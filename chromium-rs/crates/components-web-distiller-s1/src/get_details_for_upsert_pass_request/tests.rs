// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `get_details_for_upsert_pass_request_unittest.cc`.
//!
//! The C++ tests wait on a `TestFuture`. The callbacks here run on the same
//! thread as the call, so a shared slot is read after the call.
//!
//! The C++ test sends a token with non-UTF-8 bytes. The response body is a
//! `String` here, so the token uses valid UTF-8 instead.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::components::wallet::core::browser::proto::common::{
    LegalMessage, LegalMessage_Line, LegalMessage_Link,
};
use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{
    Expected, PassType, PassUpsertDetails, UserEligibility, WalletRequestError,
};

use super::GetDetailsForUpsertPassRequest;
use crate::wallet_api::{
    GetDetailsForUpsertPassRequest as ApiRequest, GetDetailsForUpsertPassResponse, RequestPassType,
    ResponseUserEligibility,
};
use crate::wallet_request::{build_client_info, WalletRequest};

/// The Chrome version of the tests, as `version_info::GetVersionNumber()` gives it.
const TEST_VERSION: &str = "120.0.6099.0";

/// A callback that stores what it is called with, as `TestFuture` does.
type Slot = Rc<RefCell<Option<Expected<PassUpsertDetails>>>>;

/// The callback that [`callback_slot`] returns.
type Callback = Box<dyn FnOnce(Expected<PassUpsertDetails>)>;

fn callback_slot() -> (Slot, Callback) {
    let slot: Slot = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&slot);
    (
        slot,
        Box::new(move |result| *sink.borrow_mut() = Some(result)),
    )
}

fn take(slot: &Slot) -> Expected<PassUpsertDetails> {
    slot.borrow_mut().take().expect("callback was not run")
}

fn response_body(response: &GetDetailsForUpsertPassResponse) -> String {
    String::from_utf8(response.encode()).expect("test response is valid UTF-8")
}

#[test]
fn get_request_url_path() {
    let (_slot, callback) = callback_slot();
    let request =
        GetDetailsForUpsertPassRequest::new(PassType::VehicleRegistration, TEST_VERSION, callback);
    assert_eq!(
        request.get_request_url_path(),
        "v1/passes:getDetailsForUpsert"
    );
}

#[test]
fn get_request_content() {
    let (_slot, callback) = callback_slot();
    let request =
        GetDetailsForUpsertPassRequest::new(PassType::VehicleRegistration, TEST_VERSION, callback);

    let request_body = request.get_request_content();
    let request_proto = ApiRequest::decode(&request_body).expect("request parses");
    let client_info = request_proto.client_info.expect("client info is set");
    assert_eq!(build_client_info(TEST_VERSION), client_info);
    let chrome_client_info = client_info
        .chrome_client_info
        .expect("chrome client info is set");
    assert_eq!(chrome_client_info.version.as_deref(), Some(TEST_VERSION));
    assert_eq!(
        request_proto.pass_type,
        Some(RequestPassType::VehicleRegistration)
    );
}

#[test]
fn on_response_success() {
    let (slot, callback) = callback_slot();
    let request = Box::new(GetDetailsForUpsertPassRequest::new(
        PassType::VehicleRegistration,
        TEST_VERSION,
        callback,
    ));

    // Non-ASCII bytes in the token check that the token is binary, not text.
    let raw_token = "test_token_\u{ff}\u{fe}";
    let legal_message = LegalMessage {
        token: Some(raw_token.as_bytes().to_vec()),
        line: vec![LegalMessage_Line {
            template: Some("By continuing, you agree to {0}.".to_string()),
            template_parameter: vec![LegalMessage_Link {
                display_text: Some("Terms".to_string()),
                url: Some("https://example.com/terms".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let response_proto = GetDetailsForUpsertPassResponse {
        legal_message: Some(legal_message.clone()),
        user_eligibility: Some(ResponseUserEligibility::Eligible),
        ..Default::default()
    };

    request.on_response(Ok(response_body(&response_proto)));

    let details = take(&slot).expect("details are returned");
    assert_eq!(details.user_eligibility, UserEligibility::Eligible);
    let actual = details.legal_message.expect("legal message is set");
    assert_eq!(actual.token.as_deref(), Some(raw_token.as_bytes()));
    assert_eq!(actual.encode(), legal_message.encode());
}

#[test]
fn on_response_ineligible() {
    let (slot, callback) = callback_slot();
    let request = Box::new(GetDetailsForUpsertPassRequest::new(
        PassType::VehicleRegistration,
        TEST_VERSION,
        callback,
    ));

    let response_proto = GetDetailsForUpsertPassResponse {
        user_eligibility: Some(ResponseUserEligibility::Ineligible),
        ..Default::default()
    };
    request.on_response(Ok(response_body(&response_proto)));

    let details = take(&slot).expect("details are returned");
    assert!(details.legal_message.is_none());
    assert_eq!(details.user_eligibility, UserEligibility::Ineligible);
}

#[test]
fn on_response_http_error() {
    let (slot, callback) = callback_slot();
    let request = Box::new(GetDetailsForUpsertPassRequest::new(
        PassType::VehicleRegistration,
        TEST_VERSION,
        callback,
    ));

    request.on_response(Err(WalletRequestError::AccessTokenFetchFailed));

    assert_eq!(take(&slot), Err(WalletRequestError::AccessTokenFetchFailed));
}

#[test]
fn on_response_parse_error() {
    let (slot, callback) = callback_slot();
    let request = Box::new(GetDetailsForUpsertPassRequest::new(
        PassType::VehicleRegistration,
        TEST_VERSION,
        callback,
    ));

    request.on_response(Ok("invalid-proto".to_string()));

    assert_eq!(take(&slot), Err(WalletRequestError::ParseResponseFailed));
}
