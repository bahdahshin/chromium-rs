// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/launchpad/features.{h,cc}`.
//!
//! `kLaunchpad` is generated from `launchpad/mojom/features.mojom`: its name is
//! "Launchpad" and it is off by default.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `launchpad::features::kLaunchpad`, from `mojom::features`.
pub const LAUNCHPAD: Feature = Feature {
    name: "Launchpad",
    enabled_by_default: false,
};

/// `kMaxTasksCacheSize`.
pub const MAX_TASKS_CACHE_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "MaxTasksCacheSize",
    default: 150,
};

/// `kEnableFetchTasksCooldown`.
pub const ENABLE_FETCH_TASKS_COOLDOWN: FeatureParam<bool> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "EnableFetchTasksCooldown",
    default: true,
};

/// `kFetchTasksCooldown`.
pub const FETCH_TASKS_COOLDOWN: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "FetchTasksCooldown",
    default: TimeDelta::from_minutes(3),
};

/// `kMaxTaskFeedbackCacheSize`.
pub const MAX_TASK_FEEDBACK_CACHE_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "MaxTaskFeedbackCacheSize",
    default: 30,
};

/// `kDebuggingDocUrl`.
pub const DEBUGGING_DOC_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "DebuggingDocUrl",
    default: "",
};

/// `kBugReportUrl`.
pub const BUG_REPORT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "BugReportUrl",
    default: "",
};

/// `kGeneralFeedbackFormUrl`.
pub const GENERAL_FEEDBACK_FORM_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "GeneralFeedbackFormUrl",
    default: "https://forms.gle/sfEC2J7QBuz6zmbD7",
};

/// `kTaskLevelFeedbackFormUrl`.
pub const TASK_LEVEL_FEEDBACK_FORM_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "TaskLevelFeedbackFormUrl",
    default: "https://docs.google.com/forms/d/e/1FAIpQLSdKC1R7AWz6L0rRlCsCkF9cT7Q4KqGCU8mfT2qNFyWscUVo8g/viewform",
};

/// `kBackgroundTaskGeneration`.
pub const BACKGROUND_TASK_GENERATION: FeatureParam<bool> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "BackgroundTaskGeneration",
    default: true,
};

/// `kBackgroundTaskGenerationInterval`.
pub const BACKGROUND_TASK_GENERATION_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "BackgroundTaskGenerationInterval",
    default: TimeDelta::from_days(1),
};

/// `kTaskGenerationTimeout`.
pub const TASK_GENERATION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "TaskGenerationTimeout",
    default: TimeDelta::from_minutes(10),
};

/// `kBackgroundTaskGenerationMaxRetries`.
pub const BACKGROUND_TASK_GENERATION_MAX_RETRIES: FeatureParam<i32> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "BackgroundTaskGenerationMaxRetries",
    default: 2,
};

/// `kBackgroundTaskGenerationRetryDelay`.
pub const BACKGROUND_TASK_GENERATION_RETRY_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "BackgroundTaskGenerationRetryDelay",
    default: TimeDelta::from_secs(5),
};

/// `kBackgroundTaskGenerationMaxRetryDelay`.
pub const BACKGROUND_TASK_GENERATION_MAX_RETRY_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LAUNCHPAD,
    name: "BackgroundTaskGenerationMaxRetryDelay",
    default: TimeDelta::from_minutes(10),
};

/// `IsBackgroundTaskGenerationEnabled`: the feature is on and its
/// `kBackgroundTaskGeneration` parameter is true.
pub fn is_background_task_generation_enabled(
    features: &chromium_base::feature::FeatureList,
) -> bool {
    features.is_enabled(&LAUNCHPAD) && BACKGROUND_TASK_GENERATION.get(features)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(!is_background_task_generation_enabled(&features));
        assert_eq!(MAX_TASKS_CACHE_SIZE.get(&features), 150);
        assert_eq!(MAX_TASK_FEEDBACK_CACHE_SIZE.get(&features), 30);
        assert_eq!(
            FETCH_TASKS_COOLDOWN.get(&features),
            TimeDelta::from_minutes(3)
        );
        assert_eq!(BACKGROUND_TASK_GENERATION_MAX_RETRIES.get(&features), 2);
        assert_eq!(
            BACKGROUND_TASK_GENERATION_INTERVAL.get(&features),
            TimeDelta::from_days(1)
        );
        assert_eq!(DEBUGGING_DOC_URL.get_string(&features), "");
        assert_eq!(
            GENERAL_FEEDBACK_FORM_URL.get_string(&features),
            "https://forms.gle/sfEC2J7QBuz6zmbD7"
        );
    }

    #[test]
    fn enabled_feature_with_defaults_generates_tasks() {
        let mut features = FeatureList::default();
        features.set_enabled(&LAUNCHPAD, true);
        assert!(is_background_task_generation_enabled(&features));
        features.set_param(&LAUNCHPAD, "BackgroundTaskGeneration", "false");
        assert!(!is_background_task_generation_enabled(&features));
    }
}
