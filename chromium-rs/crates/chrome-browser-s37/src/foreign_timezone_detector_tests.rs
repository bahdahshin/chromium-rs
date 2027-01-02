// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `foreign_timezone_detector.rs`. They port
//! `chrome/browser/text_selection/foreign_timezone_detector_unittest.cc`.
//!
//! The zone provider is a fake with the DST rules of the zones that the tests
//! use: the US rules of 2007 on, the EU rules, the New Zealand rules, and
//! fixed offsets for the rest.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chrome_browser_s18::text_selection_selection_classifier::{
    DetectedSpan, ForeignTimezoneData, SelectionCategory, SelectionDetector, SelectionPayload,
};
use chromium_base::time::{TestClock, Time, TimeDelta};

use crate::foreign_timezone_detector::{ForeignTimezoneDetector, TimeZoneProvider};

const HOUR: i64 = 3600;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    None,
    Us,
    Eu,
    Nz,
}

/// The standard offset in seconds, and the DST rule, of the zones of the tests.
fn zone_std_and_rule(zone: &str) -> Option<(i64, Rule)> {
    match zone {
        "America/Los_Angeles" => Some((-8 * HOUR, Rule::Us)),
        "America/New_York" => Some((-5 * HOUR, Rule::Us)),
        "America/Chicago" => Some((-6 * HOUR, Rule::Us)),
        "America/Denver" => Some((-7 * HOUR, Rule::Us)),
        "Europe/London" => Some((0, Rule::Eu)),
        "Europe/Paris" => Some((HOUR, Rule::Eu)),
        "Asia/Kolkata" => Some((5 * HOUR + 30 * 60, Rule::None)),
        "Pacific/Auckland" => Some((12 * HOUR, Rule::Nz)),
        "Pacific/Pago_Pago" => Some((-11 * HOUR, Rule::None)),
        _ => None,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date. `month` is 1 to 12.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year of a day count since 1970-01-01.
fn civil_year(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(month <= 2)
}

/// The day count of the `n`th Sunday of a month.
fn nth_sunday(year: i64, month: i64, n: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let weekday = (first + 4).rem_euclid(7);
    first + (7 - weekday) % 7 + 7 * (n - 1)
}

/// The day count of the last Sunday of a month.
fn last_sunday(year: i64, month: i64) -> i64 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let last = days_from_civil(next_year, next_month, 1) - 1;
    last - (last + 4).rem_euclid(7)
}

/// Whether the zone is on DST at the Unix second `t`. For a local time, `t` is
/// the wall time as if it were UTC.
fn in_dst(rule: Rule, std: i64, t: i64) -> bool {
    match rule {
        Rule::None => false,
        Rule::Us => {
            let year = civil_year(t.div_euclid(DAY));
            // Starts at 2:00 standard time, ends at 2:00 daylight time.
            let start = nth_sunday(year, 3, 2) * DAY + 2 * HOUR - std;
            let end = nth_sunday(year, 11, 1) * DAY + 2 * HOUR - (std + HOUR);
            start <= t && t < end
        }
        Rule::Eu => {
            let year = civil_year(t.div_euclid(DAY));
            let start = last_sunday(year, 3) * DAY + HOUR;
            let end = last_sunday(year, 10) * DAY + HOUR;
            start <= t && t < end
        }
        Rule::Nz => {
            // Southern hemisphere: DST spans the new year.
            let year = civil_year((t + std).div_euclid(DAY));
            let start = last_sunday(year, 9) * DAY + 2 * HOUR - std;
            let end = nth_sunday(year, 4, 1) * DAY + 3 * HOUR - (std + HOUR);
            t >= start || t < end
        }
    }
}

fn unix_secs(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_micros().div_euclid(1_000_000)
}

/// `base::Time::FromUTCExploded` for the fields the tests use.
fn make_utc_time(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> Time {
    let secs = days_from_civil(year, month, day) * DAY + hour * HOUR + minute * 60;
    Time::UNIX_EPOCH + TimeDelta::from_secs(secs)
}

/// The fake zone provider. Its default zone can be changed through `default_zone`,
/// which is shared with the test, as `base::test::ScopedRestoreDefaultTimezone`
/// changes the process default.
struct FakeZones {
    default_zone: Rc<RefCell<String>>,
}

impl TimeZoneProvider for FakeZones {
    fn default_zone_id(&self) -> String {
        self.default_zone.borrow().clone()
    }

    fn get_offset(&self, zone_id: &str, time: Time, is_local: bool) -> (TimeDelta, TimeDelta) {
        let Some((std, rule)) = zone_std_and_rule(zone_id) else {
            return (TimeDelta::ZERO, TimeDelta::ZERO);
        };
        let t = unix_secs(time);
        // A wall time is looked up by its standard-time instant, so that an
        // ambiguous wall time resolves to the standard offset.
        let probe = if is_local { t - std } else { t };
        let dst = if in_dst(rule, std, probe) {
            TimeDelta::from_secs(HOUR)
        } else {
            TimeDelta::ZERO
        };
        (TimeDelta::from_secs(std), dst)
    }
}

struct Fixture {
    clock: TestClock,
    default_zone: Rc<RefCell<String>>,
    detector: ForeignTimezoneDetector,
}

fn fixture(default_zone: &str) -> Fixture {
    let clock = TestClock::default();
    let default_zone = Rc::new(RefCell::new(default_zone.to_string()));
    let zones = FakeZones {
        default_zone: Rc::clone(&default_zone),
    };
    let detector = ForeignTimezoneDetector::with_clock(Box::new(clock.clone()), Box::new(zones));
    Fixture {
        clock,
        default_zone,
        detector,
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn foreign_categories() -> BTreeSet<SelectionCategory> {
    BTreeSet::from([SelectionCategory::ForeignTimezone])
}

/// `DetectTimezones()` with explicit eligible categories.
fn detect_with(
    detector: &mut ForeignTimezoneDetector,
    text: &[u16],
    eligible: &BTreeSet<SelectionCategory>,
) -> Vec<DetectedSpan> {
    let result: Rc<RefCell<Option<Vec<DetectedSpan>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    detector.detect(
        text,
        eligible,
        "",
        Box::new(move |spans| {
            *sink.borrow_mut() = Some(spans);
        }),
    );
    let spans = result.borrow_mut().take();
    assert!(spans.is_some(), "the callback must be invoked");
    spans.unwrap_or_default()
}

/// `DetectTimezones()` with the default eligible category.
fn detect(detector: &mut ForeignTimezoneDetector, text: &str) -> Vec<DetectedSpan> {
    detect_with(detector, &utf16(text), &foreign_categories())
}

fn matched_slice(input: &[u16], span: &DetectedSpan) -> Vec<u16> {
    let start = span.utf16_range.start();
    input[start..start + span.utf16_range.length()].to_vec()
}

fn expect_foreign_timezone(span: &DetectedSpan, expected: &ForeignTimezoneData) {
    assert_eq!(span.category(), SelectionCategory::ForeignTimezone);
    let SelectionPayload::ForeignTimezone(data) = &span.payload else {
        panic!("the payload is not a foreign timezone: {:?}", span.payload);
    };
    assert_eq!(data, expected);
}

struct TimezoneTestCase {
    input: &'static str,
    expected_match: &'static str,
    expected_payload: ForeignTimezoneData,
}

fn case(
    input: &'static str,
    expected_match: &'static str,
    utc: (i64, i64, i64, i64, i64),
    local_day_offset: i32,
) -> TimezoneTestCase {
    let (year, month, day, hour, minute) = utc;
    TimezoneTestCase {
        input,
        expected_match,
        expected_payload: ForeignTimezoneData {
            utc_time: make_utc_time(year, month, day, hour, minute),
            local_day_offset,
        },
    }
}

fn run_cases(detector: &mut ForeignTimezoneDetector, cases: &[TimezoneTestCase]) {
    for tc in cases {
        let input = utf16(tc.input);
        let spans = detect_with(detector, &input, &foreign_categories());
        assert_eq!(spans.len(), 1, "input: {}", tc.input);
        assert_eq!(matched_slice(&input, &spans[0]), utf16(tc.expected_match));
        expect_foreign_timezone(&spans[0], &tc.expected_payload);
    }
}

#[test]
fn converts_named_zones_and_handles_dst() {
    let mut fx = fixture("America/Los_Angeles");

    // 2026-01-16 02:00 UTC is still 2026-01-15 18:00 PST in America/Los_Angeles,
    // verifying that local calendar date (not UTC date) anchors the result.
    fx.clock.set_now(make_utc_time(2026, 1, 16, 2, 0));
    let winter_cases = [
        case(
            "Call at 3:00 PM CET today",
            "3:00 PM CET",
            (2026, 1, 15, 14, 0),
            0,
        ),
        case(
            "3:00 PM CET: Standup",
            "3:00 PM CET",
            (2026, 1, 15, 14, 0),
            0,
        ),
        case(
            "15:00 UTC: Maintenance",
            "15:00 UTC",
            (2026, 1, 15, 15, 0),
            0,
        ),
        case("Join at 3pm cet.", "3pm cet", (2026, 1, 15, 14, 0), 0),
        case(
            "Sync at 3:30 p.m. ET",
            "3:30 p.m. ET",
            (2026, 1, 15, 20, 30),
            0,
        ),
        case(
            "Starts 12:00 AM GMT",
            "12:00 AM GMT",
            (2026, 1, 15, 0, 0),
            -1,
        ),
        case(
            "Lunch 12:15 PM UTC",
            "12:15 PM UTC",
            (2026, 1, 15, 12, 15),
            0,
        ),
        case("Standup 10am JST", "10am JST", (2026, 1, 15, 1, 0), -1),
        case("Late 00:30 JST", "00:30 JST", (2026, 1, 14, 15, 30), -1),
        case("Night 23:30 EST", "23:30 EST", (2026, 1, 16, 4, 30), 0),
        case(
            "Briefing 9:00 a.m. AEST",
            "9:00 a.m. AEST",
            (2026, 1, 14, 23, 0),
            -1,
        ),
        case(
            "NBSP 15:00\u{00A0}CET",
            "15:00\u{00A0}CET",
            (2026, 1, 15, 14, 0),
            0,
        ),
        case(
            "Narrow 3\u{202F}pm CET",
            "3\u{202F}pm CET",
            (2026, 1, 15, 14, 0),
            0,
        ),
        case("Tab 15:00\tCET", "15:00\tCET", (2026, 1, 15, 14, 0), 0),
        case(
            "Thin 3\u{2009}pm CET",
            "3\u{2009}pm CET",
            (2026, 1, 15, 14, 0),
            0,
        ),
    ];
    run_cases(&mut fx.detector, &winter_cases);

    // Summer (PDT = UTC-7): 2026-07-15. Generic "ET" resolves to EDT (UTC-4),
    // "PT" and "PDT" match local PDT and are skipped, while fixed "PST" (UTC-8)
    // differs from local PDT and converts.
    fx.clock.set_now(make_utc_time(2026, 7, 15, 20, 0));
    let summer_cases = [
        case("Meet 3:00 PM ET", "3:00 PM ET", (2026, 7, 15, 19, 0), 0),
        case("Meet 3:00 PM CEST", "3:00 PM CEST", (2026, 7, 15, 13, 0), 0),
        case("Meet 3:00 PM PST", "3:00 PM PST", (2026, 7, 15, 23, 0), 0),
    ];
    run_cases(&mut fx.detector, &summer_cases);
    assert!(detect(&mut fx.detector, "3:00 PM PT and 3:00 PM PDT").is_empty());
}

#[test]
fn handles_dst_transition_days() {
    let mut fx = fixture("America/Los_Angeles");

    // Spring-forward day (2026-03-08): 2:30 AM PT is in the nonexistent DST gap
    // and must be rejected; 1:30 AM ET is EST (UTC-5) while 3:30 AM ET is EDT
    // (UTC-4).
    fx.clock.set_now(make_utc_time(2026, 3, 8, 20, 0));
    assert!(detect(&mut fx.detector, "2:30 AM PT and 2:30 AM ET").is_empty());

    let before_gap = detect(&mut fx.detector, "1:30 AM ET");
    assert_eq!(before_gap.len(), 1);
    expect_foreign_timezone(
        &before_gap[0],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 3, 8, 6, 30),
            local_day_offset: -1,
        },
    );

    let after_gap = detect(&mut fx.detector, "3:30 AM ET");
    assert_eq!(after_gap.len(), 1);
    expect_foreign_timezone(
        &after_gap[0],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 3, 8, 7, 30),
            local_day_offset: -1,
        },
    );

    // Fall-back day (2026-11-01): 1:30 AM PT and 1:30 AM PDT match local offset
    // and are skipped, while 3:30 AM PDT (UTC-7) differs from post-transition
    // PST (UTC-8) and converts, and ambiguous 1:30 AM ET resolves cleanly
    // through the round-trip offset check.
    fx.clock.set_now(make_utc_time(2026, 11, 1, 20, 0));
    assert!(detect(&mut fx.detector, "1:30 AM PT and 1:30 AM PDT").is_empty());
    let post_fallback_pdt = detect(&mut fx.detector, "3:30 AM PDT");
    assert_eq!(post_fallback_pdt.len(), 1);
    expect_foreign_timezone(
        &post_fallback_pdt[0],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 11, 1, 10, 30),
            local_day_offset: 0,
        },
    );

    let foreign_fallback_et = detect(&mut fx.detector, "1:30 AM ET");
    assert_eq!(foreign_fallback_et.len(), 1);
    expect_foreign_timezone(
        &foreign_fallback_et[0],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 11, 1, 6, 30),
            local_day_offset: -1,
        },
    );
}

