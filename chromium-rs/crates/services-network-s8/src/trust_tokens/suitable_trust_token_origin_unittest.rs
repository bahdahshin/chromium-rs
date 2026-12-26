// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/suitable_trust_token_origin_unittest.cc`.
//!
//! The C++ tests call the real `net::IsOriginPotentiallyTrustworthy`. Here the
//! [`TestTrust`] stand-in replaces that function, for the three origins that
//! these tests use only: `https://suitable-origin.example`,
//! `http://suitable-origin.example` and `file:///`. For these inputs the
//! stand-in gives the answers of the real function. For any other origin the
//! stand-in is not a port of the real function.

use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

use crate::trust_tokens::suitable_trust_token_origin::{
    IsOriginPotentiallyTrustworthy, SuitableTrustTokenOrigin,
};

/// Stand-in for `net::IsOriginPotentiallyTrustworthy` for the three origins
/// used in these tests: HTTPS is trustworthy, `file:` is trustworthy, and
/// HTTP is trustworthy only for localhost. The real rules are in
/// `net/base/is_potentially_trustworthy.cc`, which is not ported.
struct TestTrust;

impl IsOriginPotentiallyTrustworthy for TestTrust {
    fn is_origin_potentially_trustworthy(&self, origin: &Origin) -> bool {
        match origin.scheme() {
            b"https" | b"file" => true,
            b"http" => origin.host() == b"localhost",
            _ => false,
        }
    }
}

#[test]
fn suitable() {
    // Suitable: HTTP/HTTPS and potentially trustworthy.
    let suitable_url = gurl("https://suitable-origin.example");
    let suitable_origin = Origin::create(&Url::default(), &suitable_url);

    let created_from_url =
        SuitableTrustTokenOrigin::create_from_url(&Url::default(), &TestTrust, &suitable_url);
    let created_from_url = created_from_url.expect("created from url");
    assert_eq!(*created_from_url.origin(), suitable_origin);

    let created_from_origin = SuitableTrustTokenOrigin::create(&TestTrust, suitable_origin.clone());
    let created_from_origin = created_from_origin.expect("created from origin");
    assert_eq!(*created_from_origin.origin(), suitable_origin);

    assert_eq!(created_from_origin.serialize(), suitable_origin.serialize());
}

#[test]
fn insecure() {
    // Unsuitable: not potentially trustworthy.
    let unsuitable_url = gurl("http://suitable-origin.example");
    let unsuitable_origin = Origin::create(&Url::default(), &unsuitable_url);

    assert!(SuitableTrustTokenOrigin::create_from_url(
        &Url::default(),
        &TestTrust,
        &unsuitable_url
    )
    .is_none());
    assert!(SuitableTrustTokenOrigin::create(&TestTrust, unsuitable_origin).is_none());
}

#[test]
fn secure_but_neither_http_nor_https() {
    // Unsuitable: potentially trustworthy, but neither HTTP nor HTTPS.
    let unsuitable_url = gurl("file:///");
    let unsuitable_origin = Origin::create(&Url::default(), &unsuitable_url);

    assert!(SuitableTrustTokenOrigin::create_from_url(
        &Url::default(),
        &TestTrust,
        &unsuitable_url
    )
    .is_none());
    assert!(SuitableTrustTokenOrigin::create(&TestTrust, unsuitable_origin).is_none());
}
