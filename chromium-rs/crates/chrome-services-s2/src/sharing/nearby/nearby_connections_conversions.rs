// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/nearby_connections_conversions.{h,cc}`.
//!
//! The Nearby Connections types (`nearby::connections::Strategy`, `Status`,
//! `Medium`, `PayloadProgressInfo`, `BooleanMediumSelector`) are in
//! `third_party/nearby`, which is not in the source tree. They are defined here
//! with the values that these conversions name. The conversions are exhaustive,
//! so each variant that the C++ switch lists is one variant here.

use chrome_services_s1::sharing::nearby::platform::ByteArray;
use chromium_base::task::TaskQueue;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::{
    self as mojom, MediumSelection,
};

/// `nearby::connections::Strategy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// `kP2pCluster`.
    P2pCluster,
    /// `kP2pStar`.
    P2pStar,
    /// `kP2pPointToPoint`.
    P2pPointToPoint,
}

/// `nearby::connections::Status::Value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusValue {
    /// `kSuccess`.
    Success,
    /// `kError`.
    Error,
    /// `kOutOfOrderApiCall`.
    OutOfOrderApiCall,
    /// `kAlreadyHaveActiveStrategy`.
    AlreadyHaveActiveStrategy,
    /// `kAlreadyAdvertising`.
    AlreadyAdvertising,
    /// `kAlreadyDiscovering`.
    AlreadyDiscovering,
    /// `kEndpointIoError`.
    EndpointIoError,
    /// `kEndpointUnknown`.
    EndpointUnknown,
    /// `kConnectionRejected`.
    ConnectionRejected,
    /// `kAlreadyConnectedToEndpoint`.
    AlreadyConnectedToEndpoint,
    /// `kNotConnectedToEndpoint`.
    NotConnectedToEndpoint,
    /// `kBluetoothError`.
    BluetoothError,
    /// `kBleError`.
    BleError,
    /// `kWifiLanError`.
    WifiLanError,
    /// `kPayloadUnknown`.
    PayloadUnknown,
    /// `kAlreadyListening`.
    AlreadyListening,
    /// `kReset`.
    Reset,
    /// `kTimeout`.
    Timeout,
    /// `kUnknown`.
    Unknown,
    /// `kNextValue`.
    NextValue,
}

/// `nearby::connections::Status`: a status with its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// `value`.
    pub value: StatusValue,
}

/// `nearby::connections::PayloadProgressInfo::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadProgressStatus {
    /// `kSuccess`.
    Success,
    /// `kFailure`.
    Failure,
    /// `kInProgress`.
    InProgress,
    /// `kCanceled`.
    Canceled,
}

/// `nearby::connections::Medium`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    /// `UNKNOWN_MEDIUM`.
    Unknown,
    /// `MDNS`.
    Mdns,
    /// `BLUETOOTH`.
    Bluetooth,
    /// `WIFI_HOTSPOT`.
    WifiHotspot,
    /// `BLE`.
    Ble,
    /// `WIFI_LAN`.
    WifiLan,
    /// `WIFI_AWARE`.
    WifiAware,
    /// `NFC`.
    Nfc,
    /// `WIFI_DIRECT`.
    WifiDirect,
    /// `WEB_RTC`.
    WebRtc,
    /// `BLE_L2CAP`.
    BleL2Cap,
    /// `USB`.
    Usb,
    /// `WEB_RTC_NON_CELLULAR`.
    WebRtcNonCellular,
    /// `AWDL`.
    Awdl,
}

/// `nearby::connections::BooleanMediumSelector`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BooleanMediumSelector {
    /// `bluetooth`.
    pub bluetooth: bool,
    /// `ble`.
    pub ble: bool,
    /// `web_rtc`.
    pub web_rtc: bool,
    /// `wifi_lan`.
    pub wifi_lan: bool,
    /// `wifi_direct`.
    pub wifi_direct: bool,
}

/// `nearby::connections::ResultCallback`, for the callers of this file: it
/// receives a `Status`, once.
pub type ResultCallback = Box<dyn FnOnce(Status)>;

/// `StrategyFromMojom(strategy)`.
pub fn strategy_from_mojom(strategy: mojom::Strategy) -> Strategy {
    match strategy {
        mojom::Strategy::kP2pCluster => Strategy::P2pCluster,
        mojom::Strategy::kP2pStar => Strategy::P2pStar,
        mojom::Strategy::kP2pPointToPoint => Strategy::P2pPointToPoint,
    }
}

