// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/utils/time_utils.{h,cc}`.
//!
//! Differences from the C++:
//! - `base::Time::UTCExplode` and `base::Time::FromUTCExploded` are not in
//!   `chromium-base`. They are [`explode_utc`] and [`from_utc_exploded`] here, on
//!   the [`Exploded`] struct. The calendar is the proleptic Gregorian one, and
//!   the range starts at 1601-01-01, as in `base::Time`.
//! - The Pacific offset comes from `policy::weekly_time_utils`, which is in no
//!   crate. It is the [`TimezoneOffsets`] trait.
//! - `StatisticsProvider` is the [`MachineStatistics`] trait.
//! - The metric is written to a [`Histograms`] value that the caller passes in.
//! - `base::Clock` is the `Clock` trait from `chromium-base`.

use chromium_base::metrics::Histograms;
use chromium_base::strings::string_to_int;
use chromium_base::time::{Clock, Time, TimeDelta};

use crate::machine_statistics::{MachineStatistics, ACTIVATE_DATE_KEY};

/// `kMondayDayOfWeekIndex`.
pub const MONDAY_DAY_OF_WEEK_INDEX: i32 = 1;
/// `kThursdayDayOfWeekIndex`.
pub const THURSDAY_DAY_OF_WEEK_INDEX: i32 = 4;
/// `kActivateDateKeyNotFound`.
pub const ACTIVATE_DATE_KEY_NOT_FOUND: &str = "ACTIVATE_DATE_KEY_NOT_FOUND";
/// `kNumberOfDaysInWeek`.
pub const NUMBER_OF_DAYS_IN_WEEK: i32 = 7;
/// `kMonthsInYear`.
pub const MONTHS_IN_YEAR: i32 = 12;

/// The name of the Pacific time zone that `ConvertGmtToPt` uses.
const PACIFIC_TIME_ZONE: &str = "America/Los_Angeles";
/// The `Ash.Report.IsActivateDateSet` metric.
const IS_ACTIVATE_DATE_SET_HISTOGRAM: &str = "Ash.Report.IsActivateDateSet";

/// The offset of a time zone, from `policy::weekly_time_utils`.
pub trait TimezoneOffsets {
    /// `GetOffsetFromTimezoneToGmt(timezone, clock, &offset)`: the offset in
    /// milliseconds, or `None` when the time zone is not known. The local time is
    /// GMT minus this offset. For Pacific time the offset is +7 hours in March and
    /// +8 hours in January.
    fn offset_from_timezone_to_gmt(&self, timezone: &str, clock: &dyn Clock) -> Option<i32>;
}

/// `base::Time::Exploded`: the fields of a calendar time, in UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exploded {
    pub year: i32,
    /// 1 to 12.
    pub month: i32,
    /// 0 is Sunday, 1 is Monday, and so on. Ignored by `from_utc_exploded`.
    pub day_of_week: i32,
    /// 1 to 31.
    pub day_of_month: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub millisecond: i32,
}

impl Exploded {
    /// A date at midnight, with the day of the week left at zero.
    fn date(year: i32, month: i32, day_of_month: i32) -> Self {
        Self {
            year,
            month,
            day_of_month,
            ..Self::default()
        }
    }
}

const MICROS_PER_SECOND: i64 = 1_000_000;
const SECONDS_PER_DAY: i64 = 86_400;

/// Whether `year` is a leap year in the Gregorian calendar.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The number of days in `month` (1 to 12) of `year`.
fn days_in_month(year: i64, month: i32) -> Option<i32> {
    Some(match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => return None,
    })
}

/// The number of days from 1970-01-01 to the given civil date. This is the
/// algorithm of Howard Hinnant's `days_from_civil`.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day count from 1970-01-01. The inverse of
/// [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}

