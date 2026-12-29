// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/utils/pref_utils.{h,cc}`.
//!
//! The preserved file keeps the active statuses over a powerwash. Its messages
//! are the `private_computing` protos of `private_computing_service.proto`, which
//! are not in the source tree, so they are defined here with the fields that this
//! file uses. `base::Time::FromUTCString` is not in any crate, so it is the
//! [`UtcTimeParser`] trait. The UMA histogram is recorded into the `Histograms`
//! that the caller passes in.

use chromeos_ash_s12::time_utils::{
    format_timestamp_to_midnight_gmt_string, get_previous_month, is_same_year_and_month,
};
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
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
use components_prefs_s2::pref_service::PrefService;

/// `Ash.Report.PreservedFileReadAndParsed`: whether the preserved file was read.
pub const HISTOGRAM_PRESERVED_FILE_READ: &str = "Ash.Report.PreservedFileReadAndParsed";

/// `private_computing::PrivateComputingUseCase`. [`Self::Unknown`] is a value that
/// this file does not know, which the C++ `default` branch handles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrivateComputingUseCase {
    #[default]
    Unknown,
    /// `CROS_FRESNEL_DAILY`.
    CrosFresnelDaily,
    /// `CROS_FRESNEL_28DAY_ACTIVE`.
    CrosFresnel28DayActive,
    /// `CROS_FRESNEL_CHURN_MONTHLY_COHORT`.
    CrosFresnelChurnMonthlyCohort,
    /// `CROS_FRESNEL_CHURN_MONTHLY_OBSERVATION`.
    CrosFresnelChurnMonthlyObservation,
}

/// `private_computing::ChurnObservationStatus`. The fields are read as false when
/// they are not set, as proto2 getters do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChurnObservationStatus {
    pub is_active_current_period_minus_0: bool,
    pub is_active_current_period_minus_1: bool,
    pub is_active_current_period_minus_2: bool,
}

/// `private_computing::ActiveStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveStatus {
    pub use_case: PrivateComputingUseCase,
    /// `last_ping_date`: the date as text, for example `2023-05-01`.
    pub last_ping_date: Option<String>,
    /// `churn_active_status`.
    pub churn_active_status: Option<i32>,
    /// `period_status`.
    pub period_status: Option<ChurnObservationStatus>,
}

/// `private_computing::GetStatusResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetStatusResponse {
    pub active_status: Vec<ActiveStatus>,
}

/// `private_computing::SaveStatusRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveStatusRequest {
    pub active_status: Vec<ActiveStatus>,
}

/// `base::Time::FromUTCString`: the time of a date in UTC, or `None` when the text
/// is not a date. Each caller supplies it.
pub trait UtcTimeParser {
    fn parse_utc_string(&self, text: &str) -> Option<Time>;
}

/// `WriteLocalStateTimestampIfValid`. The C++ condition holds for every timestamp,
/// so each timestamp is written.
fn write_local_state_timestamp_if_valid(local_state: &PrefService, pref_name: &str, ts: Time) {
    if ts != Time::UNIX_EPOCH || ts != Time::default() {
        local_state.set_time(pref_name, ts);
    }
}

/// `WriteObservationLastPingTimestampIfValid`: writes the last ping of the
/// observation, which is the cohort ping moved back to the month of the active
/// period. Nothing is written when `ts` is not valid, or when the previous month
/// cannot be computed.
fn write_observation_last_ping_timestamp_if_valid(
    local_state: &PrefService,
    pref_name: &str,
    ts: Time,
) {
    // LOG(ERROR): the observation timestamp is not valid.
    if ts == Time::UNIX_EPOCH || ts == Time::default() {
        return;
    }

    if local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0) {
        local_state.set_time(pref_name, ts);
    } else if local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1) {
        if let Some(previous) = get_previous_month(ts) {
            local_state.set_time(pref_name, previous);
        }
    } else if local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2) {
        if let Some(previous) = get_previous_month(ts).and_then(get_previous_month) {
            local_state.set_time(pref_name, previous);
        }
    }
}

