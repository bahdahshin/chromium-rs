// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST`s of `media/formats/hls/tags_unittest.cc` from `ParseXSessionDataTag`
//! to `ParseXDateRangeTag`.

use super::*;
use chromium_base::time::TimeDelta;
use device_bluetooth_s1::media::hls_quirks::HlsQuirks;
use media_formats_s2::types::ByteRangeExpression;

#[test]
fn parse_x_session_data_tag() {
    run_tag_identification(
        MultivariantPlaylistTagName::XSessionData.to_tag_name(),
        "#EXT-X-SESSION-DATA:DATA-ID=\"com.google.key\",VALUE=\"value\"\n",
        Some("DATA-ID=\"com.google.key\",VALUE=\"value\""),
    );

    let name = XSessionDataTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();

    expect_err(
        XSessionDataTag::parse(
            item(
                name,
                Some("DATA-ID=\"com.google\",VALUE=\"FOO\",URI=\"google.com\""),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::InvalidSessionDateAttribute,
    );
    expect_err(
        XSessionDataTag::parse(
            item(name, Some("DATA-ID=\"com.google\",LANGUAGE=\"eng\"")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::InvalidSessionDateAttribute,
    );
    expect_err(
        XSessionDataTag::parse(item(name, Some("VALUE=\"eng\"")), &dict, &mut subs),
        ParseStatusCode::MissingSessionDataAttribute,
    );

    {
        let result = expect_ok(XSessionDataTag::parse(
            item(name, Some("DATA-ID=\"com.google.key\",VALUE=\"value\"")),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.data_id.str(), "com.google.key".as_bytes());
        assert_eq!(
            result.value.as_ref().map(|v| v.str()),
            Some("value".as_bytes())
        );
    }

    {
        let result = expect_ok(XSessionDataTag::parse(
            item(
                name,
                Some("DATA-ID=\"com.google\",URI=\"google.com\",FORMAT=JSON"),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.data_id.str(), "com.google".as_bytes());
        assert_eq!(
            result.uri.as_ref().map(|v| v.str()),
            Some("google.com".as_bytes())
        );
        assert!(result.format_is_json);
    }
}

#[test]
fn parse_x_session_key_tag() {
    run_tag_identification(
        XSessionKeyTag::NAME.to_tag_name(),
        "#EXT-X-SESSION-KEY:METHOD=NONE\n",
        Some("METHOD=NONE"),
    );

    let name = XSessionKeyTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();

    // Invalid method.
    expect_err(
        XSessionKeyTag::parse(item(name, Some("METHOD=77")), &dict, &mut subs),
        ParseStatusCode::UnsupportedEncryptionMethod,
    );
    expect_err(
        XSessionKeyTag::parse(item(name, Some("METHOD=NONE")), &dict, &mut subs),
        ParseStatusCode::MissingKeyAttribute,
    );

    // No IV when method is SAMPLE-AES-CTR.
    expect_err(
        XSessionKeyTag::parse(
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
        XSessionKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,IV=0xf4d52cf0dc2329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::MissingKeyAttribute,
    );

    {
        let result = expect_ok(XSessionKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,URI=\"https://example.com\",IV=0xf4d52cf0dc02329c3ad6578744590658"),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::Aes128);
        assert_eq!(result.uri.str(), "https://example.com".as_bytes());
        let iv = result.iv.as_ref().expect("an IV");
        assert_eq!(iv[0], 0xf4d5_2cf0_dc02_329c);
        assert_eq!(iv[1], 0x3ad6_5787_4459_0658);
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Identity);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XSessionKeyTag::parse(
            item(
                name,
                Some("METHOD=AES-128,URI=\"https://example.com\",KEYFORMAT=\"supersecretcrypto\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::Aes128);
        assert_eq!(result.uri.str(), "https://example.com".as_bytes());
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Unsupported);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XSessionKeyTag::parse(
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
        assert_eq!(result.uri.str(), "https://example.com".as_bytes());
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Unsupported);
        assert!(result.keyformat_versions.is_none());
    }
    {
        let result = expect_ok(XSessionKeyTag::parse(
            item(
                name,
                Some("METHOD=SAMPLE-AES-CTR,URI=\"https://example.com\",KEYFORMAT=\"supersecretcrypto\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.method, XKeyTagMethod::SampleAesCtr);
        assert_eq!(result.uri.str(), "https://example.com".as_bytes());
        assert!(result.iv.is_none());
        assert_eq!(result.keyformat, XKeyTagKeyFormat::Unsupported);
        assert!(result.keyformat_versions.is_none());
    }
}

#[test]
fn parse_x_stream_inf_tag() {
    run_tag_identification(
        MultivariantPlaylistTagName::XStreamInf.to_tag_name(),
        "#EXT-X-STREAM-INF:BANDWIDTH=1010,CODECS=\"foo,bar\"\n",
        Some("BANDWIDTH=1010,CODECS=\"foo,bar\""),
    );

    let name = XStreamInfTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();
    let util = TestMimeUtil;
    let parse = |content: Option<&str>, subs: &mut SubstitutionBuffer| {
        XStreamInfTag::parse(item(name, content), &dict, subs, &util)
    };

    let result = expect_ok(parse(
        Some("BANDWIDTH=1010,AVERAGE-BANDWIDTH=1000,CODECS=\"foo,bar\",SCORE=12.2"),
        &mut subs,
    ));
    assert_eq!(result.bandwidth, 1010);
    assert_eq!(result.average_bandwidth, Some(1000));
    assert_eq!(result.score, Some(12.2));
    assert_eq!(
        result.codecs.as_deref(),
        Some(&["foo".to_owned(), "bar".to_owned()][..])
    );
    assert!(result.resolution.is_none());
    assert!(result.frame_rate.is_none());

    let result = expect_ok(parse(
        Some("BANDWIDTH=1010,RESOLUTION=1920x1080,FRAME-RATE=29.97"),
        &mut subs,
    ));
    assert_eq!(result.bandwidth, 1010);
    assert!(result.average_bandwidth.is_none());
    assert!(result.score.is_none());
    assert!(result.codecs.is_none());
    let resolution = result.resolution.expect("a resolution");
    assert_eq!(resolution.width, 1920);
    assert_eq!(resolution.height, 1080);
    assert_eq!(result.frame_rate, Some(29.97));

    // "BANDWIDTH" is the only required attribute.
    let result = expect_ok(parse(Some("BANDWIDTH=5050"), &mut subs));
    assert_eq!(result.bandwidth, 5050);
    assert!(result.average_bandwidth.is_none());
    assert!(result.score.is_none());
    assert!(result.codecs.is_none());
    assert!(result.resolution.is_none());
    assert!(result.frame_rate.is_none());

    expect_err(parse(None, &mut subs), ParseStatusCode::NoTagBody);
    expect_err(
        parse(Some(""), &mut subs),
        ParseStatusCode::MissingStreamInfAttribute,
    );
    expect_err(
        parse(Some("CODECS=\"foo,bar\""), &mut subs),
        ParseStatusCode::MissingStreamInfAttribute,
    );

    // "BANDWIDTH" must be a valid DecimalInteger (non-negative).
    expect_err(
        parse(Some("BANDWIDTH=\"111\""), &mut subs),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        parse(Some("BANDWIDTH=-1"), &mut subs),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        parse(Some("BANDWIDTH=1.5"), &mut subs),
        ParseStatusCode::FailedToParseDecimalInteger,
    );

    // "AVERAGE-BANDWIDTH" must be a valid DecimalInteger (non-negative).
    expect_err(
        parse(Some("BANDWIDTH=1010,AVERAGE-BANDWIDTH=\"111\""), &mut subs),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,AVERAGE-BANDWIDTH=-1"), &mut subs),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,AVERAGE-BANDWIDTH=1.5"), &mut subs),
        ParseStatusCode::FailedToParseDecimalInteger,
    );

    // "SCORE" must be a valid DecimalFloatingPoint (non-negative).
    expect_err(
        parse(Some("BANDWIDTH=1010,SCORE=\"1\""), &mut subs),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,SCORE=-1"), &mut subs),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,SCORE=ONE"), &mut subs),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );

    // "CODECS" must be a valid string.
    expect_err(
        parse(Some("BANDWIDTH=1010,CODECS=abc,123"), &mut subs),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,CODECS=abc"), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,CODECS=123"), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,CODECS=\"\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // "CODECS" is subject to variable substitution.
    let result = expect_ok(parse(
        Some("BANDWIDTH=1010,CODECS=\"{$FOO},{$BAR}\""),
        &mut subs,
    ));
    assert_eq!(result.bandwidth, 1010);
    assert!(result.average_bandwidth.is_none());
    assert!(result.score.is_none());
    assert_eq!(
        result.codecs.as_deref(),
        Some(&["bar".to_owned(), "baz".to_owned()][..])
    );
    assert!(result.resolution.is_none());

    // "RESOLUTION" must be a valid decimal-resolution.
    expect_err(
        parse(Some("BANDWIDTH=1010,RESOLUTION=1920x"), &mut subs),
        ParseStatusCode::FailedToParseDecimalResolution,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,RESOLUTION=x123"), &mut subs),
        ParseStatusCode::FailedToParseDecimalResolution,
    );

    // "FRAME-RATE" must be a valid decimal-floating-point (unsigned).
    expect_err(
        parse(Some("BANDWIDTH=1010,FRAME-RATE=-1"), &mut subs),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,FRAME-RATE=One"), &mut subs),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,FRAME-RATE=30.0.0"), &mut subs),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );

    // "AUDIO" must be a valid quoted-string.
    expect_err(
        parse(Some("BANDWIDTH=1010,AUDIO=1"), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,AUDIO=\"\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,AUDIO=stereo"), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // "AUDIO" is subject to variable substitution.
    let result = expect_ok(parse(
        Some("BANDWIDTH=1010,AUDIO=\"{$FOO}{$BAR}\""),
        &mut subs,
    ));
    assert_eq!(result.bandwidth, 1010);
    assert!(result.average_bandwidth.is_none());
    assert!(result.score.is_none());
    assert!(result.codecs.is_none());
    assert!(result.resolution.is_none());
    assert_eq!(
        result.audio.as_ref().map(|v| v.str()),
        Some("barbaz".as_bytes())
    );
    assert!(result.video.is_none());

    // "VIDEO" must be a valid quoted-string.
    expect_err(
        parse(Some("BANDWIDTH=1010,VIDEO=1"), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,VIDEO=\"\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("BANDWIDTH=1010,VIDEO=stereo"), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // "VIDEO" is subject to variable substitution.
    let result = expect_ok(parse(
        Some("BANDWIDTH=1010,VIDEO=\"{$BAZ}{$FOO}\""),
        &mut subs,
    ));
    assert_eq!(result.bandwidth, 1010);
    assert!(result.average_bandwidth.is_none());
    assert!(result.score.is_none());
    assert!(result.codecs.is_none());
    assert!(result.resolution.is_none());
    assert_eq!(
        result.video.as_ref().map(|v| v.str()),
        Some("foobar".as_bytes())
    );
    assert!(result.audio.is_none());
}

#[test]
fn parse_inf_tag() {
    run_tag_identification(
        MediaPlaylistTagName::Inf.to_tag_name(),
        "#EXTINF:123,\t\n",
        Some("123,\t"),
    );

    let name = InfTag::NAME.to_tag_name();

    // Test some valid tags.
    let result = expect_ok(InfTag::parse(item(name, Some("123,"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs(123));
    assert_eq!(result.title.str(), b"");

    let result = expect_ok(InfTag::parse(item(name, Some("1.23,"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs_f64(1.23));
    assert_eq!(result.title.str(), b"");

    // The spec implies that whitespace characters like this usually aren't
    // permitted, but "\t" is a common occurrence for the title value.
    let result = expect_ok(InfTag::parse(item(name, Some("99.5,\t"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs_f64(99.5));
    assert_eq!(result.title.str(), b"\t");

    let result = expect_ok(InfTag::parse(item(name, Some("9.5,,,,"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs_f64(9.5));
    assert_eq!(result.title.str(), b",,,");

    let result = expect_ok(InfTag::parse(item(name, Some("12,asdfsdf   "))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs(12));
    assert_eq!(result.title.str(), b"asdfsdf   ");

    if HlsQuirks::allow_missing_segment_inf_commas() {
        let result = expect_ok(InfTag::parse(item(name, Some("123"))));
        expect_roughly_equal(result.duration, TimeDelta::from_secs(123));
        assert_eq!(result.title.str(), b"");

        let result = expect_ok(InfTag::parse(item(name, Some("123\n"))));
        expect_roughly_equal(result.duration, TimeDelta::from_secs(123));
        assert_eq!(result.title.str(), b"");
    } else {
        // By Spec, this should be an error, but alas, feral manifests exist and
        // often lack the trailing comma emblematic of their domesticated brethren.
        expect_err(
            InfTag::parse(item(name, Some("123"))),
            ParseStatusCode::MissingRequiredSegmentInfoTrailingComma,
        );
    }

    if HlsQuirks::allow_space_between_extinf_and_timestamp() {
        let result = expect_ok(InfTag::parse(item(name, Some(" 8.7,"))));
        expect_roughly_equal(result.duration, TimeDelta::from_secs_f64(8.7));
    } else {
        expect_err(
            InfTag::parse(item(name, Some(" 8.7"))),
            ParseStatusCode::FailedToParseDecimalFloatingPoint,
        );
    }

    // Test some invalid tags.
    expect_err(InfTag::parse(item(name, None)), ParseStatusCode::NoTagBody);
    expect_err(
        InfTag::parse(item(name, Some(""))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        InfTag::parse(item(name, Some(","))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        InfTag::parse(item(name, Some("-123,"))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        InfTag::parse(item(name, Some("asdf,"))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );

    let result = expect_ok(InfTag::parse(item(name, Some("0,"))));
    assert_eq!(result.duration, TimeDelta::ZERO);

    let result = expect_ok(InfTag::parse(item(name, Some("0.0,"))));
    assert_eq!(result.duration, TimeDelta::ZERO);

    // Test max value.
    let max_seconds = TimeDelta::from_micros(i64::MAX - 1).in_secs();
    let max = format!("{max_seconds},\t");
    let result = expect_ok(InfTag::parse(item(name, Some(&max))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs(max_seconds));
    let overflow = format!("{},\t", max_seconds + 1);
    expect_err(
        InfTag::parse(item(name, Some(&overflow))),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );
}

#[test]
fn parse_x_bitrate_tag() {
    let name = XBitrateTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-BITRATE:3\n", Some("3"));
    run_decimal_integer_tag_test(name, |tag| XBitrateTag::parse(tag).map(|t| t.bitrate));
}

#[test]
fn parse_x_byte_range_tag() {
    let name = XByteRangeTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-BYTERANGE:12@34\n", Some("12@34"));

    let result = expect_ok(XByteRangeTag::parse(item(name, Some("12"))));
    let range: ByteRangeExpression = result.range;
    assert_eq!(range.length, 12);
    assert_eq!(range.offset, None);
    let result = expect_ok(XByteRangeTag::parse(item(name, Some("12@34"))));
    assert_eq!(result.range.length, 12);
    assert_eq!(result.range.offset, Some(34));

    for content in ["FOOBAR", "12@", "@34", "@", " 12@34", "12@34 ", ""] {
        expect_err(
            XByteRangeTag::parse(item(name, Some(content))),
            ParseStatusCode::FailedToParseByteRange,
        );
    }
    expect_err(
        XByteRangeTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );
}

#[test]
fn parse_x_date_range_tag() {
    let name = XDateRangeTag::NAME.to_tag_name();
    run_tag_identification(
        MediaPlaylistTagName::XDateRange.to_tag_name(),
        "#EXT-X-DATERANGE:ID=\"ad\",START-DATE=\"2022-07-19T01:04:57+0000\"\n",
        Some("ID=\"ad\",START-DATE=\"2022-07-19T01:04:57+0000\""),
    );

    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();
    let time_parser = TestTimeParser;
    let parse = |content: Option<&str>, subs: &mut SubstitutionBuffer| {
        XDateRangeTag::parse(item(name, content), &dict, subs, &time_parser)
    };

    {
        let result = expect_ok(parse(
            Some("ID=\"Z\",START-DATE=\"1994-03-18T17:12:00.000-07:00\""),
            &mut subs,
        ));
        assert_eq!(result.id.str(), "Z".as_bytes());
    }
    {
        let result = expect_ok(parse(
            Some(
                "ID=\"Z\",CLASS=\"X\",START-DATE=\"2010-02-19T14:54:23.031+08:00\",CUE=\
                 \"PRE,ONCE\",END-DATE=\"2999-02-29T23:59:59.999+00:00\",DURATION=42,\
                 PLANNED-DURATION=42,END-ON-NEXT=YES",
            ),
            &mut subs,
        ));
        assert_eq!(result.id.str(), "Z".as_bytes());
        assert_eq!(
            result.client_class.as_ref().map(|c| c.str()),
            Some("X".as_bytes())
        );
        assert_eq!(result.duration, Some(42));
        assert_eq!(result.planned_duration, Some(42));
        assert_eq!(result.cue.as_ref().map(Vec::len), Some(2));
        assert!(result.end_on_next);
    }

    // Cant have PRE and POST.
    expect_err(
        parse(
            Some("ID=\"Z\",START-DATE=\"2010-02-19T14:54:23.031+08:00\",CUE=\"PRE,POST\""),
            &mut subs,
        ),
        ParseStatusCode::InvalidDateRangeAttribute,
    );

    // Duration & Planned duration must be >= 0.
    expect_err(
        parse(
            Some("ID=\"Z\",START-DATE=\"2010-02-19T14:54:23.031+08:00\",DURATION=-1"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        parse(
            Some("ID=\"Z\",START-DATE=\"2010-02-19T14:54:23.031+08:00\",PLANNED-DURATION=-1"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseDecimalInteger,
    );

    // END-ON-NEXT=YES requires a CLASS.
    expect_err(
        parse(
            Some("ID=\"Z\",START-DATE=\"2010-02-19T14:54:23.031+08:00\",END-ON-NEXT=YES"),
            &mut subs,
        ),
        ParseStatusCode::InvalidDateRangeAttribute,
    );
}
