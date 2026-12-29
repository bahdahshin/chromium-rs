// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/oobe_config/oobe_configuration_metrics.h`
//! and `.cc`.

use std::fmt::Write as _;

use chromeos_ash_s1::logging::{LogSeverity, ScopedLogMessage};
use chromeos_ash_s8::uma::uma_histogram_enumeration;

/// `kDeleteFlexOobeConfigDBusResultMetricName`.
pub const DELETE_FLEX_OOBE_CONFIG_DBUS_RESULT_METRIC_NAME: &str =
    "OOBE.OobeConfig.DeleteFlexOobeConfig.DBusResult";

/// `DBUS_ERROR_ACCESS_DENIED` of `dbus/dbus-protocol.h`. That header is not in
/// the source tree; the value is the one the other ported crates use.
const DBUS_ERROR_ACCESS_DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
/// `DBUS_ERROR_NOT_SUPPORTED`.
const DBUS_ERROR_NOT_SUPPORTED: &str = "org.freedesktop.DBus.Error.NotSupported";
/// `DBUS_ERROR_FILE_NOT_FOUND`.
const DBUS_ERROR_FILE_NOT_FOUND: &str = "org.freedesktop.DBus.Error.FileNotFound";
/// `DBUS_ERROR_IO_ERROR`.
const DBUS_ERROR_IO_ERROR: &str = "org.freedesktop.DBus.Error.IOError";

/// `DeleteFlexOobeConfigDBusResult`. The values are recorded in a histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteFlexOobeConfigDBusResult {
    Success = 0,
    ErrorUnknown = 1,
    ErrorAccessDenied = 2,
    ErrorNotSupported = 3,
    ErrorConfigNotFound = 4,
    ErrorIOError = 5,
}

impl DeleteFlexOobeConfigDBusResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: DeleteFlexOobeConfigDBusResult =
        DeleteFlexOobeConfigDBusResult::ErrorIOError;
}

/// `RecordDeleteFlexOobeConfigDBusResult`: records `result` in the
/// `OOBE.OobeConfig.DeleteFlexOobeConfig.DBusResult` enumeration histogram of
/// the current thread (see `chromeos_ash_s8::uma`).
pub fn record_delete_flex_oobe_config_dbus_result(result: DeleteFlexOobeConfigDBusResult) {
    uma_histogram_enumeration(
        DELETE_FLEX_OOBE_CONFIG_DBUS_RESULT_METRIC_NAME,
        result as i64,
    );
}

/// `ConvertDeleteFlexOobeConfigDBusError`. An unknown error name is logged with
/// `LOG(ERROR)`, and gives `ErrorUnknown`.
pub fn convert_delete_flex_oobe_config_dbus_error(
    dbus_error_code: &str,
) -> DeleteFlexOobeConfigDBusResult {
    if dbus_error_code == DBUS_ERROR_ACCESS_DENIED {
        DeleteFlexOobeConfigDBusResult::ErrorAccessDenied
    } else if dbus_error_code == DBUS_ERROR_NOT_SUPPORTED {
        DeleteFlexOobeConfigDBusResult::ErrorNotSupported
    } else if dbus_error_code == DBUS_ERROR_FILE_NOT_FOUND {
        DeleteFlexOobeConfigDBusResult::ErrorConfigNotFound
    } else if dbus_error_code == DBUS_ERROR_IO_ERROR {
        DeleteFlexOobeConfigDBusResult::ErrorIOError
    } else {
        let mut message = ScopedLogMessage::new(file!(), line!() as i32, LogSeverity::Error);
        let _ = write!(
            message.stream(),
            "Unknown DBus error code: {}",
            dbus_error_code
        );
        DeleteFlexOobeConfigDBusResult::ErrorUnknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_maps_each_known_error() {
        assert_eq!(
            convert_delete_flex_oobe_config_dbus_error(DBUS_ERROR_ACCESS_DENIED),
            DeleteFlexOobeConfigDBusResult::ErrorAccessDenied
        );
        assert_eq!(
            convert_delete_flex_oobe_config_dbus_error(DBUS_ERROR_NOT_SUPPORTED),
            DeleteFlexOobeConfigDBusResult::ErrorNotSupported
        );
        assert_eq!(
            convert_delete_flex_oobe_config_dbus_error(DBUS_ERROR_FILE_NOT_FOUND),
            DeleteFlexOobeConfigDBusResult::ErrorConfigNotFound
        );
        assert_eq!(
            convert_delete_flex_oobe_config_dbus_error(DBUS_ERROR_IO_ERROR),
            DeleteFlexOobeConfigDBusResult::ErrorIOError
        );
    }

    #[test]
    fn convert_unknown_error_is_unknown() {
        assert_eq!(
            convert_delete_flex_oobe_config_dbus_error("org.example.Other"),
            DeleteFlexOobeConfigDBusResult::ErrorUnknown
        );
        assert_eq!(
            convert_delete_flex_oobe_config_dbus_error(""),
            DeleteFlexOobeConfigDBusResult::ErrorUnknown
        );
    }

    #[test]
    fn record_stores_sample_in_thread_histograms() {
        record_delete_flex_oobe_config_dbus_result(DeleteFlexOobeConfigDBusResult::ErrorIOError);
        let h = chromeos_ash_s8::uma::histograms();
        assert_eq!(
            h.count(DELETE_FLEX_OOBE_CONFIG_DBUS_RESULT_METRIC_NAME, 5),
            1
        );
    }
}
