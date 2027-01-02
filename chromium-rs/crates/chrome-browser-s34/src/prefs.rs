// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/prefs.h` and `prefs.cc`.

use chromium_base::time::Time;
use components_prefs_s1::pref_registry_simple::{PrefRegistrySimple, DEFAULT_FLAGS};

/// `context_hub::prefs::kContextHubLastAutoTodosGenerationTime`.
pub const CONTEXT_HUB_LAST_AUTO_TODOS_GENERATION_TIME: &str =
    "context_hub.last_auto_todos_generation_time";

/// `context_hub::prefs::kContextHubTabContextSyncContainerId`.
pub const CONTEXT_HUB_TAB_CONTEXT_SYNC_CONTAINER_ID: &str =
    "context_hub.tab_context_sync.container_id";

/// `context_hub::prefs::kContextHubTopicsFishfoodFeedback`: a dictionary of
/// fishfood Topic feedback keyed by topic id. Only populated while the
/// `fishfood_feedback` param of kTopics is enabled; cleared on startup otherwise.
pub const CONTEXT_HUB_TOPICS_FISHFOOD_FEEDBACK: &str = "context_hub.topics.fishfood_feedback";

/// `context_hub::prefs::kContextHubBrowseMemoryBanksShortcut`: the user's keyboard
/// shortcut that opens the Memory Banks search palette, in `ui::Command`
/// accelerator string format. Empty when no shortcut is set, which is the default.
pub const CONTEXT_HUB_BROWSE_MEMORY_BANKS_SHORTCUT: &str =
    "context_hub.memory_banks.browse_shortcut";

/// `context_hub::prefs::kContextHubAutoTabGroupsPreferences`: the user's Auto Tab
/// Groups preferences, a short markdown document. Empty means the defaults apply.
pub const CONTEXT_HUB_AUTO_TAB_GROUPS_PREFERENCES: &str = "context_hub.auto_tab_groups.preferences";

/// `context_hub::prefs::RegisterProfilePrefs`: registers the profile prefs of
/// Context Hub with their defaults.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_time_pref(
        CONTEXT_HUB_LAST_AUTO_TODOS_GENERATION_TIME,
        Time::default(),
        DEFAULT_FLAGS,
    );
    registry.register_string_pref(CONTEXT_HUB_TAB_CONTEXT_SYNC_CONTAINER_ID, "", DEFAULT_FLAGS);
    registry.register_dictionary_pref(CONTEXT_HUB_TOPICS_FISHFOOD_FEEDBACK, DEFAULT_FLAGS);
    registry.register_string_pref(CONTEXT_HUB_BROWSE_MEMORY_BANKS_SHORTCUT, "", DEFAULT_FLAGS);
    registry.register_string_pref(CONTEXT_HUB_AUTO_TAB_GROUPS_PREFERENCES, "", DEFAULT_FLAGS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::pref_registry::RegisteredPrefType;

    #[test]
    fn registers_every_pref_with_its_type() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        let pref_registry = registry.registry();
        assert_eq!(
            pref_registry.get_registered_pref_type(CONTEXT_HUB_LAST_AUTO_TODOS_GENERATION_TIME),
            Some(RegisteredPrefType::Time)
        );
        for path in [
            CONTEXT_HUB_TAB_CONTEXT_SYNC_CONTAINER_ID,
            CONTEXT_HUB_TOPICS_FISHFOOD_FEEDBACK,
            CONTEXT_HUB_BROWSE_MEMORY_BANKS_SHORTCUT,
            CONTEXT_HUB_AUTO_TAB_GROUPS_PREFERENCES,
        ] {
            assert_eq!(
                pref_registry.get_registered_pref_type(path),
                Some(RegisteredPrefType::Other),
                "{path}"
            );
        }
    }

    #[test]
    fn pref_names_match_the_cxx_strings() {
        assert_eq!(
            CONTEXT_HUB_LAST_AUTO_TODOS_GENERATION_TIME,
            "context_hub.last_auto_todos_generation_time"
        );
        assert_eq!(
            CONTEXT_HUB_TAB_CONTEXT_SYNC_CONTAINER_ID,
            "context_hub.tab_context_sync.container_id"
        );
        assert_eq!(
            CONTEXT_HUB_TOPICS_FISHFOOD_FEEDBACK,
            "context_hub.topics.fishfood_feedback"
        );
        assert_eq!(
            CONTEXT_HUB_BROWSE_MEMORY_BANKS_SHORTCUT,
            "context_hub.memory_banks.browse_shortcut"
        );
        assert_eq!(
            CONTEXT_HUB_AUTO_TAB_GROUPS_PREFERENCES,
            "context_hub.auto_tab_groups.preferences"
        );
    }
}
