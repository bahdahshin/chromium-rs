// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/nearby_platform_metrics.{h,cc}`.
//!
//! Each function records to the histogram named in the C++, through
//! [`Histograms`], which stands in for the `UmaHistogram*` functions. A boolean
//! is recorded as 0 or 1, an enum as its value, and a duration in milliseconds.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::device::bluetooth::public::mojom::adapter::ConnectResult;
use chromium_mojom::device::bluetooth::public::mojom::device::GattResult;
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;

/// `StartAdvertisingFailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StartAdvertisingFailureReason {
    Unknown = 0,
    NoExtendedAdvertisementSupport = 1,
    AdapterRegisterAdvertisementFailed = 2,
    FailedToRegisterGattServices = 3,
}

impl StartAdvertisingFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FailedToRegisterGattServices;
}

/// `StartScanningFailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StartScanningFailureReason {
    Unknown = 0,
    AdapterObserverationFailed = 1,
    StartDiscoverySessionFailed = 2,
}

impl StartScanningFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::StartDiscoverySessionFailed;
}

fn record_bool(histograms: &Histograms, name: &str, value: bool) {
    histograms.record(name, i64::from(value));
}

/// The suffix of the histogram for one kind of advertisement.
fn advertisement_suffix(is_extended_advertisement: bool) -> &'static str {
    if is_extended_advertisement {
        ".ExtendedAdvertisement"
    } else {
        ".RegularAdvertisement"
    }
}

/// `RecordGattServerScatternetDualRoleSupported`.
pub fn record_gatt_server_scatternet_dual_role_supported(
    histograms: &Histograms,
    is_dual_role_supported: bool,
) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.ScatternetDualRoleSupported",
        is_dual_role_supported,
    );
}

/// `RecordGattServiceRegistrationResult`.
pub fn record_gatt_service_registration_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.GattServer.RegisterGattServices.Result",
        success,
    );
}

/// `RecordGattServiceRegistrationErrorReason`.
pub fn record_gatt_service_registration_error_reason(
    histograms: &Histograms,
    error_code: GattErrorCode,
) {
    histograms.record(
        "Nearby.Connections.BleV2.GattServer.RegisterGattService.FailureReason",
        error_code as i64,
    );
}

/// `RecordCreateLocalGattServiceResult`.
pub fn record_create_local_gatt_service_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.GattServer.CreateLocalGattService.Result",
        success,
    );
}

/// `RecordCreateLocalGattCharacteristicResult`.
pub fn record_create_local_gatt_characteristic_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.GattServer.CreateCharacteristic.Result",
        success,
    );
}

/// `RecordUpdateCharacteristicResult`.
pub fn record_update_characteristic_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.GattServer.UpdateCharacteristic.Result",
        success,
    );
}

/// `RecordOnLocalCharacteristicReadResult`.
pub fn record_on_local_characteristic_read_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.GattServer.OnLocalCharacteristicRead.Result",
        success,
    );
}

/// `RecordStartAdvertisingFailureReason`: the overall reason, and the reason for
/// the kind of advertisement.
pub fn record_start_advertising_failure_reason(
    histograms: &Histograms,
    reason: StartAdvertisingFailureReason,
    is_extended_advertisement: bool,
) {
    histograms.record(
        "Nearby.Connections.BleV2.StartAdvertising.FailureReason",
        reason as i64,
    );
    let name = format!(
        "Nearby.Connections.BleV2.StartAdvertising.FailureReason{}",
        advertisement_suffix(is_extended_advertisement)
    );
    histograms.record(&name, reason as i64);
}

/// `RecordStartAdvertisingResult`: the overall result, and the result for the
/// kind of advertisement.
pub fn record_start_advertising_result(
    histograms: &Histograms,
    success: bool,
    is_extended_advertisement: bool,
) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.StartAdvertising.Result",
        success,
    );
    let name = format!(
        "Nearby.Connections.BleV2.StartAdvertising.Result{}",
        advertisement_suffix(is_extended_advertisement)
    );
    record_bool(histograms, &name, success);
}

/// `RecordStartScanningFailureReason`.
pub fn record_start_scanning_failure_reason(
    histograms: &Histograms,
    reason: StartScanningFailureReason,
) {
    histograms.record(
        "Nearby.Connections.BleV2.StartScanning.FailureReason",
        reason as i64,
    );
}

/// `RecordStartScanningResult`.
pub fn record_start_scanning_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.StartScanning.Result",
        success,
    );
}

/// `RecordConnectToRemoteGattServerResult`.
pub fn record_connect_to_remote_gatt_server_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.ConnectToGattServer.Result",
        success,
    );
}