/// `Time::UTCExplode()`: the calendar fields of `ts` in UTC.
pub fn explode_utc(ts: Time) -> Exploded {
    let micros = (ts - Time::UNIX_EPOCH).in_micros();
    let seconds = micros.div_euclid(MICROS_PER_SECOND);
    let micros_in_second = micros.rem_euclid(MICROS_PER_SECOND);
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let seconds_in_day = seconds.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    // 1970-01-01 was a Thursday, which is day 4 when Sunday is 0.
    let day_of_week = (days + 4).rem_euclid(7);
    Exploded {
        year: i32::try_from(year).unwrap_or(i32::MAX),
        month: i32::try_from(month).unwrap_or_default(),
        day_of_week: i32::try_from(day_of_week).unwrap_or_default(),
        day_of_month: i32::try_from(day).unwrap_or_default(),
        hour: i32::try_from(seconds_in_day / 3_600).unwrap_or_default(),
        minute: i32::try_from((seconds_in_day % 3_600) / 60).unwrap_or_default(),
        second: i32::try_from(seconds_in_day % 60).unwrap_or_default(),
        millisecond: i32::try_from(micros_in_second / 1_000).unwrap_or_default(),
    }
}

/// `Time::FromUTCExploded()`. Returns `None` for an invalid date, or for a time
/// before 1601-01-01.
pub fn from_utc_exploded(exploded: &Exploded) -> Option<Time> {
    let year = i64::from(exploded.year);
    let month = exploded.month;
    let day = exploded.day_of_month;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month)? {
        return None;
    }
    if !(0..=23).contains(&exploded.hour)
        || !(0..=59).contains(&exploded.minute)
        || !(0..=59).contains(&exploded.second)
        || !(0..=999).contains(&exploded.millisecond)
    {
        return None;
    }
    let days = days_from_civil(year, i64::from(month), i64::from(day));
    let seconds = days
        .checked_mul(SECONDS_PER_DAY)?
        .checked_add(i64::from(exploded.hour) * 3_600)?
        .checked_add(i64::from(exploded.minute) * 60)?
        .checked_add(i64::from(exploded.second))?;
    let micros = seconds
        .checked_mul(MICROS_PER_SECOND)?
        .checked_add(i64::from(exploded.millisecond) * 1_000)?;
    // 1601-01-01 is 11644473600 seconds before the Unix epoch.
    let since_1601 = micros.checked_add(Time::UNIX_EPOCH.since_origin().in_micros())?;
    if since_1601 < 0 {
        return None;
    }
    Some(Time::from_origin(TimeDelta::from_micros(since_1601)))
}

/// `ConvertGmtToPt()`: the current time in Pacific time. When the offset is not
/// known, it uses UTC-8.
pub fn convert_gmt_to_pt(clock: &dyn Clock, offsets: &dyn TimezoneOffsets) -> Time {
    let gmt_ts = clock.now();
    debug_assert!(
        gmt_ts != Time::UNIX_EPOCH && !gmt_ts.is_null(),
        "Invalid timestamp ts = {gmt_ts:?}"
    );
    match offsets.offset_from_timezone_to_gmt(PACIFIC_TIME_ZONE, clock) {
        Some(pt_offset_ms) => gmt_ts - TimeDelta::from_millis(i64::from(pt_offset_ms)),
        None => gmt_ts - TimeDelta::from_hours(8),
    }
}

/// `GetPreviousMonth()`: midnight on the first day of the previous month, in UTC.
pub fn get_previous_month(ts: Time) -> Option<Time> {
    if ts.is_null() {
        return None;
    }
    let mut exploded = explode_utc(ts);
    // `((month - 1) + 11) % 12 + 1` wraps the month round to 1 to 12.
    exploded.month = (((exploded.month - 1) + 11) % 12) + 1;
    if exploded.month == 12 {
        exploded.year -= 1;
    }
    exploded.day_of_month = 1;
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    from_utc_exploded(&exploded)
}

/// `GetNextMonth()`: midnight on the first day of the next month, in UTC.
pub fn get_next_month(ts: Time) -> Option<Time> {
    if ts.is_null() {
        return None;
    }
    let mut exploded = explode_utc(ts);
    // `((month + 1) + 11) % 12 + 1` wraps the month round to 1 to 12.
    exploded.month = (((exploded.month + 1) + 11) % 12) + 1;
    if exploded.month == 1 {
        exploded.year += 1;
    }
    exploded.day_of_month = 1;
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    from_utc_exploded(&exploded)
}

