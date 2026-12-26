// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_features.h` and `metrics_features.cc`.
//!
//! The C++ names `kName` are `NAME` here. The feature names are the strings of
//! `BASE_FEATURE`, or the stringified identifiers in the two argument form.
//!
//! `base::FeatureList::EnableRuntimeMutability` is not in the stand-in
//! `FeatureList`. [`RuntimeMutableFeatures`] records which features were made
//! runtime mutable instead, and the caller keeps it next to the feature list.

use std::collections::BTreeSet;

use chromium_base::feature::Feature;

/// Can be used to disable structured metrics as a whole.
pub const STRUCTURED_METRICS: Feature = Feature {
    name: "EnableStructuredMetrics",
    enabled_by_default: true,
};

/// Whether to schedule a flush of persistent histogram memory immediately after
/// writing a system profile to it. Enabled on Linux, as in C++.
pub const FLUSH_PERSISTENT_SYSTEM_PROFILE_ON_WRITE: Feature = Feature {
    name: "kFlushPersistentSystemProfileOnWrite",
    enabled_by_default: true,
};

/// Double-buffered shared memory minidump user stream for SystemProfileProto.
pub const SHARED_MEMORY_SYSTEM_PROFILE_MINIDUMP: Feature = Feature {
    name: "kSharedMemorySystemProfileMinidump",
    enabled_by_default: false,
};

/// Whether to always flush Local State immediately after an UMA/UKM log upload.
pub const REPORTING_SERVICE_ALWAYS_FLUSH: Feature = Feature {
    name: "kReportingServiceAlwaysFlush",
    enabled_by_default: false,
};

/// Controls trimming for metrics logs.
pub const METRICS_LOG_TRIMMING: Feature = Feature {
    name: "kMetricsLogTrimming",
    enabled_by_default: true,
};

/// Android only in C++. The constant is here on every platform, and nothing
/// reads it except on Android.
pub const NO_RESET_METRICS_UPLOAD_BACKOFF_ON_FOREGROUND: Feature = Feature {
    name: "kNoResetMetricsUploadBackoffOnForeground",
    enabled_by_default: false,
};

/// Android only in C++. See [`NO_RESET_METRICS_UPLOAD_BACKOFF_ON_FOREGROUND`].
pub const METRICS_LOG_JOB_SCHEDULER_UPLOAD: Feature = Feature {
    name: "kMetricsLogJobSchedulerUpload",
    enabled_by_default: true,
};

/// Android only in C++. See [`NO_RESET_METRICS_UPLOAD_BACKOFF_ON_FOREGROUND`].
pub const METRICS_LOG_JOB_SCHEDULER_UPLOAD_BACKOFF_ON_STOP_TASK: Feature = Feature {
    name: "kMetricsLogJobSchedulerUploadBackoffOnStopTask",
    enabled_by_default: false,
};

/// Creates the ProfileMetricsService. Enabled by default, as a kill-switch.
pub const PER_PROFILE_METRICS: Feature = Feature {
    name: "kPerProfileMetrics",
    enabled_by_default: true,
};

/// Consolidates the application locale logic in MetricsServiceClient.
pub const CONSOLIDATE_METRICS_SERVICE_LOCALES: Feature = Feature {
    name: "kConsolidateMetricsServiceLocales",
    enabled_by_default: false,
};

/// Restructures the metrics privacy settings into a three-state model.
pub const RESTRUCTURE_METRICS_CONSENT_SETTINGS: Feature = Feature {
    name: "kRestructureMetricsConsentSettings",
    enabled_by_default: false,
};

/// No-op runtime mutable feature, enabled by default.
pub const NOOP_RUNTIME_MUTABLE_FEATURE_DEFAULT_ENABLED: Feature = Feature {
    name: "kNoopRuntimeMutableFeatureDefaultEnabled",
    enabled_by_default: true,
};

/// No-op runtime mutable feature, disabled by default.
pub const NOOP_RUNTIME_MUTABLE_FEATURE_VARIATIONS_ENABLED: Feature = Feature {
    name: "kNoopRuntimeMutableFeatureVariationsEnabled",
    enabled_by_default: false,
};

