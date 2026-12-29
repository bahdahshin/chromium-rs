// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/split_stores_and_local_upm.h`
//! and `.cc`.
//!
//! The C++ reads the Google Play Services version and whether the device is an
//! automotive device through `base::android::device_info`. That is an Android
//! call, so the port takes it as the [`AndroidDeviceInfo`] trait, which the caller
//! supplies. The logic around it is ported here.

use chromium_base::strings::string_to_int;

/// The `base::android::device_info` queries that this file makes.
pub trait AndroidDeviceInfo {
    /// `gms_version_code()`: the version code of Google Play Services, as text.
    fn gms_version_code(&self) -> &str;

    /// `is_automotive()`.
    fn is_automotive(&self) -> bool;
}

/// Minimum GMSCore version with separated stores, for devices that are not
/// automotive.
const SPLIT_STORES_UPM_MIN_VERSION_FOR_NON_AUTO: i32 = 240212000;

/// Minimum GMSCore version with separated stores, for automotive devices.
const SPLIT_STORES_UPM_MIN_VERSION_FOR_AUTO: i32 = 241512000;

/// `IsGmsCoreUpdateRequired`: whether GMSCore is too old to have the separate
/// account and local password stores. A version that cannot be parsed (for
/// example when GMSCore is not installed) counts as too old.
pub fn is_gms_core_update_required(device_info: &dyn AndroidDeviceInfo) -> bool {
    let Some(gms_version) = string_to_int::<i32>(device_info.gms_version_code()) else {
        // GMSCore version could not be parsed, probably no GMSCore installed.
        return true;
    };
    // Returns whether GMSCore version is pre account/local password separation.
    gms_version < get_split_stores_upm_min_version(device_info)
}

/// `GetSplitStoresUpmMinVersion`: the minimum GMSCore version for the split
/// stores, which depends on whether the device is automotive.
pub fn get_split_stores_upm_min_version(device_info: &dyn AndroidDeviceInfo) -> i32 {
    if device_info.is_automotive() {
        SPLIT_STORES_UPM_MIN_VERSION_FOR_AUTO
    } else {
        SPLIT_STORES_UPM_MIN_VERSION_FOR_NON_AUTO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeDeviceInfo {
        gms_version: &'static str,
        automotive: bool,
    }

    impl AndroidDeviceInfo for FakeDeviceInfo {
        fn gms_version_code(&self) -> &str {
            self.gms_version
        }

        fn is_automotive(&self) -> bool {
            self.automotive
        }
    }

    #[test]
    fn is_gms_core_update_required_cases() {
        // (description, gms version, expected on automotive, expected otherwise)
        let cases = [
            ("TrueForGmsDoesNotSupportSeparatedStores", "1", true, true),
            (
                "FalseForGmsSupportSeparatedStoresForNonAuto",
                "240212000",
                true,
                false,
            ),
            (
                "FalseForGmsSupportSeparatedStoresForAuto",
                "241512000",
                false,
                false,
            ),
        ];
        for (description, gms_version, expected_automotive, expected) in cases {
            let automotive = FakeDeviceInfo {
                gms_version,
                automotive: true,
            };
            assert_eq!(
                is_gms_core_update_required(&automotive),
                expected_automotive,
                "{description}, automotive"
            );
            let other = FakeDeviceInfo {
                gms_version,
                automotive: false,
            };
            assert_eq!(
                is_gms_core_update_required(&other),
                expected,
                "{description}"
            );
        }
    }

    #[test]
    fn unparsable_version_requires_update() {
        let device = FakeDeviceInfo {
            gms_version: "",
            automotive: false,
        };
        assert!(is_gms_core_update_required(&device));
    }

    #[test]
    fn min_version_depends_on_automotive() {
        let auto = FakeDeviceInfo {
            gms_version: "0",
            automotive: true,
        };
        let other = FakeDeviceInfo {
            gms_version: "0",
            automotive: false,
        };
        assert_eq!(get_split_stores_upm_min_version(&auto), 241512000);
        assert_eq!(get_split_stores_upm_min_version(&other), 240212000);
    }
}