/// `GetPreviousYear()`: the first day of the previous year. The month is kept,
/// as in the C++.
pub fn get_previous_year(ts: Time) -> Option<Time> {
    if ts.is_null() {
        return None;
    }
    let mut exploded = explode_utc(ts);
    exploded.year -= 1;
    exploded.day_of_month = 1;
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    from_utc_exploded(&exploded)
}

/// `IsSameYearAndMonth()`: compares the UTC year and month.
pub fn is_same_year_and_month(ts1: Time, ts2: Time) -> bool {
    let first = explode_utc(ts1);
    let second = explode_utc(ts2);
    first.year == second.year && first.month == second.month
}

/// `IsFirstActiveUnderNDaysAgo()`. True when `first_active_week` is not earlier
/// than `num_days` before `active_ts`.
pub fn is_first_active_under_n_days_ago(
    active_ts: Time,
    first_active_week: Time,
    num_days: i32,
) -> bool {
    let starting_point = active_ts - TimeDelta::from_days(i64::from(num_days));
    first_active_week >= starting_point
}

/// `FormatTimestampToMidnightGMTString()`, for example `2023-05-25 00:00:00.000 GMT`.
pub fn format_timestamp_to_midnight_gmt_string(ts: Time) -> String {
    let exploded = explode_utc(ts);
    format!(
        "{:04}-{:02}-{:02} 00:00:00.000 GMT",
        exploded.year, exploded.month, exploded.day_of_month
    )
}

/// `TimeToYYYYMMDDString()`, for example `20230525`.
pub fn time_to_yyyymmdd_string(ts: Time) -> String {
    let exploded = explode_utc(ts);
    format!(
        "{:04}{:02}{:02}",
        exploded.year, exploded.month, exploded.day_of_month
    )
}

/// `TimeToYYYYMMString()`, for example `202305`.
pub fn time_to_yyyymm_string(ts: Time) -> String {
    let exploded = explode_utc(ts);
    format!("{:04}{:02}", exploded.year, exploded.month)
}

/// `GetFirstActiveWeek()`. Reads the `YYYY-WW` activate date from the machine
/// statistics and records whether it was set.
pub fn get_first_active_week(
    statistics: &dyn MachineStatistics,
    histograms: &Histograms,
) -> Option<Time> {
    let first_active_week_str = statistics
        .get_machine_statistic(ACTIVATE_DATE_KEY)
        .unwrap_or(ACTIVATE_DATE_KEY_NOT_FOUND);
    if first_active_week_str == ACTIVATE_DATE_KEY_NOT_FOUND {
        record_is_activate_date_set(histograms, false);
        return None;
    }
    // The activate date is formatted as "YYYY-WW".
    const EXPECTED_FIRST_ACTIVE_WEEK_SIZE: usize = 7;
    const EXPECTED_DELIMITER_INDEX: usize = 4;
    if first_active_week_str.len() != EXPECTED_FIRST_ACTIVE_WEEK_SIZE
        || first_active_week_str.find('-') != Some(EXPECTED_DELIMITER_INDEX)
    {
        record_is_activate_date_set(histograms, false);
        return None;
    }
    const EXPECTED_YEAR_SIZE: usize = 4;
    const EXPECTED_WEEKS_SIZE: usize = 2;
    let parsed_year = first_active_week_str
        .get(..EXPECTED_YEAR_SIZE)
        .unwrap_or_default();
    let parsed_weeks = first_active_week_str
        .get(EXPECTED_DELIMITER_INDEX + 1..EXPECTED_DELIMITER_INDEX + 1 + EXPECTED_WEEKS_SIZE)
        .unwrap_or_default();
    if parsed_year.is_empty() || parsed_weeks.is_empty() {
        record_is_activate_date_set(histograms, false);
        return None;
    }
    let (Some(activate_year), Some(activate_week_of_year)) = (
        string_to_int::<i32>(parsed_year),
        string_to_int::<i32>(parsed_weeks),
    ) else {
        record_is_activate_date_set(histograms, false);
        return None;
    };
    let first_active_ts = vpd_activate_date_week_as_time(activate_year, activate_week_of_year);
    record_is_activate_date_set(histograms, first_active_ts.is_some());
    first_active_ts
}

