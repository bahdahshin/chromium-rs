// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST`s of `media/formats/hls/tags_unittest.cc` from `ParseXMapTag` to
//! `ParseXPartTag`.

use super::*;

/// `TimeDelta::FiniteMax().InSeconds()`, the `MaxSeconds()` of the C++ test.
fn max_seconds() -> i64 {
    TimeDelta::from_micros(i64::MAX - 1).in_secs()
}

#[test]
fn parse_x_map_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XMap.to_tag_name(),
        "#EXT-X-MAP:URI=\"foo.ts\",BYTERANGE=12@0\n",
        Some("URI=\"foo.ts\",BYTERANGE=12@0"),
    );

    let name = XMapTag::NAME.to_tag_name();
    let mut variable_dict = create_basic_dictionary();
    assert!(variable_dict.insert(create_var_name("ONE"), b"1".to_vec()));
    assert!(variable_dict.insert(create_var_name("TWO"), b"2".to_vec()));
    assert!(variable_dict.insert(create_var_name("THREE"), b"3".to_vec()));
    let mut sub_buffer = SubstitutionBuffer::new();
    let dict = &variable_dict;
    let parse = |content: Option<&str>, buf: &mut SubstitutionBuffer| {
        XMapTag::parse(item(name, content), dict, buf)
    };

    // The URI attribute is required.
    expect_err(parse(None, &mut sub_buffer), ParseStatusCode::NoTagBody);
    expect_err(
        parse(Some(""), &mut sub_buffer),
        ParseStatusCode::MissingMapAttribute,
    );
    expect_err(
        parse(Some("BYTERANGE=12"), &mut sub_buffer),
        ParseStatusCode::MissingMapAttribute,
    );
    expect_err(
        parse(Some("URI=foo.ts"), &mut sub_buffer),
        ParseStatusCode::FailedToParseQuotedString,
    );
    let result = expect_ok(parse(Some("URI=\"foo.ts\",FUTURE=PROOF"), &mut sub_buffer));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    assert!(result.byte_range.is_none());

    // The URI attribute is subject to variable substitution.
    expect_err(
        parse(Some("URI=\"{$UNDEFINED}.ts\""), &mut sub_buffer),
        ParseStatusCode::VariableUndefined,
    );
    let result = expect_ok(parse(Some("URI=\"{$FOO}_{$BAR}.ts\""), &mut sub_buffer));
    assert_eq!(result.uri.str(), "bar_baz.ts".as_bytes());
    assert!(result.byte_range.is_none());

    // Test the BYTERANGE attribute.
    expect_err(
        parse(
            Some("URI=\"foo.ts\",BYTERANGE=\"{$UNDEFINED}\""),
            &mut sub_buffer,
        ),
        ParseStatusCode::VariableUndefined,
    );
    expect_err(
        parse(Some("URI=\"foo.ts\",BYTERANGE=\"\""), &mut sub_buffer),
        ParseStatusCode::FailedToParseQuotedString,
    );
    let result = expect_ok(parse(
        Some("URI=\"foo.ts\",BYTERANGE=\"10\""),
        &mut sub_buffer,
    ));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    let range = result.byte_range.expect("a byte range");
    assert_eq!(range.length, 10);
    assert_eq!(range.offset, None);

    // The BYTERANGE attribute is subject to variable substitution.
    let result = expect_ok(parse(
        Some("URI=\"foo.ts\",BYTERANGE=\"{$ONE}{$TWO}@{$THREE}\""),
        &mut sub_buffer,
    ));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    let range = result.byte_range.expect("a byte range");
    assert_eq!(range.length, 12);
    assert_eq!(range.offset, Some(3));
}

#[test]
fn parse_x_media_sequence_tag() {
    let name = XMediaSequenceTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-MEDIA-SEQUENCE:3\n", Some("3"));
    run_decimal_integer_tag_test(name, |tag| XMediaSequenceTag::parse(tag).map(|t| t.number));
}

