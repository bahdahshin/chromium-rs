// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/segment_scorer.{h,cc}`.
//!
//! `base::Time::LocalMidnight()` needs a time zone, which chromium-base does
//! not have. The caller supplies it as a [`LocalTimeZone`]. The feature
//! parameters are read from the `FeatureList` that the caller passes in, in
//! place of the global feature state of C++.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use components_history_s1::features::{
    MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP, MVT_SCORING_PARAM_DECAY_PER_DAY,
    MVT_SCORING_PARAM_RECENCY_FACTOR, MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY,
    MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY_STAIRCASE,
};

/// The local time zone of `base::Time::LocalMidnight()`. It is not in
/// chromium-base.
pub trait LocalTimeZone {
    /// `Time::LocalMidnight()`: the midnight of the local day of `time`.
    fn local_midnight(&self, time: Time) -> Time;
}

/// A time zone that is UTC: the local midnight is the UTC midnight. It is the
/// time zone of an environment whose `TZ` is `UTC`.
#[derive(Clone, Copy, Debug, Default)]
pub struct UtcTimeZone;

impl LocalTimeZone for UtcTimeZone {
    fn local_midnight(&self, time: Time) -> Time {
        let day = TimeDelta::from_days(1).in_micros();
        let since_origin = time.since_origin().in_micros();
        let midnight = since_origin.div_euclid(day) * day;
        Time::from_origin(TimeDelta::from_micros(midnight))
    }
}

/// `SegmentScorer::RecencyFactor`: a formula that gives more weight to recent
/// visits, and less to past ones.
pub trait RecencyFactor {
    /// Computes the factor for a day that was `days_ago` days before today.
    fn compute(&self, days_ago: i32) -> f32;
}

/// `SegmentScorer::RecencyFactorClassic`.
struct RecencyFactorClassic;

impl RecencyFactor for RecencyFactorClassic {
    // Computes a smooth function that boosts today's visits by 3x, week-ago
    // visits by 2x, 3-week-ago visits by 1.5x, falling off to 1x
    // asymptotically.
    fn compute(&self, days_ago: i32) -> f32 {
        1.0 + (2.0 * (1.0 / (1.0 + days_ago as f32 / 7.0)))
    }
}

/// `SegmentScorer::RecencyFactorDecay`. Requires `0 < decay_per_day <= 1`.
struct RecencyFactorDecay {
    decay_per_day: f64,
}

impl RecencyFactor for RecencyFactorDecay {
    // Computes an exponential decay.
    fn compute(&self, days_ago: i32) -> f32 {
        self.decay_per_day.powf(f64::from(days_ago)) as f32
    }
}

/// `SegmentScorer::RecencyFactorDecayStaircase`.
struct RecencyFactorDecayStaircase;

impl RecencyFactor for RecencyFactorDecayStaircase {
    // Computes an exponential decay over the past two weeks. Thereafter, the
    // factor is a staircase function decreasing across 3 ranges.
    fn compute(&self, days_ago: i32) -> f32 {
        if days_ago <= 14 {
            return (-(days_ago as f32) / 15.0).exp() / 1.5;
        }
        if days_ago <= 45 {
            0.2
        } else if days_ago <= 70 {
            0.1
        } else {
            0.05
        }
    }
}

/// `SegmentScorer::RecencyFactor::Create`.
fn create_recency_factor(
    recency_factor_name: &str,
    features: &FeatureList,
) -> Box<dyn RecencyFactor> {
    if recency_factor_name == MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY {
        let decay_per_day = MVT_SCORING_PARAM_DECAY_PER_DAY
            .get(features)
            .clamp(1E-10, 1.0);
        return Box::new(RecencyFactorDecay { decay_per_day });
    }

    if recency_factor_name == MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY_STAIRCASE {
        return Box::new(RecencyFactorDecayStaircase);
    }

    // The classic factor is used for its name, and for any unknown name. C++
    // logs an unknown name (DVLOG).
    Box::new(RecencyFactorClassic)
}

/// `SegmentScorer`: the scoring function for a history database segment.
pub struct SegmentScorer {
    recency_factor: Box<dyn RecencyFactor>,
    /// Cap for daily visits, to prevent domination by single-day outliers.
    daily_visit_count_cap: i32,
    time_zone: Rc<dyn LocalTimeZone>,
}

