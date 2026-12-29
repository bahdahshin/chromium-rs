// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/time_period_filter_utils.cc`.
//!
//! The local time zone and the localized labels are not in any crate, so they
//! are taken as traits: [`LocalCalendar`] and [`HistoryStrings`].

use chromium_base::feature::FeatureList;
use chromium_base::time::Time;
use components_history_s1::features::BROWSING_HISTORY_FILTER_BY_TIME;

/// `history::TimePeriodOptionId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimePeriodOptionId {
    /// No time period restriction. This is the default option.
    #[default]
    AllTime = 0,
    /// The day before today.
    Yesterday = 1,
    /// Monday of the current week up to now.
    EarlierThisWeek = 2,
    /// The previous calendar week (Monday to Sunday).
    LastWeek = 3,
    /// The calendar week (Monday to Sunday) before the previous one.
    TwoWeeksAgo = 4,
}

/// `TimePeriodOptionId::kMaxValue`.
pub const TIME_PERIOD_OPTION_ID_MAX_VALUE: TimePeriodOptionId = TimePeriodOptionId::TwoWeeksAgo;

/// `history::TimePeriodOption`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimePeriodOption {
    pub id: TimePeriodOptionId,
    /// The localized label shown to the user in the filter UI.
    pub label: Vec<u16>,
    /// The start of the time period (inclusive). Null if unbounded.
    pub begin_time: Time,
    /// The end of the time period (exclusive). Null if unbounded.
    pub end_time: Time,
}

/// The `IDS_HISTORY_TIME_PERIOD_FILTER_*` message ids. The numbers are given
/// out at build time, so only the names are here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryStringId {
    TimePeriodFilterAllTime,
    TimePeriodFilterYesterday,
    TimePeriodFilterEarlierThisWeek,
    TimePeriodFilterLastWeek,
    TimePeriodFilterTwoWeeksAgo,
}

/// `l10n_util::GetStringUTF16`.
pub trait HistoryStrings {
    fn get_string_utf16(&self, id: HistoryStringId) -> Vec<u16>;
}

/// The local time zone, as used by `base::Time::LocalExplode`,
/// `LocalMidnight`, `LocalMidnightWithOffset` and `FromLocalExploded`.
pub trait LocalCalendar {
    /// `Time::Exploded::day_of_week` of `now` in local time, 0 for Sunday.
    /// `None` when the exploded value is not valid (`HasValidValues()` is
    /// false).
    fn local_day_of_week(&self, now: Time) -> Option<u32>;

    /// `Time::LocalMidnight()`.
    fn local_midnight(&self, time: Time) -> Time;

    /// `Time::LocalMidnightWithOffset(days)`.
    fn local_midnight_with_offset(&self, time: Time, days: i32) -> Time;
}

