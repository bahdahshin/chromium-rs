// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/wake_lock/wake_lock_features.h` and
//! `wake_lock_features.cc`.

use chromium_base::feature::Feature;

/// `features::kRemoveWakeLockInDestructor`. Enabled by default.
pub const REMOVE_WAKE_LOCK_IN_DESTRUCTOR: Feature = Feature {
    name: "RemoveWakeLockInDestructor",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn enabled_by_default() {
        assert!(FeatureList::default().is_enabled(&REMOVE_WAKE_LOCK_IN_DESTRUCTOR));
    }
}
