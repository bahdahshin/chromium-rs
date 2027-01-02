// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/foreign_timezone_detector.{h,cc}`.
//!
//! The C++ uses RE2 for the timezone pattern, and `base::i18n::TimeZone` for
//! the offsets. This port has neither. The pattern is matched by a small
//! backtracking matcher that follows RE2's leftmost-first rules for this one
//! expression, and the ICU zone data is the [`TimeZoneProvider`] trait. The
//! device's default zone, and the offsets of a zone, come from the provider.
//! The clock is a `chromium_base::time::Clock`.
//!
//! The calendar conversions (`UTCExplode`, `FromUTCExploded`) are written here,
//! because `chromium_base::time` has no calendar.

use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::time::Instant;

use chrome_browser_s18::text_selection_selection_classifier::{
    DetectCallback, DetectedSpan, ForeignTimezoneData, SelectionCategory, SelectionDetector,
    SelectionPayload,
};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use ui_gfx_s1::range::Range;

use crate::utf8_span_converter::{convert_utf8_spans_to_utf16_ranges, Utf8ByteSpan};

/// `base::i18n::TimeZone`: the offsets of a zone. Zones are named by their
/// IANA id, such as `America/Los_Angeles`.
pub trait TimeZoneProvider {
    /// `base::i18n::TimeZone::Default()`: the id of the device's zone.
    fn default_zone_id(&self) -> String;

    /// `TimeZone::GetOffset(time, is_local, raw, dst)`, returned as
    /// `(raw_offset, dst_offset)`. With `is_local`, `time` is a wall time, and
    /// its offset is looked up as ICU does for local times. An unknown zone has
    /// no offset, as ICU's GMT fallback.
    fn get_offset(&self, zone_id: &str, time: Time, is_local: bool) -> (TimeDelta, TimeDelta);
}

/// `base::SystemClock`-like clock for the production constructor.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let micros = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(elapsed) => i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX),
            Err(_) => 0,
        };
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let micros = i64::try_from(process_start().elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `text_selection::ForeignTimezoneDetector`.
pub struct ForeignTimezoneDetector {
    clock: Box<dyn Clock>,
    zones: Box<dyn TimeZoneProvider>,
}

impl ForeignTimezoneDetector {
    /// `ForeignTimezoneDetector()`: uses the system clock.
    pub fn new(zones: Box<dyn TimeZoneProvider>) -> Self {
        Self::with_clock(Box::new(SystemClock), zones)
    }

    /// `ForeignTimezoneDetector(const base::Clock* clock)`. The clock is owned
    /// here. Clones of a `chromium_base::time::TestClock` share their time.
    pub fn with_clock(clock: Box<dyn Clock>, zones: Box<dyn TimeZoneProvider>) -> Self {
        Self { clock, zones }
    }
}

impl SelectionDetector for ForeignTimezoneDetector {
    fn get_supported_categories(&self) -> BTreeSet<SelectionCategory> {
        BTreeSet::from([SelectionCategory::ForeignTimezone])
    }

    fn detect(
        &mut self,
        surrounding_text: &[u16],
        eligible_categories: &BTreeSet<SelectionCategory>,
        _default_region_code: &str,
        callback: DetectCallback,
    ) {
        if surrounding_text.is_empty()
            || !eligible_categories.contains(&SelectionCategory::ForeignTimezone)
        {
            callback(Vec::new());
            return;
        }
        callback(detect_foreign_timezones(
            surrounding_text,
            self.clock.as_ref(),
            self.zones.as_ref(),
        ));
    }
}

const MAX_CLOCK_MINUTE: i32 = 59;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedClockTime {
    hour_24: i32,
    minute: i32,
}

/// `base::Time::Exploded`, in UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Exploded {
    year: i64,
    month: u32,
    day_of_week: u32,
    day_of_month: u32,
    hour: u32,
    minute: u32,
    second: u32,
    millisecond: u32,
}

/// The local calendar date of today, and its UTC-encoded local midnight.
#[derive(Clone, Copy, Debug)]
struct LocalCalendarDay {
    date: Exploded,
    midnight_as_utc: Time,
}

