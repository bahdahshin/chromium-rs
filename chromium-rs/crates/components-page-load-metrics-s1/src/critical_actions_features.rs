// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/critical_actions/core/browser/features.{h,cc}`: the
//! feature flags of `critical_actions::features`.
//!
//! The C++ `IsChatLinkoutsEnabled()` reads the global feature list. Here the
//! `FeatureList` is passed in.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

pub static CRITICAL_ACTION_HISTORY: Feature = Feature {
    name: "CriticalActionHistory",
    enabled_by_default: false,
};

pub static MAX_NAVIGATION_CACHE_CAPACITY: FeatureParam<usize> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_navigation_cache_capacity",
    default: 200,
};

pub static MAX_VISIT_TO_ACTIONS_CACHE_CAPACITY: FeatureParam<usize> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_visit_to_actions_cache_capacity",
    default: 200,
};

pub static MAX_TASK_TO_CONVERSATION_CACHE_CAPACITY: FeatureParam<usize> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_task_to_conversation_cache_capacity",
    default: 200,
};

pub static MAX_TASK_TO_CRITICAL_ACTION_IDS_CACHE_CAPACITY: FeatureParam<usize> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_task_to_critical_action_ids_cache_capacity",
    default: 200,
};

pub static MAX_TASK_TO_ANCHOR_CACHE_CAPACITY: FeatureParam<usize> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_task_to_anchor_cache_capacity",
    default: 200,
};

pub const DEFAULT_MAX_PENDING_DELETIONS: i32 = 100;

pub static MAX_PENDING_DELETIONS: FeatureParam<i32> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_pending_deletions",
    default: DEFAULT_MAX_PENDING_DELETIONS,
};

pub const DEFAULT_MAX_PENDING_VISIT_IDS: i32 = 100_000;

pub static MAX_PENDING_VISIT_IDS: FeatureParam<i32> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "max_pending_visit_ids",
    default: DEFAULT_MAX_PENDING_VISIT_IDS,
};

pub static ENABLE_CHAT_LINKOUTS: FeatureParam<bool> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "enable_chat_linkouts",
    default: true,
};

pub static ENABLE_ACTION_LEVEL_CHAT_LINKOUTS: FeatureParam<bool> = FeatureParam {
    feature: &CRITICAL_ACTION_HISTORY,
    name: "enable_action_level_chat_linkouts",
    default: false,
};

/// `IsChatLinkoutsEnabled()`.
pub fn is_chat_linkouts_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CRITICAL_ACTION_HISTORY) && ENABLE_CHAT_LINKOUTS.get(features)
}

/// `IsActionLevelChatLinkoutsEnabled()`.
pub fn is_action_level_chat_linkouts_enabled(features: &FeatureList) -> bool {
    is_chat_linkouts_enabled(features) && ENABLE_ACTION_LEVEL_CHAT_LINKOUTS.get(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled_with(params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&CRITICAL_ACTION_HISTORY, true);
        for (name, value) in params {
            features.set_param(&CRITICAL_ACTION_HISTORY, name, value);
        }
        features
    }

    #[test]
    fn feature_disabled_disables_all_chat_linkouts() {
        let mut features = FeatureList::default();
        features.set_enabled(&CRITICAL_ACTION_HISTORY, false);
        assert!(!is_chat_linkouts_enabled(&features));
        assert!(!is_action_level_chat_linkouts_enabled(&features));
    }

    #[test]
    fn default_params_when_feature_enabled() {
        let features = enabled_with(&[]);
        assert!(ENABLE_CHAT_LINKOUTS.get(&features));
        assert!(!ENABLE_ACTION_LEVEL_CHAT_LINKOUTS.get(&features));
        assert!(is_chat_linkouts_enabled(&features));
        assert!(!is_action_level_chat_linkouts_enabled(&features));
        assert_eq!(MAX_TASK_TO_ANCHOR_CACHE_CAPACITY.get(&features), 200);
        assert_eq!(MAX_PENDING_DELETIONS.get(&features), 100);
        assert_eq!(MAX_PENDING_VISIT_IDS.get(&features), 100_000);
    }

    #[test]
    fn action_level_chat_linkouts_enabled_when_both_params_true() {
        let features = enabled_with(&[
            ("enable_chat_linkouts", "true"),
            ("enable_action_level_chat_linkouts", "true"),
        ]);
        assert!(is_chat_linkouts_enabled(&features));
        assert!(is_action_level_chat_linkouts_enabled(&features));
    }

    #[test]
    fn action_level_chat_linkouts_ineffective_when_chat_linkouts_disabled() {
        let features = enabled_with(&[
            ("enable_chat_linkouts", "false"),
            ("enable_action_level_chat_linkouts", "true"),
        ]);
        assert!(!is_chat_linkouts_enabled(&features));
        assert!(!is_action_level_chat_linkouts_enabled(&features));
    }

    #[test]
    fn max_task_to_anchor_cache_capacity_override() {
        let features = enabled_with(&[("max_task_to_anchor_cache_capacity", "500")]);
        assert_eq!(MAX_TASK_TO_ANCHOR_CACHE_CAPACITY.get(&features), 500);
    }

    #[test]
    fn negative_cache_capacities_fall_back_to_default() {
        let features = enabled_with(&[
            ("max_navigation_cache_capacity", "-1"),
            ("max_visit_to_actions_cache_capacity", "-1"),
            ("max_task_to_conversation_cache_capacity", "-1"),
            ("max_task_to_critical_action_ids_cache_capacity", "-1"),
            ("max_task_to_anchor_cache_capacity", "-1"),
        ]);
        assert_eq!(
            MAX_NAVIGATION_CACHE_CAPACITY.get(&features),
            MAX_NAVIGATION_CACHE_CAPACITY.default
        );
        assert_eq!(
            MAX_VISIT_TO_ACTIONS_CACHE_CAPACITY.get(&features),
            MAX_VISIT_TO_ACTIONS_CACHE_CAPACITY.default
        );
        assert_eq!(
            MAX_TASK_TO_CONVERSATION_CACHE_CAPACITY.get(&features),
            MAX_TASK_TO_CONVERSATION_CACHE_CAPACITY.default
        );
        assert_eq!(
            MAX_TASK_TO_CRITICAL_ACTION_IDS_CACHE_CAPACITY.get(&features),
            MAX_TASK_TO_CRITICAL_ACTION_IDS_CACHE_CAPACITY.default
        );
        assert_eq!(
            MAX_TASK_TO_ANCHOR_CACHE_CAPACITY.get(&features),
            MAX_TASK_TO_ANCHOR_CACHE_CAPACITY.default
        );
    }

    #[test]
    fn max_pending_deletions_override() {
        let features = enabled_with(&[
            ("max_pending_deletions", "7"),
            ("max_pending_visit_ids", "42"),
        ]);
        assert_eq!(MAX_PENDING_DELETIONS.get(&features), 7);
        assert_eq!(MAX_PENDING_VISIT_IDS.get(&features), 42);
    }
}
