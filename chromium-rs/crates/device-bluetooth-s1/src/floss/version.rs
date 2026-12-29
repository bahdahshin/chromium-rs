// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/floss/floss_version.h` and `.cc`.
//!
//! `base::Version` is `components_update_client_s1::version::Version`.

use components_update_client_s1::version::Version;

const MINIMUM_SUPPORTED_FLOSS_VER_STR: &str = "0.0";
const MAXIMUM_SUPPORTED_FLOSS_VER_STR: &str = "0.7";

/// `floss::version::IntoVersion(version)`: the major part is the high 16
/// bits, the minor part the low 16 bits.
pub fn into_version(version: u32) -> Version {
    Version::from_components(vec![get_major_version(version), get_minor_version(version)])
}

/// `floss::version::GetMajorVersion(version)`.
pub fn get_major_version(version: u32) -> u32 {
    version >> 16
}

/// `floss::version::GetMinorVersion(version)`.
pub fn get_minor_version(version: u32) -> u32 {
    version & 0xffff
}

/// `floss::version::GetMinimalSupportedVersion()`.
pub fn get_minimal_supported_version() -> Version {
    Version::parse(MINIMUM_SUPPORTED_FLOSS_VER_STR)
}

/// `floss::version::GetMaximalSupportedVersion()`.
pub fn get_maximal_supported_version() -> Version {
    Version::parse(MAXIMUM_SUPPORTED_FLOSS_VER_STR)
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::*;

    #[test]
    fn into_version_test() {
        let version = into_version(0x00640012);
        assert_eq!(version, Version::parse("100.18"));
    }

    #[test]
    fn support_version_range_test() {
        let min_version = Version::parse("0.0");
        let max_version = Version::parse("65535.65535");
        let min_supported_version = get_minimal_supported_version();
        let max_supported_version = get_maximal_supported_version();
        // `base::Version` has `<=` in C++; here it is `compare`.
        assert_ne!(
            min_version.compare(&min_supported_version),
            Ordering::Greater
        );
        assert_ne!(max_version.compare(&max_supported_version), Ordering::Less);
        assert_ne!(
            min_supported_version.compare(&max_supported_version),
            Ordering::Greater
        );
    }
}
