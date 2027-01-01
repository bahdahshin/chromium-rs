// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/preloading/preloading_features.{h,cc}`.
//!
//! The default of `kDSEPrearmDefaultMemoryThresholdMb` is the one for systems
//! other than Android, which is 0.

use chromium_base::feature::{Feature, FeatureParam};

pub const PREWARM: Feature = Feature {
    name: "Prewarm",
    enabled_by_default: true,
};
pub const PREWARM_ZERO_SUGGEST_TRIGGER: Feature = Feature {
    name: "PrewarmZeroSuggestTrigger",
    enabled_by_default: false,
};
pub const PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER: Feature = Feature {
    name: "PrewarmPageLoadAndTabSwitchAfterPaintTrigger",
    enabled_by_default: false,
};
pub const PREWARM_DISABLE_ON_STARTUP: Feature = Feature {
    name: "PrewarmDisableOnStartup",
    enabled_by_default: false,
};

/// `kPrewarmUrlOverride`. The parameter has the default name
/// `PrewarmUrlOverride`, since the macro is given no name.
pub const PREWARM_URL_OVERRIDE: FeatureParam<&'static str> = FeatureParam {
    feature: &PREWARM,
    name: "PrewarmUrlOverride",
    default: "",
};
pub const PREWARM_REVALIDATE: FeatureParam<bool> = FeatureParam {
    feature: &PREWARM,
    name: "revalidate",
    default: false,
};
pub const PREWARM_THROTTLE_PREFETCH: FeatureParam<bool> = FeatureParam {
    feature: &PREWARM,
    name: "throttle_prefetch",
    default: false,
};
pub const PREWARM_THROTTLE_USER_NAVIGATION: FeatureParam<bool> = FeatureParam {
    feature: &PREWARM,
    name: "throttle_user_navigation",
    default: false,
};
pub const FORCE_ENABLE_WITH_DEV_TOOLS: FeatureParam<bool> = FeatureParam {
    feature: &PREWARM,
    name: "force_enable_with_devtools",
    default: false,
};

/// `kDSEPrearmDefaultMemoryThresholdMb` for systems other than Android.
pub const DSE_PREARM_DEFAULT_MEMORY_THRESHOLD_MB: i32 = 0;

/// `kMinMemoryThresholdMb`.
pub const MIN_MEMORY_THRESHOLD_MB: FeatureParam<i32> = FeatureParam {
    feature: &PREWARM,
    name: "min_memory_threshold_mb",
    default: DSE_PREARM_DEFAULT_MEMORY_THRESHOLD_MB,
};
/// `kMaxBlackoutDurationSeconds`, default 86400 (one day).
pub const MAX_BLACKOUT_DURATION_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &PREWARM,
    name: "max_blackout_duration_seconds",
    default: 86400,
};

pub const PRERENDER2_WARM_UP_COMPOSITOR_FOR_BOOKMARK_BAR: Feature = Feature {
    name: "Prerender2WarmUpCompositorForBookmarkBar",
    enabled_by_default: false,
};
pub const PRERENDER2_WARM_UP_COMPOSITOR_FOR_NEW_TAB_PAGE: Feature = Feature {
    name: "Prerender2WarmUpCompositorForNewTabPage",
    enabled_by_default: false,
};
pub const OMNIBOX_DUI_PRERENDERING: Feature = Feature {
    name: "OmniboxDuiPrerendering",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&PREWARM));
        assert!(!features.is_enabled(&PREWARM_DISABLE_ON_STARTUP));
        assert_eq!(PREWARM_URL_OVERRIDE.get_string(&features), "");
        assert!(!PREWARM_REVALIDATE.get(&features));
        assert_eq!(MIN_MEMORY_THRESHOLD_MB.get(&features), 0);
        assert_eq!(MAX_BLACKOUT_DURATION_SECONDS.get(&features), 86400);
    }

    #[test]
    fn parameters_are_read_while_prewarm_is_on() {
        let mut features = FeatureList::default();
        features.set_param(&PREWARM, "min_memory_threshold_mb", "1700");
        features.set_param(&PREWARM, "revalidate", "true");
        assert_eq!(MIN_MEMORY_THRESHOLD_MB.get(&features), 1700);
        assert!(PREWARM_REVALIDATE.get(&features));
        features.set_enabled(&PREWARM, false);
        assert_eq!(MIN_MEMORY_THRESHOLD_MB.get(&features), 0);
        assert!(!PREWARM_REVALIDATE.get(&features));
    }
}
