// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `upsert_public_pass_request`, ported from
//! `components/wallet/core/browser/network/upsert_public_pass_request_unittest.cc`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::wire::Message;
use components_offline_pages_s2::wallet_http_client::{Expected, WalletRequestError};
use components_web_distiller_s1::wallet_request::WalletRequest;

use super::UpsertPublicPassRequest;
use crate::wallet_private_pass_api::{
    Pass, PassDataOneof, PassLoyaltyCard, UpsertPassRequest, UpsertPassResponse,
};

const VERSION: &str = "1.2.3.4";

type Slot = Rc<RefCell<Option<Expected<String>>>>;

#[allow(clippy::type_complexity)]
fn capture() -> (Slot, Box<dyn FnOnce(&Expected<String>)>) {
    let slot: Slot = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&slot);
    (
        slot,
        Box::new(move |result: &Expected<String>| {
            *sink.borrow_mut() = Some(result.clone());
        }),
    )
}

fn take(slot: &Slot) -> Expected<String> {
    slot.borrow_mut().take().expect("the callback ran")
}

fn request(pass: Pass) -> (Slot, Box<UpsertPublicPassRequest>) {
    let (slot, callback) = capture();
    (
        slot,
        Box::new(UpsertPublicPassRequest::new(pass, VERSION, callback)),
    )
}

#[test]
fn get_request_url_path() {
    let (_slot, request) = request(Pass::default());
    assert_eq!(request.get_request_url_path(), "v1/passes:upsert");
}

#[test]
fn get_request_content_loyalty_card() {
    let pass = Pass {
        data: Some(PassDataOneof::LoyaltyCard(PassLoyaltyCard {
            program_name: Some("p1".to_string()),
            merchant_name: Some("i1".to_string()),
            loyalty_number: Some("m1".to_string()),
            unknown_fields: Vec::new(),
        })),
        ..Pass::default()
    };
    let (_slot, request) = request(pass);
    let request_body = request.get_request_content();
    let request_proto = UpsertPassRequest::decode(&request_body).expect("the request parses");

    // Verify pass
    let pass_proto = request_proto.pass.expect("the pass is set");
    // Verify loyalty_card
    match pass_proto.data {
        Some(PassDataOneof::LoyaltyCard(card)) => {
            assert_eq!(card.merchant_name.as_deref(), Some("i1"));
            assert_eq!(card.loyalty_number.as_deref(), Some("m1"));
            assert_eq!(card.program_name.as_deref(), Some("p1"));
        }
        other => panic!("unexpected data {other:?}"),
    }
    // Verify client_info
    let version = request_proto
        .client_info
        .and_then(|info| info.chrome_client_info)
        .and_then(|info| info.version);
    assert_eq!(version.as_deref(), Some(VERSION));
}

#[test]
fn get_request_content_with_pass_id() {
    let pass = Pass {
        pass_id: Some("pass-id".to_string()),
        ..Pass::default()
    };
    let (_slot, request) = request(pass);
    let request_body = request.get_request_content();
    let request_proto = UpsertPassRequest::decode(&request_body).expect("the request parses");
    let pass_proto = request_proto.pass.expect("the pass is set");
    assert_eq!(pass_proto.pass_id.as_deref(), Some("pass-id"));
}

#[test]
fn on_response_success() {
    let (slot, request) = request(Pass::default());
    let response = UpsertPassResponse {
        pass_id: Some("pass-id".to_string()),
        unknown_fields: Vec::new(),
    };
    request.on_response(Ok(String::from_utf8(response.encode()).unwrap()));
    assert_eq!(take(&slot), Ok("pass-id".to_string()));
}

#[test]
fn on_response_error() {
    let (slot, request) = request(Pass::default());
    request.on_response(Err(WalletRequestError::AccessTokenFetchFailed));
    assert_eq!(take(&slot), Err(WalletRequestError::AccessTokenFetchFailed));
}