fn is_null_or_inf(t: Time) -> bool {
    t.is_null() || t == Time::MAX || t == Time::from_origin(TimeDelta::MIN)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The proleptic Gregorian date of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn has_valid_values(e: &Exploded) -> bool {
    (1..=12).contains(&e.month)
        && e.day_of_month >= 1
        && e.day_of_month <= days_in_month(e.year, e.month)
        && e.hour <= 23
        && e.minute <= 59
        && e.second <= 59
        && e.millisecond <= 999
}

/// `Time::UTCExplode`.
fn utc_explode(t: Time) -> Exploded {
    let micros = (t - Time::UNIX_EPOCH).in_micros();
    let secs = micros.div_euclid(1_000_000);
    let days = secs.div_euclid(86_400);
    let second_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    Exploded {
        year,
        month,
        day_of_week: (days + 4).rem_euclid(7) as u32,
        day_of_month: day,
        hour: (second_of_day / 3600) as u32,
        minute: ((second_of_day % 3600) / 60) as u32,
        second: (second_of_day % 60) as u32,
        millisecond: (micros.rem_euclid(1_000_000) / 1000) as u32,
    }
}

/// `Time::FromUTCExploded`. `None` where the C++ returns false.
fn from_utc_exploded(e: &Exploded) -> Option<Time> {
    if !has_valid_values(e) {
        return None;
    }
    let days = days_from_civil(e.year, e.month, e.day_of_month);
    let secs =
        days * 86_400 + i64::from(e.hour) * 3600 + i64::from(e.minute) * 60 + i64::from(e.second);
    let micros = secs
        .checked_mul(1_000_000)?
        .checked_add(i64::from(e.millisecond) * 1000)?;
    Some(Time::UNIX_EPOCH + TimeDelta::from_micros(micros))
}

// ---------------------------------------------------------------------------
// The timezone pattern. RE2 in the C++ matches, for every start position in
// order, the first match in backtracking priority. The expression is:
//
//   (\d{1,2})(?::(\d{2}))?(?:HS*(?i:(a\.m\.|p\.m\.|am|pm)))?HS+
//   ((?i:(?:utc|gmt)[+\-\u2212\u2013]\d{1,2}(?::\d{2})?
//     |aedt|aest|akdt|akst|cest|eest|nzdt|nzst|cdt|cet|edt|eet|est|gmt|hkt
//     |hst|jst|kst|mdt|mst|pdt|pst|sgt|utc|ct|et|mt|pt))
//
// where HS is one of space, tab, U+00A0, U+2009 and U+202F.
// ---------------------------------------------------------------------------

/// The byte ranges of the captures of one match. `end` is the end of the whole
/// match.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Caps {
    end: usize,
    hour: (usize, usize),
    minute: Option<(usize, usize)>,
    meridian: Option<(usize, usize)>,
    tz: (usize, usize),
}

/// Length in bytes of the horizontal whitespace at `pos`, or 0.
fn hspace_len(bytes: &[u8], pos: usize) -> usize {
    match bytes.get(pos..) {
        Some([b' ' | b'\t', ..]) => 1,
        Some([0xC2, 0xA0, ..]) => 2,
        Some([0xE2, 0x80, 0x89, ..]) | Some([0xE2, 0x80, 0xAF, ..]) => 3,
        _ => 0,
    }
}

/// The end of the longest run of horizontal whitespace that starts at `pos`.
fn hspace_run_end(bytes: &[u8], mut pos: usize) -> usize {
    loop {
        let len = hspace_len(bytes, pos);
        if len == 0 {
            return pos;
        }
        pos += len;
    }
}

fn ascii_digits(bytes: &[u8], pos: usize, count: usize) -> bool {
    (0..count).all(|i| bytes.get(pos + i).is_some_and(u8::is_ascii_digit))
}

