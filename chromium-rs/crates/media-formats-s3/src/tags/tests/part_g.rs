// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST`s of `media/formats/hls/tags_unittest.cc` from `ParseXServerControlTag`
//! to `ParseXTargetDurationTag`.

use super::*;

/// `TimeDelta::FiniteMax().InSeconds()`, the `MaxSeconds()` of the C++ test.
fn max_seconds() -> i64 {
    TimeDelta::from_micros(i64::MAX - 1).in_secs()
}

#[test]
fn parse_x_server_control_tag() {
    let name = XServerControlTag::NAME.to_tag_name();
    run_tag_identification(
        name,
        "#EXT-X-SERVER-CONTROL:SKIP-UNTIL=10\n",
        Some("SKIP-UNTIL=10"),
    );

    // Tag requires content.
    expect_err(
        XServerControlTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );

    // Content is allowed to be empty.
    let result = expect_ok(XServerControlTag::parse(item(name, Some(""))));
    assert!(result.skip_boundary.is_none());
    assert!(!result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    assert!(result.part_hold_back.is_none());
    assert!(!result.can_block_reload);

    let result = expect_ok(XServerControlTag::parse(item(
        name,
        Some(
            "CAN-SKIP-UNTIL=50,CAN-SKIP-DATERANGES=YES,HOLD-BACK=60,PART-HOLD-BACK=\
             40,CAN-BLOCK-RELOAD=YES,FUTURE-PROOF=YES",
        ),
    )));
    expect_roughly_equal(
        result.skip_boundary.expect("skip"),
        TimeDelta::from_secs(50),
    );
    assert!(result.can_skip_dateranges);
    expect_roughly_equal(result.hold_back.expect("hold"), TimeDelta::from_secs(60));
    expect_roughly_equal(
        result.part_hold_back.expect("part hold"),
        TimeDelta::from_secs(40),
    );
    assert!(result.can_block_reload);

    for content in [
        "CAN-SKIP-UNTIL=-5",
        "CAN-SKIP-UNTIL={$B}",
        "CAN-SKIP-UNTIL=\"5\"",
    ] {
        expect_err(
            XServerControlTag::parse(item(name, Some(content))),
            ParseStatusCode::FailedToParseDecimalFloatingPoint,
        );
    }

    let result = expect_ok(XServerControlTag::parse(item(
        name,
        Some("CAN-SKIP-UNTIL=5"),
    )));
    expect_roughly_equal(result.skip_boundary.expect("skip"), TimeDelta::from_secs(5));
    assert!(!result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    assert!(result.part_hold_back.is_none());
    assert!(!result.can_block_reload);

    // Test max value.
    let max = max_seconds();
    let content = format!("CAN-SKIP-UNTIL={max}");
    let result = expect_ok(XServerControlTag::parse(item(name, Some(&content))));
    expect_roughly_equal(
        result.skip_boundary.expect("skip"),
        TimeDelta::from_secs(max),
    );
    assert!(!result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    assert!(result.part_hold_back.is_none());
    assert!(!result.can_block_reload);

    let content = format!("CAN-SKIP-UNTIL={}", max + 1);
    expect_err(
        XServerControlTag::parse(item(name, Some(&content))),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );

    // 'CAN-SKIP-DATERANGES' requires the presence of 'CAN-SKIP-UNTIL'.
    expect_err(
        XServerControlTag::parse(item(name, Some("CAN-SKIP-DATERANGES=YES"))),
        ParseStatusCode::ConflictingServerControlAttributes,
    );
    let result = expect_ok(XServerControlTag::parse(item(
        name,
        Some("CAN-SKIP-DATERANGES=YES,CAN-SKIP-UNTIL=50"),
    )));
    expect_roughly_equal(
        result.skip_boundary.expect("skip"),
        TimeDelta::from_secs(50),
    );
    assert!(result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    assert!(result.part_hold_back.is_none());
    assert!(!result.can_block_reload);

    // The only value that results in `true` is "YES".
    for x in ["NO", "Y", "TRUE", "1", "yes"] {
        let content = format!("CAN-SKIP-DATERANGES={x},CAN-SKIP-UNTIL=50");
        let result = expect_ok(XServerControlTag::parse(item(name, Some(&content))));
        expect_roughly_equal(
            result.skip_boundary.expect("skip"),
            TimeDelta::from_secs(50),
        );
        assert!(!result.can_skip_dateranges);
        assert!(result.hold_back.is_none());
        assert!(result.part_hold_back.is_none());
        assert!(!result.can_block_reload);
    }

    // 'HOLD-BACK' must be a valid DecimalFloatingPoint.
    for content in ["HOLD-BACK=-5", "HOLD-BACK={$B}", "HOLD-BACK=\"5\""] {
        expect_err(
            XServerControlTag::parse(item(name, Some(content))),
            ParseStatusCode::FailedToParseDecimalFloatingPoint,
        );
    }

    let result = expect_ok(XServerControlTag::parse(item(name, Some("HOLD-BACK=50"))));
    assert!(result.skip_boundary.is_none());
    assert!(!result.can_skip_dateranges);
    expect_roughly_equal(result.hold_back.expect("hold"), TimeDelta::from_secs(50));
    assert!(result.part_hold_back.is_none());
    assert!(!result.can_block_reload);

    // Test max value.
    let content = format!("HOLD-BACK={max}");
    let result = expect_ok(XServerControlTag::parse(item(name, Some(&content))));
    assert!(result.skip_boundary.is_none());
    assert!(!result.can_skip_dateranges);
    expect_roughly_equal(result.hold_back.expect("hold"), TimeDelta::from_secs(max));
    assert!(result.part_hold_back.is_none());
    assert!(!result.can_block_reload);
    let content = format!("HOLD-BACK={}", max + 1);
    expect_err(
        XServerControlTag::parse(item(name, Some(&content))),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );

    // 'PART-HOLD-BACK' must be a valid DecimalFloatingPoint.
    for content in [
        "PART-HOLD-BACK=-5",
        "PART-HOLD-BACK={$B}",
        "PART-HOLD-BACK=\"5\"",
    ] {
        expect_err(
            XServerControlTag::parse(item(name, Some(content))),
            ParseStatusCode::FailedToParseDecimalFloatingPoint,
        );
    }

    let result = expect_ok(XServerControlTag::parse(item(
        name,
        Some("PART-HOLD-BACK=50"),
    )));
    assert!(result.skip_boundary.is_none());
    assert!(!result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    assert_eq!(result.part_hold_back, Some(TimeDelta::from_secs(50)));
    assert!(!result.can_block_reload);

    // Test max value.
    let content = format!("PART-HOLD-BACK={max}");
    let result = expect_ok(XServerControlTag::parse(item(name, Some(&content))));
    assert!(result.skip_boundary.is_none());
    assert!(!result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    expect_roughly_equal(
        result.part_hold_back.expect("part hold"),
        TimeDelta::from_secs(max),
    );
    assert!(!result.can_block_reload);
    let content = format!("PART-HOLD-BACK={}", max + 1);
    expect_err(
        XServerControlTag::parse(item(name, Some(&content))),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );

    // The only value that results in `true` is "YES".
    for x in ["NO", "Y", "TRUE", "1", "yes"] {
        let content = format!("CAN-BLOCK-RELOAD={x}");
        let result = expect_ok(XServerControlTag::parse(item(name, Some(&content))));
        assert!(result.skip_boundary.is_none());
        assert!(!result.can_skip_dateranges);
        assert!(result.hold_back.is_none());
        assert!(result.part_hold_back.is_none());
        assert!(!result.can_block_reload);
    }

    let result = expect_ok(XServerControlTag::parse(item(
        name,
        Some("CAN-BLOCK-RELOAD=YES"),
    )));
    assert!(result.skip_boundary.is_none());
    assert!(!result.can_skip_dateranges);
    assert!(result.hold_back.is_none());
    assert!(result.part_hold_back.is_none());
    assert!(result.can_block_reload);
}

#[test]
fn parse_x_skip_tag() {
    run_tag_identification(
        MediaPlaylistTagName::XSkip.to_tag_name(),
        "#EXT-X-SKIP:SKIPPED-SEGMENTS=10\n",
        Some("SKIPPED-SEGMENTS=10"),
    );

    let name = XSkipTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut sub_buffer = SubstitutionBuffer::new();
    let parse = |content: Option<&str>, buf: &mut SubstitutionBuffer| {
        XSkipTag::parse(item(name, content), &dict, buf)
    };

    expect_err(parse(None, &mut sub_buffer), ParseStatusCode::NoTagBody);
    expect_err(
        parse(Some("-1"), &mut sub_buffer),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(Some("UNKNOWN=10"), &mut sub_buffer),
        ParseStatusCode::MissingSkipAttribute,
    );
    expect_err(
        parse(Some("SKIPPED-SEGMENTS=f"), &mut sub_buffer),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        parse(Some("RECENTLY-REMOVED-DATERANGES=\"\""), &mut sub_buffer),
        ParseStatusCode::MissingSkipAttribute,
    );
    expect_err(
        parse(
            Some("SKIPPED-SEGMENTS=1,RECENTLY-REMOVED-DATERANGES=hello"),
            &mut sub_buffer,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("SKIPPED-SEGMENTS=1,RECENTLY-REMOVED-DATERANGES=\"\t\""),
            &mut sub_buffer,
        ),
        ParseStatusCode::MalformedDateRange,
    );

    let result = expect_ok(parse(Some("SKIPPED-SEGMENTS=10"), &mut sub_buffer));
    assert_eq!(result.skipped_segments, 10);
    assert!(result.recently_removed_dateranges.is_none());

    let with_empty_ranges = expect_ok(parse(
        Some("SKIPPED-SEGMENTS=10,RECENTLY-REMOVED-DATERANGES=\"\""),
        &mut sub_buffer,
    ));
    assert_eq!(with_empty_ranges.skipped_segments, 10);
    let ranges = with_empty_ranges
        .recently_removed_dateranges
        .expect("date ranges");
    assert_eq!(ranges.len(), 0);

    let with_some_ranges = expect_ok(parse(
        Some("SKIPPED-SEGMENTS=10,RECENTLY-REMOVED-DATERANGES=\"F\tT\""),
        &mut sub_buffer,
    ));
    assert_eq!(with_some_ranges.skipped_segments, 10);
    let ranges = with_some_ranges
        .recently_removed_dateranges
        .expect("date ranges");
    assert_eq!(ranges.len(), 2);
}

#[test]
fn parse_x_target_duration_tag() {
    let name = XTargetDurationTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-TARGETDURATION:10\n", Some("10"));

    // Content must be a valid decimal-integer.
    expect_err(
        XTargetDurationTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );
    for content in ["", "-1", "1.5", " 1", "1 ", "one", "{$ONE}", "1,"] {
        expect_err(
            XTargetDurationTag::parse(item(name, Some(content))),
            ParseStatusCode::FailedToParseDecimalInteger,
        );
    }

    let result = expect_ok(XTargetDurationTag::parse(item(name, Some("0"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs(0));

    let result = expect_ok(XTargetDurationTag::parse(item(name, Some("1"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs(1));

    let result = expect_ok(XTargetDurationTag::parse(item(name, Some("99"))));
    expect_roughly_equal(result.duration, TimeDelta::from_secs(99));

    // Test max value.
    let max = max_seconds();
    let content = max.to_string();
    let result = expect_ok(XTargetDurationTag::parse(item(name, Some(&content))));
    assert_eq!(result.duration, TimeDelta::from_secs(max));
    let content = (max + 1).to_string();
    expect_err(
        XTargetDurationTag::parse(item(name, Some(&content))),
        ParseStatusCode::ValueOverflowsTimeDelta,
    );
}