/// `RecordConnectToRemoteGattServerFailureReason`.
///
/// # Panics
///
/// Panics if `failure_reason` is `SUCCESS`, as the C++ CHECK does.
pub fn record_connect_to_remote_gatt_server_failure_reason(
    histograms: &Histograms,
    failure_reason: ConnectResult,
) {
    assert!(
        failure_reason != ConnectResult::SUCCESS,
        "Only failure reasons are expected in metric logging"
    );
    histograms.record(
        "Nearby.Connections.BleV2.ConnectToGattServer.FailureReason",
        failure_reason as i64,
    );
}

/// `RecordConnectToRemoteGattServerDuration`.
pub fn record_connect_to_remote_gatt_server_duration(histograms: &Histograms, duration: TimeDelta) {
    histograms.record(
        "Nearby.Connections.BleV2.ConnectToGattServer.Duration",
        duration.in_millis(),
    );
}

/// `RecordGattClientReadCharacteristicResult`.
pub fn record_gatt_client_read_characteristic_result(histograms: &Histograms, success: bool) {
    record_bool(
        histograms,
        "Nearby.Connections.BleV2.GattClient.ReadCharacteristic.Result",
        success,
    );
}

/// `RecordGattClientReadCharacteristicFailureReason`.
///
/// # Panics
///
/// Panics if `failure_reason` is `SUCCESS`, as the C++ CHECK does.
pub fn record_gatt_client_read_characteristic_failure_reason(
    histograms: &Histograms,
    failure_reason: GattResult,
) {
    assert!(
        failure_reason != GattResult::SUCCESS,
        "Only failure reasons are expected in metric logging"
    );
    histograms.record(
        "Nearby.Connections.BleV2.GattClient.ReadCharacteristic.FailureReason",
        failure_reason as i64,
    );
}

/// `RecordGattClientReadCharacteristicDuration`.
pub fn record_gatt_client_read_characteristic_duration(
    histograms: &Histograms,
    duration: TimeDelta,
) {
    histograms.record(
        "Nearby.Connections.BleV2.GattClient.ReadCharacteristic.Duration",
        duration.in_millis(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertising_failure_reason_is_recorded_twice() {
        let histograms = Histograms::default();
        record_start_advertising_failure_reason(
            &histograms,
            StartAdvertisingFailureReason::FailedToRegisterGattServices,
            true,
        );
        assert_eq!(
            histograms.samples("Nearby.Connections.BleV2.StartAdvertising.FailureReason"),
            vec![3]
        );
        assert_eq!(
            histograms.samples(
                "Nearby.Connections.BleV2.StartAdvertising.FailureReason.ExtendedAdvertisement"
            ),
            vec![3]
        );
    }

    #[test]
    fn advertising_result_uses_regular_suffix() {
        let histograms = Histograms::default();
        record_start_advertising_result(&histograms, false, false);
        assert_eq!(
            histograms.samples("Nearby.Connections.BleV2.StartAdvertising.Result"),
            vec![0]
        );
        assert_eq!(
            histograms
                .samples("Nearby.Connections.BleV2.StartAdvertising.Result.RegularAdvertisement"),
            vec![0]
        );
    }

    #[test]
    fn scanning_result_and_reason() {
        let histograms = Histograms::default();
        record_start_scanning_result(&histograms, true);
        record_start_scanning_failure_reason(
            &histograms,
            StartScanningFailureReason::StartDiscoverySessionFailed,
        );
        assert_eq!(
            histograms.samples("Nearby.Connections.BleV2.StartScanning.Result"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("Nearby.Connections.BleV2.StartScanning.FailureReason"),
            vec![2]
        );
    }

    #[test]
    fn duration_is_recorded_in_milliseconds() {
        let histograms = Histograms::default();
        record_connect_to_remote_gatt_server_duration(&histograms, TimeDelta::from_millis(250));
        assert_eq!(
            histograms.samples("Nearby.Connections.BleV2.ConnectToGattServer.Duration"),
            vec![250]
        );
    }

    #[test]
    fn gatt_service_registration_error_reason_uses_error_code_value() {
        let histograms = Histograms::default();
        record_gatt_service_registration_error_reason(&histograms, GattErrorCode::NotSupported);
        assert_eq!(
            histograms
                .samples("Nearby.Connections.BleV2.GattServer.RegisterGattService.FailureReason"),
            vec![7]
        );
    }

    #[test]
    #[should_panic(expected = "Only failure reasons")]
    fn connect_failure_reason_rejects_success() {
        let histograms = Histograms::default();
        record_connect_to_remote_gatt_server_failure_reason(&histograms, ConnectResult::SUCCESS);
    }

    #[test]
    #[should_panic(expected = "Only failure reasons")]
    fn read_failure_reason_rejects_success() {
        let histograms = Histograms::default();
        record_gatt_client_read_characteristic_failure_reason(&histograms, GattResult::SUCCESS);
    }
}