struct RolloverCase {
    name: &'static str,
    local_timezone: &'static str,
    now_utc: (i64, i64, i64, i64, i64),
    input: &'static str,
    expected_utc: (i64, i64, i64, i64, i64),
    expected_local_day_offset: i32,
}

#[test]
fn computes_local_day_rollover_offsets() {
    let cases = [
        RolloverCase {
            name: "SameLocalDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 1, 15, 20, 0),
            input: "3:00 PM CET",
            expected_utc: (2026, 1, 15, 14, 0),
            expected_local_day_offset: 0,
        },
        // Crosses UTC midnight (2026-01-16 04:30Z), but stays 8:30 PM PST on
        // 2026-01-15 in America/Los_Angeles.
        RolloverCase {
            name: "SameLocalDayAcrossUtcMidnight",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 1, 15, 20, 0),
            input: "23:30 EST",
            expected_utc: (2026, 1, 16, 4, 30),
            expected_local_day_offset: 0,
        },
        // 10:00 AM JST -> 5:00 PM PST previous day.
        RolloverCase {
            name: "PreviousDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 1, 15, 20, 0),
            input: "10:00 AM JST",
            expected_utc: (2026, 1, 15, 1, 0),
            expected_local_day_offset: -1,
        },
        // 11:00 PM PST -> 7:00 AM GMT next day.
        RolloverCase {
            name: "NextDay",
            local_timezone: "Europe/London",
            now_utc: (2026, 1, 15, 12, 0),
            input: "11:00 PM PST",
            expected_utc: (2026, 1, 16, 7, 0),
            expected_local_day_offset: 1,
        },
        // Month-end rollovers (Mar 31 <-> Apr 1).
        RolloverCase {
            name: "MonthEndNextDay",
            local_timezone: "Europe/London",
            now_utc: (2026, 3, 31, 12, 0),
            input: "11:00 PM PDT",
            expected_utc: (2026, 4, 1, 6, 0),
            expected_local_day_offset: 1,
        },
        RolloverCase {
            name: "MonthStartPrevDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 4, 1, 20, 0),
            input: "10:00 AM JST",
            expected_utc: (2026, 4, 1, 1, 0),
            expected_local_day_offset: -1,
        },
        // Year-boundary rollovers (Dec 31 <-> Jan 1).
        RolloverCase {
            name: "YearEndNextDay",
            local_timezone: "Europe/London",
            now_utc: (2026, 12, 31, 12, 0),
            input: "11:00 PM PST",
            expected_utc: (2027, 1, 1, 7, 0),
            expected_local_day_offset: 1,
        },
        RolloverCase {
            name: "YearStartPrevDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 1, 1, 20, 0),
            input: "00:30 JST",
            expected_utc: (2025, 12, 31, 15, 30),
            expected_local_day_offset: -1,
        },
        // Leap-day rollovers (Feb 28 <-> Feb 29 <-> Mar 1).
        RolloverCase {
            name: "LeapDayFromFeb28",
            local_timezone: "Europe/London",
            now_utc: (2024, 2, 28, 12, 0),
            input: "11:00 PM PST",
            expected_utc: (2024, 2, 29, 7, 0),
            expected_local_day_offset: 1,
        },
        RolloverCase {
            name: "LeapDayToMar1",
            local_timezone: "Europe/London",
            now_utc: (2024, 2, 29, 12, 0),
            input: "11:00 PM PST",
            expected_utc: (2024, 3, 1, 7, 0),
            expected_local_day_offset: 1,
        },
        RolloverCase {
            name: "LeapDaySameLocalDayAcrossUtcMidnight",
            local_timezone: "America/Los_Angeles",
            now_utc: (2024, 2, 29, 20, 0),
            input: "23:30 EST",
            expected_utc: (2024, 3, 1, 4, 30),
            expected_local_day_offset: 0,
        },
        RolloverCase {
            name: "Mar1ToLeapDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2024, 3, 1, 20, 0),
            input: "10:00 AM JST",
            expected_utc: (2024, 3, 1, 1, 0),
            expected_local_day_offset: -1,
        },
        RolloverCase {
            name: "LeapDayToFeb28",
            local_timezone: "America/Los_Angeles",
            now_utc: (2024, 2, 29, 20, 0),
            input: "10:00 AM JST",
            expected_utc: (2024, 2, 29, 1, 0),
            expected_local_day_offset: -1,
        },
        // DST spring-forward (23-hour day) and fall-back (25-hour day) rollovers.
        RolloverCase {
            name: "SpringForwardPrevDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 3, 8, 20, 0),
            input: "10:00 AM JST",
            expected_utc: (2026, 3, 8, 1, 0),
            expected_local_day_offset: -1,
        },
        RolloverCase {
            name: "SpringForwardNextDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 3, 8, 20, 0),
            input: "11:30 PM UTC-12",
            expected_utc: (2026, 3, 9, 11, 30),
            expected_local_day_offset: 1,
        },
        RolloverCase {
            name: "FallBackPrevDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 11, 1, 20, 0),
            input: "10:00 AM JST",
            expected_utc: (2026, 11, 1, 1, 0),
            expected_local_day_offset: -1,
        },
        RolloverCase {
            name: "FallBackNextDay",
            local_timezone: "America/Los_Angeles",
            now_utc: (2026, 11, 1, 20, 0),
            input: "11:30 PM UTC-12",
            expected_utc: (2026, 11, 2, 11, 30),
            expected_local_day_offset: 1,
        },
        // International Date Line +-2d rollovers.
        RolloverCase {
            name: "IdlPlusTwoDays",
            local_timezone: "Pacific/Auckland",
            now_utc: (2026, 1, 15, 0, 0),
            input: "11:30 PM UTC-12",
            expected_utc: (2026, 1, 16, 11, 30),
            expected_local_day_offset: 2,
        },
        RolloverCase {
            name: "IdlMinusTwoDays",
            local_timezone: "Pacific/Pago_Pago",
            now_utc: (2026, 1, 15, 20, 0),
            input: "12:30 AM UTC+14",
            expected_utc: (2026, 1, 14, 10, 30),
            expected_local_day_offset: -2,
        },
    ];

    for tc in &cases {
        let mut fx = fixture(tc.local_timezone);
        let (y, m, d, h, min) = tc.now_utc;
        fx.clock.set_now(make_utc_time(y, m, d, h, min));

        let spans = detect(&mut fx.detector, tc.input);
        assert_eq!(spans.len(), 1, "case {}", tc.name);
        let (ey, em, ed, eh, emin) = tc.expected_utc;
        expect_foreign_timezone(
            &spans[0],
            &ForeignTimezoneData {
                utc_time: make_utc_time(ey, em, ed, eh, emin),
                local_day_offset: tc.expected_local_day_offset,
            },
        );
    }
}

