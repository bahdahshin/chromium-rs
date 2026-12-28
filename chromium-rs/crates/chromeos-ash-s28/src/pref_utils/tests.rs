// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the report pref utilities, ported from `pref_utils_unittest.cc`. The
//! C++ fixture registers the prefs with `ReportController::RegisterPrefs`. Here
//! [`register_prefs`] registers the same prefs. `base::Time::FromUTCString` is the
//! fake [`FakeParser`], which reads only the `YYYY-MM-DD` dates of the tests.

use chromeos_ash_s12::time_utils::{from_utc_exploded, Exploded};
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use chromium_base::value::Value;
use components_history_s1::fresnel_pref_names::{
    DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
    DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
    DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP,
    DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP,
    DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;

use super::*;
use crate::object_test_support::make_local_state;

/// The fake of `base::Time::FromUTCString`: a `YYYY-MM-DD` date at midnight UTC.
struct FakeParser;

impl UtcTimeParser for FakeParser {
    fn parse_utc_string(&self, text: &str) -> Option<Time> {
        let mut parts = text.split('-');
        let year = parts.next()?.parse::<i32>().ok()?;
        let month = parts.next()?.parse::<i32>().ok()?;
        let day = parts.next()?.parse::<i32>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        from_utc_exploded(&Exploded {
            year,
            month,
            day_of_week: 0,
            day_of_month: day,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        })
    }
}

/// `FakeParser` for a date of the tests, which must parse.
fn utc(text: &str) -> Time {
    FakeParser
        .parse_utc_string(text)
        .expect("the dates of the tests parse")
}

/// `ReportController::RegisterPrefs`, for the prefs of the pref utilities.
fn register_prefs(registry: &PrefRegistry) {
    let epoch = Value::String(Time::UNIX_EPOCH.since_origin().in_micros().to_string());
    for name in [
        DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP,
        DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP,
        DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
        DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
    ] {
        registry.register_preference(
            name,
            epoch.clone(),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
    }
    registry.register_preference(
        DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    for name in [
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
    ] {
        registry.register_preference(
            name,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }
}

fn local_state() -> std::rc::Rc<PrefService> {
    make_local_state(register_prefs)
}

fn status(use_case: PrivateComputingUseCase, last_ping_date: &str) -> ActiveStatus {
    ActiveStatus {
        use_case,
        last_ping_date: Some(last_ping_date.to_owned()),
        ..Default::default()
    }
}

#[test]
fn restores_preserved_file() {
    // A sample response with active statuses.
    let response = GetStatusResponse {
        active_status: vec![
            status(PrivateComputingUseCase::CrosFresnelDaily, "2023-05-01"),
            status(
                PrivateComputingUseCase::CrosFresnel28DayActive,
                "2023-04-01",
            ),
        ],
    };

    let local_state = local_state();
    let histograms = Histograms::default();
    restore_local_state_with_preserved_file(&local_state, &response, &FakeParser, &histograms);

    // The local state is updated from the preserved file.
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP),
        utc("2023-05-01")
    );
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP),
        utc("2023-04-01")
    );
    assert_eq!(histograms.samples(HISTOGRAM_PRESERVED_FILE_READ), vec![1]);
}

#[test]
fn restores_invalid_preserved_file() {
    // The statuses of the epoch, and a cohort status with the churn value 0.
    let response = GetStatusResponse {
        active_status: vec![
            status(PrivateComputingUseCase::CrosFresnelDaily, "1970-01-01"),
            status(
                PrivateComputingUseCase::CrosFresnel28DayActive,
                "1970-01-01",
            ),
            ActiveStatus {
                churn_active_status: Some(0),
                ..status(
                    PrivateComputingUseCase::CrosFresnelChurnMonthlyCohort,
                    "1970-01-01",
                )
            },
        ],
    };

    let local_state = local_state();
    restore_local_state_with_preserved_file(
        &local_state,
        &response,
        &FakeParser,
        &Histograms::default(),
    );

    // The local state keeps its registered values, since the epoch is the default.
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP),
        Time::UNIX_EPOCH
    );
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP),
        Time::UNIX_EPOCH
    );
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP),
        Time::UNIX_EPOCH
    );
    assert_eq!(
        local_state.get_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS),
        0
    );
}