/// No-op runtime mutable features, for the state transitions and saturation.
pub const NOOP_RUNTIME_MUTABLE_1: Feature = Feature {
    name: "kNoopRuntimeMutable1",
    enabled_by_default: true,
};
pub const NOOP_RUNTIME_MUTABLE_2: Feature = Feature {
    name: "kNoopRuntimeMutable2",
    enabled_by_default: false,
};
pub const NOOP_RUNTIME_MUTABLE_3: Feature = Feature {
    name: "kNoopRuntimeMutable3",
    enabled_by_default: true,
};
pub const NOOP_RUNTIME_MUTABLE_4: Feature = Feature {
    name: "kNoopRuntimeMutable4",
    enabled_by_default: false,
};
pub const NOOP_RUNTIME_MUTABLE_5: Feature = Feature {
    name: "kNoopRuntimeMutable5",
    enabled_by_default: true,
};
pub const NOOP_RUNTIME_MUTABLE_6: Feature = Feature {
    name: "kNoopRuntimeMutable6",
    enabled_by_default: false,
};
pub const NOOP_RUNTIME_MUTABLE_7: Feature = Feature {
    name: "kNoopRuntimeMutable7",
    enabled_by_default: true,
};
pub const NOOP_RUNTIME_MUTABLE_8: Feature = Feature {
    name: "kNoopRuntimeMutable8",
    enabled_by_default: false,
};

/// Enables log rotation and uploading in the background on iOS.
pub const IOS_BACKGROUND_METRICS: Feature = Feature {
    name: "kIOSBackgroundMetrics",
    enabled_by_default: false,
};

/// Enables repairing invalid or non-canonical client ID backups on POSIX.
pub const CLIENT_ID_BACKUP_CORRECTNESS_FIX: Feature = Feature {
    name: "kClientIdBackupCorrectnessFix",
    enabled_by_default: false,
};

/// The features that were made runtime mutable, which the C++
/// `base::FeatureList` keeps itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeMutableFeatures {
    names: BTreeSet<&'static str>,
}

impl RuntimeMutableFeatures {
    /// `FeatureList::EnableRuntimeMutability(feature, callback)`. The callback
    /// of C++ is not stored: see [`on_noop_feature_state_changed`].
    pub fn enable_runtime_mutability(&mut self, feature: &Feature) {
        self.names.insert(feature.name);
    }

    /// `FeatureList::IsRuntimeMutabilityEnabledForTesting(feature)`.
    pub fn is_runtime_mutability_enabled_for_testing(&self, feature: &Feature) -> bool {
        self.names.contains(feature.name)
    }
}

/// The observer of the no-op features. In C++ its only effect is a `DVLOG` line,
/// which is left out. It is kept with the C++ parameters.
pub fn on_noop_feature_state_changed(
    _feature: &Feature,
    _field_trial_name: &str,
    _group_name: &str,
    _old_is_enabled: bool,
    _new_is_enabled: bool,
) {
}

/// `EnableNoopRuntimeMutableFeatures(feature_list)`: makes the ten no-op
/// features runtime mutable.
pub fn enable_noop_runtime_mutable_features(features: &mut RuntimeMutableFeatures) {
    for feature in [
        &NOOP_RUNTIME_MUTABLE_FEATURE_DEFAULT_ENABLED,
        &NOOP_RUNTIME_MUTABLE_FEATURE_VARIATIONS_ENABLED,
        &NOOP_RUNTIME_MUTABLE_1,
        &NOOP_RUNTIME_MUTABLE_2,
        &NOOP_RUNTIME_MUTABLE_3,
        &NOOP_RUNTIME_MUTABLE_4,
        &NOOP_RUNTIME_MUTABLE_5,
        &NOOP_RUNTIME_MUTABLE_6,
        &NOOP_RUNTIME_MUTABLE_7,
        &NOOP_RUNTIME_MUTABLE_8,
    ] {
        features.enable_runtime_mutability(feature);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enable_noop_runtime_mutable_features_enables_mutability() {
        let mut features = RuntimeMutableFeatures::default();
        // Initially, they do not have runtime mutability enabled.
        assert!(!features.is_runtime_mutability_enabled_for_testing(
            &NOOP_RUNTIME_MUTABLE_FEATURE_DEFAULT_ENABLED
        ));
        assert!(!features.is_runtime_mutability_enabled_for_testing(
            &NOOP_RUNTIME_MUTABLE_FEATURE_VARIATIONS_ENABLED
        ));
        enable_noop_runtime_mutable_features(&mut features);
        assert!(features.is_runtime_mutability_enabled_for_testing(
            &NOOP_RUNTIME_MUTABLE_FEATURE_DEFAULT_ENABLED
        ));
        assert!(features.is_runtime_mutability_enabled_for_testing(
            &NOOP_RUNTIME_MUTABLE_FEATURE_VARIATIONS_ENABLED
        ));
    }
}
