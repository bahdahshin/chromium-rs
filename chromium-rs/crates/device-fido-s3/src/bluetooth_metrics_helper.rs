// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_metrics_helper.h` and `.cc`: the UMA
//! histograms of the BlueZ D-Bus calls.
//!
//! `base::Time::Now()` is the [`Clock`] that the caller passes in, and the
//! histograms are a [`Histograms`] that the caller passes in, so that tests can
//! check the samples. The error response is passed as its error name, see
//! [`crate::dbus_result::get_result`].

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};

use crate::dbus_result::{get_result, DBusResult};

/// Histograms are defined under
/// tools/metrics/histograms/metadata/bluetooth/histogramx.xml.
pub const LATENCY_METRIC: &str = "Bluetooth.BlueZ.DBus.%s.Latency";
/// See [`LATENCY_METRIC`].
pub const RESULT_METRIC: &str = "Bluetooth.BlueZ.DBus.%s.Result";

// Any new methods must be defined in the 'BlueZDBusMethodName' variant set in
// tools/metrics/histograms/metadata/bluetooth/histograms.xml.
pub const CONNECT_DEVICE_METHOD: &str = "ConnectDevice";
pub const REGISTER_PROFILE_METHOD: &str = "RegisterProfile";
pub const UNREGISTER_PROFILE_METHOD: &str = "UnregisterProfile";
pub const DISCONNECT_PROFILE_METHOD: &str = "DisconnectProfile";
pub const GET_SERVICE_RECORDS_METHOD: &str = "GetServiceRecords";

/// `base::StringPrintf(kLatencyMetric, method_name)`. The format has exactly
/// one `%s`.
fn latency_metric(method_name: &str) -> String {
    LATENCY_METRIC.replacen("%s", method_name, 1)
}

/// `base::StringPrintf(kResultMetric, method_name)`.
fn result_metric(method_name: &str) -> String {
    RESULT_METRIC.replacen("%s", method_name, 1)
}

/// `bluez::RecordSuccess()`. Records the latency since `start_time` in
/// milliseconds, like `UmaHistogramMediumTimes`, and the success.
pub fn record_success(
    histograms: &Histograms,
    clock: &dyn Clock,
    method_name: &str,
    start_time: Time,
) {
    let latency = clock.now() - start_time;
    histograms.record(&latency_metric(method_name), latency.in_millis());
    histograms.record(&result_metric(method_name), DBusResult::Success.as_sample());
}

/// `bluez::RecordFailure()`. `error_name` is the name of the error response,
/// or `None` if there is no response.
pub fn record_failure(histograms: &Histograms, method_name: &str, error_name: Option<&str>) {
    let result = get_result(error_name);
    histograms.record(&result_metric(method_name), result.as_sample());
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};

    #[test]
    fn record_success_records_latency_and_result() {
        let histograms = Histograms::default();
        let clock = TestClock::default();
        let start = clock.now();
        clock.advance(TimeDelta::from_millis(250));
        record_success(&histograms, &clock, CONNECT_DEVICE_METHOD, start);
        assert_eq!(
            vec![250],
            histograms.samples("Bluetooth.BlueZ.DBus.ConnectDevice.Latency")
        );
        assert_eq!(
            1,
            histograms.count("Bluetooth.BlueZ.DBus.ConnectDevice.Result", 0)
        );
    }

    #[test]
    fn record_failure_records_the_result_of_the_error_name() {
        let histograms = Histograms::default();
        record_failure(
            &histograms,
            GET_SERVICE_RECORDS_METHOD,
            Some("org.freedesktop.DBus.Error.NoReply"),
        );
        record_failure(&histograms, GET_SERVICE_RECORDS_METHOD, None);
        assert_eq!(
            vec![1, 7],
            histograms.samples("Bluetooth.BlueZ.DBus.GetServiceRecords.Result")
        );
    }

    #[test]
    fn metric_names_substitute_the_method() {
        assert_eq!(
            "Bluetooth.BlueZ.DBus.RegisterProfile.Result",
            result_metric(REGISTER_PROFILE_METHOD)
        );
        assert_eq!(
            "Bluetooth.BlueZ.DBus.UnregisterProfile.Latency",
            latency_metric(UNREGISTER_PROFILE_METHOD)
        );
        assert_eq!(
            "Bluetooth.BlueZ.DBus.DisconnectProfile.Latency",
            latency_metric(DISCONNECT_PROFILE_METHOD)
        );
    }
}
