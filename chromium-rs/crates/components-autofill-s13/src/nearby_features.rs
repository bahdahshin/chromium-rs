// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/cross_device/nearby/nearby_features.h` and `.cc`.

use chromium_base::feature::{Feature, FeatureList};

/// `features::kEnableNearbyBleV2`.
pub static ENABLE_NEARBY_BLE_V2: Feature = Feature {
    name: "EnableNearbyBleV2",
    enabled_by_default: true,
};

/// `features::kEnableNearbyBleV2ExtendedAdvertising`.
pub static ENABLE_NEARBY_BLE_V2_EXTENDED_ADVERTISING: Feature = Feature {
    name: "EnableNearbyBleV2ExtendedAdvertising",
    enabled_by_default: true,
};

/// `features::kEnableNearbyBluetoothClassicScanning`.
pub static ENABLE_NEARBY_BLUETOOTH_CLASSIC_SCANNING: Feature = Feature {
    name: "EnableNearbyBluetoothClassicScanning",
    enabled_by_default: true,
};

/// `features::kNearbySharingWebRtc`.
pub static NEARBY_SHARING_WEB_RTC: Feature = Feature {
    name: "NearbySharingWebRtc",
    enabled_by_default: true,
};

/// `features::kNearbySharingWifiDirect`.
pub static NEARBY_SHARING_WIFI_DIRECT: Feature = Feature {
    name: "NearbySharingWifiDirect",
    enabled_by_default: true,
};

/// `features::kNearbySharingWifiLan`.
pub static NEARBY_SHARING_WIFI_LAN: Feature = Feature {
    name: "NearbySharingWifiLan",
    enabled_by_default: true,
};

/// `features::IsNearbyBleV2Enabled()`. `features` stands for the global
/// `base::FeatureList`.
pub fn is_nearby_ble_v2_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_NEARBY_BLE_V2)
}

/// `features::IsNearbyBleV2ExtendedAdvertisingEnabled()`.
pub fn is_nearby_ble_v2_extended_advertising_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_NEARBY_BLE_V2_EXTENDED_ADVERTISING)
}

/// `features::IsNearbyBluetoothClassicScanningEnabled()`.
pub fn is_nearby_bluetooth_classic_scanning_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_NEARBY_BLUETOOTH_CLASSIC_SCANNING)
}
