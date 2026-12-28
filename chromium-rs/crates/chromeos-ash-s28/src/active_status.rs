// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/churn/active_status.{h,cc}`.
//!
//! The active status is one 28-bit integer, kept in local state. The top 10
//! bits hold the number of months since January 2000. The low 18 bits hold one
//! bit per month, where bit 0 is the current month.

use chromeos_ash_s12::machine_statistics::MachineStatistics;
use chromeos_ash_s12::time_utils::{
    explode_utc, from_utc_exploded, get_first_active_week, get_previous_month, get_previous_year,
    is_same_year_and_month, Exploded, MONTHS_IN_YEAR,
};
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::{
    ChurnCohortMetadata, ChurnObservationMetadata, ChurnObservationMetadata_FirstActiveDuringCohort,
};
use components_history_s1::fresnel_pref_names::DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS;
use components_prefs_s2::pref_service::PrefService;

/// The part of local state that `ActiveStatus` reads and writes.
pub trait LocalState {
    fn get_integer(&self, path: &str) -> i32;
    fn set_integer(&self, path: &str, value: i32);
}

impl LocalState for PrefService {
    fn get_integer(&self, path: &str) -> i32 {
        PrefService::get_integer(self, path)
    }

    fn set_integer(&self, path: &str, value: i32) {
        PrefService::set_integer(self, path, value)
    }
}

pub const INCEPTION_YEAR: i32 = 2000;
pub const MONTH_COUNT_BIT_SIZE: u32 = 10;
pub const ACTIVE_MONTHS_BIT_SIZE: u32 = 18;
pub const ACTIVE_STATUS_BIT_SIZE: u32 = MONTH_COUNT_BIT_SIZE + ACTIVE_MONTHS_BIT_SIZE;

/// Monthly churn is read from bits 1 to 3 of the active months.
pub const MONTHLY_CHURN_OFFSET: i32 = 1;
/// Yearly churn is read from bits 13 to 15 of the active months.
pub const YEARLY_CHURN_OFFSET: i32 = 13;

const ACTIVE_STATUS_MASK: u64 = (1 << ACTIVE_STATUS_BIT_SIZE) - 1;
const MONTH_COUNT_MASK: u64 = (1 << MONTH_COUNT_BIT_SIZE) - 1;
const ACTIVE_MONTHS_MASK: u64 = (1 << ACTIVE_MONTHS_BIT_SIZE) - 1;

/// `ActiveStatus::kActiveStatusInceptionDate`.
pub const ACTIVE_STATUS_INCEPTION_DATE: &str = "2000-01-01 00:00:00 GMT";

/// `ACTIVE_STATUS_INCEPTION_DATE` as calendar fields.
const INCEPTION_EXPLODED: Exploded = Exploded {
    year: INCEPTION_YEAR,
    month: 1,
    day_of_week: 0,
    day_of_month: 1,
    hour: 0,
    minute: 0,
    second: 0,
    millisecond: 0,
};

/// Reads and writes the churn active status in local state.
pub struct ActiveStatus<'a> {
    local_state: &'a dyn LocalState,
    statistics: &'a dyn MachineStatistics,
    histograms: &'a Histograms,
}

impl<'a> ActiveStatus<'a> {
    /// `statistics` and `histograms` are used by `get_first_active_week`, which
    /// in C++ reads the statistics provider singleton.
    pub fn new(
        local_state: &'a dyn LocalState,
        statistics: &'a dyn MachineStatistics,
        histograms: &'a Histograms,
    ) -> Self {
        Self {
            local_state,
            statistics,
            histograms,
        }
    }

