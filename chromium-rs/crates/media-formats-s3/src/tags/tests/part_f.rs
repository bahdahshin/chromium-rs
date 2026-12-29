// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST`s of `media/formats/hls/tags_unittest.cc` from `ParseXPartInfTag` to
//! `ParseXRenditionReportTag`.

use super::*;

/// `base::Time::InMillisecondsSinceUnixEpoch`.
fn millis_since_unix_epoch(time: Time) -> i64 {
    let since_origin = time.since_origin().in_millis();
    since_origin - Time::UNIX_EPOCH.since_origin().in_millis()
}

#[test]
fn parse_x_part_inf_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XPartInf.to_tag_name(),
        "#EXT-X-PART-INF:PART-TARGET=1.0\n",
        Some("PART-TARGET=1.0"),
    );

    let name = XPartInfTag::NAME.to_tag_name();

    // PART-TARGET is required, and must be a valid DecimalFloatingPoint.
    expect_err(
        XPartInfTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some(""))),
        ParseStatusCode::MissingPartInfAttribute,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("1"))),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("PART-TARGET=-1"))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("PART-TARGET={$part-target}"))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("PART-TARGET=\"1\""))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("PART-TARGET=one"))),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("FOO=BAR"))),
        ParseStatusCode::MissingPartInfAttribute,
    );
    expect_err(
        XPartInfTag::parse(item(name, Some("PART-TARGET=10,PART-TARGET=10"))),
        ParseStatusCode::AttributeListHasDuplicateNames,
    );

    let result = expect_ok(XPartInfTag::parse(item(name, Some("PART-TARGET=1.2"))));
    expect_roughly_equal(result.target_duration, TimeDelta::from_secs_f64(1.2));
    let result = expect_ok(XPartInfTag::parse(item(name, Some("PART-TARGET=1"))));
    expect_roughly_equal(result.target_duration, TimeDelta::from_secs(1));
    let result = expect_ok(XPartInfTag::parse(item(name, Some("PART-TARGET=0"))));
    expect_roughly_equal(result.target_duration, TimeDelta::ZERO);
    let result = expect_ok(XPartInfTag::parse(item(
        name,
        Some("FOO=BAR,PART-TARGET=100,BAR=BAZ"),
    )));
    expect_roughly_equal(result.target_duration, TimeDelta::from_secs(100));

    // Test the max value.
    let max = TimeDelta::from_micros(i64::MAX - 1).in_secs();
    let content = format!("PART-TARGET={max}");
    let result = expect_ok(XPartInfTag::parse(item(name, Some(&content))));
    expect_roughly_equal(result.target_duration, TimeDelta::from_secs(max));
    let content = format!("PART-TARGET={}", max + 1);
    expect_err(
        XPartInfTag::parse(item(name, Some(&content))),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );
}

