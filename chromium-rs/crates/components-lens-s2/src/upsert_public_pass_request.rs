// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/network/upsert_public_pass_request.{h,cc}`.
//!
//! The request that creates or updates a public pass. The version that the
//! client info reports (`version_info::GetVersionNumber()` in C++) is given by
//! the caller.

use std::time::Duration;

use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{
    Expected, HttpResponse, UpsertPublicPassCallback, WalletRequestError,
};
use components_web_distiller_s1::wallet_request::{
    build_client_info, WalletNetworkRequestType, WalletRequest,
};

use crate::wallet_private_pass_api::{Pass, UpsertPassRequest, UpsertPassResponse};

/// `UpsertPublicPassRequest`.
pub struct UpsertPublicPassRequest {
    pass: Pass,
    /// `version_info::GetVersionNumber()`, reported in the client info.
    version: String,
    callback: UpsertPublicPassCallback,
}

impl UpsertPublicPassRequest {
    /// `UpsertPublicPassRequest(pass, callback)`.
    pub fn new(pass: Pass, version: &str, callback: UpsertPublicPassCallback) -> Self {
        Self {
            pass,
            version: version.to_string(),
            callback,
        }
    }
}

impl WalletRequest for UpsertPublicPassRequest {
    fn get_request_url_path(&self) -> String {
        "v1/passes:upsert".to_string()
    }

    fn get_request_content(&self) -> Vec<u8> {
        let request = UpsertPassRequest {
            pass: Some(self.pass.clone()),
            client_info: Some(build_client_info(&self.version)),
            unknown_fields: Vec::new(),
        };
        request.encode()
    }

    fn get_request_type(&self) -> WalletNetworkRequestType {
        WalletNetworkRequestType::UpsertPass
    }

    fn get_timeout(&self) -> Duration {
        Duration::from_millis(6500)
    }

    fn on_response(self: Box<Self>, http_response: HttpResponse) {
        let Self { callback, .. } = *self;
        let body = match http_response {
            Ok(body) => body,
            Err(error) => {
                let result: Expected<String> = Err(error);
                callback(&result);
                return;
            }
        };
        let response = match UpsertPassResponse::decode(body.as_bytes()) {
            Ok(response) => response,
            Err(_) => {
                let result = Err(WalletRequestError::ParseResponseFailed);
                callback(&result);
                return;
            }
        };
        // `mutable_pass_id()` gives an empty string when the response has none.
        let result = Ok(response.pass_id.unwrap_or_default());
        callback(&result);
    }
}

#[cfg(test)]
mod tests;