/// Records `Ash.Report.IsActivateDateSet` as 1 or 0, as `UmaHistogramBoolean`.
fn record_is_activate_date_set(histograms: &Histograms, is_set: bool) {
    histograms.record(IS_ACTIVATE_DATE_SET_HISTOGRAM, i64::from(is_set));
}

/// `FirstMondayOfISONewYear()`: the Monday that starts ISO week 1 of `iso_year`.
pub fn first_monday_of_iso_new_year(iso_year: i32) -> Option<Time> {
    let mut first_thursday_ts = from_utc_exploded(&Exploded::date(iso_year, 1, 1))?;
    let mut first_thursday = explode_utc(first_thursday_ts);
    // Step forward to the first Thursday of the year.
    while first_thursday.day_of_week != THURSDAY_DAY_OF_WEEK_INDEX {
        first_thursday_ts = first_thursday_ts + TimeDelta::from_days(1);
        first_thursday = explode_utc(first_thursday_ts);
    }
    Some(
        first_thursday_ts
            - TimeDelta::from_days(i64::from(
                THURSDAY_DAY_OF_WEEK_INDEX - MONDAY_DAY_OF_WEEK_INDEX,
            )),
    )
}

/// `VpdActivateDateWeekAsTime()`: the first day of `week_of_year` in `year`.
/// Week 0 is January 1st. Week 1 starts on the first Monday of the year.
pub fn vpd_activate_date_week_as_time(year: i32, week_of_year: i32) -> Option<Time> {
    if year < 0 || !(0..=53).contains(&week_of_year) {
        return None;
    }
    let jan1 = from_utc_exploded(&Exploded::date(year, 1, 1))?;
    if week_of_year == 0 {
        return Some(jan1);
    }
    // Sunday is 0, Monday is 1, and so on.
    let jan1_day_of_week = explode_utc(jan1).day_of_week;
    let days_to_first_monday = (1 - jan1_day_of_week + 7) % 7;
    let first_monday_of_year = jan1 + TimeDelta::from_days(i64::from(days_to_first_monday));
    Some(first_monday_of_year + TimeDelta::from_days(i64::from((week_of_year - 1) * 7)))
}