#[test]
fn parse_x_part_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XPart.to_tag_name(),
        "#EXT-X-PART:URI=\"foo.ts\",DURATION=1\n",
        Some("URI=\"foo.ts\",DURATION=1"),
    );

    let name = XPartTag::NAME.to_tag_name();
    let mut variable_dict = create_basic_dictionary();
    assert!(variable_dict.insert(create_var_name("NUMBER"), b"9".to_vec()));
    let mut sub_buffer = SubstitutionBuffer::new();
    let dict = &variable_dict;
    let parse = |content: Option<&str>, buf: &mut SubstitutionBuffer| {
        XPartTag::parse(item(name, content), dict, buf)
    };

    // The URI and DURATION attributes are required.
    expect_err(parse(None, &mut sub_buffer), ParseStatusCode::NoTagBody);
    expect_err(
        parse(Some(""), &mut sub_buffer),
        ParseStatusCode::MissingPartAttribute,
    );
    expect_err(
        parse(Some("URI=\"foo.ts\""), &mut sub_buffer),
        ParseStatusCode::MissingPartAttribute,
    );
    expect_err(
        parse(Some("DURATION=1"), &mut sub_buffer),
        ParseStatusCode::MissingPartAttribute,
    );
    expect_err(
        parse(Some("URI=\"\",DURATION=1"), &mut sub_buffer),
        ParseStatusCode::FailedToParseQuotedString,
    );
    let result = expect_ok(parse(Some("URI=\"foo.ts\",DURATION=1"), &mut sub_buffer));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    assert_eq!(result.duration, TimeDelta::from_secs(1));
    assert!(result.byte_range.is_none());
    assert!(!result.independent);
    assert!(!result.gap);

    // Test URI attribute.
    expect_err(
        parse(Some("URI=\"{$UNDEFINED}.ts\",DURATION=1"), &mut sub_buffer),
        ParseStatusCode::VariableUndefined,
    );
    let result = expect_ok(parse(Some("URI=\"{$BAR}.ts\",DURATION=1"), &mut sub_buffer));
    assert_eq!(result.uri.str(), "baz.ts".as_bytes());
    assert_eq!(result.duration, TimeDelta::from_secs(1));
    assert!(result.byte_range.is_none());
    assert!(!result.independent);
    assert!(!result.gap);

    // Test DURATION attribute.
    let max = max_seconds();
    let duration = format!("URI=\"foo.ts\",DURATION={max}");
    let result = expect_ok(parse(Some(&duration), &mut sub_buffer));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    expect_roughly_equal(result.duration, TimeDelta::from_secs(max));
    assert!(result.byte_range.is_none());
    assert!(!result.independent);
    assert!(!result.gap);
    let overflow = format!("URI=\"foo.ts\",DURATION={}", max + 1);
    expect_err(
        parse(Some(&overflow), &mut sub_buffer),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );

    // Test BYTERANGE attribute.
    expect_err(
        parse(
            Some("URI=\"foo.ts\",DURATION=1,BYTERANGE=\"{$UNDEFINED}\""),
            &mut sub_buffer,
        ),
        ParseStatusCode::VariableUndefined,
    );
    expect_err(
        parse(
            Some("URI=\"foo.ts\",DURATION=1,BYTERANGE=\"\""),
            &mut sub_buffer,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    let result = expect_ok(parse(
        Some("URI=\"foo.ts\",DURATION=1,BYTERANGE=\"12\""),
        &mut sub_buffer,
    ));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    assert_eq!(result.duration, TimeDelta::from_secs(1));
    let range = result.byte_range.expect("a byte range");
    assert_eq!(range.length, 12);
    assert_eq!(range.offset, None);
    assert!(!result.independent);
    assert!(!result.gap);

    let result = expect_ok(parse(
        Some("URI=\"foo.ts\",DURATION=1,BYTERANGE=\"{$NUMBER}@3\""),
        &mut sub_buffer,
    ));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    assert_eq!(result.duration, TimeDelta::from_secs(1));
    let range = result.byte_range.expect("a byte range");
    assert_eq!(range.length, 9);
    assert_eq!(range.offset, Some(3));
    assert!(!result.independent);
    assert!(!result.gap);

    // Test the INDEPENDENT attribute.
    let result = expect_ok(parse(
        Some("URI=\"foo.ts\",DURATION=1,INDEPENDENT=YES"),
        &mut sub_buffer,
    ));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    assert_eq!(result.duration, TimeDelta::from_secs(1));
    assert!(result.byte_range.is_none());
    assert!(result.independent);
    assert!(!result.gap);

    for x in ["NO", "Y", "TRUE", "1", "yes"] {
        let content = format!("URI=\"foo.ts\",DURATION=1,INDEPENDENT={x}");
        let result = expect_ok(parse(Some(&content), &mut sub_buffer));
        assert_eq!(result.uri.str(), "foo.ts".as_bytes());
        assert_eq!(result.duration, TimeDelta::from_secs(1));
        assert!(result.byte_range.is_none());
        assert!(!result.independent);
        assert!(!result.gap);
    }

    // Test the GAP attribute.
    let result = expect_ok(parse(
        Some("URI=\"foo.ts\",DURATION=1,GAP=YES"),
        &mut sub_buffer,
    ));
    assert_eq!(result.uri.str(), "foo.ts".as_bytes());
    assert_eq!(result.duration, TimeDelta::from_secs(1));
    assert!(result.byte_range.is_none());
    assert!(!result.independent);
    assert!(result.gap);

    for x in ["NO", "Y", "TRUE", "1", "yes"] {
        let content = format!("URI=\"foo.ts\",DURATION=1,GAP={x}");
        let result = expect_ok(parse(Some(&content), &mut sub_buffer));
        assert_eq!(result.uri.str(), "foo.ts".as_bytes());
        assert_eq!(result.duration, TimeDelta::from_secs(1));
        assert!(result.byte_range.is_none());
        assert!(!result.independent);
        assert!(!result.gap);
    }
}
