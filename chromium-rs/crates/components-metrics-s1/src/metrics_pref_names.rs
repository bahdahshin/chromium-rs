// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_pref_names.h`.
//!
//! The Android-only preferences are left out: they are compiled only for
//! `BUILDFLAG(IS_ANDROID)`.

/// Preference paths of the metrics component. The names are the C++ `k`
/// constants without the `k` prefix.
pub mod prefs {
    pub const INSTALL_DATE: &str = "uninstall_metrics.installation_date2";

    pub const METRICS_PROVISIONAL_CLIENT_ID: &str = "user_experience_metrics.provisional_client_id";

    pub const METRICS_CLIENT_ID: &str = "user_experience_metrics.client_id2";

    pub const METRICS_DEFAULT_OPT_IN: &str = "user_experience_metrics.default_opt_in";

    pub const METRICS_INITIAL_LOGS: &str = "user_experience_metrics.initial_logs2";

    pub const METRICS_INITIAL_LOGS_METADATA: &str =
        "user_experience_metrics.unsent_log_metadata.initial_logs";

    pub const METRICS_LIMITED_ENTROPY_RANDOMIZATION_SOURCE: &str =
        "user_experience_metrics.limited_entropy_randomization_source";

    pub const METRICS_LOG_FINALIZED_RECORD_ID: &str =
        "user_experience_metrics.log_finalized_record_id";

    pub const METRICS_LOG_RECORD_ID: &str = "user_experience_metrics.log_record_id";

    pub const METRICS_LOW_ENTROPY_SOURCE: &str = "user_experience_metrics.low_entropy_source3";
    pub const METRICS_OLD_LOW_ENTROPY_SOURCE: &str = "user_experience_metrics.low_entropy_source2";
    pub const METRICS_PSEUDO_LOW_ENTROPY_SOURCE: &str =
        "user_experience_metrics.pseudo_low_entropy_source";

    pub const METRICS_MACHINE_ID: &str = "user_experience_metrics.machine_id";

    pub const METRICS_ONGOING_LOGS: &str = "user_experience_metrics.ongoing_logs2";

    pub const METRICS_ONGOING_LOGS_METADATA: &str =
        "user_experience_metrics.unsent_log_metadata.ongoing_logs";

    pub const METRICS_RESET_IDS: &str = "user_experience_metrics.reset_metrics_ids";

    pub const METRICS_RESET_UKM_CLIENT_ID: &str = "user_experience_metrics.reset_ukm_client_id";

    pub const METRICS_REPORTING_ENABLED: &str = "user_experience_metrics.reporting_enabled";
    pub const METRICS_REPORTING_ENABLED_TIMESTAMP: &str =
        "user_experience_metrics.client_id_timestamp";
    pub const METRICS_SESSION_ID: &str = "user_experience_metrics.session_id";

    pub const METRICS_USER_DEMOGRAPHICS_BIRTH_YEAR_OFFSET: &str = "demographics_birth_year_offset";

    pub const METRICS_LAST_SEEN_PREFIX: &str = "user_experience_metrics.last_seen.";
    pub const METRICS_FILE_METRICS_METADATA: &str = "user_experience_metrics.file_metrics_metadata";

    pub const METRICS_APP_DRIVE_HAS_SEEK_PENALTY: &str =
        "user_experience_metrics.app_drive_has_seek_penalty";
    pub const METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY: &str =
        "user_experience_metrics.user_data_drive_has_seek_penalty";

    pub const CLONED_RESET_COUNT: &str = "cloned_install.count";
    pub const FIRST_CLONED_RESET_TIMESTAMP: &str = "cloned_install.first_timestamp";
    pub const LAST_CLONED_RESET_TIMESTAMP: &str = "cloned_install.last_timestamp";
    pub const SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION: &str =
        "cloned_install.session_start_last_detection_timestamp";

    pub const STABILITY_BROWSER_LAST_LIVE_TIME_STAMP: &str =
        "user_experience_metrics.stability.browser_last_live_timestamp";
    pub const STABILITY_CRASH_COUNT_DUE_TO_GMS_CORE_UPDATE: &str =
        "user_experience_metrics.stability.crash_count_due_to_gms_core_update";

    pub const STABILITY_EXITED_CLEANLY: &str = "user_experience_metrics.stability.exited_cleanly";

    pub const STABILITY_FILE_METRICS_UNSENT_SAMPLES_COUNT: &str =
        "user_experience_metrics.stability.file_metrics_unsent_samples_count";

    pub const STABILITY_FILE_METRICS_UNSENT_FILES_COUNT: &str =
        "user_experience_metrics.stability.file_metrics_unsent_files_count";

    pub const STABILITY_GMS_CORE_VERSION: &str =
        "user_experience_metrics.stability.gms_core_version";

    pub const STABILITY_SAVED_SYSTEM_PROFILE: &str =
        "user_experience_metrics.stability.saved_system_profile";

    pub const STABILITY_SAVED_SYSTEM_PROFILE_HASH: &str =
        "user_experience_metrics.stability.saved_system_profile_hash";

    pub const STABILITY_STATS_BUILD_TIME: &str =
        "user_experience_metrics.stability.stats_buildtime";

    pub const STABILITY_STATS_VERSION: &str = "user_experience_metrics.stability.stats_version";

    pub const STABILITY_SYSTEM_CRASH_COUNT: &str =
        "user_experience_metrics.stability.system_crash_count";

    pub const METRICS_CURRENT_USER_ID: &str = "metrics.current_user_id";
}
