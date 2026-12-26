// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/features.h` and `features.cc`. The
//! names are the C++ identifiers, as `BASE_FEATURE` uses them.

use chromium_base::feature::Feature;

pub const ENCRYPTED_PREF_HASHING: Feature = Feature {
    name: "kEncryptedPrefHashing",
    enabled_by_default: true,
};

pub const ENABLE_ENCRYPTED_TRACKED_PREF_ON_ENTERPRISE: Feature = Feature {
    name: "kEnableEncryptedTrackedPrefOnEnterprise",
    enabled_by_default: true,
};

pub const DISALLOW_LEGACY_PREF_MAC_FALLBACK: Feature = Feature {
    name: "kDisallowLegacyPrefMacFallback",
    enabled_by_default: false,
};

pub const TREAT_UNDECRYPTABLE_ENCRYPTED_HASH_AS_MISSING: Feature = Feature {
    name: "kTreatUndecryptableEncryptedHashAsMissing",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&ENCRYPTED_PREF_HASHING));
        assert!(features.is_enabled(&ENABLE_ENCRYPTED_TRACKED_PREF_ON_ENTERPRISE));
        assert!(!features.is_enabled(&DISALLOW_LEGACY_PREF_MAC_FALLBACK));
        assert!(features.is_enabled(&TREAT_UNDECRYPTABLE_ENCRYPTED_HASH_AS_MISSING));
    }
}
