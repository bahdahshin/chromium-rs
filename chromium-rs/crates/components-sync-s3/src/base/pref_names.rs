// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/pref_names.h`: the names of the sync prefs.
//!
//! The C++ header selects some names by platform. This port defines all of
//! them, since the Linux and ChromeOS sides are the ones that are ported, and
//! the names are plain strings.

/// `syncer::prefs`.
pub mod prefs {
    pub const ENABLE_LOCAL_SYNC_BACKEND: &str = "sync.enable_local_sync_backend";
    pub const LOCAL_SYNC_BACKEND_DIR: &str = "sync.local_sync_backend_dir";
    pub const CLEAN_UP_STATS_TABLE_FROM_ACCOUNT_PASSWORD_STORE: &str =
        "sync.clean_up_stats_table_from_account_password_store";

    /// `syncer::prefs::internal`.
    pub mod internal {
        pub const SYNC_INITIAL_SYNC_FEATURE_SETUP_COMPLETE: &str = "sync.has_setup_completed";
        pub const SYNC_KEEP_EVERYTHING_SYNCED: &str = "sync.keep_everything_synced";
        pub const SELECTED_TYPES_PER_ACCOUNT: &str = "sync.selected_types_per_account";
        pub const SYNC_TRANSPORT_DATA_PER_ACCOUNT: &str = "sync.transport_data_per_account";

        pub const SYNC_DISABLED_VIA_DASHBOARD: &str = "sync.disabled_via_dashboard";
        pub const SYNC_ALL_OS_TYPES: &str = "sync.all_os_types";
        pub const SYNC_OS_APPS: &str = "sync.os_apps";
        pub const SYNC_OS_PREFERENCES: &str = "sync.os_preferences";
        pub const SYNC_WIFI_CONFIGURATIONS: &str = "sync.wifi_configurations";
        pub const SYNC_APPS: &str = "sync.apps";
        pub const SYNC_AUTOFILL: &str = "sync.autofill";
        pub const SYNC_BOOKMARKS: &str = "sync.bookmarks";
        pub const SYNC_COOKIES: &str = "sync.cookies";
        pub const SYNC_EXTENSIONS: &str = "sync.extensions";
        pub const SYNC_HISTORY: &str = "sync.typed_urls";
        pub const SYNC_PASSWORDS: &str = "sync.passwords";
        pub const SYNC_PAYMENTS: &str = "sync.payments";
        pub const SYNC_PREFERENCES: &str = "sync.preferences";
        pub const SYNC_PRODUCT_COMPARISON: &str = "sync.product_comparison";
        pub const SYNC_READING_LIST: &str = "sync.reading_list";
        pub const SYNC_SAVED_TAB_GROUPS: &str = "sync.saved_tab_groups";
        pub const SYNC_TABS: &str = "sync.tabs";
        pub const SYNC_THEMES: &str = "sync.themes";
        pub const SYNC_MANAGED: &str = "sync.managed";
        pub const SYNC_CACHED_PASSPHRASE_TYPE: &str = "sync.cached_passphrase_type";
        pub const SYNC_CACHED_PERSISTENT_AUTH_ERROR_FOR_METRICS: &str =
            "sync.cached_persistent_auth_error";
        pub const SYNC_CACHED_TRUSTED_VAULT_AUTO_UPGRADE_EXPERIMENT_GROUP: &str =
            "sync.cached_trusted_vault_auto_upgrade_experiment_group";
        pub const SYNC_ENCRYPTION_BOOTSTRAP_TOKEN_PER_ACCOUNT: &str =
            "sync.encryption_bootstrap_token_per_account";
        pub const SYNC_PASSPHRASE_PROMPT_MUTED_PRODUCT_VERSION: &str =
            "sync.passphrase_prompt_muted_product_version";
        pub const SYNC_FEATURE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION: &str =
            "sync.feature_status_for_sync_to_signin";
        pub const SYNC_DATA_TYPE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION_PREFIX: &str =
            "sync.data_type_status_for_sync_to_signin";
        pub const MIGRATE_READING_LIST_FROM_LOCAL_TO_ACCOUNT: &str =
            "sync.migrate_reading_list_from_local_to_account";
        pub const MIGRATE_EXTENSIONS_FROM_LOCAL_TO_ACCOUNT: &str =
            "sync.migrate_extensions_from_local_to_account";
        pub const MIGRATE_THEME_FROM_LOCAL_TO_ACCOUNT: &str =
            "sync.migrate_theme_from_local_to_account";
        pub const READING_LIST_PREF_MIGRATED_TO_ACCOUNT: &str =
            "sync.reading_list_pref_migrated_to_account";
        pub const SYNC_TO_SIGNIN_MIGRATION_STATE: &str = "sync.sync_to_signin_migration_state";
        pub const FIRST_TIME_TRIED_TO_MIGRATE_SYNC_FEATURE_PAUSED_TO_SIGNIN: &str =
            "sync.first_time_tried_to_migrate_sync_feature_paused_to_signin";
        pub const WIPED_APPS_AND_APP_SETTINGS_DATA: &str = "sync.wiped_apps_and_app_settings_data";
    }
}