/// The date is read up to its first NUL byte, as `c_str()` gives it.
#[test]
fn restores_last_ping_date_up_to_nul() {
    let response = GetStatusResponse {
        active_status: vec![status(
            PrivateComputingUseCase::CrosFresnelDaily,
            "2023-05-01\0INVALID",
        )],
    };

    let local_state = local_state();
    restore_local_state_with_preserved_file(
        &local_state,
        &response,
        &FakeParser,
        &Histograms::default(),
    );

    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP),
        utc("2023-05-01")
    );
}

#[test]
fn restores_invalid_last_ping_date() {
    let response = GetStatusResponse {
        active_status: vec![status(
            PrivateComputingUseCase::CrosFresnelDaily,
            "INVALID_TS_STRING",
        )],
    };

    let local_state = local_state();
    let histograms = Histograms::default();
    restore_local_state_with_preserved_file(&local_state, &response, &FakeParser, &histograms);

    // The local state keeps its registered value, since the date does not parse.
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP),
        Time::UNIX_EPOCH
    );
    assert_eq!(histograms.samples(HISTOGRAM_PRESERVED_FILE_READ), vec![0]);
}

#[test]
fn creates_preserved_file_contents() {
    let local_state = local_state();
    // A sample PrefService with stored values.
    local_state.set_time(
        DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP,
        utc("2023-05-01"),
    );
    local_state.set_time(
        DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP,
        utc("2023-04-01"),
    );
    // Normally the churn cohort and the observation have the same last ping dates.
    // This is the odd case in which the observation is in the same month.
    local_state.set_time(
        DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
        utc("2023-03-01"),
    );
    local_state.set_time(
        DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
        utc("2023-03-01"),
    );
    local_state.set_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS, 1);
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        true,
    );
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        true,
    );
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
        true,
    );

    let save_request = create_preserved_file_contents(&local_state);

    // Active status stored for: 1DA, 28DA, churn cohort, and churn observation.
    let statuses = &save_request.active_status;
    assert_eq!(statuses.len(), 4);
    assert_eq!(
        statuses[0].use_case,
        PrivateComputingUseCase::CrosFresnelDaily
    );
    assert_eq!(
        statuses[0].last_ping_date.as_deref(),
        Some("2023-05-01 00:00:00.000 GMT")
    );
    assert_eq!(
        statuses[1].use_case,
        PrivateComputingUseCase::CrosFresnel28DayActive
    );
    assert_eq!(
        statuses[1].last_ping_date.as_deref(),
        Some("2023-04-01 00:00:00.000 GMT")
    );
    assert_eq!(
        statuses[2].use_case,
        PrivateComputingUseCase::CrosFresnelChurnMonthlyCohort
    );
    assert_eq!(
        statuses[2].last_ping_date.as_deref(),
        Some("2023-03-01 00:00:00.000 GMT")
    );
    assert_eq!(statuses[2].churn_active_status, Some(1));
    assert_eq!(
        statuses[3].use_case,
        PrivateComputingUseCase::CrosFresnelChurnMonthlyObservation
    );
    assert_eq!(
        statuses[3].period_status,
        Some(ChurnObservationStatus {
            is_active_current_period_minus_0: true,
            is_active_current_period_minus_1: true,
            is_active_current_period_minus_2: true,
        })
    );
}

#[test]
fn creates_contents_for_unsynced_cohort_and_observation() {
    let local_state = local_state();
    // The odd case in which the cohort and the observation have different dates.
    local_state.set_time(
        DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
        utc("2023-03-01"),
    );
    local_state.set_time(
        DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
        utc("2023-02-01"),
    );
    local_state.set_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS, 1);
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        true,
    );
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        true,
    );
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
        true,
    );

    let save_request = create_preserved_file_contents(&local_state);

    // Only the churn cohort is stored. The observation is out of sync with it.
    let statuses = &save_request.active_status;
    assert_eq!(statuses.len(), 1);
    assert_eq!(
        statuses[0].use_case,
        PrivateComputingUseCase::CrosFresnelChurnMonthlyCohort
    );
    assert_eq!(
        statuses[0].last_ping_date.as_deref(),
        Some("2023-03-01 00:00:00.000 GMT")
    );
    assert_eq!(statuses[0].churn_active_status, Some(1));
}