/// `RestoreLocalStateWithPreservedFile`: writes the prefs from the preserved file.
/// A last ping date that does not parse, or a use case that is not known, leaves
/// that status out and makes the read fail. The result is recorded in UMA.
pub fn restore_local_state_with_preserved_file(
    local_state: &PrefService,
    response: &GetStatusResponse,
    parser: &dyn UtcTimeParser,
    histograms: &Histograms,
) {
    let mut read_success = true;
    for active_status in &response.active_status {
        // Parse and validate the ping date before attempting to restore the value.
        let mut last_ping_ts = Time::default();
        if let Some(last_ping_date) = &active_status.last_ping_date {
            // The C++ code passes `c_str()`, so the text ends at its first NUL byte.
            let text = last_ping_date.split('\0').next().unwrap_or_default();
            match parser.parse_utc_string(text) {
                Some(ts) => last_ping_ts = ts,
                None => {
                    // LOG(ERROR): failed to convert the last ping date.
                    read_success = false;
                    continue;
                }
            }
        }

        match active_status.use_case {
            PrivateComputingUseCase::CrosFresnelDaily => {
                write_local_state_timestamp_if_valid(
                    local_state,
                    DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP,
                    last_ping_ts,
                );
            }
            PrivateComputingUseCase::CrosFresnel28DayActive => {
                write_local_state_timestamp_if_valid(
                    local_state,
                    DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP,
                    last_ping_ts,
                );
            }
            PrivateComputingUseCase::CrosFresnelChurnMonthlyCohort => {
                write_local_state_timestamp_if_valid(
                    local_state,
                    DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
                    last_ping_ts,
                );
                if let Some(churn_active_status) = active_status.churn_active_status {
                    if churn_active_status != 0 {
                        local_state.set_integer(
                            DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS,
                            churn_active_status,
                        );
                    }
                }
            }
            PrivateComputingUseCase::CrosFresnelChurnMonthlyObservation => {
                if let Some(period_status) = active_status.period_status {
                    local_state.set_boolean(
                        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
                        period_status.is_active_current_period_minus_0,
                    );
                    local_state.set_boolean(
                        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
                        period_status.is_active_current_period_minus_1,
                    );
                    local_state.set_boolean(
                        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
                        period_status.is_active_current_period_minus_2,
                    );
                    let cohort_ts =
                        local_state.get_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP);
                    write_observation_last_ping_timestamp_if_valid(
                        local_state,
                        DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
                        cohort_ts,
                    );
                }
            }
            PrivateComputingUseCase::Unknown => {
                // LOG(ERROR): restoring the local state failed, as the use case is unknown.
                read_success = false;
            }
        }
    }

    histograms.record(HISTOGRAM_PRESERVED_FILE_READ, i64::from(read_success));
}

/// `CreatePreservedFileContents`: the active statuses of the local state, to keep
/// over a powerwash. A status with the default time is left out.
pub fn create_preserved_file_contents(local_state: &PrefService) -> SaveStatusRequest {
    let one_day_ts = local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP);
    let twenty_eight_day_ts =
        local_state.get_time(DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP);
    let cohort_ts = local_state.get_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP);
    let observation_ts =
        local_state.get_time(DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP);
    let churn_active_status = local_state.get_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS);
    let period_0 =
        local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0);
    let period_1 =
        local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1);
    let period_2 =
        local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2);

    let mut save_request = SaveStatusRequest::default();

    // Store 1-day-active data.
    if one_day_ts != Time::default() && one_day_ts != Time::UNIX_EPOCH {
        save_request.active_status.push(ActiveStatus {
            use_case: PrivateComputingUseCase::CrosFresnelDaily,
            last_ping_date: Some(format_timestamp_to_midnight_gmt_string(one_day_ts)),
            ..Default::default()
        });
    }

    // Store 28-day-active data.
    if twenty_eight_day_ts != Time::default() && twenty_eight_day_ts != Time::UNIX_EPOCH {
        save_request.active_status.push(ActiveStatus {
            use_case: PrivateComputingUseCase::CrosFresnel28DayActive,
            last_ping_date: Some(format_timestamp_to_midnight_gmt_string(twenty_eight_day_ts)),
            ..Default::default()
        });
    }

    // Store churn data.
    if cohort_ts != Time::default() && cohort_ts != Time::UNIX_EPOCH {
        save_request.active_status.push(ActiveStatus {
            use_case: PrivateComputingUseCase::CrosFresnelChurnMonthlyCohort,
            last_ping_date: Some(format_timestamp_to_midnight_gmt_string(cohort_ts)),
            churn_active_status: Some(churn_active_status),
            ..Default::default()
        });

        // Store the monthly observation data. It is saved only when it is in the
        // same month as the last cohort ping.
        if is_same_year_and_month(observation_ts, cohort_ts) {
            save_request.active_status.push(ActiveStatus {
                use_case: PrivateComputingUseCase::CrosFresnelChurnMonthlyObservation,
                period_status: Some(ChurnObservationStatus {
                    is_active_current_period_minus_0: period_0,
                    is_active_current_period_minus_1: period_1,
                    is_active_current_period_minus_2: period_2,
                }),
                ..Default::default()
            });
        }
    }

    save_request
}

#[cfg(test)]
mod tests;
