// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/time_util_unittest.cc`.

#![allow(clippy::expect_used)]

use super::*;

/// A zone that is always two hours ahead of UTC.
struct PlusTwo;

impl LocalTimeZone for PlusTwo {
    fn offset_at_utc(&self, _utc: Time) -> TimeDelta {
        TimeDelta::from_hours(2)
    }
}

/// The C++ `FormatTime` helper: `YYMMDDhhmmssmmm`. C++ explodes in local time;
/// this explodes in UTC, the zone that the functions without a zone use.
fn format_time(time: Time) -> String {
    let e = explode(time, None);
    format!(
        "{:02}{:02}{:02}{:02}{:02}{:02}{:03}",
        e.year % 100,
        e.month,
        e.day_of_month,
        e.hour,
        e.minute,
        e.second,
        e.millisecond
    )
}

#[test]
fn get_time_from_string_local_timezone() {
    let exploded = Exploded {
        year: 2013,
        month: 1,
        day_of_month: 15,
        hour: 17,
        minute: 11,
        second: 35,
        millisecond: 374,
        ..Exploded::default()
    };
    let local_time = from_exploded(&exploded, Some(&UtcLocalTimeZone)).expect("valid local time");

    // Without a timezone suffix the time is local.
    let test_time = get_time_from_string("2013-01-15T17:11:35.374").expect("valid time");
    assert_eq!(local_time, test_time);
}

#[test]
fn get_time_from_string_local_timezone_uses_the_zone() {
    let exploded = Exploded {
        year: 2013,
        month: 1,
        day_of_month: 15,
        hour: 17,
        minute: 11,
        second: 35,
        millisecond: 374,
        ..Exploded::default()
    };
    let local_time = from_exploded(&exploded, Some(&PlusTwo)).expect("valid local time");
    let test_time =
        get_time_from_string_in_zone("2013-01-15T17:11:35.374", &PlusTwo).expect("valid time");
    assert_eq!(local_time, test_time);
    // Two hours ahead of UTC, so the UTC time is two hours earlier.
    let utc = get_time_from_string("2013-01-15T15:11:35.374Z").expect("valid time");
    assert_eq!(local_time, utc);
}

#[test]
fn get_time_from_string_non_trivial_timezones() {
    let target_time = get_time_from_string("2012-07-14T01:03:21.151Z").expect("valid time");

    // Positive offset (hour only).
    let test_time = get_time_from_string("2012-07-14T02:03:21.151+01").expect("valid time");
    assert_eq!(format_time(target_time), format_time(test_time));

    // Positive offset (hour and minutes).
    let test_time = get_time_from_string("2012-07-14T07:33:21.151+06:30").expect("valid time");
    assert_eq!(format_time(target_time), format_time(test_time));

    // Negative offset.
    let test_time = get_time_from_string("2012-07-13T18:33:21.151-06:30").expect("valid time");
    assert_eq!(format_time(target_time), format_time(test_time));
}

#[test]
fn get_time_from_string_basic() {
    // The special timezone "Z" (UTC) is handled.
    let exploded1 = Exploded {
        year: 2005,
        month: 1,
        day_of_month: 7,
        hour: 8,
        minute: 2,
        ..Exploded::default()
    };
    let out_time = from_exploded(&exploded1, None).expect("valid time");
    let test_time = get_time_from_string("2005-01-07T08:02:00Z").expect("valid time");
    assert_eq!(format_time(out_time), format_time(test_time));

    // A simple timezone "-08:00" is handled: 17:57 - 8 hours = 09:57.
    let exploded2 = Exploded {
        year: 2005,
        month: 8,
        day_of_month: 9,
        hour: 17,
        minute: 57,
        ..Exploded::default()
    };
    let out_time = from_exploded(&exploded2, None).expect("valid time");
    let test_time = get_time_from_string("2005-08-09T09:57:00-08:00").expect("valid time");
    assert_eq!(format_time(out_time), format_time(test_time));

    // Milliseconds (.123) are handled.
    let exploded3 = Exploded {
        year: 2005,
        month: 1,
        day_of_month: 7,
        hour: 8,
        minute: 2,
        millisecond: 123,
        ..Exploded::default()
    };
    let out_time = from_exploded(&exploded3, None).expect("valid time");
    let test_time = get_time_from_string("2005-01-07T08:02:00.123Z").expect("valid time");
    assert_eq!(format_time(out_time), format_time(test_time));
}

