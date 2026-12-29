// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/factory_ping_embargo_check.{h,cc}`.
//!
//! The C++ reads `base::Time::Now()`, which is passed in here as a [`Clock`].
//! Parsing the UTC date is `base::Time::FromUTCString`, which the C++ does
//! with NSPR's `PR_ParseTimeString`; it is the trait [`UtcTimeParser`] here.

use chromeos_ash_s15::statistics_provider::StatisticsProvider;
use chromeos_ash_s8::uma::uma_histogram_enumeration;
use chromium_base::time::{Clock, Time, TimeDelta};

/// `kEmbargoEndDateGarbageDateThreshold`: a date this far in the future is
/// ignored.
pub const EMBARGO_END_DATE_GARBAGE_DATE_THRESHOLD: TimeDelta = TimeDelta::from_days(14);

/// `FactoryPingEmbargoState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactoryPingEmbargoState {
    /// There is no correctly formatted factory ping embargo end date value in
    /// VPD.
    MissingOrMalformed,
    /// There is a correctly formatted factory ping embargo end date value in VPD
    /// which is too far in the future (indicating that the time source used in
    /// the factory to write the embargo end date was not based on a not
    /// synchronized clock).
    Invalid,
    /// The embargo period has not passed yet.
    NotPassed,
    /// The embargo period has passed.
    Passed,
}

/// The values of the `EndDateValidity` histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EndDateValidityHistogramValue {
    Malformed = 0,
    Invalid = 1,
    Valid = 2,
}

/// `base::Time::FromUTCString`.
pub trait UtcTimeParser {
    /// Parses `text` as a UTC date and time. `None` when it is not one.
    fn parse_utc_string(&self, text: &str) -> Option<Time>;
}

/// `RecordEndDateValidity`: nothing is recorded without a prefix.
fn record_end_date_validity(uma_prefix: Option<&str>, value: EndDateValidityHistogramValue) {
    if let Some(uma_prefix) = uma_prefix {
        uma_histogram_enumeration(&format!("{uma_prefix}.EndDateValidity"), value as i64);
    }
}

/// `GetPingEmbargoState`: the state of the embargo that `key_name` gives in the
/// machine statistics.
pub fn get_ping_embargo_state(
    statistics_provider: &dyn StatisticsProvider,
    parser: &dyn UtcTimeParser,
    clock: &dyn Clock,
    key_name: &str,
    uma_prefix: Option<&str>,
) -> FactoryPingEmbargoState {
    let Some(ping_embargo_end_date) = statistics_provider.get_machine_statistic(key_name) else {
        return FactoryPingEmbargoState::MissingOrMalformed;
    };
    let Some(parsed_time) = parser.parse_utc_string(ping_embargo_end_date) else {
        chromeos_ash_s1::pa_log!(Error, "{key_name} exists but cannot be parsed.");
        record_end_date_validity(uma_prefix, EndDateValidityHistogramValue::Malformed);
        return FactoryPingEmbargoState::MissingOrMalformed;
    };
    let now = clock.now();
    if parsed_time - now >= EMBARGO_END_DATE_GARBAGE_DATE_THRESHOLD {
        // If the date is more than this many days in the future, ignore it.
        // Because it indicates that the device is not connected to an NTP server
        // in the factory, and its internal clock could be off when the date is
        // written.
        record_end_date_validity(uma_prefix, EndDateValidityHistogramValue::Invalid);
        return FactoryPingEmbargoState::Invalid;
    }
    record_end_date_validity(uma_prefix, EndDateValidityHistogramValue::Valid);
    if now > parsed_time {
        FactoryPingEmbargoState::Passed
    } else {
        FactoryPingEmbargoState::NotPassed
    }
}

