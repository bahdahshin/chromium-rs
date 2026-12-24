// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of the preferences that the search metrics use (pref_names.h/.cc).
//! The C++ names are `k...`; these are the same strings in snake case.

/// Integer pref used by the daily event of the search metrics reporter.
pub const LOCAL_SEARCH_SERVICE_METRICS_DAILY_SAMPLE: &str =
    "local_search_service.metrics.daily_sample";
// Clean up after the service is sandboxed.
pub const LOCAL_SEARCH_SERVICE_SYNC_METRICS_DAILY_SAMPLE: &str =
    "local_search_service_sync.metrics.daily_sample";

/// Integer prefs that back the event counts of the search metrics reporter.
pub const LOCAL_SEARCH_SERVICE_METRICS_CROS_SETTINGS_COUNT: &str =
    "local_search_service.metrics.cros_settings_count";
pub const LOCAL_SEARCH_SERVICE_METRICS_HELP_APP_COUNT: &str =
    "local_search_service.metrics.help_app_count";
pub const LOCAL_SEARCH_SERVICE_METRICS_HELP_APP_LAUNCHER_COUNT: &str =
    "local_search_service.metrics.help_app_launcher_count";
pub const LOCAL_SEARCH_SERVICE_METRICS_PERSONALIZATION_COUNT: &str =
    "local_search_service.metrics.personalization_count";
pub const LOCAL_SEARCH_SERVICE_METRICS_SHORTCUTS_APP_COUNT: &str =
    "local_search_service.metrics.shortcuts_app_count";
// Clean up after the service is sandboxed.
pub const LOCAL_SEARCH_SERVICE_SYNC_METRICS_CROS_SETTINGS_COUNT: &str =
    "local_search_service_sync.metrics.cros_settings_count";
pub const LOCAL_SEARCH_SERVICE_SYNC_METRICS_HELP_APP_COUNT: &str =
    "local_search_service_sync.metrics.help_app_count";
pub const LOCAL_SEARCH_SERVICE_SYNC_METRICS_HELP_APP_LAUNCHER_COUNT: &str =
    "local_search_service_sync.metrics.help_app_launcher_count";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_cpp_strings() {
        assert_eq!(
            LOCAL_SEARCH_SERVICE_SYNC_METRICS_CROS_SETTINGS_COUNT,
            "local_search_service_sync.metrics.cros_settings_count"
        );
        assert_eq!(
            LOCAL_SEARCH_SERVICE_METRICS_SHORTCUTS_APP_COUNT,
            "local_search_service.metrics.shortcuts_app_count"
        );
    }
}