/// Whether `ch` matches the ASCII letter `lit` under RE2's case folding, which
/// also folds `K` (U+212A KELVIN SIGN) to `k` and `s` (U+017F LATIN SMALL
/// LETTER LONG S) to `s`.
fn fold_matches(ch: char, lit: u8) -> bool {
    if ch.to_ascii_lowercase() as u32 == u32::from(lit) {
        return true;
    }
    matches!((lit, ch), (b's', '\u{17F}') | (b'k', '\u{212A}'))
}

/// Matches the literal `lit` case-insensitively at `pos`. Returns the end.
fn match_ci(text: &str, pos: usize, lit: &str) -> Option<usize> {
    let mut chars = text.get(pos..)?.char_indices();
    let mut end = pos;
    for lit_byte in lit.bytes() {
        let (offset, ch) = chars.next()?;
        if !fold_matches(ch, lit_byte) {
            return None;
        }
        end = pos + offset + ch.len_utf8();
    }
    Some(end)
}

/// `[+-]|\u2212|\u2013` at `pos`. Returns the end of the sign.
fn match_sign(text: &str, pos: usize) -> Option<usize> {
    let rest = text.get(pos..)?;
    ["+", "-", "\u{2212}", "\u{2013}"]
        .into_iter()
        .find(|sign| rest.starts_with(*sign))
        .map(|sign| pos + sign.len())
}

/// `(?:utc|gmt)(?:[+-]|\u2212|\u2013)\d{1,2}(?::\d{2})?` after the zone name.
/// Returns the end of the match.
fn match_utc_offset_tail(text: &str, pos: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let after_sign = match_sign(text, pos)?;
    for digits in [2, 1] {
        if ascii_digits(bytes, after_sign, digits) {
            let end = after_sign + digits;
            // The colon part is greedy: take it when it matches.
            if bytes.get(end) == Some(&b':') && ascii_digits(bytes, end + 1, 2) {
                return Some(end + 3);
            }
            return Some(end);
        }
    }
    None
}

/// The zone token after the whitespace. Returns the end of the match.
fn match_tz(text: &str, pos: usize) -> Option<usize> {
    for prefix in ["utc", "gmt"] {
        if let Some(after_prefix) = match_ci(text, pos, prefix) {
            if let Some(end) = match_utc_offset_tail(text, after_prefix) {
                return Some(end);
            }
        }
    }
    [
        "aedt", "aest", "akdt", "akst", "cest", "eest", "nzdt", "nzst", "cdt", "cet", "edt", "eet",
        "est", "gmt", "hkt", "hst", "jst", "kst", "mdt", "mst", "pdt", "pst", "sgt", "utc", "ct",
        "et", "mt", "pt",
    ]
    .into_iter()
    .find_map(|lit| match_ci(text, pos, lit))
}

/// `HS*(?i:(a\.m\.|p\.m\.|am|pm))` at `pos`, where `pos` is the end of the
/// maximal whitespace run. Returns the end of the meridian.
fn match_meridian(text: &str, pos: usize) -> Option<usize> {
    ["a.m.", "p.m.", "am", "pm"]
        .into_iter()
        .find_map(|lit| match_ci(text, pos, lit))
}

/// Completes a match after the hour, the optional minute and the optional
/// meridian. `after_time` is where `HS+` starts.
fn finish_match(
    text: &str,
    start: usize,
    hour_end: usize,
    minute: Option<(usize, usize)>,
    meridian: Option<(usize, usize)>,
    after_time: usize,
) -> Option<Caps> {
    let tz_start = hspace_run_end(text.as_bytes(), after_time);
    if tz_start == after_time {
        return None;
    }
    let tz_end = match_tz(text, tz_start)?;
    Some(Caps {
        end: tz_end,
        hour: (start, hour_end),
        minute,
        meridian,
        tz: (tz_start, tz_end),
    })
}

