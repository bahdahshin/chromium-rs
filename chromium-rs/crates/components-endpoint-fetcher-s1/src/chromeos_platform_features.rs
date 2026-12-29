// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/chromeos_platform_features.{h,cc}`: the Bluetooth
//! feature flags of ChromeOS.

use chromium_base::feature::Feature;

/// `chromeos::bluetooth::features::kBluetoothFlossTelephony`: enables the
/// Bluetooth telephony feature for Floss. Enabled by default.
pub const BLUETOOTH_FLOSS_TELEPHONY: Feature = Feature {
    name: "kBluetoothFlossTelephony",
    enabled_by_default: true,
};

/// `chromeos::bluetooth::features::kBluetoothBtsnoopInternals`: enables the
/// option to collect a btsnoop log from `chrome://bluetooth-internals`.
/// Disabled by default.
pub const BLUETOOTH_BTSNOOP_INTERNALS: Feature = Feature {
    name: "kBluetoothBtsnoopInternals",
    enabled_by_default: false,
};