    pub fn get_value(&self) -> i32 {
        self.local_state
            .get_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS)
    }

    pub fn set_value(&self, val: i32) {
        self.local_state
            .set_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS, val)
    }

    /// The stored value as the 28 low bits of an unsigned integer. This is how
    /// `std::bitset<28>` reads an `int`.
    fn stored_bits(&self) -> u64 {
        (i64::from(self.get_value()) as u64) & ACTIVE_STATUS_MASK
    }

    /// Returns the 28-bit active status with the current month also marked as
    /// active. `None` for an unset or epoch `ts`, or when `ts` is not in a later
    /// month than the stored value.
    pub fn calculate_new_value(&self, ts: Time) -> Option<i32> {
        if ts.is_null() || ts == Time::UNIX_EPOCH {
            return None;
        }
        let exploded = explode_utc(ts);
        let new_months_from_inception = (i64::from(exploded.year) - i64::from(INCEPTION_YEAR))
            * i64::from(MONTHS_IN_YEAR)
            + i64::from(exploded.month - 1);
        let previous_months_from_inception = i64::from(self.get_months_since_inception());
        if new_months_from_inception <= previous_months_from_inception {
            return None;
        }

        // Shift the 18 bits to the left by the number of months that passed,
        // and set the last bit to 1 to mark this month as active. Bits shifted
        // out of the 18 bits are lost.
        let shift = new_months_from_inception - previous_months_from_inception;
        let previous_bits = self.get_active_month_bits() as u64;
        let shifted = match u32::try_from(shift) {
            Ok(s) if s < ACTIVE_MONTHS_BIT_SIZE => (previous_bits << s) & ACTIVE_MONTHS_MASK,
            _ => 0,
        };
        let new_active_months = shifted | 1;

        // The first 10 bits hold the months since inception, and the last 18
        // bits hold the active months.
        let months_bits = (new_months_from_inception as u64) & ACTIVE_STATUS_MASK;
        let updated_value =
            ((months_bits << ACTIVE_MONTHS_BIT_SIZE) & ACTIVE_STATUS_MASK) | new_active_months;
        i32::try_from(updated_value).ok()
    }

    /// The month of the stored value, as a timestamp.
    pub fn get_current_active_month_timestamp(&self) -> Option<Time> {
        let months_from_inception = self.get_months_since_inception();
        let inception_ts = get_inception_month_timestamp()?;
        let years_from_inception = months_from_inception / MONTHS_IN_YEAR;
        let months_from_inception_remaining = months_from_inception % MONTHS_IN_YEAR;

        let mut exploded = explode_utc(inception_ts);
        exploded.year += years_from_inception;
        exploded.month += months_from_inception_remaining;
        from_utc_exploded(&exploded)
    }

    /// Metadata for the churn cohort request, for a ping at `active_ts`.
    pub fn calculate_cohort_metadata(&self, active_ts: Time) -> Option<ChurnCohortMetadata> {
        let new_active_status = self.calculate_new_value(active_ts)?;
        Some(ChurnCohortMetadata {
            active_status_value: Some(new_active_status),
            is_first_active_in_cohort: self.is_first_active_in_cohort(active_ts),
            ..Default::default()
        })
    }

    /// Metadata for the churn observation request. `period` is in [0, 2]:
    /// 0 is the 3-month period starting this month, 1 the one starting last
    /// month, and 2 the one starting two months ago.
    pub fn calculate_observation_metadata(
        &self,
        active_ts: Time,
        period: i32,
    ) -> Option<ChurnObservationMetadata> {
        debug_assert!((0..=2).contains(&period), "Period must be in [0,2] range.");

        // Observation metadata is generated if the cohort ping was sent for the
        // month.
        if let Some(cur_active_month_ts) = self.get_current_active_month_timestamp() {
            if !is_same_year_and_month(cur_active_month_ts, active_ts) {
                return None;
            }
        }

        let mut metadata = ChurnObservationMetadata::default();
        let is_monthly_active = self.is_device_active_in_month(MONTHLY_CHURN_OFFSET + period);
        let is_yearly_active = self.is_device_active_in_month(YEARLY_CHURN_OFFSET + period);
        metadata.monthly_active_status = Some(is_monthly_active);
        metadata.yearly_active_status = Some(is_yearly_active);

        let Some(first_active_week) = self.get_first_active_week() else {
            return Some(metadata);
        };

        let last_month_ts = get_previous_month(active_ts);
        let two_months_ago_ts = get_previous_month(last_month_ts.unwrap_or_default());
        let three_months_ago_ts = get_previous_month(two_months_ago_ts.unwrap_or_default());
        let (Some(last_month_ts), Some(two_months_ago_ts), Some(three_months_ago_ts)) =
            (last_month_ts, two_months_ago_ts, three_months_ago_ts)
        else {
            return None;
        };

        let (month_before_start_ts, year_before_start_ts) = match period {
            0 => (Some(last_month_ts), get_previous_year(last_month_ts)),
            1 => (
                Some(two_months_ago_ts),
                get_previous_year(two_months_ago_ts),
            ),
            2 => (
                Some(three_months_ago_ts),
                get_previous_year(three_months_ago_ts),
            ),
            _ => (None, None),
        };
        let (Some(month_before_start_ts), Some(year_before_start_ts)) =
            (month_before_start_ts, year_before_start_ts)
        else {
            return Some(metadata);
        };

        // The device's first active status in the different cohort months.
        let first_active = if is_same_year_and_month(first_active_week, month_before_start_ts)
            && is_monthly_active
        {
            ChurnObservationMetadata_FirstActiveDuringCohort::FIRST_ACTIVE_IN_MONTHLY_COHORT
        } else if is_same_year_and_month(first_active_week, year_before_start_ts)
            && is_yearly_active
        {
            ChurnObservationMetadata_FirstActiveDuringCohort::FIRST_ACTIVE_IN_YEARLY_COHORT
        } else {
            ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
        };
        metadata.first_active_during_cohort = Some(first_active);
        Some(metadata)
    }

    /// The number of months since inception, from the top 10 bits.
    fn get_months_since_inception(&self) -> i32 {
        let months = (self.stored_bits() >> ACTIVE_MONTHS_BIT_SIZE) & MONTH_COUNT_MASK;
        i32::try_from(months).unwrap_or_default()
    }

    /// The 18 low bits: one bit per month, bit 0 being the current month.
    fn get_active_month_bits(&self) -> i32 {
        let bits = self.stored_bits() & ACTIVE_MONTHS_MASK;
        i32::try_from(bits).unwrap_or_default()
    }

    /// Whether the device was active `month_idx` months ago, for `month_idx` in
    /// [0, 17]. Other indices give `false`.
    fn is_device_active_in_month(&self, month_idx: i32) -> bool {
        debug_assert!(
            (0..=17).contains(&month_idx),
            "Month must be in [0,17] range."
        );
        match u32::try_from(month_idx) {
            Ok(idx) if idx < ACTIVE_MONTHS_BIT_SIZE => (self.stored_bits() >> idx) & 1 == 1,
            _ => false,
        }
    }

    /// Whether `active_ts` is in the month of the first active week. `None`
    /// when the activate date is not set.
    fn is_first_active_in_cohort(&self, active_ts: Time) -> Option<bool> {
        let first_active_week = self.get_first_active_week()?;
        Some(is_same_year_and_month(first_active_week, active_ts))
    }

    fn get_first_active_week(&self) -> Option<Time> {
        get_first_active_week(self.statistics, self.histograms)
    }
}

