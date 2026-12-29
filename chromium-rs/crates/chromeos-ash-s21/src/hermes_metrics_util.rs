// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/hermes_metrics_util.{h,cc}`.
//!
//! The `UmaHistogram*` calls go to the histograms of this thread, see
//! `chromeos_ash_s8::uma`.

use chromeos_ash_s2::hermes_response_status::{HermesResponseStatus, HERMES_USER_ERROR_CODES};
use chromeos_ash_s8::uma::{histograms, uma_histogram_enumeration};
use chromium_base::time::TimeDelta;
use net_base_s6::dbus_result::DBusResult;

/// Logs the result of installing a profile with a QR code.
pub fn log_install_via_qr_code_result(
    status: HermesResponseStatus,
    dbus_result: DBusResult,
    is_initial_install: bool,
) {
    uma_histogram_enumeration(
        "Network.Cellular.ESim.InstallViaQrCode.Result",
        status as i64,
    );
    if is_initial_install {
        uma_histogram_enumeration(
            "Network.Cellular.ESim.InstallViaQrCode.Result.InitialAttempt",
            status as i64,
        );
    } else {
        uma_histogram_enumeration(
            "Network.Cellular.ESim.InstallViaQrCode.Result.Retry",
            status as i64,
        );
    }
    if status == HermesResponseStatus::ErrorUnknownResponse {
        uma_histogram_enumeration(
            "Network.Cellular.ESim.InstallViaQrCode.DBusResult",
            dbus_result.as_sample(),
        );
    }
    if status == HermesResponseStatus::Success || !HERMES_USER_ERROR_CODES.contains(&status) {
        uma_histogram_enumeration(
            "Network.Cellular.ESim.Installation.NonUserErrorSuccessRate",
            status as i64,
        );
    }
}

/// Logs the result of installing a pending profile.
pub fn log_install_pending_profile_result(status: HermesResponseStatus) {
    uma_histogram_enumeration(
        "Network.Cellular.ESim.InstallPendingProfile.Result",
        status as i64,
    );
}

/// Logs the result of enabling a profile.
pub fn log_enable_profile_result(status: HermesResponseStatus) {
    uma_histogram_enumeration("Network.Cellular.ESim.EnableProfile.Result", status as i64);
}

/// Logs the result of disabling a profile.
pub fn log_disable_profile_result(status: HermesResponseStatus) {
    uma_histogram_enumeration("Network.Cellular.ESim.DisableProfile.Result", status as i64);
}

/// Logs the result of uninstalling a profile.
pub fn log_uninstall_profile_result(status: HermesResponseStatus) {
    uma_histogram_enumeration(
        "Network.Cellular.ESim.UninstallProfile.Result",
        status as i64,
    );
}

/// `UMA_HISTOGRAM_LONG_TIMES`: the latency is recorded in milliseconds.
pub fn log_refresh_installed_profiles_latency(call_latency: TimeDelta) {
    histograms().record(
        "Network.Cellular.ESim.RefreshInstalledProfilesLatency",
        call_latency.in_millis(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s8::uma::{histograms, set_histograms};
    use chromium_base::metrics::Histograms;

    /// Runs `f` with fresh histograms and returns them.
    fn record_with(f: impl FnOnce()) -> Histograms {
        let previous = set_histograms(Histograms::default());
        f();
        let current = histograms();
        set_histograms(previous);
        current
    }

    #[test]
    fn qr_code_result_initial_success() {
        let h = record_with(|| {
            log_install_via_qr_code_result(HermesResponseStatus::Success, DBusResult::Success, true)
        });
        assert_eq!(h.total("Network.Cellular.ESim.InstallViaQrCode.Result"), 1);
        assert_eq!(
            h.count(
                "Network.Cellular.ESim.InstallViaQrCode.Result.InitialAttempt",
                0
            ),
            1
        );
        assert_eq!(
            h.total("Network.Cellular.ESim.InstallViaQrCode.Result.Retry"),
            0
        );
        assert_eq!(
            h.total("Network.Cellular.ESim.InstallViaQrCode.DBusResult"),
            0
        );
        assert_eq!(
            h.total("Network.Cellular.ESim.Installation.NonUserErrorSuccessRate"),
            1
        );
    }

    #[test]
    fn qr_code_result_unknown_response_records_dbus_result() {
        let h = record_with(|| {
            log_install_via_qr_code_result(
                HermesResponseStatus::ErrorUnknownResponse,
                DBusResult::ErrorNoReply,
                false,
            )
        });
        assert_eq!(
            h.count(
                "Network.Cellular.ESim.InstallViaQrCode.DBusResult",
                DBusResult::ErrorNoReply.as_sample()
            ),
            1
        );
        assert_eq!(
            h.total("Network.Cellular.ESim.InstallViaQrCode.Result.Retry"),
            1
        );
    }

    #[test]
    fn qr_code_user_error_is_not_in_non_user_error_rate() {
        let h = record_with(|| {
            log_install_via_qr_code_result(
                HermesResponseStatus::ErrorAlreadyEnabled,
                DBusResult::Success,
                true,
            )
        });
        assert_eq!(
            h.total("Network.Cellular.ESim.Installation.NonUserErrorSuccessRate"),
            0
        );
    }

    #[test]
    fn single_result_histograms() {
        let h = record_with(|| {
            log_install_pending_profile_result(HermesResponseStatus::ErrorPendingProfile);
            log_enable_profile_result(HermesResponseStatus::ErrorWrongState);
            log_disable_profile_result(HermesResponseStatus::ErrorUnknown);
            log_uninstall_profile_result(HermesResponseStatus::Success);
        });
        assert_eq!(
            h.count(
                "Network.Cellular.ESim.InstallPendingProfile.Result",
                HermesResponseStatus::ErrorPendingProfile as i64
            ),
            1
        );
        assert_eq!(
            h.count(
                "Network.Cellular.ESim.EnableProfile.Result",
                HermesResponseStatus::ErrorWrongState as i64
            ),
            1
        );
        assert_eq!(
            h.count(
                "Network.Cellular.ESim.DisableProfile.Result",
                HermesResponseStatus::ErrorUnknown as i64
            ),
            1
        );
        assert_eq!(
            h.count("Network.Cellular.ESim.UninstallProfile.Result", 0),
            1
        );
    }

    #[test]
    fn refresh_latency_is_in_milliseconds() {
        let h = record_with(|| {
            log_refresh_installed_profiles_latency(TimeDelta::from_millis(250));
        });
        assert_eq!(
            h.samples("Network.Cellular.ESim.RefreshInstalledProfilesLatency"),
            vec![250]
        );
    }
}
