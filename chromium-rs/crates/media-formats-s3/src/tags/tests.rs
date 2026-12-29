// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `media/formats/hls/tags_unittest.cc`, with the helpers of
//! `media/formats/hls/test_util.h`.
//!
//! The C++ `ErrorTest` and `OkTest` helpers are the functions [`expect_err`]
//! and [`expect_ok`]. The tests call the parsers with the same content, the
//! same variable dictionary and the same expected status codes.

use super::*;
use chromium_base::time::TimeDelta;
use gpu_command_buffer_s9::media::formats::hls::items::{get_next_line_item, LineItem};
use media_base_s8::mime_util::MimeUtilInternal;
use media_formats_s2::source_string::SourceLineIterator;
use media_formats_s2::types::{DecimalInteger, TimeStringParser};
use std::fmt::Debug;

mod part_a;
mod part_b;
mod part_c;
mod part_d;
mod part_e;
mod part_f;
mod part_g;

/// `CreateVarName`: `VariableName::Parse(SourceString::CreateForTesting(name))`.
pub(super) fn create_var_name(name: &str) -> VariableName {
    VariableName::parse(SourceString::create_for_testing(name.as_bytes())).expect("valid name")
}

/// `CreateBasicDictionary`.
pub(super) fn create_basic_dictionary() -> VariableDictionary {
    let mut dict = VariableDictionary::new();
    assert!(dict.insert(create_var_name("FOO"), b"bar".to_vec()));
    assert!(dict.insert(create_var_name("BAR"), b"baz".to_vec()));
    assert!(dict.insert(create_var_name("EMPTY"), b"".to_vec()));
    assert!(dict.insert(create_var_name("BAZ"), b"foo".to_vec()));
    dict
}

/// `TagItem::Create(ToTagName(T::kName), SourceString::CreateForTesting(content))`,
/// or `TagItem::CreateEmpty(ToTagName(T::kName), 1)` when `content` is `None`.
pub(super) fn item(name: TagName, content: Option<&str>) -> TagItem<'_> {
    match content {
        Some(content) => {
            TagItem::create(name, SourceString::create_for_testing(content.as_bytes()))
        }
        None => TagItem::create_empty(name, 1),
    }
}

/// `ErrorTest`: the parse fails with `code`.
#[track_caller]
pub(super) fn expect_err<T: Debug>(result: Result<T, ParseStatus>, code: ParseStatusCode) {
    match result {
        Ok(value) => panic!("expected {code:?}, parsed {value:?}"),
        Err(error) => assert_eq!(error.code(), Some(code)),
    }
}

/// `OkTest`: the parse succeeds and gives the value.
#[track_caller]
pub(super) fn expect_ok<T>(result: Result<T, ParseStatus>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("expected success, got {:?}", error.code()),
    }
}

/// `RunTagIdentificationTest`: the first item of `line` is the tag `name`
/// with content `expected_content`.
#[track_caller]
pub(super) fn run_tag_identification(name: TagName, line: &str, expected_content: Option<&str>) {
    let mut iter = SourceLineIterator::new(line.as_bytes());
    let item = get_next_line_item(&mut iter).expect("a line item");
    let LineItem::Tag(tag) = item else {
        panic!("not a tag: {line:?}")
    };
    assert_eq!(tag.get_name(), Some(name));
    assert_eq!(
        tag.get_content().map(|content| content.str().to_vec()),
        expected_content.map(|content| content.as_bytes().to_vec())
    );
}

