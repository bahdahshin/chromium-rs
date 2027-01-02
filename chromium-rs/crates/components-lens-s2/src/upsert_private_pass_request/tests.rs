// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `upsert_private_pass_request`, ported from
//! `components/wallet/core/browser/network/upsert_private_pass_request_unittest.cc`.
//!
//! The C++ fixture enables `kWalletApiPrivatePassesConsent`, so the tests pass
//! `consent_feature_enabled = true`. The C++ session IDs are random, so the
//! tests use fixed session IDs.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::components::wallet::core::browser::proto::private_pass::{
    PrivatePass, PrivatePass_DataOneof, PrivatePass_DriverLicense, PrivatePass_Passport,
};
use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{Expected, WalletRequestError};
use components_web_distiller_s1::wallet_request::WalletRequest;

use super::UpsertPrivatePassRequest;
use crate::wallet_private_pass_api::{
    UpsertPrivatePassRequest as ApiRequest, UpsertPrivatePassResponse,
};

const VERSION: &str = "1.2.3.4";
const SESSION_ID: u128 = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210;

type Slot = Rc<RefCell<Option<Expected<PrivatePass>>>>;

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

fn passport_pass() -> PrivatePass {
    PrivatePass {
        data: Some(PrivatePass_DataOneof::Passport(
            PrivatePass_Passport::default(),
        )),
        ..PrivatePass::default()
    }
}

fn request(pass: PrivatePass, session_id: Option<u128>) -> (Slot, Box<UpsertPrivatePassRequest>) {
    let (slot, callback) = capture();
    let request = UpsertPrivatePassRequest::new(pass, session_id, true, VERSION, callback);
    (slot, Box::new(request))
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn get_request_url_path() {
    let (_slot, request) = request(passport_pass(), Some(SESSION_ID));
    assert_eq!(request.get_request_url_path(), "v1/e/privatePasses:upsert");
}

#[test]
fn get_request_headers() {
    {
        let pass = PrivatePass {
            data: Some(PrivatePass_DataOneof::DriverLicense(
                PrivatePass_DriverLicense::default(),
            )),
            ..PrivatePass::default()
        };
        let (_slot, request) = request(pass, Some(SESSION_ID));
        let headers = request.get_request_headers();
        assert_eq!(header(&headers, "EES-S7E-Mode"), Some("proto"));
        assert_eq!(
            header(&headers, "EES-Proto-Tokenization"),
            Some("1.2.2;574")
        );
    }
    {
        let (_slot, request) = request(passport_pass(), Some(SESSION_ID));
        let headers = request.get_request_headers();
        assert_eq!(header(&headers, "EES-S7E-Mode"), Some("proto"));
        assert_eq!(
            header(&headers, "EES-Proto-Tokenization"),
            Some("1.3.2;574")
        );
    }
}

#[test]
fn get_request_content() {
    let pass = PrivatePass {
        pass_id: Some("pass-id".to_string()),
        data: Some(PrivatePass_DataOneof::Passport(PrivatePass_Passport {
            owner_name: Some("owner".to_string()),
            passport_number: Some("number".to_string()),
            country_code: Some("US".to_string()),
            ..PrivatePass_Passport::default()
        })),
        ..PrivatePass::default()
    };
    let (_slot, request) = request(pass, None);
    let request_body = request.get_request_content();
    let request_proto = ApiRequest::decode(&request_body).expect("the request parses");
    let private_pass = request_proto.private_pass.expect("the pass is set");
    assert_eq!(private_pass.pass_id.as_deref(), Some("pass-id"));
    match private_pass.data {
        Some(PrivatePass_DataOneof::Passport(passport)) => {
            assert_eq!(passport.owner_name.as_deref(), Some("owner"));
            assert_eq!(passport.passport_number.as_deref(), Some("number"));
            assert_eq!(passport.country_code.as_deref(), Some("US"));
        }
        other => panic!("unexpected data {other:?}"),
    }
    let version = request_proto
        .client_info
        .and_then(|info| info.chrome_client_info)
        .and_then(|info| info.version);
    assert_eq!(version.as_deref(), Some(VERSION));
    // No session ID was provided to the constructor and hence no session_id
    // should be set. Since the `pass` has an ID and the request thus corresponds
    // to an update, providing a session ID in this test is unrealistic.
    assert!(request_proto.session_id.is_none());
}

#[test]
fn get_request_content_session_id() {
    let (_slot, request) = request(PrivatePass::default(), Some(SESSION_ID));
    let request_body = request.get_request_content();
    let request_proto = ApiRequest::decode(&request_body).expect("the request parses");
    let uuid = request_proto
        .session_id
        .and_then(|session_id| session_id.uuid)
        .expect("the session ID is set");
    assert_eq!(
        uuid.most_significant_uuid_bits,
        Some((SESSION_ID >> 64) as u64)
    );
    assert_eq!(uuid.least_significant_uuid_bits, Some(SESSION_ID as u64));
}

#[test]
fn on_response_success() {
    let (slot, request) = request(passport_pass(), Some(SESSION_ID));
    let response = UpsertPrivatePassResponse {
        private_pass: Some(PrivatePass {
            pass_id: Some("returned-id".to_string()),
            ..PrivatePass::default()
        }),
        unknown_fields: Vec::new(),
    };
    request.on_response(Ok(String::from_utf8(response.encode()).unwrap()));
    let result = take(&slot).expect("the pass is returned");
    assert_eq!(result.pass_id.as_deref(), Some("returned-id"));
}

#[test]
fn on_response_error() {
    let (slot, request) = request(passport_pass(), Some(SESSION_ID));
    request.on_response(Err(WalletRequestError::AccessTokenFetchFailed));
    assert_eq!(take(&slot), Err(WalletRequestError::AccessTokenFetchFailed));
}

#[test]
fn on_response_parse_error() {
    let (slot, request) = request(passport_pass(), Some(SESSION_ID));
    request.on_response(Ok("invalid-proto".to_string()));
    assert_eq!(take(&slot), Err(WalletRequestError::ParseResponseFailed));
}