/// `ConvertTimeToISO8601String()`: `YYYY-WW`, using the ISO week of `ts`. The last
/// week of the previous year is written as week 52, and the first week of the
/// next year as week 01. An unset time or an error gives the empty string.
pub fn convert_time_to_iso8601_string(ts: Time) -> String {
    if ts.is_null() {
        return String::new();
    }
    let activate_year = explode_utc(ts).year;
    let Some(first_monday_iso_year) = first_monday_of_iso_new_year(activate_year) else {
        return String::new();
    };
    // Dates before the first Monday are in the last week of the previous year.
    // Week 52 is used for simplicity, even when the year has 53 weeks.
    if ts < first_monday_iso_year {
        return format!("{}-52", activate_year - 1);
    }
    let Some(first_monday_iso_year_next) = first_monday_of_iso_new_year(activate_year + 1) else {
        return String::new();
    };
    // Dates from the first Monday of the next year are in its first week.
    if ts >= first_monday_iso_year_next {
        return format!("{}-01", activate_year + 1);
    }
    let days_difference =
        (ts - first_monday_iso_year).in_micros() / (SECONDS_PER_DAY * MICROS_PER_SECOND);
    let activate_week_of_year = days_difference / 7 + 1;
    format!("{activate_year}-{activate_week_of_year:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// `base::Time::FromUTCExploded` with a 7-field initializer, as the tests
    /// write it. The argument order is year, month, day of week, day of month,
    /// hour, minute and second.
    fn at(year: i32, month: i32, day_of_month: i32, hour: i32, minute: i32, second: i32) -> Time {
        from_utc_exploded(&Exploded {
            year,
            month,
            day_of_week: 0,
            day_of_month,
            hour,
            minute,
            second,
            millisecond: 0,
        })
        .unwrap_or_default()
    }

    fn at_midnight(year: i32, month: i32, day_of_month: i32) -> Time {
        at(year, month, day_of_month, 0, 0, 0)
    }

    struct NoOffset;

    impl TimezoneOffsets for NoOffset {
        fn offset_from_timezone_to_gmt(&self, _timezone: &str, _clock: &dyn Clock) -> Option<i32> {
            None
        }
    }

    /// Statistics with the given activate date.
    struct Activate(Option<&'static str>);

    impl MachineStatistics for Activate {
        fn get_machine_statistic(&self, name: &str) -> Option<&str> {
            if name == ACTIVATE_DATE_KEY {
                self.0
            } else {
                None
            }
        }
    }

    #[test]
    fn calendar_round_trips() {
        let ts = at(2023, 5, 25, 23, 59, 59);
        let exploded = explode_utc(ts);
        assert_eq!(exploded.year, 2023);
        assert_eq!(exploded.month, 5);
        assert_eq!(exploded.day_of_month, 25);
        assert_eq!(exploded.day_of_week, 4); // Thursday
        assert_eq!(exploded.hour, 23);
        assert_eq!(exploded.minute, 59);
        assert_eq!(exploded.second, 59);
    }

    #[test]
    fn from_utc_exploded_rejects_invalid_dates() {
        assert!(from_utc_exploded(&Exploded::date(2023, 2, 29)).is_none());
        assert!(from_utc_exploded(&Exploded::date(2024, 2, 29)).is_some());
        assert!(from_utc_exploded(&Exploded::date(2023, 13, 1)).is_none());
        assert!(from_utc_exploded(&Exploded::date(1600, 1, 1)).is_none());
    }

    // The test `ConvertGmtToPt` expects -8 hours in January, and
    // `ConvertGmtToPtDaylightSavings` expects -7 hours in March. Both depend on
    // the Pacific offset from `policy::weekly_time_utils`, which is in no crate.
    // They are not ported here.

    #[test]
    fn convert_gmt_to_pt_unknown_time_zone() {
        // When the offset of the time zone is not known, the time is UTC-8.
        let clock = TestClock::default();
        let ts = at_midnight(2023, 1, 28);
        clock.set_now(ts);
        let pt_ts = convert_gmt_to_pt(&clock, &NoOffset);
        assert_eq!(pt_ts - ts, TimeDelta::from_hours(-8));
    }

    #[test]
    fn convert_gmt_to_pt_uses_the_offset() {
        struct Offset(i32);
        impl TimezoneOffsets for Offset {
            fn offset_from_timezone_to_gmt(
                &self,
                timezone: &str,
                _clock: &dyn Clock,
            ) -> Option<i32> {
                assert_eq!(timezone, PACIFIC_TIME_ZONE);
                Some(self.0)
            }
        }
        let clock = TestClock::default();
        let ts = at_midnight(2023, 3, 13);
        clock.set_now(ts);
        let pt_ts = convert_gmt_to_pt(&clock, &Offset(7 * 3_600_000));
        assert_eq!(pt_ts - ts, TimeDelta::from_hours(-7));
    }

    #[test]
    fn get_previous_month_test() {
        assert_eq!(
            get_previous_month(at_midnight(2023, 5, 28)),
            Some(at_midnight(2023, 4, 1))
        );
    }

    #[test]
    fn get_next_month_test() {
        assert_eq!(
            get_next_month(at_midnight(2023, 5, 28)),
            Some(at_midnight(2023, 6, 1))
        );
    }

    #[test]
    fn get_previous_year_test() {
        assert_eq!(
            get_previous_year(at_midnight(2023, 5, 28)),
            Some(at_midnight(2022, 5, 1))
        );
    }

    #[test]
    fn get_previous_month_january() {
        assert_eq!(
            get_previous_month(at_midnight(2023, 1, 28)),
            Some(at_midnight(2022, 12, 1))
        );
    }

    #[test]
    fn get_next_month_december() {
        assert_eq!(
            get_next_month(at_midnight(2023, 12, 28)),
            Some(at_midnight(2024, 1, 1))
        );
    }

    #[test]
    fn get_previous_year_january() {
        assert_eq!(
            get_previous_year(at_midnight(2023, 1, 28)),
            Some(at_midnight(2022, 1, 1))
        );
    }

    #[test]
    fn unset_time_gives_no_month() {
        assert_eq!(get_previous_month(Time::default()), None);
        assert_eq!(get_next_month(Time::default()), None);
        assert_eq!(get_previous_year(Time::default()), None);
    }

    #[test]
    fn is_same_year_and_month_test() {
        let ts1 = at_midnight(2023, 5, 25);
        let ts2 = at_midnight(2023, 5, 10);
        assert!(is_same_year_and_month(ts1, ts2));
        assert!(!is_same_year_and_month(ts1, at_midnight(2023, 6, 10)));
        assert!(!is_same_year_and_month(ts1, at_midnight(2024, 5, 25)));
    }

    /// 2023-05-25 23:59:59.999, the input of the string tests.
    fn at_string_test_input() -> Time {
        from_utc_exploded(&Exploded {
            year: 2023,
            month: 5,
            day_of_week: 0,
            day_of_month: 25,
            hour: 23,
            minute: 59,
            second: 59,
            millisecond: 999,
        })
        .unwrap_or_default()
    }

    #[test]
    fn format_timestamp_to_midnight_gmt_string_test() {
        assert_eq!(
            format_timestamp_to_midnight_gmt_string(at_string_test_input()),
            "2023-05-25 00:00:00.000 GMT"
        );
    }

    #[test]
    fn time_to_yyyymmdd_string_test() {
        assert_eq!(time_to_yyyymmdd_string(at_string_test_input()), "20230525");
    }

    #[test]
    fn time_to_yyyymm_string_test() {
        assert_eq!(time_to_yyyymm_string(at_string_test_input()), "202305");
    }

    #[test]
    fn get_first_active_week_test() {
        let histograms = Histograms::default();
        let result = get_first_active_week(&Activate(Some("2023-18")), &histograms);
        assert_eq!(result, Some(at_midnight(2023, 5, 1)));
        assert_eq!(histograms.count(IS_ACTIVATE_DATE_SET_HISTOGRAM, 1), 1);
    }

    #[test]
    fn get_first_active_week_when_not_set() {
        let histograms = Histograms::default();
        assert_eq!(get_first_active_week(&Activate(None), &histograms), None);
        assert_eq!(histograms.count(IS_ACTIVATE_DATE_SET_HISTOGRAM, 0), 1);
    }

    #[test]
    fn get_first_active_week_rejects_bad_formats() {
        let histograms = Histograms::default();
        for bad in [
            "2023_18",
            "2023-1",
            "2023-1x",
            "20-2023",
            "ACTIVATE_DATE_KEY_NOT_FOUND",
        ] {
            assert_eq!(
                get_first_active_week(&Activate(Some(bad)), &histograms),
                None,
                "{bad}"
            );
        }
        assert_eq!(histograms.count(IS_ACTIVATE_DATE_SET_HISTOGRAM, 0), 5);
    }

    #[test]
    fn vpd_activate_date_week_as_time_2024_w01() {
        // 2024 starts on a Monday, so week 01 starts on Jan 1st.
        assert_eq!(
            vpd_activate_date_week_as_time(2024, 1),
            Some(at_midnight(2024, 1, 1))
        );
    }

    #[test]
    fn vpd_activate_date_week_as_time_2023_w00() {
        // 2023 starts on a Sunday. Week 00 is Jan 1st.
        assert_eq!(
            vpd_activate_date_week_as_time(2023, 0),
            Some(at_midnight(2023, 1, 1))
        );
    }

    #[test]
    fn vpd_activate_date_week_as_time_2023_w01() {
        // 2023 starts on a Sunday. The first Monday is Jan 2nd.
        assert_eq!(
            vpd_activate_date_week_as_time(2023, 1),
            Some(at_midnight(2023, 1, 2))
        );
    }

    #[test]
    fn vpd_activate_date_week_as_time_2020_w00() {
        // 2020 starts on a Wednesday. Week 00 is Jan 1st.
        assert_eq!(
            vpd_activate_date_week_as_time(2020, 0),
            Some(at_midnight(2020, 1, 1))
        );
    }

    #[test]
    fn vpd_activate_date_week_as_time_2020_w01() {
        // 2020 starts on a Wednesday. The first Monday is Jan 6th.
        assert_eq!(
            vpd_activate_date_week_as_time(2020, 1),
            Some(at_midnight(2020, 1, 6))
        );
    }

    #[test]
    fn vpd_activate_date_week_as_time_2023_w10() {
        // Week 10 starts nine weeks after the first Monday, Jan 2nd.
        assert_eq!(
            vpd_activate_date_week_as_time(2023, 10),
            Some(at_midnight(2023, 3, 6))
        );
    }

    #[test]
    fn invalid_vpd_activate_date_week_as_time() {
        assert_eq!(vpd_activate_date_week_as_time(0, -1), None);
        assert_eq!(vpd_activate_date_week_as_time(-1, 0), None);
        // A week of the year greater than 53.
        assert_eq!(vpd_activate_date_week_as_time(2023, 54), None);
    }

    #[test]
    fn first_monday_of_iso_new_year_2000() {
        assert_eq!(
            first_monday_of_iso_new_year(2000),
            Some(at_midnight(2000, 1, 3))
        );
    }

    #[test]
    fn first_monday_of_iso_new_year_2001() {
        assert_eq!(
            first_monday_of_iso_new_year(2001),
            Some(at_midnight(2001, 1, 1))
        );
    }

    #[test]
    fn first_monday_of_iso_new_year_2020() {
        assert_eq!(
            first_monday_of_iso_new_year(2020),
            Some(at_midnight(2019, 12, 30))
        );
    }

    #[test]
    fn first_monday_of_iso_new_year_2025() {
        assert_eq!(
            first_monday_of_iso_new_year(2025),
            Some(at_midnight(2024, 12, 30))
        );
    }

    #[test]
    fn convert_time_to_iso8601_string_test() {
        // Cross validated against https://planetcalc.com/8540/
        let cases = [
            ((2025, 1, 1), "2025-01"),
            ((2020, 1, 1), "2020-01"),
            ((2023, 1, 1), "2022-52"),
            ((2023, 12, 30), "2023-52"),
            ((2019, 12, 30), "2020-01"),
            ((2019, 8, 25), "2019-34"),
            ((2020, 8, 25), "2020-35"),
            ((2021, 8, 25), "2021-34"),
            ((2023, 11, 25), "2023-47"),
            ((2020, 12, 27), "2020-52"),
            ((2020, 12, 28), "2020-53"),
            ((2021, 1, 4), "2021-01"),
            // Edge case: week 52 is returned, although the previous year has 53
            // weeks.
            ((2021, 1, 3), "2020-52"),
        ];
        for ((year, month, day), expected) in cases {
            let ts = at(year, month, day, 12, 30, 0);
            assert_eq!(
                convert_time_to_iso8601_string(ts),
                expected,
                "{year}-{month}-{day}"
            );
        }
    }

    #[test]
    fn is_first_active_under_four_months_ago() {
        // Each case is (active, first active, expected). Four months is 124 days.
        let cases = [
            ((2021, 1, 3), (2021, 1, 3), true),
            ((2021, 1, 31), (2020, 10, 1), true),
            ((2021, 1, 31), (2020, 9, 1), false),
        ];
        for ((ay, am, ad), (fy, fm, fd), expected) in cases {
            let active = at(ay, am, ad, 12, 30, 0);
            let first = at(fy, fm, fd, 12, 30, 0);
            assert_eq!(
                is_first_active_under_n_days_ago(active, first, 31 * 4),
                expected
            );
        }
    }

    #[test]
    fn is_first_active_under_five_weeks_ago() {
        let cases = [
            ((2021, 1, 3), (2021, 1, 3), true),
            ((2021, 2, 4), (2020, 12, 31), true),
            ((2021, 1, 31), (2020, 9, 1), false),
        ];
        for ((ay, am, ad), (fy, fm, fd), expected) in cases {
            let active = at(ay, am, ad, 12, 30, 0);
            let first = at(fy, fm, fd, 12, 30, 0);
            assert_eq!(
                is_first_active_under_n_days_ago(active, first, 7 * 5),
                expected
            );
        }
    }
}
