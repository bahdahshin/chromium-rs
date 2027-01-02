// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/diagnostics_ui/backend/common/histogram_util.h` and `.cc`.
//!
//! Each function records what the C++ `base::UmaHistogram*` call records, on the
//! [`Histograms`] it is given. The C++ functions write to the process-wide
//! histogram recorder; here the recorder is passed in.
//!
//! Times are recorded in milliseconds, as `UmaHistogramLongTimes100` does.
//! Enums are recorded as their numeric values.
//!
//! The C++ `LOG(WARNING)` of `EmitCrosHealthdProbeError` is not ported.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::chromeos::ash::services::cros_healthd::public::mojom::cros_healthd_probe::ErrorType;

use crate::mojom_enums::{RoutineType, StandardRoutineResult};
use crate::routine_properties::get_routine_metric_name;

/// `metrics::DataError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DataError {
    /// Null or nullptr value.
    NoData = 0,
    /// For numeric values that are NaN.
    NotANumber = 1,
    /// Expectation about data not met. Ex. routing prefix is between zero and
    /// thirty-two.
    ExpectationNotMet = 2,
}

/// `DataError::kMaxValue`.
pub const DATA_ERROR_MAX_VALUE: DataError = DataError::ExpectationNotMet;

const PROBE_ERROR_METRIC_BATTERY_INFO_SOURCE: &str =
    "ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.BatteryInfo";
const PROBE_ERROR_METRIC_CPU_INFO_SOURCE: &str =
    "ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.CpuInfo";
const PROBE_ERROR_METRIC_MEMORY_INFO_SOURCE: &str =
    "ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.MemoryInfo";
const PROBE_ERROR_METRIC_SYSTEM_INFO_SOURCE: &str =
    "ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.SystemInfo";

/// `GetMetricNameForSourceType`. Returns the empty string for a source type that
/// has no metric.
fn get_metric_name_for_source_type(source_type: &str) -> &'static str {
    match source_type {
        "battery info" => PROBE_ERROR_METRIC_BATTERY_INFO_SOURCE,
        "cpu info" => PROBE_ERROR_METRIC_CPU_INFO_SOURCE,
        "memory info" => PROBE_ERROR_METRIC_MEMORY_INFO_SOURCE,
        "system info" => PROBE_ERROR_METRIC_SYSTEM_INFO_SOURCE,
        _ => "",
    }
}

/// `EmitAppOpenDuration`.
pub fn emit_app_open_duration(histograms: &Histograms, time_elapsed: TimeDelta) {
    histograms.record(
        "ChromeOS.DiagnosticsUi.OpenDuration",
        time_elapsed.in_millis(),
    );
}

/// `EmitMemoryRoutineDuration`.
pub fn emit_memory_routine_duration(histograms: &Histograms, memory_routine_duration: TimeDelta) {
    histograms.record(
        "ChromeOS.DiagnosticsUi.MemoryRoutineDuration",
        memory_routine_duration.in_millis(),
    );
}

/// `EmitRoutineRunCount`.
pub fn emit_routine_run_count(histograms: &Histograms, routine_count: u16) {
    histograms.record(
        "ChromeOS.DiagnosticsUi.RoutineCount",
        i64::from(routine_count),
    );
}

/// `EmitRoutineResult`.
pub fn emit_routine_result(
    histograms: &Histograms,
    routine_type: RoutineType,
    result: StandardRoutineResult,
) {
    let name = format!(
        "ChromeOS.DiagnosticsUi.{}",
        get_routine_metric_name(routine_type)
    );
    histograms.record(&name, result as i64);
}

/// `EmitSystemDataError`.
pub fn emit_system_data_error(histograms: &Histograms, error: DataError) {
    histograms.record("ChromeOS.DiagnosticsUi.Error.System", error as i64);
}

/// `EmitBatteryDataError`.
pub fn emit_battery_data_error(histograms: &Histograms, error: DataError) {
    histograms.record("ChromeOS.DiagnosticsUi.Error.Battery", error as i64);
}

/// `EmitNetworkDataError`.
pub fn emit_network_data_error(histograms: &Histograms, error: DataError) {
    histograms.record("ChromeOS.DiagnosticsUi.Error.Network", error as i64);
}

/// `EmitCrosHealthdProbeError`. Records nothing for a source type that has no
/// metric.
pub fn emit_cros_healthd_probe_error(
    histograms: &Histograms,
    source_type: &str,
    error_type: ErrorType,
) {
    let metric_name = get_metric_name_for_source_type(source_type);
    if metric_name.is_empty() {
        return;
    }
    histograms.record(metric_name, error_type as i64);
}

/// `EmitKeyboardTesterRoutineDuration`.
pub fn emit_keyboard_tester_routine_duration(
    histograms: &Histograms,
    keyboard_tester_routine_duration: TimeDelta,
) {
    histograms.record(
        "ChromeOS.DiagnosticsUi.KeyboardTesterRoutineDuration",
        keyboard_tester_routine_duration.in_millis(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_durations_in_milliseconds() {
        let histograms = Histograms::default();
        emit_app_open_duration(&histograms, TimeDelta::from_millis(1500));
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.OpenDuration"),
            vec![1500]
        );
        emit_memory_routine_duration(&histograms, TimeDelta::from_secs(2));
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.MemoryRoutineDuration"),
            vec![2000]
        );
        emit_keyboard_tester_routine_duration(&histograms, TimeDelta::from_millis(7));
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.KeyboardTesterRoutineDuration"),
            vec![7]
        );
    }

    #[test]
    fn records_routine_result_under_routine_name() {
        let histograms = Histograms::default();
        emit_routine_result(
            &histograms,
            RoutineType::kCpuCache,
            StandardRoutineResult::kTestFailed,
        );
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.CpuCacheResult"),
            vec![StandardRoutineResult::kTestFailed as i64]
        );
    }

    #[test]
    fn records_data_errors_and_counts() {
        let histograms = Histograms::default();
        emit_system_data_error(&histograms, DataError::NotANumber);
        emit_battery_data_error(&histograms, DataError::ExpectationNotMet);
        emit_network_data_error(&histograms, DataError::NoData);
        emit_routine_run_count(&histograms, 65535);
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.Error.System"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.Error.Battery"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.Error.Network"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.RoutineCount"),
            vec![65535]
        );
        assert_eq!(DATA_ERROR_MAX_VALUE, DataError::ExpectationNotMet);
    }

    #[test]
    fn probe_error_uses_metric_for_known_sources_only() {
        let histograms = Histograms::default();
        emit_cros_healthd_probe_error(&histograms, "battery info", ErrorType::kParseError);
        emit_cros_healthd_probe_error(&histograms, "cpu info", ErrorType::kUnknown);
        emit_cros_healthd_probe_error(&histograms, "memory info", ErrorType::kFileReadError);
        emit_cros_healthd_probe_error(&histograms, "system info", ErrorType::kServiceUnavailable);
        emit_cros_healthd_probe_error(&histograms, "network info", ErrorType::kParseError);
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.BatteryInfo"),
            vec![ErrorType::kParseError as i64]
        );
        assert_eq!(
            histograms.samples("ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.CpuInfo"),
            vec![ErrorType::kUnknown as i64]
        );
        assert_eq!(
            histograms.total("ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.SystemInfo"),
            1
        );
        assert_eq!(
            histograms.total("ChromeOS.DiagnosticsUi.Error.CrosHealthdProbeError.MemoryInfo"),
            1
        );
    }
}
