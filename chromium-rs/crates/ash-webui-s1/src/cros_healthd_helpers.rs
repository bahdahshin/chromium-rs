// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/diagnostics_ui/backend/system/cros_healthd_helpers.{h,cc}`.
//!
//! The C++ returns pointers into the response, which may be null. These return
//! `Option` references. `histograms` is the sink of the histograms that the C++
//! records with `EmitCrosHealthdProbeError` and `EmitSystemDataError`.
//!
//! `mojom::RoutineUpdate` and its union of `cros_healthd_diagnostics.mojom` have
//! no crate, so [`get_non_interactive_routine_update`] takes the union through
//! [`RoutineUpdateUnion`].

use ash_public_s2::histogram_util::{
    emit_cros_healthd_probe_error, emit_system_data_error, DataError,
};
use chromium_base::metrics::Histograms;
use chromium_mojom::chromeos::ash::services::cros_healthd::public::mojom::cros_healthd_probe::{
    BatteryInfo, BatteryResult, CpuInfo, CpuResult, MemoryInfo, MemoryResult, ProbeError,
    SystemInfo, SystemResult, TelemetryInfo,
};

/// `CheckResponse`: true if `result` is set and is not an error. An error is
/// recorded with `EmitCrosHealthdProbeError`. A missing result is logged.
fn check_response<R>(
    result: Option<&R>,
    type_name: &str,
    histograms: &Histograms,
    error_of: impl Fn(&R) -> Option<&ProbeError>,
) -> bool {
    let Some(result) = result else {
        // `LOG(ERROR)`: the response has no `type_name`.
        return false;
    };
    if let Some(error) = error_of(result) {
        emit_cros_healthd_probe_error(histograms, type_name, error.r#type);
        // `LOG(ERROR)`: the error message is not kept.
        return false;
    }
    true
}

/// `GetBatteryInfo`.
pub fn get_battery_info<'a>(
    info: &'a TelemetryInfo,
    histograms: &Histograms,
) -> Option<&'a BatteryInfo> {
    let result = info.battery_result.as_ref();
    if !check_response(result, "battery info", histograms, |result| match result {
        BatteryResult::Error(error) => Some(error),
        BatteryResult::BatteryInfo(_) => None,
    }) {
        return None;
    }
    match result {
        Some(BatteryResult::BatteryInfo(battery_info)) => battery_info.as_ref(),
        _ => None,
    }
}

/// `GetCpuInfo`. A missing or failed result is recorded as `kNoData` in the
/// system data error histogram.
pub fn get_cpu_info<'a>(info: &'a TelemetryInfo, histograms: &Histograms) -> Option<&'a CpuInfo> {
    let result = info.cpu_result.as_ref();
    if !check_response(result, "cpu info", histograms, |result| match result {
        CpuResult::Error(error) => Some(error),
        CpuResult::CpuInfo(_) => None,
    }) {
        emit_system_data_error(histograms, DataError::NoData);
        return None;
    }
    match result {
        Some(CpuResult::CpuInfo(cpu_info)) => Some(cpu_info),
        _ => None,
    }
}

/// `GetMemoryInfo`.
pub fn get_memory_info<'a>(
    info: &'a TelemetryInfo,
    histograms: &Histograms,
) -> Option<&'a MemoryInfo> {
    let result = info.memory_result.as_ref();
    if !check_response(result, "memory info", histograms, |result| match result {
        MemoryResult::Error(error) => Some(error),
        MemoryResult::MemoryInfo(_) => None,
    }) {
        return None;
    }
    match result {
        Some(MemoryResult::MemoryInfo(memory_info)) => Some(memory_info),
        _ => None,
    }
}

/// `GetSystemInfo`. A missing or failed result is recorded as `kNoData` in the
/// system data error histogram.
pub fn get_system_info<'a>(
    info: &'a TelemetryInfo,
    histograms: &Histograms,
) -> Option<&'a SystemInfo> {
    let result = info.system_result.as_ref();
    if !check_response(result, "system info", histograms, |result| match result {
        SystemResult::Error(error) => Some(error),
        SystemResult::SystemInfo(_) => None,
    }) {
        emit_system_data_error(histograms, DataError::NoData);
        return None;
    }
    match result {
        Some(SystemResult::SystemInfo(system_info)) => Some(system_info),
        _ => None,
    }
}

/// The tag of a `RoutineUpdateUnion`, with the non-interactive update it holds.
/// The update is `None` when the union's pointer is null.
pub enum RoutineUpdateUnionTag<'a, N> {
    /// `kInteractiveUpdate`.
    Interactive,
    /// `kNoninteractiveUpdate`.
    NonInteractive(Option<&'a N>),
}

