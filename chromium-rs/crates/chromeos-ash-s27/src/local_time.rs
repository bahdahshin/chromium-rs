// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Local time for the weekly time code.
//!
//! The C++ calls `base::Time::LocalExplode` and `base::Time::FromLocalExploded`,
//! which read the time zone of the process (the `TZ` setting, or the system
//! zone). Those are operating system calls, so the caller supplies them here as
//! a [`LocalTimeZone`].

use chromeos_ash_s12::time_utils::{explode_utc, from_utc_exploded, Exploded};
use chromium_base::time::Time;

/// The calls of `base::Time` that need the local time zone.
pub trait LocalTimeZone {
    /// `Time::LocalExplode()`: the calendar fields of `time` in local time.
    fn local_explode(&self, time: Time) -> Exploded;

    /// `Time::FromLocalExploded()`: the time that has the local calendar fields
    /// `exploded`. Returns `None` when those fields do not exist in the local
    /// time zone (for example a time skipped by a clock change), or are invalid.
    fn time_from_local_exploded(&self, exploded: &Exploded) -> Option<Time>;
}

/// A local time zone that is UTC. Use it where the device time zone is UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UtcLocalTime;

impl LocalTimeZone for UtcLocalTime {
    fn local_explode(&self, time: Time) -> Exploded {
        explode_utc(time)
    }

    fn time_from_local_exploded(&self, exploded: &Exploded) -> Option<Time> {
        from_utc_exploded(exploded)
    }
}

/// `Time::Exploded::HasValidValues()`: whether every field is in range.
pub fn has_valid_values(exploded: &Exploded) -> bool {
    (1..=12).contains(&exploded.month)
        && (0..=6).contains(&exploded.day_of_week)
        && (1..=31).contains(&exploded.day_of_month)
        && (0..=23).contains(&exploded.hour)
        && (0..=59).contains(&exploded.minute)
        && (0..=60).contains(&exploded.second)
        && (0..=999).contains(&exploded.millisecond)
}
