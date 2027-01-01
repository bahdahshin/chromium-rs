// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/features.{h,cc}`: the feature flags and
//! parameters of Context Hub.
//!
//! The parameters of the `browser::context_hub::mojom` features (`AutoTodos`,
//! `AutoTabGroups`, `SmartSearch`, `ProjectResume`, `Topics`) are declared here
//! with the names and default states of `chrome/browser/ui/webui/context_hub/
//! context_hub.mojom`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// The features of `context_hub.mojom` that the parameters below belong to.
/// Their names and default states are the ones in the mojom file.
mod mojom {
    use chromium_base::feature::Feature;

    pub const AUTO_TABS_GROUPS: Feature = Feature {
        name: "AutoTabGroups",
        enabled_by_default: false,
    };
    pub const AUTO_TODOS: Feature = Feature {
        name: "AutoTodos",
        enabled_by_default: false,
    };
    pub const SMART_SEARCH: Feature = Feature {
        name: "SmartSearch",
        enabled_by_default: false,
    };
    pub const TOPICS: Feature = Feature {
        name: "Topics",
        enabled_by_default: false,
    };
    pub const PROJECT_RESUME: Feature = Feature {
        name: "ProjectResume",
        enabled_by_default: false,
    };
}

/// The main feature flag for the Context Hub service. When disabled,
/// all Context Hub features and services are turned off.
pub const CONTEXT_HUB: Feature = Feature {
    name: "ContextHub",
    enabled_by_default: false,
};

/// Overrides the timeout of the Context Memory Service FetchContext call.
pub const AUTO_TODOS_TIMEOUT_SECONDS: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "auto_todos_timeout_seconds",
    default: TimeDelta::from_secs(30),
};

/// Overrides the inactivity threshold for tab-based todos generation.
pub const TAB_BASED_TODOS_INACTIVITY_THRESHOLD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "tab_based_todos_inactivity_threshold",
    default: TimeDelta::from_hours(1),
};

/// Overrides the timeout for waiting for a tab to finish loading before
/// extracting page content for tab-based todos.
pub const TAB_LOAD_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "tab_load_timeout",
    default: TimeDelta::from_secs(7),
};

/// The interval at which the first-party AutoTodos background job runs.
pub const FIRST_PARTY_AUTO_TODOS_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "first_party_auto_todos_interval",
    default: TimeDelta::from_days(1),
};

/// The maximum number of retries for first-party AutoTodos generation on
/// transient errors.
pub const FIRST_PARTY_AUTO_TODOS_MAX_RETRIES: FeatureParam<i32> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "first_party_auto_todos_max_retries",
    default: 2,
};

/// The initial delay between retries for first-party AutoTodos generation.
pub const FIRST_PARTY_AUTO_TODOS_RETRY_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "first_party_auto_todos_retry_delay",
    default: TimeDelta::from_secs(5),
};

/// The time-to-live (TTL) for auto todos stored in the cache.
pub const AUTO_TODOS_CACHE_TTL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::AUTO_TODOS,
    name: "auto_todos_cache_ttl",
    default: TimeDelta::from_days(30),
};

/// The feature flag for the Memory Banks feature in Context Hub.
pub const MEMORY_BANKS: Feature = Feature {
    name: "MemoryBanks",
    enabled_by_default: false,
};

/// The maximum number of entries to keep in Memory Banks storage.
pub const MAX_MEMORY_BANK_ENTRIES: FeatureParam<usize> = FeatureParam {
    feature: &MEMORY_BANKS,
    name: "max_memory_bank_entries",
    default: 100,
};

/// The maximum number of turns stored in the memory bank chat history cache.
pub const MAX_MEMORY_BANK_CHAT_HISTORY_TURNS: FeatureParam<usize> = FeatureParam {
    feature: &MEMORY_BANKS,
    name: "MaxMemoryBankChatHistoryTurns",
    default: 20,
};

/// The maximum number of image entries per memory bank chat request whose images
/// are fetched and attached to the request. Any other image entries are sent
/// without image bytes.
pub const MAX_MEMORY_BANK_CHAT_IMAGES: FeatureParam<usize> = FeatureParam {
    feature: &MEMORY_BANKS,
    name: "MaxMemoryBankChatImages",
    default: 10,
};

/// The maximum width and height, in pixels, of each image attached to a memory
/// bank chat request. Larger images are downscaled to fit, preserving their
/// aspect ratio, before they are PNG-encoded; non-positive values disable
/// downscaling.
pub const MAX_MEMORY_BANK_CHAT_IMAGE_DIMENSION: FeatureParam<i32> = FeatureParam {
    feature: &MEMORY_BANKS,
    name: "MaxMemoryBankChatImageDimension",
    default: 1024,
};

/// The minimum similarity score a memory bank entry must reach to be returned by
/// semantic search. Defaults to 0.7.
pub const MEMORY_BANK_SEARCH_SCORE_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &MEMORY_BANKS,
    name: "MemoryBankSearchScoreThreshold",
    default: 0.7,
};