impl SegmentScorer {
    /// `SegmentScorer::CreateFromFeatureFlags`. The recency factor and the cap
    /// come from the feature parameters in `features`.
    pub fn create_from_feature_flags(
        features: &FeatureList,
        time_zone: Rc<dyn LocalTimeZone>,
    ) -> Self {
        let recency_factor_name = MVT_SCORING_PARAM_RECENCY_FACTOR.get_string(features);
        let recency_factor = create_recency_factor(&recency_factor_name, features);
        let daily_visit_count_cap = MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP.get(features);
        SegmentScorer {
            recency_factor,
            daily_visit_count_cap,
            time_zone,
        }
    }

    /// `SegmentScorer::Create`. The cap comes from the feature parameters in
    /// `features`.
    pub fn create(
        recency_factor_name: &str,
        features: &FeatureList,
        time_zone: Rc<dyn LocalTimeZone>,
    ) -> Self {
        let recency_factor = create_recency_factor(recency_factor_name, features);
        // Open in C++ (crbug.com/405422202): Explicitly define in the omnibox feature config.
        let daily_visit_count_cap = MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP.get(features);
        SegmentScorer {
            recency_factor,
            daily_visit_count_cap,
            time_zone,
        }
    }

    /// `SegmentScorer::Compute`. Scores the visits of the days in `time_slots`,
    /// with `visit_counts` of each day. Days older than `recency_window_days`
    /// are ignored.
    ///
    /// # Panics
    ///
    /// If `time_slots` and `visit_counts` have different lengths. C++ CHECKs
    /// this.
    pub fn compute(
        &self,
        time_slots: &[Time],
        visit_counts: &[i32],
        now: Time,
        recency_window_days: Option<usize>,
    ) -> f32 {
        assert_eq!(time_slots.len(), visit_counts.len());
        let mut score = 0.0_f32;
        let today_midnight = self.time_zone.local_midnight(now);

        for (&time_slot, &visit_count) in time_slots.iter().zip(visit_counts) {
            let visit_count = visit_count.min(self.daily_visit_count_cap);
            // Score for this day in isolation.
            let day_visits_score = if (visit_count as f32) <= 0.0 {
                0.0
            } else {
                1.0 + (visit_count as f32).ln()
            };
            // Recent visits count more than historical ones, so multiply a
            // recency factor related to how long ago this day was. Round the
            // difference between local midnights to the nearest 24-hour day, so
            // that 23-hour and 25-hour DST transition days count as 1 calendar
            // day, and visits after 23:00 on a 25-hour fall-back day have
            // `days_ago == 0`.
            let slot_midnight = self.time_zone.local_midnight(time_slot);
            let days_ago =
                ((today_midnight - slot_midnight) + TimeDelta::from_hours(12)).in_days() as i32;
            // Ignore entries older than `recency_window_days`.
            if let Some(window) = recency_window_days {
                if days_ago > window as i32 {
                    continue;
                }
            }
            score += self.recency_factor.compute(days_ago) * day_visits_score;
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::time::{Time, TimeDelta};
    use components_history_s1::features::{
        MOST_VISITED_TILES_NEW_SCORING, MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP,
        MVT_SCORING_PARAM_DECAY_PER_DAY, MVT_SCORING_PARAM_RECENCY_FACTOR,
        MVT_SCORING_PARAM_RECENCY_FACTOR_CLASSIC, MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY,
        MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY_STAIRCASE,
    };

    use super::*;

    /// A segment usage scenario: successive daily visit counts from today back.
    struct SegmentTestItem {
        name: &'static str,
        time_slots: Vec<Time>,
        visit_counts: Vec<i32>,
        score: f32,
    }

    /// 1 Sep 2024 10:00 UTC, and its midnight. The time zone is UTC, and no
    /// daylight saving time change falls within the test data.
    fn fake_now() -> Time {
        Time::from_time_t(1_725_184_800)
    }

    fn fake_midnight() -> Time {
        Time::from_time_t(1_725_148_800)
    }

    fn make_test_item(name: &'static str, daily_visit_counts: &[i32]) -> SegmentTestItem {
        let mut time_slots = Vec::new();
        let mut visit_counts = Vec::new();
        for (days_ago, &visit_count) in daily_visit_counts.iter().enumerate() {
            if visit_count > 0 {
                time_slots.push(fake_midnight() - TimeDelta::from_days(days_ago as i64));
                visit_counts.push(visit_count);
            }
        }
        SegmentTestItem {
            name,
            time_slots,
            visit_counts,
            score: 0.0,
        }
    }

    /// The test items. `daily_visit_counts` are the counts from 0, 1, 2, ... days ago.
    fn make_test_items() -> Vec<SegmentTestItem> {
        vec![
            make_test_item("1 today", &[1]),
            make_test_item("10 today", &[10]),
            make_test_item("10 last 2 days", &[5, 5]),
            make_test_item("10 last 5 days", &[2, 2, 2, 2, 2]),
            make_test_item("10 last 10 days", &[1, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
            make_test_item(
                "10 last 19 days",
                &[1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
            ),
            make_test_item("10 decrease last 4 days", &[1, 2, 3, 4]),
            make_test_item("10 increase last 4 days", &[4, 3, 2, 1]),
            make_test_item("10 over 2 days week apart", &[5, 0, 0, 0, 0, 0, 0, 5]),
        ]
    }

    /// Scores the items and returns their names, highest score first. The sort is
    /// stable, as the C++ `std::stable_sort` is.
    fn get_test_data_ranking_using_scorer(
        mut test_items: Vec<SegmentTestItem>,
        scorer: &SegmentScorer,
        recency_window_days: Option<usize>,
    ) -> Vec<&'static str> {
        for item in &mut test_items {
            item.score = scorer.compute(
                &item.time_slots,
                &item.visit_counts,
                fake_now(),
                recency_window_days,
            );
        }
        let mut order: Vec<usize> = (0..test_items.len()).collect();
        order.sort_by(|&a, &b| {
            test_items[b]
                .score
                .partial_cmp(&test_items[a].score)
                .unwrap_or(Ordering::Equal)
        });
        order.iter().map(|&i| test_items[i].name).collect()
    }

    fn utc() -> Rc<dyn LocalTimeZone> {
        Rc::new(UtcTimeZone)
    }

    #[test]
    fn rank_by_default_scorer() {
        let mut features = FeatureList::default();
        features.set_enabled(&MOST_VISITED_TILES_NEW_SCORING, true);
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_RECENCY_FACTOR.name,
            MVT_SCORING_PARAM_RECENCY_FACTOR_CLASSIC,
        );
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP.name,
            &i32::MAX.to_string(),
        );
        let scorer = SegmentScorer::create_from_feature_flags(&features, utc());
        let names_by_rank = get_test_data_ranking_using_scorer(make_test_items(), &scorer, None);
        assert_eq!(
            names_by_rank,
            [
                "10 last 10 days",
                "10 last 5 days",
                "10 last 19 days",
                "10 increase last 4 days",
                "10 decrease last 4 days",
                "10 last 2 days",
                "10 over 2 days week apart",
                "10 today",
                "1 today",
            ]
        );
    }

    #[test]
    fn rank_by_decay_cap1_scorer() {
        let mut features = FeatureList::default();
        features.set_enabled(&MOST_VISITED_TILES_NEW_SCORING, true);
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_RECENCY_FACTOR.name,
            MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY,
        );
        // exp(-1.0 / 11).
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_DECAY_PER_DAY.name,
            "0.9131007162822623",
        );
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP.name,
            "1",
        );
        let scorer = SegmentScorer::create_from_feature_flags(&features, utc());
        let names_by_rank = get_test_data_ranking_using_scorer(make_test_items(), &scorer, None);
        assert_eq!(
            names_by_rank,
            [
                "10 last 10 days",
                "10 last 19 days",
                "10 last 5 days",
                "10 decrease last 4 days",
                "10 increase last 4 days",
                "10 last 2 days",
                "10 over 2 days week apart",
                "1 today",
                "10 today",
            ]
        );
    }

    #[test]
    fn rank_by_decay_staircase_cap10_scorer() {
        let mut features = FeatureList::default();
        features.set_enabled(&MOST_VISITED_TILES_NEW_SCORING, true);
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_RECENCY_FACTOR.name,
            MVT_SCORING_PARAM_RECENCY_FACTOR_DECAY_STAIRCASE,
        );
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP.name,
            "10",
        );
        let scorer = SegmentScorer::create_from_feature_flags(&features, utc());
        let names_by_rank = get_test_data_ranking_using_scorer(make_test_items(), &scorer, None);
        assert_eq!(
            names_by_rank,
            [
                "10 last 10 days",
                "10 last 5 days",
                "10 increase last 4 days",
                "10 decrease last 4 days",
                "10 last 19 days",
                "10 last 2 days",
                "10 over 2 days week apart",
                "10 today",
                "1 today",
            ]
        );
    }

    #[test]
    fn desktop_rank_by_decay_default_visit_cap10_day_cap5_scorer() {
        let mut features = FeatureList::default();
        features.set_enabled(&MOST_VISITED_TILES_NEW_SCORING, true);
        features.set_param(
            &MOST_VISITED_TILES_NEW_SCORING,
            MVT_SCORING_PARAM_DAILY_VISIT_COUNT_CAP.name,
            "10",
        );
        // Consider the last 5 days of data, using the classic decay.
        let scorer =
            SegmentScorer::create(MVT_SCORING_PARAM_RECENCY_FACTOR_CLASSIC, &features, utc());
        let names_by_rank = get_test_data_ranking_using_scorer(make_test_items(), &scorer, Some(4));
        assert_eq!(
            names_by_rank,
            [
                "10 last 5 days",
                "10 increase last 4 days",
                "10 decrease last 4 days",
                "10 last 2 days",
                "10 last 10 days",
                "10 today",
                "10 over 2 days week apart",
                "10 last 19 days",
                "1 today",
            ]
        );
    }

    /// Days since 1970-01-01 of a civil date.
    fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The civil year of a day count since 1970-01-01.
    fn year_from_days(days: i64) -> i64 {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400;
        if month <= 2 {
            year + 1
        } else {
            year
        }
    }

    /// The first Sunday on or after the day `days`. Day 0 is a Thursday.
    fn first_sunday_on_or_after(days: i64) -> i64 {
        let weekday_from_sunday = (days + 4).rem_euclid(7);
        days + (7 - weekday_from_sunday) % 7
    }

    /// The days of the start and the end of US daylight saving time in `year`:
    /// the second Sunday of March and the first Sunday of November.
    fn us_daylight_saving_days(year: i64) -> (i64, i64) {
        let start = first_sunday_on_or_after(days_from_civil(year, 3, 1)) + 7;
        let end = first_sunday_on_or_after(days_from_civil(year, 11, 1));
        (start, end)
    }

    /// The time zone of America/Los_Angeles, with the US daylight saving rules
    /// of the years since 2007. Daylight saving starts at 02:00 standard time
    /// and ends at 02:00 daylight time, so the local midnight of the start day
    /// is in standard time, and that of the end day in daylight time.
    struct LosAngelesTimeZone;

    impl LocalTimeZone for LosAngelesTimeZone {
        fn local_midnight(&self, time: Time) -> Time {
            let secs = time.to_time_t();
            // Daylight saving is decided from the UTC instant: it starts at
            // 10:00 UTC and ends at 09:00 UTC.
            let standard_days = (secs - 8 * 3_600).div_euclid(86_400);
            let (start, end) = us_daylight_saving_days(year_from_days(standard_days));
            let daylight = secs >= start * 86_400 + 10 * 3_600 && secs < end * 86_400 + 9 * 3_600;
            let offset_secs = if daylight { 7 * 3_600 } else { 8 * 3_600 };
            let local_days = (secs - offset_secs).div_euclid(86_400);
            // The local midnight of its day is in daylight time after the start
            // day and up to and including the end day.
            let (start, end) = us_daylight_saving_days(year_from_days(local_days));
            let midnight_daylight = local_days > start && local_days <= end;
            let offset_hours = if midnight_daylight { 7 } else { 8 };
            Time::from_time_t(local_days * 86_400 + offset_hours * 3_600)
        }
    }

    #[test]
    fn dst_fall_back_25_hour_day() {
        // 1 Nov 2026 23:30 in Los Angeles, on the day that daylight saving time
        // ends, so that the day has 25 hours.
        let fall_back_night = Time::from_time_t(1_793_604_600);
        let time_zone = LosAngelesTimeZone;
        // The midnight of the next day, 2 Nov 2026 00:00 in standard time, so
        // that the day from the midnight to the next midnight is 25 hours.
        let next_midnight = time_zone.local_midnight(Time::from_time_t(1_793_606_400));
        let day_length =
            next_midnight.since_origin() - time_zone.local_midnight(fall_back_night).since_origin();
        assert_eq!(day_length, TimeDelta::from_hours(25));
        let scorer = SegmentScorer::create(
            MVT_SCORING_PARAM_RECENCY_FACTOR_CLASSIC,
            &FeatureList::default(),
            Rc::new(LosAngelesTimeZone),
        );
        let score = scorer.compute(
            &[time_zone.local_midnight(fall_back_night)],
            &[5],
            fall_back_night,
            Some(0),
        );
        assert!(score > 0.0);
    }
}