/// `GetRlzPingEmbargoState`: the RLZ ping embargo, without a histogram.
pub fn get_rlz_ping_embargo_state(
    statistics_provider: &dyn StatisticsProvider,
    parser: &dyn UtcTimeParser,
    clock: &dyn Clock,
) -> FactoryPingEmbargoState {
    get_ping_embargo_state(
        statistics_provider,
        parser,
        clock,
        chromeos_ash_s15::statistics_provider::RLZ_EMBARGO_END_DATE_KEY,
        None,
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use chromeos_ash_s15::statistics_provider::{
        FlagValue, LoadingState, StatisticsProvider, VpdStatus, RLZ_EMBARGO_END_DATE_KEY,
    };
    use chromium_base::time::{Clock, TestClock, Time, TimeDelta};

    use super::*;

    /// 2018-01-22 12:00:00 UTC, the time of the tests.
    const NOW_SECS: i64 = 1_516_622_400;

    /// `FakeStatisticsProvider`: the machine statistics are the values that a test
    /// sets.
    #[derive(Default)]
    struct FakeStatisticsProvider {
        statistics: HashMap<String, String>,
    }

    impl FakeStatisticsProvider {
        fn set_machine_statistic(&mut self, name: &str, value: &str) {
            self.statistics.insert(name.to_owned(), value.to_owned());
        }
    }

    impl StatisticsProvider for FakeStatisticsProvider {
        fn start_loading_machine_statistics(&self, _load_oem_manifest: bool) {}

        fn schedule_on_machine_statistics_loaded(&self, callback: Box<dyn FnOnce()>) {
            callback();
        }

        fn get_machine_statistic(&self, name: &str) -> Option<&str> {
            self.statistics.get(name).map(String::as_str)
        }

        fn get_machine_flag(&self, _name: &str) -> FlagValue {
            FlagValue::Unset
        }

        fn shutdown(&self) {}

        fn is_running_on_vm(&self) -> bool {
            false
        }

        fn is_cros_debug_mode(&self) -> bool {
            false
        }

        fn get_vpd_status(&self) -> VpdStatus {
            VpdStatus::Unknown
        }

        fn get_loading_state(&self) -> LoadingState {
            LoadingState::Finished
        }

        fn get_updated_hardware_class(&self) -> Option<String> {
            None
        }
    }

    /// Days since 1970-01-01 of a civil date, for the proleptic Gregorian
    /// calendar.
    fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let year = if month <= 2 { year - 1 } else { year };
        let era = if year >= 0 { year } else { year - 399 } / 400;
        let year_of_era = year - era * 400;
        let month_from_march = (month + 9) % 12;
        let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The civil date of `days` since 1970-01-01.
    fn civil_from_days(days: i64) -> (i64, i64, i64) {
        let days = days + 719_468;
        let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
        let day_of_era = days - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let year = year_of_era + era * 400;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
        let month = if month_from_march < 10 {
            month_from_march + 3
        } else {
            month_from_march - 9
        };
        (if month <= 2 { year + 1 } else { year }, month, day)
    }

    /// The date that is `days_offset` days from the time of the tests, as
    /// `YYYY-MM-DD`, as the C++ `GenerateEmbargoEndDate` writes it.
    fn generate_embargo_end_date(days_offset: i64) -> String {
        let days = (NOW_SECS + days_offset * 86_400).div_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        format!("{year:04}-{month:02}-{day:02}")
    }

    /// Parses `YYYY-MM-DD` as midnight UTC. Any other text is rejected.
    struct DateParser;

    impl UtcTimeParser for DateParser {
        fn parse_utc_string(&self, text: &str) -> Option<Time> {
            let mut parts = text.split('-');
            let year: i64 = parts.next()?.parse().ok()?;
            let month: i64 = parts.next()?.parse().ok()?;
            let day: i64 = parts.next()?.parse().ok()?;
            if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
                return None;
            }
            let secs = days_from_civil(year, month, day) * 86_400;
            Some(Time::from_time_t(secs))
        }
    }

    fn clock() -> TestClock {
        let clock = TestClock::default();
        clock.set_now(Time::from_time_t(NOW_SECS));
        clock
    }

    fn state(statistics: &FakeStatisticsProvider) -> FactoryPingEmbargoState {
        let clock = clock();
        get_rlz_ping_embargo_state(statistics, &DateParser, &clock as &dyn Clock)
    }

    #[test]
    fn no_value() {
        let statistics = FakeStatisticsProvider::default();
        assert_eq!(
            state(&statistics),
            FactoryPingEmbargoState::MissingOrMalformed
        );
    }

    #[test]
    fn malformed_value() {
        let mut statistics = FakeStatisticsProvider::default();
        statistics.set_machine_statistic(RLZ_EMBARGO_END_DATE_KEY, "blabla");
        assert_eq!(
            state(&statistics),
            FactoryPingEmbargoState::MissingOrMalformed
        );
    }

    /// The end date is too far in the future to be plausible.
    #[test]
    fn invalid_value() {
        let mut statistics = FakeStatisticsProvider::default();
        statistics.set_machine_statistic(RLZ_EMBARGO_END_DATE_KEY, &generate_embargo_end_date(15));
        assert_eq!(state(&statistics), FactoryPingEmbargoState::Invalid);
    }

    /// The current time is before a valid and plausible end date.
    #[test]
    fn embargo_not_passed() {
        let mut statistics = FakeStatisticsProvider::default();
        statistics.set_machine_statistic(RLZ_EMBARGO_END_DATE_KEY, &generate_embargo_end_date(1));
        assert_eq!(state(&statistics), FactoryPingEmbargoState::NotPassed);
    }

    /// The current time is after a valid and plausible end date.
    #[test]
    fn embargo_passed() {
        let mut statistics = FakeStatisticsProvider::default();
        statistics.set_machine_statistic(RLZ_EMBARGO_END_DATE_KEY, &generate_embargo_end_date(-1));
        assert_eq!(state(&statistics), FactoryPingEmbargoState::Passed);
    }

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(civil_from_days(days_from_civil(2018, 1, 22)), (2018, 1, 22));
        assert_eq!(civil_from_days(days_from_civil(2000, 2, 29)), (2000, 2, 29));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        // The embargo date of one day after the test time.
        assert_eq!(generate_embargo_end_date(1), "2018-01-23");
        assert_eq!(TimeDelta::from_days(1).in_secs_floored(), 86_400);
    }
}
