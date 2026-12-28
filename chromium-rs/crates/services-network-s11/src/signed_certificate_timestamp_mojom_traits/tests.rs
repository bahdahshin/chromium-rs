// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/signed_certificate_timestamp_mojom_traits_unittest.cc`.
//!
//! The C++ tests serialize with `mojo::test::SerializeAndDeserialize`. Here the
//! round trip is the trait functions, without the wire form. The scheme
//! values are the TLS SignatureScheme code points of RFC 8446. The BoringSSL
//! header that defines them is not in the source tree, so they are written
//! here as numbers. The C++ test also round-trips `SSL_SIGN_ML_DSA_44`, which is
//! not confirmed in the tree and is left out.

use std::sync::Arc;

use chromium_base::time::Time;

use super::*;

/// The C++ `SerializeAndDeserialize` round trip of a `DigitallySigned`.
fn digitally_signed_round_trip(original: &DigitallySigned) -> Option<DigitallySigned> {
    digitally_signed_from_mojom(digitally_signed_to_mojom(original))
}

#[test]
fn digitally_signed_traits_roundtrips() {
    // The scheme is passed through uninterpreted, so values that are not
    // implemented (or not assigned) must round-trip too.
    for scheme in [0x0000u16, 0x0401, 0x0403, 0xffff] {
        let original = DigitallySigned {
            signature_scheme: scheme,
            signature_data: vec![(scheme & 0xff) as u8; 5],
        };
        let copied = digitally_signed_round_trip(&original);
        assert_eq!(Some(original), copied, "with signature_scheme {scheme}");
    }
}

#[test]
fn digitally_signed_traits_empty_signature_rejected() {
    let original = DigitallySigned {
        signature_scheme: 0x0403,
        signature_data: Vec::new(),
    };
    assert_eq!(None, digitally_signed_round_trip(&original));
}

fn sample_sct() -> SignedCertificateTimestamp {
    SignedCertificateTimestamp {
        version: Version::V1,
        log_id: b"log-id".to_vec(),
        timestamp: Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_millis(1_500),
        extensions: vec![0x01, 0x02],
        signature: DigitallySigned {
            signature_scheme: 0x0403,
            signature_data: vec![0xaa, 0xbb, 0xcc],
        },
        origin: Origin::SCT_FROM_OCSP_RESPONSE,
        log_description: b"Example log".to_vec(),
    }
}

#[test]
fn sct_round_trip_keeps_fields() {
    let original = sample_sct();
    let mojom = sct_to_mojom(&original).expect("the sample SCT has a mojom form");
    let copied = sct_from_mojom(mojom).expect("the signature is not empty");
    assert_eq!(original, *copied);
}

#[test]
fn sct_every_origin_round_trips() {
    for origin in [
        Origin::SCT_EMBEDDED,
        Origin::SCT_FROM_TLS_EXTENSION,
        Origin::SCT_FROM_OCSP_RESPONSE,
    ] {
        let mut original = sample_sct();
        original.origin = origin;
        let mojom = sct_to_mojom(&original).expect("a known origin has a mojom form");
        assert_eq!(origin, sct_origin_from_mojom(mojom.origin));
        assert_eq!(Some(mojom.origin), sct_origin_to_mojom(origin));
    }
}

#[test]
fn sct_unknown_origin_and_version_have_no_mojom_form() {
    // SCT_ORIGIN_MAX is the C++ NOTREACHED() case of ToMojom.
    assert_eq!(None, sct_origin_to_mojom(Origin::SCT_ORIGIN_MAX));
    assert_eq!(None, sct_origin_to_mojom(Origin(7)));
    assert_eq!(None, sct_version_to_mojom(Version(1)));

    let mut sct = sample_sct();
    sct.version = Version(1);
    assert_eq!(None, sct_to_mojom(&sct));
}

#[test]
fn sct_non_utf8_log_id_has_no_mojom_form() {
    // A mojom string is valid UTF-8, so a binary log_id is not sent as one.
    let mut sct = sample_sct();
    sct.log_id = vec![0xff, 0xfe];
    assert_eq!(None, sct_to_mojom(&sct));

    let mut sct = sample_sct();
    sct.log_description = vec![0xc3];
    assert_eq!(None, sct_to_mojom(&sct));
}

#[test]
fn sct_empty_signature_is_rejected_on_read() {
    let mut mojom = sct_to_mojom(&sample_sct()).expect("the sample SCT has a mojom form");
    mojom.signature.signature.clear();
    assert!(sct_from_mojom(mojom).is_none());
}

#[test]
fn sct_null_handling() {
    let mut value: Option<Arc<SignedCertificateTimestamp>> = Some(Arc::new(sample_sct()));
    assert!(!sct_is_null(&value));
    sct_set_to_null(&mut value);
    assert!(sct_is_null(&value));
    assert!(value.is_none());
}