#[test]
fn converts_explicit_utc_and_gmt_offsets() {
    let mut fx = fixture("America/Los_Angeles");
    fx.clock.set_now(make_utc_time(2026, 1, 15, 20, 0));

    let cases = [
        case("Window 15:00 UTC+2", "15:00 UTC+2", (2026, 1, 15, 13, 0), 0),
        case(
            "Window 15:00 UTC+02:00",
            "15:00 UTC+02:00",
            (2026, 1, 15, 13, 0),
            0,
        ),
        case(
            "India 10:30 UTC+05:30",
            "10:30 UTC+05:30",
            (2026, 1, 15, 5, 0),
            -1,
        ),
        case(
            "Subhour 10:30 UTC-00:30",
            "10:30 UTC-00:30",
            (2026, 1, 15, 11, 0),
            0,
        ),
        case(
            "Newfoundland 10:30 UTC-03:30",
            "10:30 UTC-03:30",
            (2026, 1, 15, 14, 0),
            0,
        ),
        case(
            "Min offset 10:00 UTC-12:00",
            "10:00 UTC-12:00",
            (2026, 1, 15, 22, 0),
            0,
        ),
        case(
            "Max offset 10:00 UTC+14:00",
            "10:00 UTC+14:00",
            (2026, 1, 14, 20, 0),
            -1,
        ),
        case("Call 3pm GMT-4", "3pm GMT-4", (2026, 1, 15, 19, 0), 0),
        case(
            "Unicode minus 3pm UTC\u{2212}05:00",
            "3pm UTC\u{2212}05:00",
            (2026, 1, 15, 20, 0),
            0,
        ),
        case(
            "En-dash 3pm GMT\u{2013}3",
            "3pm GMT\u{2013}3",
            (2026, 1, 15, 18, 0),
            0,
        ),
        case("Zero 14:00 UTC+0", "14:00 UTC+0", (2026, 1, 15, 14, 0), 0),
    ];
    run_cases(&mut fx.detector, &cases);

    // Offsets matching the local UTC-8 offset are skipped.
    assert!(detect(&mut fx.detector, "14:00 UTC-8 and 2pm GMT-08:00").is_empty());
}

