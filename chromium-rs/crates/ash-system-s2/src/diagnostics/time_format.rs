// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The date and time texts of the diagnostics logs, from
//! `base::TimeFormatShortDateAndTime` and
//! `base::TimeFormatShortDateAndTimeWithTimeZone`. Those depend on the locale,
//! and no crate has them, so they are a trait that the caller supplies.

use chromium_base::time::{Clock, Time};

/// The locale-dependent formats of a time.
pub trait TimeFormatter {
    /// `base::TimeFormatShortDateAndTime`.
    fn short_date_and_time(&self, time: Time) -> String;

    /// `base::TimeFormatShortDateAndTimeWithTimeZone`.
    fn short_date_and_time_with_time_zone(&self, time: Time) -> String;
}

/// `GetCurrentDateTimeAsString` of the routine and networking logs.
pub fn get_current_date_time_as_string(clock: &dyn Clock, formatter: &dyn TimeFormatter) -> String {
    formatter.short_date_and_time(clock.now())
}

/// `GetCurrentDateTimeWithTimeZoneAsString` of the telemetry log.
pub fn get_current_date_time_with_time_zone_as_string(
    clock: &dyn Clock,
    formatter: &dyn TimeFormatter,
) -> String {
    formatter.short_date_and_time_with_time_zone(clock.now())
}