/// `RunEmptyTagTest`.
pub(super) fn run_empty_tag_test<F>(name: TagName, parse: F)
where
    F: Fn(TagItem<'_>) -> Result<(), ParseStatus>,
{
    // Empty content is the only allowed content.
    assert!(parse(item(name, None)).is_ok());

    // Test with non-empty content.
    for content in ["", " ", "a", "1234", "\t"] {
        expect_err(parse(item(name, Some(content))), ParseStatusCode::NoTagBody);
    }
}

/// `RunDecimalIntegerTagTest`: a tag whose content is a `DecimalInteger`.
/// `get` parses the tag and returns the integer.
pub(super) fn run_decimal_integer_tag_test<F>(name: TagName, get: F)
where
    F: Fn(TagItem<'_>) -> Result<DecimalInteger, ParseStatus>,
{
    // Content is required.
    expect_err(get(item(name, None)), ParseStatusCode::NoTagBody);
    expect_err(
        get(item(name, Some(""))),
        ParseStatusCode::FailedToParseDecimalInteger,
    );

    // Content must be a valid decimal-integer.
    for content in ["-1", "-1.5", "-.5", ".5", "0.5", "one", " 1 ", "1,", "{$X}"] {
        expect_err(
            get(item(name, Some(content))),
            ParseStatusCode::FailedToParseDecimalInteger,
        );
    }

    assert_eq!(get(item(name, Some("0"))).ok(), Some(0));
    assert_eq!(get(item(name, Some("1"))).ok(), Some(1));
    assert_eq!(get(item(name, Some("10"))).ok(), Some(10));
    assert_eq!(get(item(name, Some("14"))).ok(), Some(14));
}

/// `RoughlyEqual(lhs, rhs)` of `test_util.h`: the two durations differ by at
/// most one millisecond.
#[track_caller]
pub(super) fn expect_roughly_equal(lhs: TimeDelta, rhs: TimeDelta) {
    let difference = i128::from(lhs.in_micros()) - i128::from(rhs.in_micros());
    assert!(difference.abs() <= 1000, "{lhs:?} is not {rhs:?}");
}

/// A `TimeStringParser` for the date-times that the tests use: ISO 8601 with a
/// year, month, day, hour, minute, second, an optional fraction, and a zone
/// offset `Z`, `+HH:MM` or `+HHMM`. It returns the microseconds since the Unix
/// epoch, or `None` for any other text.
pub(super) struct TestTimeParser;

impl TimeStringParser for TestTimeParser {
    fn parse_time_string(&self, text: &[u8], is_local: bool) -> Option<i64> {
        let _ = is_local;
        let text = std::str::from_utf8(text).ok()?;
        let (date, rest) = text.split_at_checked(10)?;
        let [y, m, d] = date.split('-').collect::<Vec<_>>()[..] else {
            return None;
        };
        let rest = rest.strip_prefix('T')?;
        let (clock, zone) = rest.split_at_checked(8)?;
        let mut parts = clock.split(':');
        let (hour, minute, second) = (parts.next()?, parts.next()?, parts.next()?);
        let year: i64 = y.parse().ok()?;
        let month: i64 = m.parse().ok()?;
        let day: i64 = d.parse().ok()?;
        let (hour, minute, second): (i64, i64, i64) = (
            hour.parse().ok()?,
            minute.parse().ok()?,
            second.parse().ok()?,
        );
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        if hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        // Optional fraction in microseconds.
        let (fraction, zone) = match zone.strip_prefix('.') {
            Some(after) => {
                let end = after.find(|c: char| !c.is_ascii_digit())?;
                let digits = &after[..end];
                if digits.is_empty() || digits.len() > 6 {
                    return None;
                }
                let value: i64 = digits.parse().ok()?;
                (value * 10_i64.pow(6 - digits.len() as u32), &after[end..])
            }
            None => (0, zone),
        };
        let offset_minutes = match zone {
            "Z" => 0,
            _ => {
                let sign = match zone.as_bytes().first()? {
                    b'+' => 1,
                    b'-' => -1,
                    _ => return None,
                };
                let body = &zone[1..];
                let (oh, om) = match body.len() {
                    5 if body.as_bytes()[2] == b':' => (&body[..2], &body[3..]),
                    4 => (&body[..2], &body[2..]),
                    _ => return None,
                };
                let oh: i64 = oh.parse().ok()?;
                let om: i64 = om.parse().ok()?;
                sign * (oh * 60 + om)
            }
        };
        // Days since the epoch, for a proleptic Gregorian calendar.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_minutes * 60;
        seconds.checked_mul(1_000_000)?.checked_add(fraction)
    }
}

/// `split_codecs` of `media::MimeUtil`: the codecs of `codecs`, trimmed of
/// quotes and whitespace. Used by the tests as `MimeUtilInternal`.
pub(super) struct TestMimeUtil;

impl MimeUtilInternal for TestMimeUtil {
    fn is_supported_media_mime_type(&self, mime_type: &str) -> bool {
        let _ = mime_type;
        unreachable!("the HLS tag parsers do not check MIME types")
    }

    fn split_codecs(&self, codecs: &str, codecs_out: &mut Vec<String>) {
        // `base::TrimString(codecs, "\"", TRIM_ALL)`, then split on ',' keeping
        // empty parts, and trim the whitespace of each part.
        let trimmed = codecs.trim_matches('"');
        codecs_out.clear();
        codecs_out.extend(trimmed.split(',').map(|part| part.trim().to_owned()));
        // An empty or all-whitespace input gives no codecs.
        if codecs_out.len() == 1 && codecs_out[0].is_empty() {
            codecs_out.clear();
        }
    }

    fn strip_codecs(&self, codecs: &mut Vec<String>) {
        let _ = codecs;
        unreachable!("the HLS tag parsers do not strip codecs")
    }

    fn parse_video_codec_string(
        &self,
        mime_type: &str,
        codec_id: &str,
        allow_ambiguous_matches: bool,
    ) -> Option<media_base_s8::media_types::VideoType> {
        let _ = (mime_type, codec_id, allow_ambiguous_matches);
        unreachable!("the HLS tag parsers do not parse video codecs")
    }

    fn parse_audio_codec_string(
        &self,
        mime_type: &str,
        codec_id: &str,
        allow_ambiguous_matches: bool,
    ) -> Option<media_base_s8::media_types::AudioType> {
        let _ = (mime_type, codec_id, allow_ambiguous_matches);
        unreachable!("the HLS tag parsers do not parse audio codecs")
    }

    fn is_supported_media_format(
        &self,
        mime_type: &str,
        codecs: &[String],
        is_encrypted: bool,
    ) -> media_base_s8::mime_util::SupportsType {
        let _ = (mime_type, codecs, is_encrypted);
        unreachable!("the HLS tag parsers do not check formats")
    }
}