#[test]
fn get_time_from_string_rejects_bad_input() {
    // No "T", or more than one that is not an empty part.
    assert_eq!(get_time_from_string("2005-01-07 08:02:00Z"), None);
    assert_eq!(get_time_from_string("2005-01-07T08:02:00TT09:00:00Z"), None);
    // Empty parts are dropped, as SPLIT_WANT_NONEMPTY does, so a trailing "T"
    // is accepted.
    assert!(get_time_from_string("2005-01-07T08:02:00T").is_some());
    // Date with the wrong number of parts.
    assert_eq!(get_time_from_string("2005-01T08:02:00Z"), None);
    // Time with the wrong number of parts.
    assert_eq!(get_time_from_string("2005-01-07T08:02Z"), None);
    // A timezone offset that is not a number.
    assert_eq!(get_time_from_string("2005-01-07T08:02:00+xx"), None);
    // A day that does not exist.
    assert_eq!(get_time_from_string("2005-02-30T08:02:00Z"), None);
    // A leap second is not accepted, because it does not round trip.
    assert_eq!(get_time_from_string("2005-12-31T23:59:60Z"), None);
    // Whitespace is not a number.
    assert_eq!(get_time_from_string("2005-01-07T 8:02:00Z"), None);
}

#[test]
fn get_time_from_string_ignores_fractions_that_are_not_milliseconds() {
    // Only fractions of three digits are read. A fraction of another length
    // is accepted, and its value is ignored.
    let test_time = get_time_from_string("2005-01-07T08:02:00.5Z").expect("valid time");
    let out_time = get_time_from_string("2005-01-07T08:02:00Z").expect("valid time");
    assert_eq!(test_time, out_time);
}

#[test]
fn get_date_only_from_string_basic() {
    let exploded = Exploded {
        year: 2009,
        month: 10,
        day_of_month: 23,
        ..Exploded::default()
    };
    let out_time = from_exploded(&exploded, None).expect("valid time");
    let test_time = get_date_only_from_string("2009-10-23").expect("valid time");
    assert_eq!(format_time(out_time), format_time(test_time));
}

#[test]
fn format_time_as_string_test() {
    let exploded = Exploded {
        year: 2012,
        month: 7,
        day_of_month: 19,
        hour: 15,
        minute: 59,
        second: 13,
        millisecond: 123,
        ..Exploded::default()
    };
    let time = from_exploded(&exploded, None).expect("valid time");
    assert_eq!(format_time_as_string(time), "2012-07-19T15:59:13.123Z");

    assert_eq!(format_time_as_string(Time::default()), "null");
}

#[test]
fn format_time_as_string_local_time() {
    let exploded = Exploded {
        year: 2012,
        month: 7,
        day_of_month: 19,
        hour: 15,
        minute: 59,
        second: 13,
        millisecond: 123,
        ..Exploded::default()
    };
    let time = from_exploded(&exploded, Some(&UtcLocalTimeZone)).expect("valid time");
    assert_eq!(
        format_time_as_string_localtime(time),
        "2012-07-19T15:59:13.123"
    );

    assert_eq!(format_time_as_string_localtime(Time::default()), "null");
}

#[test]
fn calendar_round_trip_and_weekday() {
    // 1970-01-01 was a Thursday.
    let epoch = explode(Time::UNIX_EPOCH, None);
    assert_eq!((epoch.year, epoch.month, epoch.day_of_month), (1970, 1, 1));
    assert_eq!(epoch.day_of_week, 4);

    // 2012-07-19 was a Thursday, and a leap year is handled.
    let t = get_date_only_from_string("2012-07-19").expect("valid date");
    assert_eq!(explode(t, None).day_of_week, 4);
    assert!(get_date_only_from_string("2012-02-29").is_some());
    assert!(get_date_only_from_string("2013-02-29").is_none());
}

#[test]
fn utc_midnight_drops_the_time_of_day() {
    let t = get_time_from_string("2010-05-06T23:59:59.999Z").expect("valid time");
    let midnight = utc_midnight(t);
    assert_eq!(format_time_as_string(midnight), "2010-05-06T00:00:00.000Z");
}
