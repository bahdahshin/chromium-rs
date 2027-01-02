// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/features.h` and `features.cc`.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kGCMBlockingTaskRunnerUserVisible`: disabled by default.
pub static GCM_BLOCKING_TASK_RUNNER_USER_VISIBLE: Feature = Feature {
    name: "GCMBlockingTaskRunnerUserVisible",
    enabled_by_default: false,
};

/// `kGCMMessageBuffering`: enabled by default.
pub static GCM_MESSAGE_BUFFERING: Feature = Feature {
    name: "GCMMessageBuffering",
    enabled_by_default: true,
};

const DEFAULT_GCM_MESSAGE_BUFFERING_TTL_SECONDS: i32 = 45;

/// `kGCMMessageBufferingTTLSeconds`, the parameter of `kGCMMessageBuffering`.
static GCM_MESSAGE_BUFFERING_TTL_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &GCM_MESSAGE_BUFFERING,
    name: "message_buffering_ttl_seconds",
    default: DEFAULT_GCM_MESSAGE_BUFFERING_TTL_SECONDS,
};

/// `GetGCMMessageBufferingTTL()`. A value of zero or less uses the default
/// of 45 seconds.
pub fn get_gcm_message_buffering_ttl(features: &FeatureList) -> TimeDelta {
    let mut ttl_seconds = GCM_MESSAGE_BUFFERING_TTL_SECONDS.get(features);
    if ttl_seconds <= 0 {
        ttl_seconds = DEFAULT_GCM_MESSAGE_BUFFERING_TTL_SECONDS;
    }
    TimeDelta::from_secs(i64::from(ttl_seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&GCM_BLOCKING_TASK_RUNNER_USER_VISIBLE));
        assert!(features.is_enabled(&GCM_MESSAGE_BUFFERING));
        assert_eq!(
            get_gcm_message_buffering_ttl(&features),
            TimeDelta::from_secs(45)
        );
    }

    #[test]
    fn ttl_parameter() {
        let mut features = FeatureList::default();
        features.set_param(
            &GCM_MESSAGE_BUFFERING,
            "message_buffering_ttl_seconds",
            "10",
        );
        assert_eq!(
            get_gcm_message_buffering_ttl(&features),
            TimeDelta::from_secs(10)
        );
    }

    #[test]
    fn ttl_zero_and_negative_use_default() {
        for value in ["0", "-5"] {
            let mut features = FeatureList::default();
            features.set_param(
                &GCM_MESSAGE_BUFFERING,
                "message_buffering_ttl_seconds",
                value,
            );
            assert_eq!(
                get_gcm_message_buffering_ttl(&features),
                TimeDelta::from_secs(45)
            );
        }
    }

    #[test]
    fn ttl_disabled_feature_uses_default() {
        let mut features = FeatureList::default();
        features.set_enabled(&GCM_MESSAGE_BUFFERING, false);
        features.set_param(
            &GCM_MESSAGE_BUFFERING,
            "message_buffering_ttl_seconds",
            "10",
        );
        assert_eq!(
            get_gcm_message_buffering_ttl(&features),
            TimeDelta::from_secs(45)
        );
    }
}
