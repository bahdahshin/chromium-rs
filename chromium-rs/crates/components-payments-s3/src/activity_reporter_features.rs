// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/activity_reporter/features.h` and `features.cc`.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;
use components_leveldb_proto_s1::persisted_data::PING_FRESHNESS_MAX_AGE;

/// `activity_reporter::features::kActivityReporterCustomTabAppId`.
pub static ACTIVITY_REPORTER_CUSTOM_TAB_APP_ID: Feature = Feature {
    name: "ActivityReporterCustomTabAppId",
    enabled_by_default: false,
};

/// `activity_reporter::features::kActivityReporterPingFreshnessRotation`.
pub static ACTIVITY_REPORTER_PING_FRESHNESS_ROTATION: Feature = Feature {
    name: "ActivityReporterPingFreshnessRotation",
    enabled_by_default: false,
};

/// `activity_reporter::features::kPingFreshnessRotationMaxAge`: the parameter
/// of the rotation feature. Its default is `update_client::kPingFreshnessMaxAge`.
pub static PING_FRESHNESS_ROTATION_MAX_AGE: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ACTIVITY_REPORTER_PING_FRESHNESS_ROTATION,
    name: "PingFreshnessMaxAge",
    default: PING_FRESHNESS_MAX_AGE,
};

/// The lowest value of the rotation max age: 24 hours.
const MIN_PING_FRESHNESS_ROTATION_MAX_AGE: TimeDelta = TimeDelta::from_hours(24);

/// The highest value of the rotation max age: 28 days.
const MAX_PING_FRESHNESS_ROTATION_MAX_AGE: TimeDelta = TimeDelta::from_days(28);

/// `activity_reporter::features::GetPingFreshnessRotationMaxAge()`: the
/// parameter, clamped to 24 hours to 28 days. A parameter that is not
/// positive gives the update client's default. `features` is the feature list
/// that the C++ reads globally.
pub fn get_ping_freshness_rotation_max_age(features: &FeatureList) -> TimeDelta {
    let max_age = PING_FRESHNESS_ROTATION_MAX_AGE.get(features);
    if max_age <= TimeDelta::from_micros(0) {
        return PING_FRESHNESS_MAX_AGE;
    }
    max_age.clamp(
        MIN_PING_FRESHNESS_ROTATION_MAX_AGE,
        MAX_PING_FRESHNESS_ROTATION_MAX_AGE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_the_update_client_max_age() {
        let features = FeatureList::default();
        assert_eq!(
            get_ping_freshness_rotation_max_age(&features),
            TimeDelta::from_hours(53)
        );
    }
}