/// The first match that starts at `start`, in backtracking priority order.
fn match_at(text: &str, start: usize) -> Option<Caps> {
    let bytes = text.as_bytes();
    for hour_len in [2, 1] {
        if !ascii_digits(bytes, start, hour_len) {
            continue;
        }
        let hour_end = start + hour_len;
        let mut minute_options: Vec<(Option<(usize, usize)>, usize)> = Vec::new();
        if bytes.get(hour_end) == Some(&b':') && ascii_digits(bytes, hour_end + 1, 2) {
            minute_options.push((Some((hour_end + 1, hour_end + 3)), hour_end + 3));
        }
        minute_options.push((None, hour_end));
        for (minute, after_minute) in minute_options {
            // The optional meridian group comes first. Its `HS*` takes the whole
            // run, because a meridian starts with a letter.
            let run_end = hspace_run_end(bytes, after_minute);
            if let Some(meridian_end) = match_meridian(text, run_end) {
                if let Some(caps) = finish_match(
                    text,
                    start,
                    hour_end,
                    minute,
                    Some((run_end, meridian_end)),
                    meridian_end,
                ) {
                    return Some(caps);
                }
            }
            if let Some(caps) = finish_match(text, start, hour_end, minute, None, after_minute) {
                return Some(caps);
            }
        }
    }
    None
}

/// `regex.Match(text, pos, size, UNANCHORED, ...)`: the leftmost match that
/// starts at or after `pos`.
fn find_match_from(text: &str, pos: usize) -> Option<Caps> {
    let bytes = text.as_bytes();
    (pos..bytes.len()).find_map(|start| {
        if bytes.get(start).is_some_and(u8::is_ascii_digit) {
            match_at(text, start)
        } else {
            None
        }
    })
}

/// `IsLatinWordChar`: `[\p{Latin}\p{M}\p{Nd}]`. The ranges are a subset of the
/// Unicode tables: the Latin letters of the Basic Latin, Latin-1, Latin
/// Extended-A and -B and Latin Extended Additional blocks, the combining marks
/// of the common blocks, and the decimal digits of the common scripts.
fn is_latin_word_char(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x41..=0x5A
            | 0x61..=0x7A
            | 0xAA
            | 0xBA
            | 0xC0..=0xD6
            | 0xD8..=0xF6
            | 0xF8..=0x24F
            | 0x1E00..=0x1EFF
            | 0x2C60..=0x2C7F
            | 0xA720..=0xA7FF
            | 0xFF21..=0xFF3A
            | 0xFF41..=0xFF5A
            | 0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x30..=0x39
            | 0x0660..=0x0669
            | 0x06F0..=0x06F9
            | 0x07C0..=0x07C9
            | 0x0966..=0x096F
            | 0x09E6..=0x09EF
            | 0x0E50..=0x0E59
            | 0xFF10..=0xFF19
    )
}

/// `HasInvalidLeadingContext`: rejects a match that is glued onto an earlier
/// token, because RE2 has no lookbehind.
fn has_invalid_leading_context(text: &str, start: usize) -> bool {
    if start == 0 {
        return false;
    }
    let prev_byte = text.as_bytes().get(start - 1).copied();
    if matches!(prev_byte, Some(b':' | b'.' | b'/' | b'_')) {
        return true;
    }
    previous_utf8_codepoint(text, start).is_some_and(is_latin_word_char)
}

/// `PreviousUtf8Codepoint`: the code point that ends right before `pos`.
fn previous_utf8_codepoint(text: &str, pos: usize) -> Option<char> {
    text.get(..pos)?.chars().next_back()
}

/// `NextUtf8Codepoint`: the code point that starts at `pos`.
fn next_utf8_codepoint(text: &str, pos: usize) -> Option<char> {
    text.get(pos..)?.chars().next()
}

/// `ConsumeMinusPrefix`: strips a leading `-`, U+2212 or U+2013.
fn consume_minus_prefix(text: &str) -> Option<&str> {
    ["-", "\u{2212}", "\u{2013}"]
        .into_iter()
        .find_map(|prefix| text.strip_prefix(prefix))
}

