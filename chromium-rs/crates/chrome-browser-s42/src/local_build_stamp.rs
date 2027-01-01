// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/login/local_build_stamp.{h,cc}.
//!
//! The stamp is one line of text for developer builds. The time is the
//! modification time of the running binary, as in the C++, which reads it from
//! `base::FILE_EXE`. Here that is `std::env::current_exe`.

use std::fs;
use std::time::SystemTime;

use chromium_base::time::{Time, TimeDelta};

/// Returns the local build stamp of the running binary. `source` says where the
/// build comes from. This reads the file system, so it must be called where
/// blocking is allowed.
pub fn read_local_build_stamp(source: &str) -> String {
    // The modification time is kept when the binary is copied to a device.
    let link_time = std::env::current_exe()
        .ok()
        .and_then(|binary| fs::metadata(binary).ok())
        .and_then(|metadata| metadata.modified().ok())
        .map(system_time_to_time)
        .unwrap_or_default();
    format_local_build_stamp(link_time, source)
}

/// Converts a system time to `base::Time`. Times before the Unix epoch are not
/// kept and give the null time.
fn system_time_to_time(time: SystemTime) -> Time {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_micros()).ok())
        .map(|micros| Time::UNIX_EPOCH + TimeDelta::from_micros(micros))
        .unwrap_or_default()
}

/// Returns the UTC civil date and time of `time`: year, month, day, hour and
/// minute.
fn utc_civil_time(time: Time) -> (i64, u32, u32, u32, u32) {
    let secs = time.to_time_t();
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);

    // Days since 1970-01-01 to a proleptic Gregorian date.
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

    (
        year,
        month as u32,
        day as u32,
        (secs_of_day / 3600) as u32,
        ((secs_of_day % 3600) / 60) as u32,
    )
}

/// Returns the local build stamp for a binary that was linked at `link_time`. A
/// null `link_time` means that the time is not known.
pub fn format_local_build_stamp(link_time: Time, source: &str) -> String {
    let time_text = if link_time.is_null() {
        "unknown time".to_owned()
    } else {
        let (year, month, day, hour, minute) = utc_civil_time(link_time);
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
    };
    format!("Local build: {time_text} | {source}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_with_link_time() {
        // 2 Dec 2026 10:41:59 UTC.
        let link_time = Time::from_time_t(1_796_208_119);
        assert_eq!(
            "Local build: 2026-12-02 10:41 UTC | my-host | 0123456789ab (my-branch)",
            format_local_build_stamp(link_time, "my-host | 0123456789ab (my-branch)")
        );
    }

    #[test]
    fn format_pads_with_zeros() {
        // 3 Jan 2027 04:05:06 UTC.
        let link_time = Time::from_time_t(1_798_949_106);
        assert_eq!(
            "Local build: 2027-01-03 04:05 UTC | my-host",
            format_local_build_stamp(link_time, "my-host")
        );
    }

    #[test]
    fn format_without_link_time() {
        assert_eq!(
            "Local build: unknown time | my-host",
            format_local_build_stamp(Time::default(), "my-host")
        );
    }

    #[test]
    fn format_unix_epoch() {
        assert_eq!(
            "Local build: 1970-01-01 00:00 UTC | h",
            format_local_build_stamp(Time::from_time_t(1), "h")
        );
    }

    #[test]
    fn reads_time_of_running_binary() {
        let stamp = read_local_build_stamp("my-host");
        assert!(stamp.starts_with("Local build: 20"), "{stamp}");
        assert!(stamp.ends_with(" UTC | my-host"), "{stamp}");
    }
}
