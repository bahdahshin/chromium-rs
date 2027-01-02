// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/network/get_unmasked_pass_request.{h,cc}`.
//!
//! The request for one unmasked private pass. The version that the client info
//! reports (`version_info::GetVersionNumber()` in C++) is given by the caller.

use std::time::Duration;

use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{
    Expected, GetUnmaskedPassCallback, HttpResponse, WalletRequestError,
};
use components_web_distiller_s1::wallet_request::{
    build_client_info, WalletNetworkRequestType, WalletRequest,
};

use crate::wallet_private_pass_api::{
    GetPrivatePassResultOneof, GetPrivatePassesRequest, GetPrivatePassesResponse,
};

/// `GetUnmaskedPassRequest`.
pub struct GetUnmaskedPassRequest {
    pass_id: String,
    /// `version_info::GetVersionNumber()`, reported in the client info.
    version: String,
    callback: GetUnmaskedPassCallback,
}

impl GetUnmaskedPassRequest {
    /// `GetUnmaskedPassRequest(pass_id, callback)`.
    pub fn new(pass_id: &str, version: &str, callback: GetUnmaskedPassCallback) -> Self {
        Self {
            pass_id: pass_id.to_string(),
            version: version.to_string(),
            callback,
        }
    }
}

impl WalletRequest for GetUnmaskedPassRequest {
    fn get_request_url_path(&self) -> String {
        "v1/e/privatePasses:batchGet".to_string()
    }

    fn get_request_content(&self) -> Vec<u8> {
        let request = GetPrivatePassesRequest {
            pass_ids: vec![self.pass_id.clone()],
            client_info: Some(build_client_info(&self.version)),
            unknown_fields: Vec::new(),
        };
        request.encode()
    }

    fn get_request_type(&self) -> WalletNetworkRequestType {
        WalletNetworkRequestType::GetUnmaskedPrivatePass
    }

    fn get_timeout(&self) -> Duration {
        Duration::from_secs(30)
    }

    fn on_response(self: Box<Self>, http_response: HttpResponse) {
        let Self { callback, .. } = *self;
        let body = match http_response {
            Ok(body) => body,
            Err(error) => {
                let result: Expected<_> = Err(error);
                callback(&result);
                return;
            }
        };
        let response = match GetPrivatePassesResponse::decode(body.as_bytes()) {
            Ok(response) => response,
            Err(_) => {
                let result = Err(WalletRequestError::ParseResponseFailed);
                callback(&result);
                return;
            }
        };
        // Since only one pass was requested, only the first result is used.
        let Some(first) = response.results.into_iter().next() else {
            let result = Err(WalletRequestError::GenericError);
            callback(&result);
            return;
        };
        // An error result and a missing pass are both generic errors: the RpcStatus
        // is not mapped to a WalletRequestError.
        let result = match first.result {
            Some(GetPrivatePassResultOneof::PrivatePass(pass)) => Ok(*pass),
            Some(GetPrivatePassResultOneof::Error(_)) | None => {
                Err(WalletRequestError::GenericError)
            }
        };
        callback(&result);
    }
}

#[cfg(test)]
mod tests;
