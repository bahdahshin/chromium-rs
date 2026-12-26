// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/time.h` and `.cc`.

use chromium_base::time::{Time, TimeDelta};

/// Microseconds since the Unix epoch, which is [`Time::UNIX_EPOCH`]. The
/// subtraction saturates, as the C++ `TimeDelta` does.
fn unix_micros(time: Time) -> i64 {
    (time.since_origin() - Time::UNIX_EPOCH.since_origin()).in_micros()
}

/// The infinite times, which `base::Time` keeps without the epoch offset:
/// `Time::Max()` and `Time::Min()`. Returns `None` for the other times.
fn infinite_time_sign(time: Time) -> Option<i64> {
    let since_origin = time.since_origin();
    if since_origin.is_infinite() {
        Some(since_origin.in_micros())
    } else {
        None
    }
}

/// `TimeToProtoTime`: milliseconds since the Unix epoch. The null time is 0,
/// and the infinite times are `i64::MAX` and `i64::MIN`.
pub fn time_to_proto_time(time: Time) -> i64 {
    if time.is_null() {
        return 0;
    }
    if let Some(micros) = infinite_time_sign(time) {
        return if micros < 0 { i64::MIN } else { i64::MAX };
    }
    TimeDelta::from_micros(unix_micros(time)).in_millis()
}

/// `ProtoTimeToTime`: the time of `proto_time` milliseconds since the Unix epoch.
pub fn proto_time_to_time(proto_time: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(proto_time)
}

/// `Time::InMillisecondsFSinceUnixEpoch`: fractional milliseconds since the
/// Unix epoch. The null time is 0, and the infinite times are infinities.
pub fn in_milliseconds_f_since_unix_epoch(time: Time) -> f64 {
    if time.is_null() {
        return 0.0;
    }
    if let Some(micros) = infinite_time_sign(time) {
        return if micros < 0 {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    unix_micros(time) as f64 / 1000.0
}

/// A civil date and clock time, as `base::Time::Exploded` holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Exploded {
    year: i64,
    month: i64,
    day_of_month: i64,
    hour: i64,
    minute: i64,
    second: i64,
}

/// The civil date of `days` since 1970-01-01 (proleptic Gregorian calendar).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Explodes `local_micros` (microseconds since the Unix epoch, in local time),
/// truncated to milliseconds, as `Time::LocalExplode` does.
fn explode_local(local_micros: i64) -> Exploded {
    let seconds = local_micros.div_euclid(1_000_000);
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day_of_month) = civil_from_days(days);
    Exploded {
        year,
        month,
        day_of_month,
        hour: second_of_day / 3600,
        minute: second_of_day % 3600 / 60,
        second: second_of_day % 60,
    }
}

/// `GetTimeDebugString`: the time in local time with its offset, such as
/// "2024-03-05 10:20:30 +0530", or "Z" when the local time is UTC.
///
/// `local_offset` is the offset of local time from UTC at `time`. The C++
/// reads it from the system's time zone, which this port does not have.
pub fn get_time_debug_string(time: Time, local_offset: TimeDelta) -> String {
    let unix = unix_micros(time);
    let local_micros = unix + local_offset.in_micros();
    let local_exploded = explode_local(local_micros);

    // The local time is kept to milliseconds, so the offset is measured from
    // the truncated local time, as `FromUTCExploded` does.
    let local_as_utc_micros = local_micros.div_euclid(1000) * 1000;
    let offset = TimeDelta::from_micros(local_as_utc_micros - unix);

    let mut offset_str = String::from("Z");
    if offset.in_micros() != 0 {
        let total_minutes = offset.in_minutes();
        let hours = total_minutes / 60;
        let minutes = (total_minutes % 60).abs();
        offset_str = if minutes == 0 {
            format!("{hours:+03}")
        } else {
            format!("{hours:+03}{minutes:02}")
        };
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {offset_str}",
        local_exploded.year,
        local_exploded.month,
        local_exploded.day_of_month,
        local_exploded.hour,
        local_exploded.minute,
        local_exploded.second,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proto_time_round_trips_in_milliseconds() {
        let time = proto_time_to_time(1_700_000_000_123);
        assert_eq!(1_700_000_000_123, time_to_proto_time(time));
        assert_eq!(0, time_to_proto_time(Time::default()));
    }

    #[test]
    fn infinite_times_keep_their_extremes() {
        assert_eq!(i64::MAX, time_to_proto_time(Time::MAX));
        let min = Time::from_origin(TimeDelta::MIN);
        assert_eq!(i64::MIN, time_to_proto_time(min));
        assert_eq!(f64::INFINITY, in_milliseconds_f_since_unix_epoch(Time::MAX));
        assert_eq!(f64::NEG_INFINITY, in_milliseconds_f_since_unix_epoch(min));
        // A proto time of `i64::MAX` milliseconds is the largest time.
        assert_eq!(Time::MAX, proto_time_to_time(i64::MAX));
        assert_eq!(i64::MAX, time_to_proto_time(proto_time_to_time(i64::MAX)));
    }

    #[test]
    fn unix_epoch_is_zero_milliseconds() {
        assert_eq!(0, time_to_proto_time(Time::UNIX_EPOCH));
        assert_eq!(0.0, in_milliseconds_f_since_unix_epoch(Time::UNIX_EPOCH));
    }

    #[test]
    fn debug_string_in_utc() {
        let time = proto_time_to_time(0);
        assert_eq!(
            "1970-01-01 00:00:00 Z",
            get_time_debug_string(time, TimeDelta::ZERO)
        );
    }

    #[test]
    fn debug_string_with_offsets() {
        // 2024-03-05 10:20:30 UTC.
        let time = proto_time_to_time(1_709_634_030_000);
        assert_eq!(
            "2024-03-05 10:20:30 Z",
            get_time_debug_string(time, TimeDelta::ZERO)
        );
        assert_eq!(
            "2024-03-05 15:50:30 +0530",
            get_time_debug_string(time, TimeDelta::from_minutes(330))
        );
        assert_eq!(
            "2024-03-05 06:20:30 -04",
            get_time_debug_string(time, TimeDelta::from_minutes(-240))
        );
        assert_eq!(
            "2024-03-05 19:20:30 +09",
            get_time_debug_string(time, TimeDelta::from_hours(9))
        );
    }
}
