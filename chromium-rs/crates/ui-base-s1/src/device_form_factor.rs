// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/device_form_factor.{h,cc}`: the form factor of the device.

use std::collections::BTreeSet;

/// `ui::DeviceFormFactor`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeviceFormFactor {
    Desktop = 0,
    Phone = 1,
    Tablet = 2,
    Tv = 3,
    Automotive = 4,
    Foldable = 5,
    Xr = 6,
}

/// `DEVICE_FORM_FACTOR_MIN_VALUE`.
pub const DEVICE_FORM_FACTOR_MIN_VALUE: DeviceFormFactor = DeviceFormFactor::Desktop;
/// `DEVICE_FORM_FACTOR_MAX_VALUE`.
pub const DEVICE_FORM_FACTOR_MAX_VALUE: DeviceFormFactor = DeviceFormFactor::Xr;

/// `ui::DeviceFormFactorSet`, an `base::EnumSet` in C++.
pub type DeviceFormFactorSet = BTreeSet<DeviceFormFactor>;

/// `ui::GetDeviceFormFactor`. The header says that DESKTOP is always returned
/// on platforms other than Android and iOS. The Linux and ChromeOS side of the
/// function is therefore this constant.
pub fn get_device_form_factor() -> DeviceFormFactor {
    DeviceFormFactor::Desktop
}

/// `ui::DeviceFormFactorToString`: a stable name for metrics. The values are
/// sent in telemetry, so they must not change.
pub fn device_form_factor_to_string(device_form_factor: DeviceFormFactor) -> &'static str {
    match device_form_factor {
        DeviceFormFactor::Desktop => "desktop",
        DeviceFormFactor::Phone => "phone",
        DeviceFormFactor::Tablet => "tablet",
        DeviceFormFactor::Tv => "tv",
        DeviceFormFactor::Automotive => "automotive",
        DeviceFormFactor::Foldable => "foldable",
        DeviceFormFactor::Xr => "xr",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_stable() {
        assert_eq!(
            device_form_factor_to_string(DeviceFormFactor::Desktop),
            "desktop"
        );
        assert_eq!(
            device_form_factor_to_string(DeviceFormFactor::Phone),
            "phone"
        );
        assert_eq!(
            device_form_factor_to_string(DeviceFormFactor::Tablet),
            "tablet"
        );
        assert_eq!(device_form_factor_to_string(DeviceFormFactor::Tv), "tv");
        assert_eq!(
            device_form_factor_to_string(DeviceFormFactor::Automotive),
            "automotive"
        );
        assert_eq!(
            device_form_factor_to_string(DeviceFormFactor::Foldable),
            "foldable"
        );
        assert_eq!(device_form_factor_to_string(DeviceFormFactor::Xr), "xr");
    }

    #[test]
    fn desktop_on_linux() {
        assert_eq!(get_device_form_factor(), DeviceFormFactor::Desktop);
        let mut set = DeviceFormFactorSet::new();
        set.insert(DEVICE_FORM_FACTOR_MAX_VALUE);
        assert!(set.contains(&DeviceFormFactor::Xr));
    }
}
