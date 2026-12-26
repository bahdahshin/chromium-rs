// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/search_engines_pref_names.h`, for
//! Linux. The name for iOS is not here.

/// `prefs`: the names of the search engine preferences.
pub mod prefs {
    pub const DEFAULT_SEARCH_PROVIDER_GUID: &str = "default_search_provider.guid";
    pub const DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP: &str =
        "default_search_provider.choice_screen_completion_timestamp";
    pub const DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION: &str =
        "default_search_provider.choice_screen_completion_version";
    pub const DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM: &str =
        "default_search_provider.choice_screen_completion_program";
    pub const DEFAULT_SEARCH_PROVIDER_GUEST_MODE_PREPOPULATED_ID: &str =
        "default_search_provider.guest_mode_prepopulated_id";
    pub const DEFAULT_SEARCH_PROVIDER_PENDING_CHOICE_SCREEN_DISPLAY_STATE: &str =
        "default_search_provider.pending_choice_screen_display_state";
    pub const DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_RANDOM_SHUFFLE_SEED: &str =
        "default_search_provider.choice_screen_random_shuffle_seed";
    pub const DEFAULT_SEARCH_PROVIDER_CONTEXT_MENU_ACCESS_ALLOWED: &str =
        "default_search_provider.context_menu_access_allowed";
    pub const DEFAULT_SEARCH_PROVIDER_ENABLED: &str = "default_search_provider.enabled";
    pub const UNACKNOWLEDGED_DEFAULT_SEARCH_ENGINE_RESET_OCCURRED: &str =
        "default_search_provider.reset_occurred";
    pub const DEFAULT_SEARCH_ENGINE_MIRROR_CHECK_RESET_TIME_STAMP: &str =
        "default_search_provider.reset_time";
    pub const RESET_TIME_FOR_LAST_SHOWN_NOTIFICATION: &str =
        "default_search_provider.notification_reset_time";
    pub const SEARCH_PROVIDER_OVERRIDES: &str = "search_provider_overrides";
    pub const SEARCH_PROVIDER_OVERRIDES_VERSION: &str = "search_provider_overrides_version";
    pub const SEARCH_ENGINES_STUDY_GROUP: &str = "search_engines.client_side_study_group";
}
