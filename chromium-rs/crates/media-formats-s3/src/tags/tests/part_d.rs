// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST`s of `media/formats/hls/tags_unittest.cc` from `ParseXDiscontinuityTag`
//! to `ParseXKeyTag`.

use super::*;

#[test]
fn parse_x_discontinuity_tag() {
    let name = XDiscontinuityTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-DISCONTINUITY\n", None);
    run_empty_tag_test(name, |tag| XDiscontinuityTag::parse(tag).map(|_| ()));
}

#[test]
fn parse_x_discontinuity_sequence_tag() {
    let name = XDiscontinuitySequenceTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-DISCONTINUITY-SEQUENCE:3\n", Some("3"));
    run_decimal_integer_tag_test(name, |tag| {
        XDiscontinuitySequenceTag::parse(tag).map(|t| t.number)
    });
}

#[test]
fn parse_x_end_list_tag() {
    let name = XEndListTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-ENDLIST\n", None);
    run_empty_tag_test(name, |tag| XEndListTag::parse(tag).map(|_| ()));
}

#[test]
fn parse_x_gap_tag() {
    let name = XGapTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-GAP\n", None);
    run_empty_tag_test(name, |tag| XGapTag::parse(tag).map(|_| ()));
}

#[test]
fn parse_x_i_frames_only_tag() {
    let name = XIFramesOnlyTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-I-FRAMES-ONLY\n", None);
    run_empty_tag_test(name, |tag| XIFramesOnlyTag::parse(tag).map(|_| ()));
}

#[test]
fn parse_x_key_tag() {
    let name = XKeyTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-KEY:METHOD=NONE\n", Some("METHOD=NONE"));

    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();

    // Invalid method.
    expect_err(
        XKeyTag::parse(item(name, Some("METHOD=77")), &dict, &mut subs),
        ParseStatusCode::UnsupportedEncryptionMethod,
    );

    // If method is NONE, other attributes MUST NOT be present.
    expect_err(
        XKeyTag::parse(
            item(name, Some("METHOD=NONE,URI=\"https://example.com\"")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::ConflictingKeyTagAttributes,
    );
    expect_err(
        XKeyTag::parse(
            item(
                name,
                Some("METHOD=NONE,IV=0xf4d52cf0dc02329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::ConflictingKeyTagAttributes,
    );
    expect_err(
        XKeyTag::parse(
            item(name, Some("METHOD=NONE,KEYFORMAT=identity")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::ConflictingKeyTagAttributes,
    );
    expect_err(
        XKeyTag::parse(
            item(name, Some("METHOD=NONE,KEYFORMATVERSIONS=1/2/3")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::ConflictingKeyTagAttributes,
    );

    // No IV when method is SAMPLE-AES-CTR.
    expect_err(
        XKeyTag::parse(
            item(
                name,
                Some("METHOD=SAMPLE-AES-CTR,IV=0xf4d52cf0dc02329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::MissingKeyAttribute,
    );

    // Invalid IV.
    expect_err(
        XKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,IV=0xf4d52cf0dc2329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::MissingKeyAttribute,
    );

    // Not allowed certain methods with clearkey or widevine.
    expect_err(
        XKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,FORMAT=\"org.w3.clearkey\",IV=0xf4d52cf0dc02329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::MissingKeyAttribute,
    );
    // Not allowed certain methods with clearkey or widevine.
    expect_err(
        XKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-256,FORMAT=\"org.w3.clearkey\",IV=0xf4d52cf0dc02329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::MissingKeyAttribute,
    );

    {
        let result = expect_ok(XKeyTag::parse(
            item(name, Some("METHOD=NONE")),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::None);
        assert!(result.uri.is_none());
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Identity);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,URI=\"https://example.com\",IV=0xf4d52cf0dc02329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::Aes128);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        let iv = result.iv.as_ref().expect("an IV");
        assert_eq!(iv[0], 0xf4d5_2cf0_dc02_329c);
        assert_eq!(iv[1], 0x3ad6_5787_4459_0658);
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Identity);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,URI=\"https://example.com\",KEYFORMAT=\"supersecretcrypto\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::Aes128);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Unsupported);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some(
                    "METHOD=SAMPLE-AES,URI=\"https://example.com\",KEYFORMAT=\"supersecretcrypto\"",
                ),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::SampleAes);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Unsupported);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=SAMPLE-AES-CTR,URI=\"https://example.com\",KEYFORMAT=\"supersecretcrypto\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::SampleAesCtr);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Unsupported);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=SAMPLE-AES-CTR,URI=\"https://example.com\",KEYFORMAT=\"urn:uuid:3ea8778f-7742-4bf9-b18b-e834b2acbd47\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::SampleAesCtr);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::ClearKeyCenc);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=SAMPLE-AES,URI=\"https://example.com\",KEYFORMAT=\"urn:uuid:be58615b-19c4-4684-88b3-c8c57e99e957\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::SampleAes);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::ClearKeyCbcs);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=SAMPLE-AES-CTR,URI=\"https://example.com\",KEYFORMAT=\"org.w3.clearkey\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::SampleAesCtr);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::ClearKey);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,URI=\"https://example.com\",KEYFORMAT=\"urn:uuid:3ea8778f-7742-4bf9-b18b-e834b2acbd47\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::Aes128);
        assert_eq!(
            result.uri.as_ref().map(|u| u.str()),
            Some("https://example.com".as_bytes())
        );
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::ClearKeyCenc);
        assert!(result.keyformat_versions.is_none());
    }
}