#[test]
fn skips_local_timezone_and_ineligible_category() {
    let mut fx = fixture("America/Los_Angeles");
    fx.clock.set_now(make_utc_time(2026, 1, 15, 20, 0));

    {
        assert!(detect(&mut fx.detector, "3:00 PM PST, 3pm PT, 15:00 UTC-8").is_empty());
        // Skips detection when `kForeignTimezone` is absent from
        // `eligible_categories`.
        let measurement_only = BTreeSet::from([SelectionCategory::MeasurementUnit]);
        assert!(detect_with(&mut fx.detector, &utf16("3:00 PM CET"), &measurement_only).is_empty());
        assert!(detect_with(&mut fx.detector, &utf16("3:00 PM CET"), &BTreeSet::new()).is_empty());
    }

    {
        *fx.default_zone.borrow_mut() = "Europe/Paris".to_string();
        assert!(detect(&mut fx.detector, "3:00 PM CET and 15:00 UTC+1").is_empty());
        let spans = detect(&mut fx.detector, "3:00 PM PT");
        assert_eq!(spans.len(), 1);
        expect_foreign_timezone(
            &spans[0],
            &ForeignTimezoneData {
                utc_time: make_utc_time(2026, 1, 15, 23, 0),
                local_day_offset: 1,
            },
        );
    }

    {
        // 2026-01-15 20:00 UTC is 2026-01-16 01:30 in Asia/Kolkata (UTC+05:30).
        *fx.default_zone.borrow_mut() = "Asia/Kolkata".to_string();
        assert!(detect(&mut fx.detector, "10:30 UTC+05:30").is_empty());
        let spans = detect(&mut fx.detector, "10:30 UTC+5");
        assert_eq!(spans.len(), 1);
        expect_foreign_timezone(
            &spans[0],
            &ForeignTimezoneData {
                utc_time: make_utc_time(2026, 1, 16, 5, 30),
                local_day_offset: 0,
            },
        );
    }
}

