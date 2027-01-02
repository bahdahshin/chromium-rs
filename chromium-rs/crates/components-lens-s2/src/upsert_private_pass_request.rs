// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/network/upsert_private_pass_request.{h,cc}`.
//!
//! The request that creates or updates a private pass.
//!
//! Differences from the C++:
//! - The `features::kWalletApiPrivatePassesConsent` check is the argument
//!   `consent_feature_enabled`, and the version is the argument `version`.
//! - The session ID is a `u128`, which is `ConsentAuditor::SessionId::AsInteger()`.
//! - For a pass with no data set, the `EES-Proto-Tokenization` header is left
//!   out.

use std::time::Duration;

use chromium_proto::components::wallet::core::browser::proto::private_pass::{
    PrivatePass, PrivatePass_DataOneof,
};
use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{
    Expected, HttpResponse, UpsertPrivatePassCallback, WalletRequestError,
};
use components_web_distiller_s1::wallet_request::{
    build_client_info, WalletNetworkRequestType, WalletRequest,
};

use crate::wallet_private_pass_api::{
    SessionId, SessionIdUuid, UpsertPrivatePassRequest as ApiRequest, UpsertPrivatePassResponse,
};

/// The value of `kWalletPrivatePassData`, the data type in the tokenization.
const WALLET_PRIVATE_PASS_DATA: i32 = 574;

/// `PrivatePass::kFooFieldNumber`, `PrivatePass::Foo::kBarFieldNumber` and
/// `api::UpsertPrivatePassRequest::kPrivatePassFieldNumber` of the protos.
const ROOT_TAG: u32 = 1;
const DRIVER_LICENSE_FIELD: u32 = 2;
const DRIVER_LICENSE_NUMBER_FIELD: u32 = 2;
const PASSPORT_FIELD: u32 = 3;
const PASSPORT_NUMBER_FIELD: u32 = 2;
const ID_CARD_FIELD: u32 = 7;
const ID_NUMBER_FIELD: u32 = 2;
const REDRESS_NUMBER_FIELD: u32 = 8;
const REDRESS_NUMBER_FIELD_NUMBER: u32 = 2;
const KNOWN_TRAVELER_NUMBER_FIELD: u32 = 9;
const KNOWN_TRAVELER_NUMBER_FIELD_NUMBER: u32 = 2;

/// `BuildEESTokenizationForPass()`. `None` when the pass has no data set.
fn build_ees_tokenization_for_pass(pass: &PrivatePass) -> Option<String> {
    let (field, inner) = match &pass.data {
        Some(PrivatePass_DataOneof::DriverLicense(_)) => {
            (DRIVER_LICENSE_FIELD, DRIVER_LICENSE_NUMBER_FIELD)
        }
        Some(PrivatePass_DataOneof::Passport(_)) => (PASSPORT_FIELD, PASSPORT_NUMBER_FIELD),
        Some(PrivatePass_DataOneof::IdCard(_)) => (ID_CARD_FIELD, ID_NUMBER_FIELD),
        Some(PrivatePass_DataOneof::RedressNumber(_)) => {
            (REDRESS_NUMBER_FIELD, REDRESS_NUMBER_FIELD_NUMBER)
        }
        Some(PrivatePass_DataOneof::KnownTravelerNumber(_)) => (
            KNOWN_TRAVELER_NUMBER_FIELD,
            KNOWN_TRAVELER_NUMBER_FIELD_NUMBER,
        ),
        None => return None,
    };
    Some(format!(
        "{ROOT_TAG}.{field}.{inner};{WALLET_PRIVATE_PASS_DATA}"
    ))
}

/// `UpsertPrivatePassRequest`.
pub struct UpsertPrivatePassRequest {
    pass: PrivatePass,
    /// Set for requests that create a new pass, which have no `pass_id`.
    session_id: Option<u128>,
    consent_feature_enabled: bool,
    /// `version_info::GetVersionNumber()`, reported in the client info.
    version: String,
    callback: UpsertPrivatePassCallback,
}

impl UpsertPrivatePassRequest {
    /// `UpsertPrivatePassRequest(pass, session_id, callback)`.
    ///
    /// # Panics
    ///
    /// Panics if the pass has no `pass_id` and no session ID is given, as the
    /// C++ `CHECK` does.
    pub fn new(
        pass: PrivatePass,
        session_id: Option<u128>,
        consent_feature_enabled: bool,
        version: &str,
        callback: UpsertPrivatePassCallback,
    ) -> Self {
        assert!(
            pass.pass_id.is_some() || session_id.is_some(),
            "a session ID is required when a pass without an ID is upserted"
        );
        Self {
            pass,
            session_id,
            consent_feature_enabled,
            version: version.to_string(),
            callback,
        }
    }
}

impl WalletRequest for UpsertPrivatePassRequest {
    fn get_request_url_path(&self) -> String {
        "v1/e/privatePasses:upsert".to_string()
    }

    fn get_request_content(&self) -> Vec<u8> {
        let mut request = ApiRequest {
            private_pass: Some(self.pass.clone()),
            client_info: Some(build_client_info(&self.version)),
            session_id: None,
            unknown_fields: Vec::new(),
        };
        if let Some(session_id) = self.session_id {
            if self.consent_feature_enabled {
                request.session_id = Some(SessionId {
                    uuid: Some(SessionIdUuid {
                        most_significant_uuid_bits: Some((session_id >> 64) as u64),
                        least_significant_uuid_bits: Some(session_id as u64),
                        unknown_fields: Vec::new(),
                    }),
                    unknown_fields: Vec::new(),
                });
            }
        }
        request.encode()
    }

    fn get_request_headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![("EES-S7E-Mode".to_string(), "proto".to_string())];
        if let Some(tokenization) = build_ees_tokenization_for_pass(&self.pass) {
            headers.push(("EES-Proto-Tokenization".to_string(), tokenization));
        }
        headers
    }

    fn get_request_type(&self) -> WalletNetworkRequestType {
        WalletNetworkRequestType::UpsertPrivatePass
    }

    fn get_timeout(&self) -> Duration {
        Duration::from_millis(6500)
    }

    fn on_response(self: Box<Self>, http_response: HttpResponse) {
        let Self { callback, .. } = *self;
        let body = match http_response {
            Ok(body) => body,
            Err(error) => {
                let result: Expected<PrivatePass> = Err(error);
                callback(&result);
                return;
            }
        };
        let response = match UpsertPrivatePassResponse::decode(body.as_bytes()) {
            Ok(response) => response,
            Err(_) => {
                let result = Err(WalletRequestError::ParseResponseFailed);
                callback(&result);
                return;
            }
        };
        // `mutable_private_pass()` gives an empty pass when the response has none.
        let result = Ok(response.private_pass.unwrap_or_default());
        callback(&result);
    }
}

#[cfg(test)]
mod tests;
