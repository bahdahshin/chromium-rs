// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluez/bluez_features.h` and `.cc`.

use chromium_base::feature::Feature;

/// `bluez::features::kLinkLayerPrivacy`, disabled by default.
pub const LINK_LAYER_PRIVACY: Feature = Feature {
    name: "kLinkLayerPrivacy",
    enabled_by_default: false,
};

/// `bluez::features::kBluezStopActivityOnSystemSuspend`, enabled by default.
pub const BLUEZ_STOP_ACTIVITY_ON_SYSTEM_SUSPEND: Feature = Feature {
    name: "kBluezStopActivityOnSystemSuspend",
    enabled_by_default: true,
};
