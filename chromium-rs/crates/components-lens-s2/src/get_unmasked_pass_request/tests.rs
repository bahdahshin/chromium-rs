// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `get_unmasked_pass_request`, ported from
//! `components/wallet/core/browser/network/get_unmasked_pass_request_unittest.cc`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::components::wallet::core::browser::proto::private_pass::{
    PrivatePass, PrivatePass_DataOneof, PrivatePass_Passport,
};
use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{Expected, WalletRequestError};
use components_web_distiller_s1::wallet_request::WalletRequest;

use super::GetUnmaskedPassRequest;
use crate::wallet_private_pass_api::{
    GetPrivatePassResult, GetPrivatePassResultOneof, GetPrivatePassesRequest,
    GetPrivatePassesResponse,
};

const VERSION: &str = "1.2.3.4";

type Slot = Rc<RefCell<Option<Expected<PrivatePass>>>>;

/// A callback that stores the result, as `TestFuture::GetCallback()` does.
#[allow(clippy::type_complexity)]
fn capture() -> (Slot, Box<dyn FnOnce(&Expected<PrivatePass>)>) {
    let slot: Slot = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&slot);
    (
        slot,
        Box::new(move |result: &Expected<PrivatePass>| {
            *sink.borrow_mut() = Some(result.clone());
        }),
    )
}

fn take(slot: &Slot) -> Expected<PrivatePass> {
    slot.borrow_mut().take().expect("the callback ran")
}

fn request(pass_id: &str) -> (Slot, Box<GetUnmaskedPassRequest>) {
    let (slot, callback) = capture();
    let request = GetUnmaskedPassRequest::new(pass_id, VERSION, callback);
    (slot, Box::new(request))
}

#[test]
fn get_request_url_path() {
    let (_slot, request) = request("pass-id");
    assert_eq!(
        request.get_request_url_path(),
        "v1/e/privatePasses:batchGet"
    );
}

#[test]
fn get_request_content() {
    let (_slot, request) = request("pass-id");
    let request_body = request.get_request_content();
    let request_proto = GetPrivatePassesRequest::decode(&request_body).expect("the request parses");
    assert_eq!(request_proto.pass_ids.len(), 1);
    assert_eq!(request_proto.pass_ids[0], "pass-id");
    let version = request_proto
        .client_info
        .and_then(|info| info.chrome_client_info)
        .and_then(|info| info.version);
    assert_eq!(version.as_deref(), Some(VERSION));
}

#[test]
fn on_response_success() {
    let (slot, request) = request("pass-id");
    let passport = PrivatePass_Passport {
        passport_number: Some("secret-number".to_string()),
        ..PrivatePass_Passport::default()
    };
    let pass = PrivatePass {
        pass_id: Some("pass-id".to_string()),
        data: Some(PrivatePass_DataOneof::Passport(passport)),
        ..PrivatePass::default()
    };
    let response = GetPrivatePassesResponse {
        results: vec![GetPrivatePassResult {
            pass_id: Some("pass-id".to_string()),
            result: Some(GetPrivatePassResultOneof::PrivatePass(Box::new(pass))),
            unknown_fields: Vec::new(),
        }],
        unknown_fields: Vec::new(),
    };
    request.on_response(Ok(String::from_utf8(response.encode()).unwrap()));
    let result = take(&slot).expect("the pass is returned");
    assert_eq!(result.pass_id.as_deref(), Some("pass-id"));
    match result.data {
        Some(PrivatePass_DataOneof::Passport(passport)) => {
            assert_eq!(passport.passport_number.as_deref(), Some("secret-number"));
        }
        other => panic!("unexpected data {other:?}"),
    }
}

#[test]
fn on_response_result_error() {
    let (slot, request) = request("pass-id");
    let response = GetPrivatePassesResponse {
        results: vec![GetPrivatePassResult {
            pass_id: Some("pass-id".to_string()),
            // INVALID_ARGUMENT
            result: Some(GetPrivatePassResultOneof::Error(
                chromium_proto::components::wallet::core::browser::proto::common::RpcStatus {
                    code: Some(3),
                    message: Some("Invalid ID".to_string()),
                    details: Vec::new(),
                    unknown_fields: Vec::new(),
                },
            )),
            unknown_fields: Vec::new(),
        }],
        unknown_fields: Vec::new(),
    };
    request.on_response(Ok(String::from_utf8(response.encode()).unwrap()));
    assert_eq!(take(&slot), Err(WalletRequestError::GenericError));
}

#[test]
fn on_response_empty_results() {
    let (slot, request) = request("pass-id");
    let response = GetPrivatePassesResponse::default();
    request.on_response(Ok(String::from_utf8(response.encode()).unwrap()));
    assert_eq!(take(&slot), Err(WalletRequestError::GenericError));
}

#[test]
fn on_response_http_error() {
    let (slot, request) = request("pass-id");
    request.on_response(Err(WalletRequestError::AccessTokenFetchFailed));
    assert_eq!(take(&slot), Err(WalletRequestError::AccessTokenFetchFailed));
}

#[test]
fn on_response_parse_error() {
    let (slot, request) = request("pass-id");
    request.on_response(Ok("invalid-proto".to_string()));
    assert_eq!(take(&slot), Err(WalletRequestError::ParseResponseFailed));
}