/// The maximum number of entries returned by memory bank semantic search.
pub const MAX_MEMORY_BANK_SEARCH_RESULTS: FeatureParam<usize> = FeatureParam {
    feature: &MEMORY_BANKS,
    name: "MaxMemoryBankSearchResults",
    default: 10,
};

/// Enables generating on-device visual captions and including them when
/// computing passage embeddings for image memory bank entries.
pub const MEMORY_BANK_IMAGE_CAPTIONS: Feature = Feature {
    name: "MemoryBankImageCaptions",
    enabled_by_default: false,
};

/// The maximum number of tab groups stored in the in-memory tab group store.
pub const MAX_TAB_GROUPS: FeatureParam<i32> = FeatureParam {
    feature: &mojom::AUTO_TABS_GROUPS,
    name: "max_tab_groups",
    default: 50,
};

/// The maximum number of turns stored in the tab group chat history cache.
pub const MAX_TAB_GROUP_CHAT_HISTORY_TURNS: FeatureParam<usize> = FeatureParam {
    feature: &mojom::AUTO_TABS_GROUPS,
    name: "max_tab_group_chat_history_turns",
    default: 20,
};

/// The feature flag for using SQLite database storage for Context Hub.
/// When disabled, Memory Banks will use in-memory storage if MemoryBanks
/// feature is enabled.
pub const CONTEXT_HUB_DATABASE_STORAGE: Feature = Feature {
    name: "ContextHubDatabaseStorage",
    enabled_by_default: false,
};

/// The feature flag for using TabContextSyncService storage for Memory Banks.
/// When enabled alongside Memory Banks feature, Memory Banks will use
/// TabContextSyncMemoryBank. If Memory Banks is enabled but this flag is false,
/// the impl will proceed to check the kContextHubDatabaseStorage flag above.
pub const CONTEXT_HUB_TAB_CONTEXT_SYNC_STORAGE: Feature = Feature {
    name: "ContextHubTabContextSyncStorage",
    enabled_by_default: false,
};

/// Overrides the timeout of the Context Memory Service FetchContext call for
/// smart search.
pub const SMART_SEARCH_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::SMART_SEARCH,
    name: "smart_search_timeout",
    default: TimeDelta::from_secs(15),
};

/// Overrides the timeout of the Context Memory Service `FetchContext()` call
/// for Project Resume. Defaults to 10 minutes since server-side synthesis
/// across Gmail, Calendar, and Drive can take several minutes.
pub const PROJECT_RESUME_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::PROJECT_RESUME,
    name: "ProjectResumeTimeout",
    default: TimeDelta::from_minutes(10),
};

/// The time-to-live (TTL) for Project Resume cards stored in the in-memory
/// cache.
pub const PROJECT_RESUME_CACHE_TTL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &mojom::PROJECT_RESUME,
    name: "ProjectResumeCacheTtl",
    default: TimeDelta::from_hours(24),
};

/// Whether the fishfood feedback UI and export flow are enabled for Topics.
pub const TOPICS_FISHFOOD_FEEDBACK: FeatureParam<bool> = FeatureParam {
    feature: &mojom::TOPICS,
    name: "fishfood_feedback",
    default: false,
};