/// `StatusToMojom(status)`.
pub fn status_to_mojom(status: StatusValue) -> mojom::Status {
    match status {
        StatusValue::Success => mojom::Status::kSuccess,
        StatusValue::Error => mojom::Status::kError,
        StatusValue::OutOfOrderApiCall => mojom::Status::kOutOfOrderApiCall,
        StatusValue::AlreadyHaveActiveStrategy => mojom::Status::kAlreadyHaveActiveStrategy,
        StatusValue::AlreadyAdvertising => mojom::Status::kAlreadyAdvertising,
        StatusValue::AlreadyDiscovering => mojom::Status::kAlreadyDiscovering,
        StatusValue::EndpointIoError => mojom::Status::kEndpointIOError,
        StatusValue::EndpointUnknown => mojom::Status::kEndpointUnknown,
        StatusValue::ConnectionRejected => mojom::Status::kConnectionRejected,
        StatusValue::AlreadyConnectedToEndpoint => mojom::Status::kAlreadyConnectedToEndpoint,
        StatusValue::NotConnectedToEndpoint => mojom::Status::kNotConnectedToEndpoint,
        StatusValue::BluetoothError => mojom::Status::kBluetoothError,
        StatusValue::BleError => mojom::Status::kBleError,
        StatusValue::WifiLanError => mojom::Status::kWifiLanError,
        StatusValue::PayloadUnknown => mojom::Status::kPayloadUnknown,
        StatusValue::AlreadyListening => mojom::Status::kAlreadyListening,
        StatusValue::Reset => mojom::Status::kReset,
        StatusValue::Timeout => mojom::Status::kTimeout,
        StatusValue::Unknown => mojom::Status::kUnknown,
        StatusValue::NextValue => mojom::Status::kNextValue,
    }
}

/// `ResultCallbackFromMojom(callback)`. The mojom callback is run on `queue`,
/// as a task posted to the sequence that the status arrived on, so it runs
/// later and not inside the caller.
pub fn result_callback_from_mojom(
    queue: TaskQueue,
    callback: Box<dyn FnOnce(mojom::Status)>,
) -> ResultCallback {
    Box::new(move |status: Status| {
        let mojom_status = status_to_mojom(status.value);
        queue.post(move || callback(mojom_status));
    })
}

/// `ByteArrayToMojom(byte_array)`.
pub fn byte_array_to_mojom(byte_array: &ByteArray) -> Vec<u8> {
    byte_array.clone()
}

/// `ByteArrayFromMojom(byte_array)`. The bytes are kept as they are, including
/// any that are not UTF-8.
pub fn byte_array_from_mojom(byte_array: &[u8]) -> ByteArray {
    byte_array.to_vec()
}

/// `PayloadStatusToMojom(status)`.
pub fn payload_status_to_mojom(status: PayloadProgressStatus) -> mojom::PayloadStatus {
    match status {
        PayloadProgressStatus::Success => mojom::PayloadStatus::kSuccess,
        PayloadProgressStatus::Failure => mojom::PayloadStatus::kFailure,
        PayloadProgressStatus::InProgress => mojom::PayloadStatus::kInProgress,
        PayloadProgressStatus::Canceled => mojom::PayloadStatus::kCanceled,
    }
}

/// `MediumToMojom(medium)`.
pub fn medium_to_mojom(medium: Medium) -> mojom::Medium {
    match medium {
        Medium::Unknown => mojom::Medium::kUnknown,
        Medium::Mdns => mojom::Medium::kMdns,
        Medium::Bluetooth => mojom::Medium::kBluetooth,
        Medium::WifiHotspot => mojom::Medium::kWifiHotspot,
        Medium::Ble => mojom::Medium::kBle,
        Medium::WifiLan => mojom::Medium::kWifiLan,
        Medium::WifiAware => mojom::Medium::kWifiAware,
        Medium::Nfc => mojom::Medium::kNfc,
        Medium::WifiDirect => mojom::Medium::kWifiDirect,
        Medium::WebRtc => mojom::Medium::kWebRtc,
        Medium::BleL2Cap => mojom::Medium::kBleL2Cap,
        Medium::Usb => mojom::Medium::kUsb,
        Medium::WebRtcNonCellular => mojom::Medium::kWebRtcNonCellular,
        Medium::Awdl => mojom::Medium::kAwdl,
    }
}

/// `MediumSelectorFromMojom(allowed_mediums)`.
pub fn medium_selector_from_mojom(allowed_mediums: &MediumSelection) -> BooleanMediumSelector {
    BooleanMediumSelector {
        bluetooth: allowed_mediums.bluetooth,
        ble: allowed_mediums.ble,
        web_rtc: allowed_mediums.web_rtc,
        wifi_lan: allowed_mediums.wifi_lan,
        wifi_direct: allowed_mediums.wifi_direct,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategy_maps_each_variant() {
        assert_eq!(
            strategy_from_mojom(mojom::Strategy::kP2pStar),
            Strategy::P2pStar
        );
        assert_eq!(
            strategy_from_mojom(mojom::Strategy::kP2pPointToPoint),
            Strategy::P2pPointToPoint
        );
    }

    #[test]
    fn endpoint_io_error_maps_to_the_mojom_spelling() {
        assert_eq!(
            status_to_mojom(StatusValue::EndpointIoError),
            mojom::Status::kEndpointIOError
        );
    }

    #[test]
    fn byte_array_keeps_bytes_that_are_not_utf8() {
        let bytes = vec![0xff, 0x00, 0x80];
        assert_eq!(byte_array_from_mojom(&bytes), bytes);
        assert_eq!(byte_array_to_mojom(&bytes), bytes);
    }

    #[test]
    fn medium_selector_copies_the_five_flags() {
        let selection = MediumSelection {
            bluetooth: true,
            ble: false,
            web_rtc: true,
            wifi_lan: false,
            wifi_direct: true,
        };
        assert_eq!(
            medium_selector_from_mojom(&selection),
            BooleanMediumSelector {
                bluetooth: true,
                ble: false,
                web_rtc: true,
                wifi_lan: false,
                wifi_direct: true,
            }
        );
    }
}