#[test]
fn rejects_false_positives_and_malformed_times() {
    let mut fx = fixture("America/Los_Angeles");
    fx.clock.set_now(make_utc_time(2026, 1, 15, 20, 0));

    assert!(detect(&mut fx.detector, "").is_empty());
    let unpaired: Vec<u16> = vec![
        u16::from(b'3'),
        u16::from(b'p'),
        u16::from(b'm'),
        u16::from(b' '),
        u16::from(b'C'),
        u16::from(b'E'),
        u16::from(b'T'),
        0xD800,
    ];
    assert!(detect_with(&mut fx.detector, &unpaired, &foreign_categories()).is_empty());

    let rejected = [
        // Missing both :mm and am/pm.
        "10 PST",
        "15 CET",
        "2 PT",
        "10 UTC+2",
        // Invalid clock times.
        "0pm CET",
        "13pm CET",
        "24:00 CET",
        "25:00 CET",
        "3:60 pm CET",
        // Out-of-range or malformed UTC/GMT offsets.
        "15:00 UTC+15",
        "15:00 UTC-13",
        "15:00 UTC+14:01",
        "15:00 UTC-12:01",
        "15:00 UTC+2:60",
        "15:00 UTC+2:3",
        "15:00 UTC+123",
        "15:00 UTC+2:30:00",
        "15:00 UTC+",
        "15:00 UTC-",
        "15:00 UTC-a",
        "15:00 UTC- 5",
        "15:00 UTC-+2",
        "15:00 UTC\u{2212}a",
        "15:00 UTC\u{2212} 5",
        "15:00 GMT-",
        "10:30 UTC+5.5",
        "15:00 GMT-3.5",
        // French/Spanish/Italian 24h prose, lowercase 24h offsets, and accented /
        // combining-mark / non-ASCII-digit UTF-8 word continuations.
        "Entre 14:00 et 16:00",
        "15:00 est annulé",
        "15:00 cet après-midi",
        "15:00 utc+2",
        "10:00 et al.",
        "15:00 está",
        "15:00 età",
        "é3pm CET",
        "3pm CETé",
        "e\u{301}3pm CET",
        "3pm CET\u{301}",
        "3pm CET\u{663}",
        // Ambiguous or non-timezone tokens.
        "3pm CST",
        "3pm IST",
        "3pm WEST",
        "3pm CETfoo",
        "3pm CET2",
        "3:00 PM CET_1",
        // Invalid leading context.
        "12:3:00 PM CET",
        "v3pm CET",
        "foo_3pm CET",
        "1.3:00 CET",
        "10/3pm CET",
    ];
    for input in rejected {
        assert!(detect(&mut fx.detector, input).is_empty(), "input: {input}");
    }

    // Null or infinite clock timestamps bail out cleanly instead of clamping or
    // emitting null UTC payloads.
    for invalid_now in [
        Time::default(),
        Time::from_origin(TimeDelta::MIN),
        Time::MAX,
    ] {
        fx.clock.set_now(invalid_now);
        assert!(detect(&mut fx.detector, "3:00 PM CET").is_empty());
    }
}

