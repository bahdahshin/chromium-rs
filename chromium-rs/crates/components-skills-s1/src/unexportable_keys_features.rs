// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/features.h` and `.cc`.
//!
//! The defaults are those of Linux. The C++ enables `kUnexportableKeyDeletion`
//! only on macOS and `kEnableUnexportableKeysSpareKeyPool` only on Windows.

use chromium_base::feature::Feature;

/// `kEnableBoundSessionCredentialsSoftwareKeysForManualTesting`.
pub const ENABLE_BOUND_SESSION_CREDENTIALS_SOFTWARE_KEYS_FOR_MANUAL_TESTING: Feature = Feature {
    name: "EnableBoundSessionCredentialsSoftwareKeysForManualTesting",
    enabled_by_default: false,
};

/// `kUnexportableKeyDeletion`. Enabled by default on macOS only, so disabled
/// here.
pub const UNEXPORTABLE_KEY_DELETION: Feature = Feature {
    name: "UnexportableKeyDeletion",
    enabled_by_default: false,
};

/// `kEnableUnexportableKeysSpareKeyPool`. Enabled by default on Windows only,
/// so disabled here.
pub const ENABLE_UNEXPORTABLE_KEYS_SPARE_KEY_POOL: Feature = Feature {
    name: "EnableUnexportableKeysSpareKeyPool",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn defaults_on_linux() {
        let features = FeatureList::default();
        assert!(!features
            .is_enabled(&ENABLE_BOUND_SESSION_CREDENTIALS_SOFTWARE_KEYS_FOR_MANUAL_TESTING));
        assert!(!features.is_enabled(&UNEXPORTABLE_KEY_DELETION));
        assert!(!features.is_enabled(&ENABLE_UNEXPORTABLE_KEYS_SPARE_KEY_POOL));
    }

    #[test]
    fn names() {
        assert_eq!("UnexportableKeyDeletion", UNEXPORTABLE_KEY_DELETION.name);
        assert_eq!(
            "EnableUnexportableKeysSpareKeyPool",
            ENABLE_UNEXPORTABLE_KEYS_SPARE_KEY_POOL.name
        );
    }
}
