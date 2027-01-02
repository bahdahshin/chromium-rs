// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/wallet/core/browser/network/get_details_for_upsert_pass_request.h`
//! and `.cc`: the request for the details that a pass upsert needs, such as the
//! legal message and the user eligibility.
//!
//! Differences from the C++: the callback is a `Box<dyn FnOnce>`, which can
//! never be null, so the `CHECK` on it is not needed. The version that the
//! request reports is `version_info::GetVersionNumber()` in C++, which is not in
//! a crate, so the constructor takes it.

use std::time::Duration;

use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{
    Expected, GetDetailsForUpsertPassCallback, HttpResponse, PassType, PassUpsertDetails,
    UserEligibility, WalletRequestError,
};

use crate::wallet_api::{
    GetDetailsForUpsertPassRequest as ApiRequest, GetDetailsForUpsertPassResponse, RequestPassType,
    ResponseUserEligibility,
};
use crate::wallet_request::{build_client_info, WalletNetworkRequestType, WalletRequest};

/// `ToProtoPassType`.
fn to_proto_pass_type(pass_type: PassType) -> RequestPassType {
    match pass_type {
        PassType::VehicleRegistration => RequestPassType::VehicleRegistration,
        PassType::LoyaltyCard => RequestPassType::LoyaltyCard,
        PassType::Unspecified => RequestPassType::Unspecified,
    }
}

/// `FromProtoUserEligibility`.
fn from_proto_user_eligibility(
    user_eligibility: Option<ResponseUserEligibility>,
) -> UserEligibility {
    match user_eligibility {
        Some(ResponseUserEligibility::Eligible) => UserEligibility::Eligible,
        Some(ResponseUserEligibility::Ineligible) => UserEligibility::Ineligible,
        Some(ResponseUserEligibility::Unspecified) => UserEligibility::Unspecified,
        // The proto getter returns the default for an unset field, and the
        // switch falls through to `kUnspecified` for any other number.
        None | Some(ResponseUserEligibility::Unknown(_)) => UserEligibility::Unspecified,
    }
}

/// `GetDetailsForUpsertPassRequest`.
pub struct GetDetailsForUpsertPassRequest {
    pass_type: PassType,
    /// `version_info::GetVersionNumber()`, reported in the client info.
    version: String,
    callback: GetDetailsForUpsertPassCallback,
}

impl GetDetailsForUpsertPassRequest {
    /// `GetDetailsForUpsertPassRequest(pass_type, callback)`, with the Chrome
    /// version that the client info reports.
    pub fn new(
        pass_type: PassType,
        version: &str,
        callback: GetDetailsForUpsertPassCallback,
    ) -> Self {
        Self {
            pass_type,
            version: version.to_string(),
            callback,
        }
    }
}

impl WalletRequest for GetDetailsForUpsertPassRequest {
    fn get_request_url_path(&self) -> String {
        "v1/passes:getDetailsForUpsert".to_string()
    }

    fn get_request_content(&self) -> Vec<u8> {
        let request = ApiRequest {
            client_info: Some(build_client_info(&self.version)),
            pass_type: Some(to_proto_pass_type(self.pass_type)),
            unknown_fields: Vec::new(),
        };
        request.encode()
    }

    fn get_request_type(&self) -> WalletNetworkRequestType {
        WalletNetworkRequestType::GetDetailsForUpsertPass
    }

    fn get_timeout(&self) -> Duration {
        Duration::from_millis(6500)
    }

    fn on_response(self: Box<Self>, http_response: HttpResponse) {
        let Self { callback, .. } = *self;
        let body = match http_response {
            Ok(body) => body,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };
        let response = match GetDetailsForUpsertPassResponse::decode(body.as_bytes()) {
            Ok(response) => response,
            Err(_) => {
                callback(Err(WalletRequestError::ParseResponseFailed));
                return;
            }
        };
        // The server omits `legal_message` (which also carries the context `token`)
        // if the user/account is not eligible for disclosures (e.g. non-US regions or
        // missing capabilities). In this case, `legal_message` is `None`, and
        // the client proceeds with the regular save flow without legal disclosures.
        let legal_message = response.legal_message;
        let details: Expected<PassUpsertDetails> = Ok(PassUpsertDetails {
            legal_message,
            user_eligibility: from_proto_user_eligibility(response.user_eligibility),
        });
        callback(details);
    }
}

#[cfg(test)]
mod tests;