#[test]
fn parse_x_playlist_type_tag() {
    let name = XPlaylistTypeTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-PLAYLIST-TYPE:VOD\n", Some("VOD"));
    run_tag_identification(name, "#EXT-X-PLAYLIST-TYPE:EVENT\n", Some("EVENT"));

    let result = expect_ok(XPlaylistTypeTag::parse(item(name, Some("EVENT"))));
    assert_eq!(result.r#type, PlaylistType::Event);
    let result = expect_ok(XPlaylistTypeTag::parse(item(name, Some("VOD"))));
    assert_eq!(result.r#type, PlaylistType::Vod);

    for content in ["FOOBAR", "EEVENT", " EVENT", "EVENT "] {
        expect_err(
            XPlaylistTypeTag::parse(item(name, Some(content))),
            ParseStatusCode::UnknownPlaylistType,
        );
    }
    expect_err(
        XPlaylistTypeTag::parse(item(name, Some(""))),
        ParseStatusCode::NoTagBody,
    );
    expect_err(
        XPlaylistTypeTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );
}

#[test]
fn parse_x_preload_hint_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XPreloadHint.to_tag_name(),
        "#EXT-X-PRELOAD-HINT:TYPE=PART,URI=\"foo.ts\"\n",
        Some("TYPE=PART,URI=\"foo.ts\""),
    );

    let name = XPreloadHintTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();
    let parse = |content: Option<&str>, subs: &mut SubstitutionBuffer| {
        XPreloadHintTag::parse(item(name, content), &dict, subs)
    };

    expect_err(
        parse(None, &mut subs),
        ParseStatusCode::MissingPreloadHintAttribute,
    );
    expect_err(
        parse(Some("URI"), &mut subs),
        ParseStatusCode::InvalidPreloadHintAttribute,
    );
    expect_err(
        parse(Some("URI="), &mut subs),
        ParseStatusCode::InvalidPreloadHintAttribute,
    );
    expect_err(
        parse(Some("URI=\""), &mut subs),
        ParseStatusCode::InvalidPreloadHintAttribute,
    );
    expect_err(
        parse(Some("URI=\"foo\""), &mut subs),
        ParseStatusCode::MissingPreloadHintAttribute,
    );
    expect_err(
        parse(Some("URI=\"foo\",TYPE=PAR"), &mut subs),
        ParseStatusCode::InvalidPreloadHintType,
    );

    let result = expect_ok(parse(Some("URI=\"foo\",TYPE=PART"), &mut subs));
    assert_eq!(result.r#type, XPreloadHintType::Part);
    assert_eq!(result.uri.str(), "foo".as_bytes());
    assert_eq!(result.byterange_start, None);
    assert_eq!(result.byterange_length, None);

    let result = expect_ok(parse(
        Some("URI=\"foo\",TYPE=PART,BYTERANGE-LENGTH=1,BYTERANGE-START=2"),
        &mut subs,
    ));
    assert_eq!(result.r#type, XPreloadHintType::Part);
    assert_eq!(result.uri.str(), "foo".as_bytes());
    assert_eq!(result.byterange_start, Some(2));
    assert_eq!(result.byterange_length, Some(1));
}

#[test]
fn parse_x_program_date_time_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XProgramDateTime.to_tag_name(),
        "#EXT-X-PROGRAM-DATE-TIME:2022-07-20T21:04:57.123+00:00\n",
        Some("2022-07-20T21:04:57.123+00:00"),
    );

    let name = XProgramDateTimeTag::NAME.to_tag_name();
    let time_parser = TestTimeParser;
    let parse =
        |content: Option<&str>| XProgramDateTimeTag::parse(item(name, content), &time_parser);

    expect_err(parse(None), ParseStatusCode::NoTagBody);
    expect_err(parse(Some("")), ParseStatusCode::MalformedDate);
    expect_err(parse(Some("today")), ParseStatusCode::MalformedDate);

    let result = expect_ok(parse(Some("2010-02-19T14:54:23.031+08:00")));
    assert_eq!(millis_since_unix_epoch(result.time), 1266562463031);

    let result = expect_ok(parse(Some("1970-01-01T00:00:00.1+00:00")));
    assert_eq!(millis_since_unix_epoch(result.time), 100);
}

#[test]
fn parse_x_rendition_report_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XRenditionReport.to_tag_name(),
        "#EXT-X-RENDITION-REPORT:URI=\"foo.m3u8\",LAST-MSN=200\n",
        Some("URI=\"foo.m3u8\",LAST-MSN=200"),
    );

    let name = XRenditionReportTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();
    let parse = |content: Option<&str>, subs: &mut SubstitutionBuffer| {
        XRenditionReportTag::parse(item(name, content), &dict, subs)
    };

    expect_err(parse(None, &mut subs), ParseStatusCode::NoTagBody);
    expect_err(
        parse(Some("URI"), &mut subs),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(Some("URI=\""), &mut subs),
        ParseStatusCode::MalformedAttributeList,
    );

    let result = expect_ok(parse(Some(""), &mut subs));
    assert!(result.uri.is_none());
    assert!(result.last_msn.is_none());
    assert!(result.last_part.is_none());

    let result = expect_ok(parse(Some("URI=\"foo\""), &mut subs));
    assert_eq!(
        result.uri.as_ref().map(|uri| uri.str()),
        Some("foo".as_bytes())
    );
    assert!(result.last_msn.is_none());
    assert!(result.last_part.is_none());

    let result = expect_ok(parse(Some("LAST-MSN=3,"), &mut subs));
    assert!(result.uri.is_none());
    assert_eq!(result.last_msn, Some(3));
    assert!(result.last_part.is_none());

    let result = expect_ok(parse(Some("LAST-PART=3"), &mut subs));
    assert!(result.uri.is_none());
    assert!(result.last_msn.is_none());
    assert_eq!(result.last_part, Some(3));

    let result = expect_ok(parse(Some("URI=\"x\",LAST-PART=3,LAST-MSN=1"), &mut subs));
    assert_eq!(
        result.uri.as_ref().map(|uri| uri.str()),
        Some("x".as_bytes())
    );
    assert_eq!(result.last_msn, Some(1));
    assert_eq!(result.last_part, Some(3));
}
