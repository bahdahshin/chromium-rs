// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_proto::wire::Message;

use super::*;
use crate::features::SITE_TOKEN_PROVIDER_ENABLED;
use crate::site_token_data::{
    GeneratePlatformSiteTokensRequest, GeneratePlatformSiteTokensResponse, SiteToken,
};
use crate::site_token_test_utils::{FakeIdentity, FakeLoader};

fn features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SITE_TOKEN_PROVIDER_ENABLED, true);
    features.set_param(&SITE_TOKEN_PROVIDER_ENABLED, "oauth2_scope", "test_scope");
    features.set_param(
        &SITE_TOKEN_PROVIDER_ENABLED,
        "site_token_endpoint_url",
        "https://example.com/fetch",
    );
    features
}

/// Signs in, runs one fetch to completion and returns the callback's result.
fn fetch_tokens(loader: &Rc<FakeLoader>) -> Option<TokenMap> {
    let identity = Rc::new(FakeIdentity::default());
    identity.sign_in();
    let received: Rc<RefCell<Option<Option<TokenMap>>>> = Rc::new(RefCell::new(None));
    let provider = create(identity, Rc::clone(loader), features());
    let sink = Rc::clone(&received);
    provider.set_token_update_callback(Rc::new(move |tokens| {
        *sink.borrow_mut() = Some(tokens);
    }));
    provider.update_state();
    let result = received.borrow_mut().take();
    result.flatten()
}

#[test]
fn fetches_successfully() {
    let mut token = SiteToken::default();
    token.domain = "site-1".to_owned();
    token.token = "token-value-123".to_owned();
    let mut response = GeneratePlatformSiteTokensResponse::default();
    response.site_tokens.push(token);
    let loader = FakeLoader::answering(200, &response.encode());

    let tokens = fetch_tokens(&loader).expect("the fetch succeeds");
    assert_eq!(tokens.len(), 1);
    assert_eq!(
        tokens.get("site-1").map(String::as_str),
        Some("token-value-123")
    );

    // The request asks for the tokens of the signed-in user.
    let requests = loader.requests.borrow();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.url.spec(), b"https://example.com/fetch");
    let (body, content_type) = request.body.clone().expect("the request has a body");
    assert_eq!(content_type, "application/x-protobuf");
    let decoded = GeneratePlatformSiteTokensRequest::decode(body.as_bytes())
        .expect("the body is a request proto");
    assert_eq!(decoded.name, "users/me");
}

#[test]
fn reports_failure_on_server_error() {
    let loader = FakeLoader::answering(500, b"");
    assert_eq!(fetch_tokens(&loader), None);
}

#[test]
fn reports_failure_on_unparseable_response() {
    let loader = FakeLoader::answering(200, b"not a proto");
    assert_eq!(fetch_tokens(&loader), None);
}

#[test]
fn normalize_domain_test() {
    assert_eq!(normalize_domain("example.com"), "example.com");
    assert_eq!(normalize_domain("www.example.com"), "example.com");
    assert_eq!(normalize_domain("WWW.EXAMPLE.COM"), "example.com");
    assert_eq!(normalize_domain("sub.example.com"), "sub.example.com");
    assert_eq!(normalize_domain("localhost"), "localhost");
}

#[test]
fn parse_allowlisted_domains_test() {
    let domains = parse_allowlisted_domains("example.com, www.example2.com , Sub.Example3.Com ,, ");
    assert_eq!(domains.len(), 3);
    assert!(domains.contains("example.com"));
    assert!(domains.contains("example2.com"));
    assert!(domains.contains("sub.example3.com"));
}