/// `mojom::RoutineUpdateUnion`.
pub trait RoutineUpdateUnion {
    /// `mojom::NonInteractiveRoutineUpdate`.
    type NonInteractiveUpdate;

    /// `which()` with the payload of the chosen member.
    fn tag(&self) -> RoutineUpdateUnionTag<'_, Self::NonInteractiveUpdate>;
}

/// `GetNonInteractiveRoutineUpdate`: the non-interactive update of `update`,
/// or `None` for an interactive one.
pub fn get_non_interactive_routine_update<U: RoutineUpdateUnion>(
    routine_update_union: &U,
) -> Option<&U::NonInteractiveUpdate> {
    match routine_update_union.tag() {
        RoutineUpdateUnionTag::Interactive => None,
        RoutineUpdateUnionTag::NonInteractive(update) => update,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::chromeos::ash::services::cros_healthd::public::mojom::cros_healthd_probe::ErrorType;

    fn error(error_type: ErrorType) -> ProbeError {
        ProbeError {
            r#type: error_type,
            msg: "failed".to_owned(),
        }
    }

    #[test]
    fn missing_results_are_none_and_record_no_data_for_cpu_and_system() {
        let histograms = Histograms::default();
        let info = TelemetryInfo::default();
        assert!(get_battery_info(&info, &histograms).is_none());
        assert!(get_cpu_info(&info, &histograms).is_none());
        assert!(get_memory_info(&info, &histograms).is_none());
        assert!(get_system_info(&info, &histograms).is_none());
        // Only the cpu and the system info record the data error.
        assert_eq!(2, histograms.total("ChromeOS.DiagnosticsUi.Error.System"));
        assert_eq!(
            2,
            histograms.count(
                "ChromeOS.DiagnosticsUi.Error.System",
                DataError::NoData as i64
            )
        );
    }

    #[test]
    fn present_results_are_returned() {
        let histograms = Histograms::default();
        let info = TelemetryInfo {
            battery_result: Some(BatteryResult::BatteryInfo(Some(BatteryInfo::default()))),
            cpu_result: Some(CpuResult::CpuInfo(CpuInfo::default())),
            memory_result: Some(MemoryResult::MemoryInfo(MemoryInfo::default())),
            system_result: Some(SystemResult::SystemInfo(SystemInfo::default())),
            ..TelemetryInfo::default()
        };
        assert!(get_battery_info(&info, &histograms).is_some());
        assert!(get_cpu_info(&info, &histograms).is_some());
        assert!(get_memory_info(&info, &histograms).is_some());
        assert!(get_system_info(&info, &histograms).is_some());
        assert_eq!(0, histograms.total("ChromeOS.DiagnosticsUi.Error.System"));
    }

    #[test]
    fn an_empty_battery_payload_is_none_without_an_error() {
        let histograms = Histograms::default();
        let info = TelemetryInfo {
            battery_result: Some(BatteryResult::BatteryInfo(None)),
            ..TelemetryInfo::default()
        };
        assert!(get_battery_info(&info, &histograms).is_none());
        assert_eq!(0, histograms.total("ChromeOS.DiagnosticsUi.Error.System"));
    }

    #[test]
    fn errors_are_none_and_cpu_and_system_record_no_data() {
        let histograms = Histograms::default();
        let info = TelemetryInfo {
            battery_result: Some(BatteryResult::Error(error(ErrorType::kParseError))),
            cpu_result: Some(CpuResult::Error(error(ErrorType::kFileReadError))),
            memory_result: Some(MemoryResult::Error(error(ErrorType::kUnknown))),
            system_result: Some(SystemResult::Error(error(ErrorType::kServiceUnavailable))),
            ..TelemetryInfo::default()
        };
        assert!(get_battery_info(&info, &histograms).is_none());
        assert!(get_memory_info(&info, &histograms).is_none());
        assert!(get_cpu_info(&info, &histograms).is_none());
        assert!(get_system_info(&info, &histograms).is_none());
        assert_eq!(2, histograms.total("ChromeOS.DiagnosticsUi.Error.System"));
    }

    struct FakeUnion(Option<u32>);

    impl RoutineUpdateUnion for FakeUnion {
        type NonInteractiveUpdate = u32;

        fn tag(&self) -> RoutineUpdateUnionTag<'_, u32> {
            match &self.0 {
                Some(update) => RoutineUpdateUnionTag::NonInteractive(Some(update)),
                None => RoutineUpdateUnionTag::Interactive,
            }
        }
    }

    #[test]
    fn routine_update_is_the_non_interactive_payload() {
        let non_interactive = FakeUnion(Some(7));
        assert_eq!(
            Some(&7),
            get_non_interactive_routine_update(&non_interactive)
        );
        let interactive = FakeUnion(None);
        assert_eq!(None, get_non_interactive_routine_update(&interactive));
    }
}