/// `history::ComputeTimePeriodOptions`. Returns an empty list when the
/// `BrowsingHistoryFilterByTime` feature is disabled.
pub fn compute_time_period_options<C: LocalCalendar, S: HistoryStrings>(
    features: &FeatureList,
    calendar: &C,
    strings: &S,
    now: Time,
) -> Vec<TimePeriodOption> {
    // If feature is disabled, return an empty list.
    if !features.is_enabled(&BROWSING_HISTORY_FILTER_BY_TIME) {
        return Vec::new();
    }

    let all_time = TimePeriodOption {
        id: TimePeriodOptionId::AllTime,
        label: strings.get_string_utf16(HistoryStringId::TimePeriodFilterAllTime),
        begin_time: Time::default(),
        end_time: Time::default(),
    };

    // Weeks start on Monday. `day_of_week` is 0-based starting from Sunday.
    let Some(day_of_week) = calendar.local_day_of_week(now) else {
        // Without a valid day of week the week-based options can't be computed, so
        // degrade gracefully by offering only the unfiltered option.
        return vec![all_time];
    };

    let today = calendar.local_midnight(now);
    let yesterday = calendar.local_midnight_with_offset(today, -1);
    let days_since_monday = ((day_of_week + 6) % 7) as i32;
    let this_week_start = calendar.local_midnight_with_offset(today, -days_since_monday);
    let last_week_start = calendar.local_midnight_with_offset(this_week_start, -7);
    let two_weeks_ago_start = calendar.local_midnight_with_offset(last_week_start, -7);

    vec![
        all_time,
        TimePeriodOption {
            id: TimePeriodOptionId::Yesterday,
            label: strings.get_string_utf16(HistoryStringId::TimePeriodFilterYesterday),
            begin_time: yesterday,
            end_time: today,
        },
        TimePeriodOption {
            id: TimePeriodOptionId::EarlierThisWeek,
            label: strings.get_string_utf16(HistoryStringId::TimePeriodFilterEarlierThisWeek),
            begin_time: this_week_start,
            end_time: now,
        },
        TimePeriodOption {
            id: TimePeriodOptionId::LastWeek,
            label: strings.get_string_utf16(HistoryStringId::TimePeriodFilterLastWeek),
            begin_time: last_week_start,
            end_time: this_week_start,
        },
        TimePeriodOption {
            id: TimePeriodOptionId::TwoWeeksAgo,
            label: strings.get_string_utf16(HistoryStringId::TimePeriodFilterTwoWeeksAgo),
            begin_time: two_weeks_ago_start,
            end_time: last_week_start,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::time::TimeDelta;

    /// A local time zone that is UTC. The tests use the same calendar for
    /// every date they build, so they do not depend on the time zone of the
    /// machine.
    struct UtcCalendar;

    const DAY_MICROS: i64 = 86_400 * 1_000_000;

    fn micros_since_unix_epoch(time: Time) -> i64 {
        (time - Time::UNIX_EPOCH).in_micros()
    }

    fn from_micros_since_unix_epoch(micros: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    impl LocalCalendar for UtcCalendar {
        fn local_day_of_week(&self, now: Time) -> Option<u32> {
            // 1970-01-01 was a Thursday, which is day 4 counted from Sunday.
            let days = micros_since_unix_epoch(now).div_euclid(DAY_MICROS);
            Some((days + 4).rem_euclid(7) as u32)
        }

        fn local_midnight(&self, time: Time) -> Time {
            let micros = micros_since_unix_epoch(time);
            from_micros_since_unix_epoch(micros.div_euclid(DAY_MICROS) * DAY_MICROS)
        }

        fn local_midnight_with_offset(&self, time: Time, days: i32) -> Time {
            let midnight = self.local_midnight(time);
            midnight + TimeDelta::from_days(i64::from(days))
        }
    }

    /// Stands in for `l10n_util::GetStringUTF16` with the English labels.
    struct FakeStrings;

    impl HistoryStrings for FakeStrings {
        fn get_string_utf16(&self, id: HistoryStringId) -> Vec<u16> {
            let text = match id {
                HistoryStringId::TimePeriodFilterAllTime => "All time",
                HistoryStringId::TimePeriodFilterYesterday => "Yesterday",
                HistoryStringId::TimePeriodFilterEarlierThisWeek => "Earlier this week",
                HistoryStringId::TimePeriodFilterLastWeek => "Last week",
                HistoryStringId::TimePeriodFilterTwoWeeksAgo => "Two weeks ago",
            };
            text.encode_utf16().collect()
        }
    }

    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&BROWSING_HISTORY_FILTER_BY_TIME, true);
        features
    }

    /// `base::Time::FromLocalExploded` with the UTC calendar.
    fn local_date(year: i64, month: i64, day: i64) -> Time {
        let days = days_from_civil(year, month, day);
        from_micros_since_unix_epoch(days * DAY_MICROS)
    }

    /// Days since 1970-01-01 of a proleptic Gregorian date.
    fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn label(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn period(
        id: TimePeriodOptionId,
        text: &str,
        begin_time: Time,
        end_time: Time,
    ) -> TimePeriodOption {
        TimePeriodOption {
            id,
            label: label(text),
            begin_time,
            end_time,
        }
    }

    fn compute(now: Time) -> Vec<TimePeriodOption> {
        compute_time_period_options(&enabled_features(), &UtcCalendar, &FakeStrings, now)
    }

    #[test]
    fn feature_disabled_returns_no_options() {
        let mut features = FeatureList::default();
        features.set_enabled(&BROWSING_HISTORY_FILTER_BY_TIME, false);
        let options = compute_time_period_options(
            &features,
            &UtcCalendar,
            &FakeStrings,
            from_micros_since_unix_epoch(0),
        );
        assert!(options.is_empty());
    }

    #[test]
    fn options_have_matching_labels() {
        let options = compute(from_micros_since_unix_epoch(0) + TimeDelta::from_hours(1));
        let ids_and_labels: Vec<(TimePeriodOptionId, Vec<u16>)> =
            options.iter().map(|o| (o.id, o.label.clone())).collect();
        assert_eq!(
            ids_and_labels,
            vec![
                (TimePeriodOptionId::AllTime, label("All time")),
                (TimePeriodOptionId::Yesterday, label("Yesterday")),
                (
                    TimePeriodOptionId::EarlierThisWeek,
                    label("Earlier this week")
                ),
                (TimePeriodOptionId::LastWeek, label("Last week")),
                (TimePeriodOptionId::TwoWeeksAgo, label("Two weeks ago")),
            ]
        );
    }

    #[test]
    fn mid_week() {
        // Wednesday, January 17th 2024, 15:30 local time.
        let now = local_date(2024, 1, 17) + TimeDelta::from_hours(15) + TimeDelta::from_minutes(30);
        assert_eq!(
            compute(now),
            vec![
                period(
                    TimePeriodOptionId::AllTime,
                    "All time",
                    Time::default(),
                    Time::default()
                ),
                period(
                    TimePeriodOptionId::Yesterday,
                    "Yesterday",
                    local_date(2024, 1, 16),
                    local_date(2024, 1, 17)
                ),
                period(
                    TimePeriodOptionId::EarlierThisWeek,
                    "Earlier this week",
                    local_date(2024, 1, 15),
                    now
                ),
                period(
                    TimePeriodOptionId::LastWeek,
                    "Last week",
                    local_date(2024, 1, 8),
                    local_date(2024, 1, 15)
                ),
                period(
                    TimePeriodOptionId::TwoWeeksAgo,
                    "Two weeks ago",
                    local_date(2024, 1, 1),
                    local_date(2024, 1, 8)
                ),
            ]
        );
    }

    #[test]
    fn on_monday() {
        // Monday, January 15th 2024, 10:00 local time. The week starts on Monday, so
        // "Earlier this week" only covers today so far and "Yesterday" falls into
        // last week.
        let now = local_date(2024, 1, 15) + TimeDelta::from_hours(10);
        assert_eq!(
            compute(now),
            vec![
                period(
                    TimePeriodOptionId::AllTime,
                    "All time",
                    Time::default(),
                    Time::default()
                ),
                period(
                    TimePeriodOptionId::Yesterday,
                    "Yesterday",
                    local_date(2024, 1, 14),
                    local_date(2024, 1, 15)
                ),
                period(
                    TimePeriodOptionId::EarlierThisWeek,
                    "Earlier this week",
                    local_date(2024, 1, 15),
                    now
                ),
                period(
                    TimePeriodOptionId::LastWeek,
                    "Last week",
                    local_date(2024, 1, 8),
                    local_date(2024, 1, 15)
                ),
                period(
                    TimePeriodOptionId::TwoWeeksAgo,
                    "Two weeks ago",
                    local_date(2024, 1, 1),
                    local_date(2024, 1, 8)
                ),
            ]
        );
    }

    #[test]
    fn on_sunday() {
        // Sunday, January 21st 2024, 23:59 local time. Sunday is the last day of the
        // week, so "Earlier this week" spans Monday through now.
        let now = local_date(2024, 1, 21) + TimeDelta::from_hours(23) + TimeDelta::from_minutes(59);
        assert_eq!(
            compute(now),
            vec![
                period(
                    TimePeriodOptionId::AllTime,
                    "All time",
                    Time::default(),
                    Time::default()
                ),
                period(
                    TimePeriodOptionId::Yesterday,
                    "Yesterday",
                    local_date(2024, 1, 20),
                    local_date(2024, 1, 21)
                ),
                period(
                    TimePeriodOptionId::EarlierThisWeek,
                    "Earlier this week",
                    local_date(2024, 1, 15),
                    now
                ),
                period(
                    TimePeriodOptionId::LastWeek,
                    "Last week",
                    local_date(2024, 1, 8),
                    local_date(2024, 1, 15)
                ),
                period(
                    TimePeriodOptionId::TwoWeeksAgo,
                    "Two weeks ago",
                    local_date(2024, 1, 1),
                    local_date(2024, 1, 8)
                ),
            ]
        );
    }

    #[test]
    fn across_month_boundary() {
        // Thursday, February 1st 2024. All ranges except "Yesterday"'s end fall into
        // January.
        let now = local_date(2024, 2, 1) + TimeDelta::from_hours(9);
        assert_eq!(
            compute(now),
            vec![
                period(
                    TimePeriodOptionId::AllTime,
                    "All time",
                    Time::default(),
                    Time::default()
                ),
                period(
                    TimePeriodOptionId::Yesterday,
                    "Yesterday",
                    local_date(2024, 1, 31),
                    local_date(2024, 2, 1)
                ),
                period(
                    TimePeriodOptionId::EarlierThisWeek,
                    "Earlier this week",
                    local_date(2024, 1, 29),
                    now
                ),
                period(
                    TimePeriodOptionId::LastWeek,
                    "Last week",
                    local_date(2024, 1, 22),
                    local_date(2024, 1, 29)
                ),
                period(
                    TimePeriodOptionId::TwoWeeksAgo,
                    "Two weeks ago",
                    local_date(2024, 1, 15),
                    local_date(2024, 1, 22)
                ),
            ]
        );
    }
}
