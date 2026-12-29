// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/floss/floss_features.h` and `.cc`.
//!
//! The C++ functions read the global `base::FeatureList`. Here the feature
//! list is an argument. `IsDeviceLaunchedFloss` reads
//! `base::SysInfo::HardwareModelName()`, which is passed in as
//! `hardware_model_name`. `BUILDFLAG(IS_CHROMEOS)` is the `is_chromeos`
//! argument: the C++ returns `false` from both functions on the other systems,
//! Linux included.

use chromium_base::feature::{Feature, FeatureList};

/// `floss::features::kFlossEnabled`: named "Floss", disabled by default.
pub const FLOSS_ENABLED: Feature = Feature {
    name: "Floss",
    enabled_by_default: false,
};

/// `floss::features::kLLPrivacyIsAvailable`, enabled by default.
pub const LL_PRIVACY_IS_AVAILABLE: Feature = Feature {
    name: "kLLPrivacyIsAvailable",
    enabled_by_default: true,
};

/// The boards that Floss is not launched on. The first part of the model name
/// is compared with each.
const NOT_LAUNCHED_BOARDS: [&str; 1] = [""];

/// `IsDeviceLaunchedFloss()`: the part of the hardware model name before the
/// first `-` is not one of the boards that Floss is not launched on.
fn is_device_launched_floss(hardware_model_name: &str) -> bool {
    let board = match hardware_model_name.find('-') {
        Some(pos) => hardware_model_name
            .get(..pos)
            .unwrap_or(hardware_model_name),
        None => hardware_model_name,
    };
    !NOT_LAUNCHED_BOARDS.contains(&board)
}

/// `IsFlossEnabled()`. Floss is on when its feature state was not set and the
/// device is launched with Floss; otherwise the feature state decides. Always
/// `false` when `is_chromeos` is `false`.
pub fn is_floss_enabled(
    features: &FeatureList,
    hardware_model_name: &str,
    is_chromeos: bool,
) -> bool {
    if !is_chromeos {
        return false;
    }
    if !features.is_overridden(&FLOSS_ENABLED) && is_device_launched_floss(hardware_model_name) {
        return true;
    }
    features.is_enabled(&FLOSS_ENABLED)
}

/// `IsLLPrivacyAvailable()`. Always `false` when `is_chromeos` is `false`.
pub fn is_ll_privacy_available(features: &FeatureList, is_chromeos: bool) -> bool {
    is_chromeos && features.is_enabled(&LL_PRIVACY_IS_AVAILABLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floss_enabled_by_device_unless_overridden() {
        let features = FeatureList::default();
        assert!(is_floss_enabled(&features, "board-model", true));
        // An empty board is not launched.
        assert!(!is_floss_enabled(&features, "-model", true));
        assert!(!is_floss_enabled(&features, "", true));

        let mut overridden = FeatureList::default();
        overridden.set_enabled(&FLOSS_ENABLED, false);
        assert!(!is_floss_enabled(&overridden, "board-model", true));
    }

    #[test]
    fn floss_is_off_outside_chromeos() {
        let mut enabled = FeatureList::default();
        enabled.set_enabled(&FLOSS_ENABLED, true);
        assert!(!is_floss_enabled(
            &FeatureList::default(),
            "board-model",
            false
        ));
        assert!(!is_floss_enabled(&enabled, "board-model", false));
    }

    #[test]
    fn ll_privacy_follows_its_default() {
        assert!(is_ll_privacy_available(&FeatureList::default(), true));
        let mut features = FeatureList::default();
        features.set_enabled(&LL_PRIVACY_IS_AVAILABLE, false);
        assert!(!is_ll_privacy_available(&features, true));
        assert!(!is_ll_privacy_available(&FeatureList::default(), false));
    }
}