/// The inception month, 2000-01-01 00:00 UTC.
fn get_inception_month_timestamp() -> Option<Time> {
    from_utc_exploded(&INCEPTION_EXPLODED)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use chromeos_ash_s12::time_utils::{from_utc_exploded, get_next_month};

    use super::*;

    /// The fake time of the C++ tests: 2023-01-01 00:00 GMT.
    fn at(year: i32, month: i32, day_of_month: i32) -> Time {
        from_utc_exploded(&Exploded {
            year,
            month,
            day_of_week: 0,
            day_of_month,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        })
        .unwrap_or_default()
    }

    fn fake_now() -> Time {
        at(2023, 1, 1)
    }

    #[derive(Default)]
    struct FakeLocalState {
        integer: Cell<i32>,
    }

    impl LocalState for FakeLocalState {
        fn get_integer(&self, path: &str) -> i32 {
            assert_eq!(path, DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS);
            self.integer.get()
        }

        fn set_integer(&self, path: &str, value: i32) {
            assert_eq!(path, DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS);
            self.integer.set(value);
        }
    }

    #[derive(Default)]
    struct FakeStatistics {
        values: BTreeMap<String, String>,
    }

    impl MachineStatistics for FakeStatistics {
        fn get_machine_statistic(&self, name: &str) -> Option<&str> {
            self.values.get(name).map(String::as_str)
        }
    }

    #[derive(Default)]
    struct Fixture {
        local_state: FakeLocalState,
        statistics: FakeStatistics,
        histograms: Histograms,
    }

    impl Fixture {
        fn active(&self) -> ActiveStatus<'_> {
            ActiveStatus::new(&self.local_state, &self.statistics, &self.histograms)
        }

        fn set_activate_date(&mut self, activate_date: &str) {
            self.statistics.values.insert(
                chromeos_ash_s12::machine_statistics::ACTIVATE_DATE_KEY.to_owned(),
                activate_date.to_owned(),
            );
        }
    }

    #[test]
    fn inception_date_string_matches_calendar_fields() {
        let e = INCEPTION_EXPLODED;
        let formatted = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} GMT",
            e.year, e.month, e.day_of_month, e.hour, e.minute, e.second
        );
        assert_eq!(formatted, ACTIVE_STATUS_INCEPTION_DATE);
        assert_eq!(get_inception_month_timestamp(), Some(at(2000, 1, 1)));
    }

    #[test]
    fn set_and_get_value() {
        let fixture = Fixture::default();
        fixture.active().set_value(42);
        assert_eq!(fixture.active().get_value(), 42);
    }

    #[test]
    fn calculate_value() {
        let fixture = Fixture::default();
        let value = fixture.active().calculate_new_value(fake_now());
        assert_eq!(value, Some(72351745));

        assert_eq!(fixture.active().calculate_new_value(Time::default()), None);
        assert_eq!(fixture.active().calculate_new_value(Time::UNIX_EPOCH), None);
        let inception = at(2000, 1, 1);
        let before_inception = from_utc_exploded(&Exploded {
            year: 1999,
            month: 12,
            day_of_week: 0,
            day_of_month: 31,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        });
        assert_eq!(inception, at(2000, 1, 1));
        assert_eq!(
            fixture
                .active()
                .calculate_new_value(before_inception.unwrap_or_default()),
            None
        );
    }

    #[test]
    fn calculate_new_value_same_month_as_previous_returns_none() {
        let fixture = Fixture::default();
        let value = fixture
            .active()
            .calculate_new_value(fake_now())
            .unwrap_or_default();
        fixture.active().set_value(value);
        assert_eq!(fixture.active().calculate_new_value(fake_now()), None);
    }

    #[test]
    fn calculate_new_value_new_month_returns_updated_value() {
        let fixture = Fixture::default();
        let value = fixture
            .active()
            .calculate_new_value(fake_now())
            .unwrap_or_default();
        fixture.active().set_value(value);
        let next_month_ts = get_next_month(fake_now()).unwrap_or_default();
        let new_value = fixture.active().calculate_new_value(next_month_ts);
        assert!(new_value.is_some_and(|v| v > value));
    }

    #[test]
    fn get_current_active_month_timestamp() {
        let fixture = Fixture::default();
        assert_eq!(fixture.active().get_value(), 0);
        assert_eq!(
            fixture.active().get_current_active_month_timestamp(),
            Some(at(2000, 1, 1))
        );
        let val = fixture
            .active()
            .calculate_new_value(fake_now())
            .unwrap_or_default();
        fixture.active().set_value(val);
        assert_eq!(
            fixture.active().get_current_active_month_timestamp(),
            Some(fake_now())
        );
    }

    #[test]
    fn calculate_cohort_metadata_returns_expected_metadata() {
        let fixture = Fixture::default();
        let val = fixture
            .active()
            .calculate_new_value(fake_now())
            .unwrap_or_default();
        fixture.active().set_value(val);
        let next_month_ts = get_next_month(fake_now()).unwrap_or_default();
        let metadata = fixture
            .active()
            .calculate_cohort_metadata(next_month_ts)
            .unwrap_or_default();
        assert_eq!(metadata.active_status_value(), 72613891);
        assert!(!metadata.is_first_active_in_cohort());
        assert_eq!(
            fixture.active().get_current_active_month_timestamp(),
            Some(fake_now())
        );
    }

    #[test]
    fn calculate_cohort_metadata_return_first_active() {
        let mut fixture = Fixture::default();
        fixture.set_activate_date("2023-02");
        let metadata = fixture
            .active()
            .calculate_cohort_metadata(fake_now())
            .unwrap_or_default();
        assert_eq!(metadata.active_status_value(), 72351745);
        assert!(metadata.is_first_active_in_cohort());
    }

    #[test]
    fn calculate_cohort_metadata_same_month_as_previous_returns_none() {
        let fixture = Fixture::default();
        let val = fixture
            .active()
            .calculate_new_value(fake_now())
            .unwrap_or_default();
        fixture.active().set_value(val);
        assert_eq!(fixture.active().calculate_cohort_metadata(fake_now()), None);
    }

    #[test]
    fn calculate_observation_metadata_returns_expected_metadata() {
        let fixture = Fixture::default();
        fixture.active().set_value(72613887);
        let m0 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 0);
        let m1 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 1);
        let m2 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 2);
        for m in [&m0, &m1, &m2] {
            let m = m.as_ref().unwrap_or_else(|| panic!("no metadata"));
            assert!(m.monthly_active_status());
            assert!(m.yearly_active_status());
            assert_eq!(
                m.first_active_during_cohort(),
                ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
            );
        }
    }

    #[test]
    fn calculate_observation_metadata_returns_expected_metadata_active_months() {
        let fixture = Fixture::default();
        fixture.active().set_value(72605693);
        let m0 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 0);
        let m1 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 1);
        let m2 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 2);
        let (m0, m1, m2) = (
            m0.unwrap_or_default(),
            m1.unwrap_or_default(),
            m2.unwrap_or_default(),
        );
        assert!(!m0.monthly_active_status());
        assert!(m1.monthly_active_status());
        assert!(m2.monthly_active_status());
        assert!(!m0.yearly_active_status());
        assert!(m1.yearly_active_status());
        assert!(m2.yearly_active_status());
        for m in [&m0, &m1, &m2] {
            assert_eq!(
                m.first_active_during_cohort(),
                ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
            );
        }
    }

    #[test]
    fn calculate_observation_metadata_returns_first_active_yearly() {
        let mut fixture = Fixture::default();
        fixture.active().set_value(72359937);
        fixture.set_activate_date("2021-52");
        let m0 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 0)
            .unwrap_or_default();
        let m1 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 1)
            .unwrap_or_default();
        let m2 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 2)
            .unwrap_or_default();
        assert!(!m0.monthly_active_status());
        assert!(!m1.monthly_active_status());
        assert!(!m2.monthly_active_status());
        assert!(m0.yearly_active_status());
        assert!(!m1.yearly_active_status());
        assert!(!m2.yearly_active_status());
        assert_eq!(
            m0.first_active_during_cohort(),
            ChurnObservationMetadata_FirstActiveDuringCohort::FIRST_ACTIVE_IN_YEARLY_COHORT
        );
        assert_eq!(
            m1.first_active_during_cohort(),
            ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
        );
        assert_eq!(
            m2.first_active_during_cohort(),
            ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
        );
    }

    #[test]
    fn calculate_observation_metadata_returns_first_active_monthly() {
        let mut fixture = Fixture::default();
        fixture.active().set_value(72351747);
        fixture.set_activate_date("2022-52");
        let m0 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 0)
            .unwrap_or_default();
        let m1 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 1)
            .unwrap_or_default();
        let m2 = fixture
            .active()
            .calculate_observation_metadata(fake_now(), 2)
            .unwrap_or_default();
        assert!(m0.monthly_active_status());
        assert!(!m1.monthly_active_status());
        assert!(!m2.monthly_active_status());
        assert!(!m0.yearly_active_status());
        assert!(!m1.yearly_active_status());
        assert!(!m2.yearly_active_status());
        assert_eq!(
            m0.first_active_during_cohort(),
            ChurnObservationMetadata_FirstActiveDuringCohort::FIRST_ACTIVE_IN_MONTHLY_COHORT
        );
        assert_eq!(
            m1.first_active_during_cohort(),
            ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
        );
        assert_eq!(
            m2.first_active_during_cohort(),
            ChurnObservationMetadata_FirstActiveDuringCohort::EXISTED_OR_NOT_ACTIVE_YET
        );
    }

    #[test]
    fn calculate_observation_metadata_returns_none_misaligned_cohort_and_observation() {
        let fixture = Fixture::default();
        fixture.active().set_value(72089601);
        assert_eq!(
            fixture
                .active()
                .calculate_observation_metadata(fake_now(), 0),
            None
        );
        assert_eq!(
            fixture
                .active()
                .calculate_observation_metadata(fake_now(), 1),
            None
        );
        assert_eq!(
            fixture
                .active()
                .calculate_observation_metadata(fake_now(), 2),
            None
        );
    }

    #[test]
    fn get_first_active_week_activate_date_not_set_returns_none() {
        let fixture = Fixture::default();
        assert_eq!(fixture.active().get_first_active_week(), None);
    }

    #[test]
    fn get_first_active_week_activate_date_set_returns_expected_week() {
        let mut fixture = Fixture::default();
        fixture.set_activate_date("2021-23");
        assert_eq!(
            fixture.active().get_first_active_week(),
            Some(at(2021, 6, 7))
        );
        fixture.set_activate_date("2023-52");
        assert_eq!(
            fixture.active().get_first_active_week(),
            Some(at(2023, 12, 25))
        );
    }

    #[test]
    fn get_first_active_week_invalid_activate_date_set() {
        let mut fixture = Fixture::default();
        for date in ["2021-xx", "2023-99", "-------"] {
            fixture.set_activate_date(date);
            assert_eq!(fixture.active().get_first_active_week(), None);
        }
    }
}
