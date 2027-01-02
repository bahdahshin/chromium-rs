// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/guest_os/guest_os_prefs.{h,cc}`.

use chromium_base::time::TimeDelta;
use components_prefs_s1::pref_registry_simple::{PrefRegistrySimple, DEFAULT_FLAGS};

/// `guest_os::prefs::kEngagementTimeTotal`: the suffix of the pref name.
pub const K_ENGAGEMENT_TIME_TOTAL: &str = ".engagement_time.total";
/// `guest_os::prefs::kEngagementTimeForeground`.
pub const K_ENGAGEMENT_TIME_FOREGROUND: &str = ".engagement_time.foreground";
/// `guest_os::prefs::kEngagementTimeBackground`.
pub const K_ENGAGEMENT_TIME_BACKGROUND: &str = ".engagement_time.background";
/// `guest_os::prefs::kEngagementTimeOsVersion`.
pub const K_ENGAGEMENT_TIME_OS_VERSION: &str = ".engagement_time.os_version";
/// `guest_os::prefs::kEngagementTimeDayId`.
pub const K_ENGAGEMENT_TIME_DAY_ID: &str = ".engagement_time.day_id";

/// `guest_os::prefs::RegisterEngagementProfilePrefs(registry, pref_prefix)`:
/// registers the engagement time prefs, each with the prefix in front of its
/// suffix.
pub fn register_engagement_profile_prefs(registry: &PrefRegistrySimple, pref_prefix: &str) {
    registry.register_time_delta_pref(
        &format!("{pref_prefix}{K_ENGAGEMENT_TIME_BACKGROUND}"),
        TimeDelta::default(),
        DEFAULT_FLAGS,
    );
    registry.register_integer_pref(
        &format!("{pref_prefix}{K_ENGAGEMENT_TIME_DAY_ID}"),
        0,
        DEFAULT_FLAGS,
    );
    registry.register_time_delta_pref(
        &format!("{pref_prefix}{K_ENGAGEMENT_TIME_FOREGROUND}"),
        TimeDelta::default(),
        DEFAULT_FLAGS,
    );
    registry.register_string_pref(
        &format!("{pref_prefix}{K_ENGAGEMENT_TIME_OS_VERSION}"),
        "",
        DEFAULT_FLAGS,
    );
    registry.register_time_delta_pref(
        &format!("{pref_prefix}{K_ENGAGEMENT_TIME_TOTAL}"),
        TimeDelta::default(),
        DEFAULT_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::pref_registry::RegisteredPrefType;

    #[test]
    fn suffixes_match_the_cpp_constants() {
        assert_eq!(K_ENGAGEMENT_TIME_TOTAL, ".engagement_time.total");
        assert_eq!(K_ENGAGEMENT_TIME_FOREGROUND, ".engagement_time.foreground");
        assert_eq!(K_ENGAGEMENT_TIME_BACKGROUND, ".engagement_time.background");
        assert_eq!(K_ENGAGEMENT_TIME_OS_VERSION, ".engagement_time.os_version");
        assert_eq!(K_ENGAGEMENT_TIME_DAY_ID, ".engagement_time.day_id");
    }

    #[test]
    fn registers_each_pref_with_the_prefix_and_its_type() {
        let registry = PrefRegistrySimple::new();
        register_engagement_profile_prefs(&registry, "profile.");
        let time_delta = [
            K_ENGAGEMENT_TIME_TOTAL,
            K_ENGAGEMENT_TIME_FOREGROUND,
            K_ENGAGEMENT_TIME_BACKGROUND,
        ];
        for suffix in time_delta {
            assert_eq!(
                registry
                    .registry()
                    .get_registered_pref_type(&format!("profile.{suffix}")),
                Some(RegisteredPrefType::Int64),
                "{suffix}"
            );
        }
        assert_eq!(
            registry
                .registry()
                .get_registered_pref_type(&format!("profile.{K_ENGAGEMENT_TIME_DAY_ID}")),
            Some(RegisteredPrefType::Other)
        );
        assert_eq!(
            registry
                .registry()
                .get_registered_pref_type(&format!("profile.{K_ENGAGEMENT_TIME_OS_VERSION}")),
            Some(RegisteredPrefType::Other)
        );
        // Nothing is registered without the prefix.
        assert_eq!(
            registry
                .registry()
                .get_registered_pref_type(K_ENGAGEMENT_TIME_TOTAL),
            None
        );
    }
}