/// `HasInvalidTrailingContext`: rejects a match that is glued onto a trailing
/// word or a malformed offset, while allowing a schedule colon, a sentence
/// period and a range hyphen.
fn has_invalid_trailing_context(text: &str, end: usize, tz_token: &str) -> bool {
    let bytes = text.as_bytes();
    let (Some(&next), Some(rest)) = (bytes.get(end), text.get(end..)) else {
        return false;
    };
    let next_char_is_word = next_utf8_codepoint(text, end).is_some_and(is_latin_word_char);
    if next == b'_' || next == b'+' || next_char_is_word {
        return true;
    }
    if next == b':' && bytes.get(end + 1).is_some_and(u8::is_ascii_alphanumeric) {
        return true;
    }
    if next == b'.' && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        return true;
    }
    (tz_token.eq_ignore_ascii_case("utc") || tz_token.eq_ignore_ascii_case("gmt"))
        && consume_minus_prefix(rest).is_some()
}

/// `ParseClockTime`.
fn parse_clock_time(
    hour_str: &str,
    minute_str: &str,
    meridian_str: &str,
) -> Option<ParsedClockTime> {
    const MAX_CLOCK_HOUR_12: i32 = 12;
    const MAX_CLOCK_HOUR_24: i32 = 23;

    // Require an explicit ":mm" or a meridian, so that "10 PST" does not match.
    if minute_str.is_empty() && meridian_str.is_empty() {
        return None;
    }
    let mut hour: i32 = hour_str.parse().ok()?;
    let mut minute: i32 = 0;
    if !minute_str.is_empty() {
        minute = minute_str.parse().ok()?;
        if !(0..=MAX_CLOCK_MINUTE).contains(&minute) {
            return None;
        }
    }
    if !meridian_str.is_empty() {
        if !(1..=MAX_CLOCK_HOUR_12).contains(&hour) {
            return None;
        }
        let is_pm = meridian_str
            .as_bytes()
            .first()
            .is_some_and(|b| b.eq_ignore_ascii_case(&b'p'));
        hour = (hour % MAX_CLOCK_HOUR_12) + if is_pm { MAX_CLOCK_HOUR_12 } else { 0 };
    } else if !(0..=MAX_CLOCK_HOUR_24).contains(&hour) {
        return None;
    }
    Some(ParsedClockTime {
        hour_24: hour,
        minute,
    })
}

/// `ParseExplicitUtcOffset`: `UTC±H[:MM]` and `GMT±H[:MM]`, in lower case.
fn parse_explicit_utc_offset(lower_tz: &str) -> Option<TimeDelta> {
    let rest = lower_tz
        .strip_prefix("utc")
        .or_else(|| lower_tz.strip_prefix("gmt"))?;
    let (sign, rest) = match rest.strip_prefix('+') {
        Some(after) => (1, after),
        None => (-1, consume_minus_prefix(rest)?),
    };
    let (hours, minutes): (i64, i64) = match rest.find(':') {
        None => (rest.parse().ok()?, 0),
        Some(colon) => {
            let hours: i64 = rest.get(..colon)?.parse().ok()?;
            let minutes: i64 = rest.get(colon + 1..)?.parse().ok()?;
            if !(0..=i64::from(MAX_CLOCK_MINUTE)).contains(&minutes) {
                return None;
            }
            (hours, minutes)
        }
    };
    if hours < 0 {
        return None;
    }
    let min_utc_offset = TimeDelta::from_hours(-12);
    let max_utc_offset = TimeDelta::from_hours(14);
    let offset = (TimeDelta::from_hours(hours) + TimeDelta::from_minutes(minutes)).mul(sign);
    if offset < min_utc_offset || offset > max_utc_offset {
        return None;
    }
    Some(offset)
}

fn total_utc_offset(
    zones: &dyn TimeZoneProvider,
    zone_id: &str,
    time: Time,
    is_local: bool,
) -> TimeDelta {
    let (raw_offset, dst_offset) = zones.get_offset(zone_id, time, is_local);
    raw_offset + dst_offset
}