#[test]
fn handles_multibyte_ranges_and_recovery() {
    let mut fx = fixture("America/Los_Angeles");
    fx.clock.set_now(make_utc_time(2026, 1, 15, 20, 0));

    // Multibyte emoji + CJK prefixes and CJK suffix without spaces.
    let text = utf16("\u{1F525} \u{6771}\u{4EAC} 3pm CET and 10:30 JST\u{3067}\u{3059}");
    let spans = detect_with(&mut fx.detector, &text, &foreign_categories());
    assert_eq!(spans.len(), 2);

    assert_eq!(matched_slice(&text, &spans[0]), utf16("3pm CET"));
    expect_foreign_timezone(
        &spans[0],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 1, 15, 14, 0),
            local_day_offset: 0,
        },
    );

    assert_eq!(matched_slice(&text, &spans[1]), utf16("10:30 JST"));
    expect_foreign_timezone(
        &spans[1],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 1, 15, 1, 30),
            local_day_offset: -1,
        },
    );

    // Hyphenated time ranges preserve both sides.
    let range_text = utf16("3pm CET-4pm CET and 15:00 UTC+2-16:00 UTC+2");
    let named_range = detect_with(&mut fx.detector, &range_text, &foreign_categories());
    assert_eq!(named_range.len(), 4);
    assert_eq!(
        matched_slice(&range_text, &named_range[0]),
        utf16("3pm CET")
    );
    assert_eq!(
        matched_slice(&range_text, &named_range[1]),
        utf16("4pm CET")
    );
    assert_eq!(
        matched_slice(&range_text, &named_range[2]),
        utf16("15:00 UTC+2")
    );
    assert_eq!(
        matched_slice(&range_text, &named_range[3]),
        utf16("16:00 UTC+2")
    );

    // A rejected span ("15:00 UTC-4") must not swallow the valid time inside it.
    let recovery_text = utf16("15:00 UTC-4pm CET");
    let recovered = detect_with(&mut fx.detector, &recovery_text, &foreign_categories());
    assert_eq!(recovered.len(), 1);
    assert_eq!(
        matched_slice(&recovery_text, &recovered[0]),
        utf16("4pm CET")
    );
    expect_foreign_timezone(
        &recovered[0],
        &ForeignTimezoneData {
            utc_time: make_utc_time(2026, 1, 15, 15, 0),
            local_day_offset: 0,
        },
    );
}
