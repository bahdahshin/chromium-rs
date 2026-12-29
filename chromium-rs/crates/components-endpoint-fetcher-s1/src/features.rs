// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/base/features.{h,cc}`: the feature flags of `device`.
//!
//! The Windows, Android and Apple features are left out, as the Linux and
//! ChromeOS side is the one ported. See the crate documentation.

use chromium_base::feature::Feature;

/// `device::features::kWebBluetoothConfirmPairingSupport`, compiled for Windows
/// and Linux. Disabled by default.
pub const WEB_BLUETOOTH_CONFIRM_PAIRING_SUPPORT: Feature = Feature {
    name: "kWebBluetoothConfirmPairingSupport",
    enabled_by_default: false,
};
