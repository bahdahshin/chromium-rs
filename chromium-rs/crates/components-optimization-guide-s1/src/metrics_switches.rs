// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_switches.h` and `metrics_switches.cc`.
//!
//! `base::CommandLine::ForCurrentProcess()` does not exist here, so the functions
//! that read or write the process command line take the command line as a
//! parameter.

use chromium_base::command_line::CommandLine;

/// `metrics::switches`: the names of the command-line switches.
pub mod switches {
    pub const EXPORT_UMA_LOGS_TO_FILE: &str = "export-uma-logs-to-file";
    pub const EXPORT_UKM_LOGS_TO_FILE: &str = "export-ukm-logs-to-file";
    pub const FORCE_ENABLE_METRICS_REPORTING: &str = "force-enable-metrics-reporting";
    pub const FORCE_MSBB_SETTING_ON_FOR_UKM: &str = "force-msbb-setting-on-for-ukm";
    pub const METRICS_RECORDING_ONLY: &str = "metrics-recording-only";
    pub const METRICS_UPLOAD_INTERVAL_SEC: &str = "metrics-upload-interval";
    pub const RESET_VARIATION_STATE: &str = "reset-variation-state";
    pub const UKM_SERVER_URL: &str = "ukm-server-url";
    pub const UMA_INSECURE_SERVER_URL: &str = "uma-insecure-server-url";
    pub const UMA_SERVER_URL: &str = "uma-server-url";
}

/// `IsMetricsRecordingOnlyEnabled()`, for the given command line.
pub fn is_metrics_recording_only_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(switches::METRICS_RECORDING_ONLY)
}

/// `IsMetricsReportingForceEnabled()`, for the given command line.
pub fn is_metrics_reporting_force_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(switches::FORCE_ENABLE_METRICS_REPORTING)
}

/// `IsMsbbSettingForcedOnForUkm()`, for the given command line.
pub fn is_msbb_setting_forced_on_for_ukm(command_line: &CommandLine) -> bool {
    command_line.has_switch(switches::FORCE_MSBB_SETTING_ON_FOR_UKM)
}

/// `EnableMetricsRecordingOnlyForTesting(command_line)`: adds the switch when
/// it is not there yet.
pub fn enable_metrics_recording_only_for_testing(command_line: &mut CommandLine) {
    if !command_line.has_switch(switches::METRICS_RECORDING_ONLY) {
        command_line.append_switch(switches::METRICS_RECORDING_ONLY, "");
    }
}

/// `ForceEnableMetricsReportingForTesting()`, on the given command line: adds
/// the switch when it is not there yet.
pub fn force_enable_metrics_reporting_for_testing(command_line: &mut CommandLine) {
    if !command_line.has_switch(switches::FORCE_ENABLE_METRICS_REPORTING) {
        command_line.append_switch(switches::FORCE_ENABLE_METRICS_REPORTING, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_only_switch_is_added_once() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        assert!(!is_metrics_recording_only_enabled(&command_line));
        enable_metrics_recording_only_for_testing(&mut command_line);
        enable_metrics_recording_only_for_testing(&mut command_line);
        assert!(is_metrics_recording_only_enabled(&command_line));
        assert!(!is_metrics_reporting_force_enabled(&command_line));
        assert!(!is_msbb_setting_forced_on_for_ukm(&command_line));
    }

    #[test]
    fn force_enable_switch_is_added_once() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        force_enable_metrics_reporting_for_testing(&mut command_line);
        force_enable_metrics_reporting_for_testing(&mut command_line);
        assert!(is_metrics_reporting_force_enabled(&command_line));
        assert_eq!(command_line.switches().len(), 1);
    }
}