/// `ResolveSourceOffset`: the UTC offset of a zone token at `wall_time_as_utc`.
/// Ambiguous abbreviations such as CST and IST are left out, as in the C++.
fn resolve_source_offset(
    zones: &dyn TimeZoneProvider,
    tz_token: &str,
    wall_time_as_utc: Time,
) -> Option<TimeDelta> {
    let lower = tz_token.to_ascii_lowercase();

    // Fixed standard and daylight abbreviations.
    let fixed_hours: Option<i64> = match lower.as_str() {
        "aedt" => Some(11),
        "aest" => Some(10),
        "akdt" => Some(-8),
        "akst" => Some(-9),
        "cdt" => Some(-5),
        "cest" => Some(2),
        "cet" => Some(1),
        "edt" => Some(-4),
        "eest" => Some(3),
        "eet" => Some(2),
        "est" => Some(-5),
        "gmt" => Some(0),
        "hkt" => Some(8),
        "hst" => Some(-10),
        "jst" => Some(9),
        "kst" => Some(9),
        "mdt" => Some(-6),
        "mst" => Some(-7),
        "nzdt" => Some(13),
        "nzst" => Some(12),
        "pdt" => Some(-7),
        "pst" => Some(-8),
        "sgt" => Some(8),
        "utc" => Some(0),
        _ => None,
    };
    if let Some(hours) = fixed_hours {
        return Some(TimeDelta::from_hours(hours));
    }

    // Generic abbreviations, resolved with the DST rules of today's date.
    let dynamic_zone = match lower.as_str() {
        "ct" => Some("America/Chicago"),
        "et" => Some("America/New_York"),
        "mt" => Some("America/Denver"),
        "pt" => Some("America/Los_Angeles"),
        _ => None,
    };
    if let Some(zone) = dynamic_zone {
        if is_null_or_inf(wall_time_as_utc) {
            return None;
        }
        let offset = total_utc_offset(zones, zone, wall_time_as_utc, true);

        // Round trip through `is_local = false`. A wall time inside a DST gap
        // does not map back to the same offset, and is rejected.
        let candidate_utc = wall_time_as_utc - offset;
        if is_null_or_inf(candidate_utc) {
            return None;
        }
        if total_utc_offset(zones, zone, candidate_utc, false) != offset {
            return None;
        }
        return Some(offset);
    }

    parse_explicit_utc_offset(&lower)
}

/// `ExplodeLocalCalendarDay`.
fn explode_local_calendar_day(local_time_as_utc: Time) -> Option<LocalCalendarDay> {
    if is_null_or_inf(local_time_as_utc) {
        return None;
    }
    let mut exploded = utc_explode(local_time_as_utc);
    if !has_valid_values(&exploded) {
        return None;
    }
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    let midnight_as_utc = from_utc_exploded(&exploded)?;
    if is_null_or_inf(midnight_as_utc) {
        return None;
    }
    Some(LocalCalendarDay {
        date: exploded,
        midnight_as_utc,
    })
}

/// `GetLocalCalendarDay`: today's local date in `local_zone`, from `clock`.
fn get_local_calendar_day(
    zones: &dyn TimeZoneProvider,
    local_zone: &str,
    clock: &dyn Clock,
) -> Option<LocalCalendarDay> {
    let now = clock.now();
    if is_null_or_inf(now) {
        return None;
    }
    explode_local_calendar_day(now + total_utc_offset(zones, local_zone, now, false))
}

/// `ResolveForeignTimezoneData`. `None` when the time is already local.
fn resolve_foreign_timezone_data(
    zones: &dyn TimeZoneProvider,
    wall_time_as_utc: Time,
    source_offset: TimeDelta,
    local_zone: &str,
    today_midnight_as_utc: Time,
) -> Option<ForeignTimezoneData> {
    let utc_time = wall_time_as_utc - source_offset;
    if is_null_or_inf(utc_time) {
        return None;
    }
    let local_offset = total_utc_offset(zones, local_zone, utc_time, false);
    if source_offset == local_offset {
        return None;
    }

    let target_day = explode_local_calendar_day(utc_time + local_offset)?;
    let day_delta = target_day.midnight_as_utc - today_midnight_as_utc;
    if day_delta.is_infinite() {
        return None;
    }
    Some(ForeignTimezoneData {
        utc_time,
        local_day_offset: i32::try_from(day_delta.in_days()).ok()?,
    })
}