/// URL of the Google Form where raters upload exported Topics feedback JSON.
pub const TOPICS_FEEDBACK_FORM_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &mojom::TOPICS,
    name: "feedback_form_url",
    default: "https://docs.google.com/forms/d/e/1FAIpQLScveRiPPpd8I1qCa042yaHr8dj7AphFLtMlzh_WYjkDB1vjMQ/viewform",
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn main_feature_is_disabled_by_default() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&CONTEXT_HUB));
        assert!(!features.is_enabled(&MEMORY_BANKS));
        assert!(!features.is_enabled(&MEMORY_BANK_IMAGE_CAPTIONS));
        assert!(!features.is_enabled(&CONTEXT_HUB_DATABASE_STORAGE));
        assert!(!features.is_enabled(&CONTEXT_HUB_TAB_CONTEXT_SYNC_STORAGE));
    }

    #[test]
    fn feature_names() {
        assert_eq!(CONTEXT_HUB.name, "ContextHub");
        assert_eq!(MEMORY_BANKS.name, "MemoryBanks");
        assert_eq!(MEMORY_BANK_IMAGE_CAPTIONS.name, "MemoryBankImageCaptions");
        assert_eq!(
            CONTEXT_HUB_DATABASE_STORAGE.name,
            "ContextHubDatabaseStorage"
        );
        assert_eq!(
            CONTEXT_HUB_TAB_CONTEXT_SYNC_STORAGE.name,
            "ContextHubTabContextSyncStorage"
        );
    }

    #[test]
    fn defaults_when_feature_is_off() {
        let features = FeatureList::default();
        assert_eq!(
            AUTO_TODOS_TIMEOUT_SECONDS.get(&features),
            TimeDelta::from_secs(30)
        );
        assert_eq!(
            TAB_BASED_TODOS_INACTIVITY_THRESHOLD.get(&features),
            TimeDelta::from_hours(1)
        );
        assert_eq!(TAB_LOAD_TIMEOUT.get(&features), TimeDelta::from_secs(7));
        assert_eq!(
            FIRST_PARTY_AUTO_TODOS_INTERVAL.get(&features),
            TimeDelta::from_days(1)
        );
        assert_eq!(FIRST_PARTY_AUTO_TODOS_MAX_RETRIES.get(&features), 2);
        assert_eq!(
            FIRST_PARTY_AUTO_TODOS_RETRY_DELAY.get(&features),
            TimeDelta::from_secs(5)
        );
        assert_eq!(
            AUTO_TODOS_CACHE_TTL.get(&features),
            TimeDelta::from_days(30)
        );
        assert_eq!(MAX_MEMORY_BANK_ENTRIES.get(&features), 100);
        assert_eq!(MAX_MEMORY_BANK_CHAT_HISTORY_TURNS.get(&features), 20);
        assert_eq!(MAX_MEMORY_BANK_CHAT_IMAGES.get(&features), 10);
        assert_eq!(MAX_MEMORY_BANK_CHAT_IMAGE_DIMENSION.get(&features), 1024);
        assert_eq!(MEMORY_BANK_SEARCH_SCORE_THRESHOLD.get(&features), 0.7);
        assert_eq!(MAX_MEMORY_BANK_SEARCH_RESULTS.get(&features), 10);
        assert_eq!(MAX_TAB_GROUPS.get(&features), 50);
        assert_eq!(MAX_TAB_GROUP_CHAT_HISTORY_TURNS.get(&features), 20);
        assert_eq!(
            SMART_SEARCH_TIMEOUT.get(&features),
            TimeDelta::from_secs(15)
        );
        assert_eq!(
            PROJECT_RESUME_TIMEOUT.get(&features),
            TimeDelta::from_minutes(10)
        );
        assert_eq!(
            PROJECT_RESUME_CACHE_TTL.get(&features),
            TimeDelta::from_hours(24)
        );
        assert!(!TOPICS_FISHFOOD_FEEDBACK.get(&features));
        assert_eq!(
            TOPICS_FEEDBACK_FORM_URL.get_string(&features),
            "https://docs.google.com/forms/d/e/1FAIpQLScveRiPPpd8I1qCa042yaHr8dj7AphFLtMlzh_WYjkDB1vjMQ/viewform"
        );
    }

    #[test]
    fn memory_bank_parameters_can_be_overridden() {
        let mut features = FeatureList::default();
        features.set_enabled(&MEMORY_BANKS, true);
        features.set_param(&MEMORY_BANKS, "max_memory_bank_entries", "7");
        features.set_param(&MEMORY_BANKS, "MaxMemoryBankChatImages", "3");
        features.set_param(&MEMORY_BANKS, "MemoryBankSearchScoreThreshold", "0.25");
        assert_eq!(MAX_MEMORY_BANK_ENTRIES.get(&features), 7);
        assert_eq!(MAX_MEMORY_BANK_CHAT_IMAGES.get(&features), 3);
        assert_eq!(MEMORY_BANK_SEARCH_SCORE_THRESHOLD.get(&features), 0.25);
        // Not set: the default.
        assert_eq!(MAX_MEMORY_BANK_SEARCH_RESULTS.get(&features), 10);
    }

    #[test]
    fn parameter_of_disabled_feature_is_ignored() {
        let mut features = FeatureList::default();
        features.set_param(&MEMORY_BANKS, "max_memory_bank_entries", "7");
        assert_eq!(MAX_MEMORY_BANK_ENTRIES.get(&features), 100);
    }

    #[test]
    fn negative_size_parameter_gives_default() {
        let mut features = FeatureList::default();
        features.set_enabled(&MEMORY_BANKS, true);
        features.set_param(&MEMORY_BANKS, "max_memory_bank_entries", "-1");
        assert_eq!(MAX_MEMORY_BANK_ENTRIES.get(&features), 100);
    }

    #[test]
    fn topics_feedback_form_url_can_be_overridden() {
        let mut features = FeatureList::default();
        features.set_enabled(&mojom::TOPICS, true);
        features.set_param(
            &mojom::TOPICS,
            "feedback_form_url",
            "https://example.test/form",
        );
        features.set_param(&mojom::TOPICS, "fishfood_feedback", "true");
        assert_eq!(
            TOPICS_FEEDBACK_FORM_URL.get_string(&features),
            "https://example.test/form"
        );
        assert!(TOPICS_FISHFOOD_FEEDBACK.get(&features));
    }
}