/// `DetectForeignTimezones`.
fn detect_foreign_timezones(
    surrounding_text: &[u16],
    clock: &dyn Clock,
    zones: &dyn TimeZoneProvider,
) -> Vec<DetectedSpan> {
    // Unpaired surrogates have no UTF-8 form, as with `base::UTF16ToUTF8`.
    let Ok(utf8_text) = String::from_utf16(surrounding_text) else {
        return Vec::new();
    };

    let mut utf8_spans: Vec<Utf8ByteSpan> = Vec::new();
    let mut detected_payloads: Vec<ForeignTimezoneData> = Vec::new();
    // The device zone and today's date. Read on the first valid time.
    let mut local: Option<(String, LocalCalendarDay)> = None;

    let mut pos = 0;
    while pos < utf8_text.len() {
        let Some(caps) = find_match_from(&utf8_text, pos) else {
            break;
        };
        let match_start = caps.hour.0;
        let match_end = caps.end;
        // Advance past the first byte, which is an ASCII digit, so that a valid
        // time inside a rejected span is still found.
        pos = match_start + 1;

        let tz_token = utf8_text.get(caps.tz.0..caps.tz.1).unwrap_or("");
        if has_invalid_leading_context(&utf8_text, match_start)
            || has_invalid_trailing_context(&utf8_text, match_end, tz_token)
        {
            continue;
        }

        // Uppercase zone tokens are required for 24-hour times without a
        // meridian, so that French words such as "et" and "est" do not match.
        let meridian_str = caps
            .meridian
            .and_then(|(s, e)| utf8_text.get(s..e))
            .unwrap_or("");
        if meridian_str.is_empty() && tz_token.bytes().any(|b| b.is_ascii_lowercase()) {
            continue;
        }

        let hour_str = utf8_text.get(caps.hour.0..caps.hour.1).unwrap_or("");
        let minute_str = caps
            .minute
            .and_then(|(s, e)| utf8_text.get(s..e))
            .unwrap_or("");
        let Some(parsed_time) = parse_clock_time(hour_str, minute_str, meridian_str) else {
            continue;
        };

        if local.is_none() {
            let zone_id = zones.default_zone_id();
            let Some(today) = get_local_calendar_day(zones, &zone_id, clock) else {
                return Vec::new();
            };
            local = Some((zone_id, today));
        }
        let Some((local_zone, today)) = local.as_ref() else {
            return Vec::new();
        };

        let mut wall = today.date;
        wall.hour = parsed_time.hour_24 as u32;
        wall.minute = parsed_time.minute as u32;
        wall.second = 0;
        wall.millisecond = 0;
        let Some(wall_time_as_utc) = from_utc_exploded(&wall) else {
            continue;
        };

        let Some(source_offset) = resolve_source_offset(zones, tz_token, wall_time_as_utc) else {
            continue;
        };

        // A syntactically valid span is consumed, even when it matches the
        // local zone and is skipped below.
        pos = match_end;

        let Some(payload) = resolve_foreign_timezone_data(
            zones,
            wall_time_as_utc,
            source_offset,
            local_zone,
            today.midnight_as_utc,
        ) else {
            continue;
        };

        utf8_spans.push(Utf8ByteSpan {
            start: match_start,
            end: match_end,
        });
        detected_payloads.push(payload);
    }

    if utf8_spans.is_empty() {
        return Vec::new();
    }

    let utf16_ranges: Vec<Range> =
        convert_utf8_spans_to_utf16_ranges(surrounding_text, utf8_text.as_bytes(), &utf8_spans);
    utf16_ranges
        .into_iter()
        .zip(detected_payloads)
        .filter(|(range, _)| range.is_valid())
        .map(|(range, payload)| {
            DetectedSpan::new(range, SelectionPayload::ForeignTimezone(payload))
        })
        .collect()
}
