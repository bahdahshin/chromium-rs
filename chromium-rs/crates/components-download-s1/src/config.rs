// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/config.h` and
//! `config.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::strings::string_to_int;
use chromium_base::time::TimeDelta;

use crate::features::DOWNLOAD_SERVICE_FEATURE;

/// Configuration name for battery query interval, measured in seconds.
pub const BATTERY_QUERY_INTERVAL_CONFIG: &str = "battery_query_interval_seconds";

/// Configuration name for download battery percentage.
pub const DOWNLOAD_BATTERY_PERCENTAGE_CONFIG: &str = "download_battery_percentage";

/// Configuration name for max concurrent downloads.
pub const MAX_CONCURRENT_DOWNLOADS_CONFIG: &str = "max_concurrent_downloads";

/// Configuration name for maximum running downloads.
pub const MAX_RUNNING_DOWNLOADS_CONFIG: &str = "max_running_downloads";

/// Configuration name for maximum scheduled downloads.
pub const MAX_SCHEDULED_DOWNLOADS_CONFIG: &str = "max_scheduled_downloads";

/// Configuration name for maximum retry count.
pub const MAX_RETRY_COUNT_CONFIG: &str = "max_retry_count";

/// Configuration name for maximum resumption count.
pub const MAX_RESUMPTION_COUNT_CONFIG: &str = "max_resumption_count";

/// Configuration name for file keep alive time.
pub const FILE_KEEP_ALIVE_TIME_MINUTES_CONFIG: &str = "file_keep_alive_time_minutes";

/// Configuration name for maximum duration that the file can be kept alive.
pub const MAX_FILE_KEEP_ALIVE_TIME_MINUTES_CONFIG: &str = "max_file_keep_alive_time_minutes";

/// Configuration name for file keep alive time.
pub const FILE_CLEANUP_WINDOW_MINUTES_CONFIG: &str = "file_cleanup_window";

/// Configuration name for window start time.
pub const WINDOW_START_TIME_SECONDS_CONFIG: &str = "window_start_time_seconds";

/// Configuration name for window end time.
pub const WINDOW_END_TIME_SECONDS_CONFIG: &str = "window_end_time_seconds";

/// Configuration name for start up delay, measured in milliseconds.
pub const NETWORK_STARTUP_DELAY_MS_CONFIG: &str = "start_up_delay_ms";

/// Configuration name for start up delay when triggered from a background
/// task, measured in milliseconds.
pub const NETWORK_STARTUP_DELAY_BACKGROUND_TASK_MS_CONFIG: &str =
    "start_up_delay_background_task_ms";

/// Configuration name for the delay to notify network status change, measured
/// in milliseconds.
pub const NETWORK_CHANGE_DELAY_MS_CONFIG: &str = "network_change_delay_ms";

/// Default delay to notify the observer after a navigation completes.
pub const DEFAULT_NAVIGATION_COMPLETION_DELAY: TimeDelta = TimeDelta::from_secs(30);

/// Default timeout for a navigation.
pub const DEFAULT_NAVIGATION_TIMEOUT_DELAY: TimeDelta = TimeDelta::from_secs(300);

/// Configuration name for the download resumption delay after a navigation
/// completes, measured in seconds.
pub const NAVIGATION_COMPLETION_DELAY_SECONDS_CONFIG: &str = "navigation_completion_delay_seconds";

/// Configuration name for the timeout value from the start of a navigation
/// after which if still no response, download service will resume. Measured in
/// seconds.
pub const NAVIGATION_TIMEOUT_DELAY_SECONDS_CONFIG: &str = "navigation_timeout_delay_seconds";

/// Configuration name for the minimum timeout value after which an upload can
/// be killed if the client still hasn't responded with the upload data.
/// Measured in seconds.
pub const PENDING_UPLOAD_TIMEOUT_DELAY_SECONDS_CONFIG: &str =
    "pending_upload_timeout_delay_seconds";

/// Configuration name for the retry delay when the download is failed,
/// measured in milliseconds.
pub const DOWNLOAD_RETRY_DELAY_MS_CONFIG: &str = "retry_delay_ms";

const DEFAULT_BATTERY_QUERY_INTERVAL: TimeDelta = TimeDelta::from_secs(120);
const DEFAULT_DOWNLOAD_BATTERY_PERCENTAGE: i32 = 50;
const DEFAULT_MAX_CONCURRENT_DOWNLOADS: u32 = 4;
const DEFAULT_MAX_RUNNING_DOWNLOADS: u32 = 2;
const DEFAULT_MAX_SCHEDULED_DOWNLOADS: u32 = 15;
const DEFAULT_MAX_RETRY_COUNT: u32 = 5;
const DEFAULT_MAX_RESUMPTION_COUNT: u32 = 15;
/// Keep the file alive for 12 hours by default.
const DEFAULT_FILE_KEEP_ALIVE_TIME: TimeDelta = TimeDelta::from_hours(12);
/// Default is 7 days.
const DEFAULT_MAX_FILE_KEEP_ALIVE_TIME: TimeDelta = TimeDelta::from_days(7);
/// The system will schedule a cleanup task within this window.
const DEFAULT_FILE_CLEANUP_WINDOW: TimeDelta = TimeDelta::from_hours(24);
/// Default value for the start window time for OS to schedule background task.
const DEFAULT_WINDOW_START_TIME: TimeDelta = TimeDelta::from_minutes(5);
/// Default value for the end window time for OS to schedule background task.
const DEFAULT_WINDOW_END_TIME: TimeDelta = TimeDelta::from_hours(8);
/// Default value for start up delay to wait for network stack ready.
const DEFAULT_NETWORK_STARTUP_DELAY: TimeDelta = TimeDelta::from_secs(2);
/// Default value for start up delay to wait for network stack ready when
/// triggered from a background task.
/// The default delay to notify the observer when network changes from
/// disconnected to connected.
const DEFAULT_NETWORK_CHANGE_DELAY: TimeDelta = TimeDelta::from_secs(5);
/// The default timeout for a pending upload.
const DEFAULT_PENDING_UPLOAD_TIMEOUT_DELAY: TimeDelta = TimeDelta::from_secs(30);
/// The default value of download retry delay when the download is failed.
const DEFAULT_DOWNLOAD_RETRY_DELAY: TimeDelta = TimeDelta::from_secs(20);

/// Download service configuration.
///
/// Loaded based on experiment parameters from the server. Use default values if
/// no server configuration was detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Configuration {
    /// An interval to throttle battery status queries.
    pub battery_query_interval: TimeDelta,
    /// Minimum battery percentage to start the background task or start the
    /// download when battery requirement is sensitive.
    pub download_battery_percentage: i32,
    /// The maximum number of downloads the DownloadService can have currently
    /// in Active or Paused states.
    pub max_concurrent_downloads: u32,
    /// The maximum number of downloads the DownloadService can have currently
    /// in only Active state.
    pub max_running_downloads: u32,
    /// The maximum number of downloads that are scheduled for each client
    /// using the download service.
    pub max_scheduled_downloads: u32,
    /// The maximum number of retries before the download is aborted.
    pub max_retry_count: u32,
    /// The maximum number of conceptually 'free' resumptions before the
    /// download is aborted. This is a failsafe to prevent constantly hammering
    /// the source.
    pub max_resumption_count: u32,
    /// The time that the download service will keep the files around before
    /// deleting them if the client hasn't handle the files.
    pub file_keep_alive_time: TimeDelta,
    /// The maximum time that the download service can keep the files around
    /// before forcefully deleting them even if the client doesn't agree.
    pub max_file_keep_alive_time: TimeDelta,
    /// The length of the flexible time window during which the scheduler must
    /// schedule a file cleanup task.
    pub file_cleanup_window: TimeDelta,
    /// The start window time for OS to schedule background task. The OS will
    /// trigger the background task in this window.
    pub window_start_time: TimeDelta,
    /// The end window time for OS to schedule background task. The OS will
    /// trigger the background task in this window.
    pub window_end_time: TimeDelta,
    /// The delay to initialize internal components to wait for network stack
    /// ready.
    pub network_startup_delay: TimeDelta,
    /// The delay to initialize internal components to wait for network stack
    /// ready when triggered from a background task.
    pub network_startup_delay_backgroud_task: TimeDelta,
    /// The delay to notify network status changes.
    pub network_change_delay: TimeDelta,
    /// The delay to notify about the navigation completion.
    pub navigation_completion_delay: TimeDelta,
    /// The timeout to wait for after a navigation starts.
    pub navigation_timeout_delay: TimeDelta,
    /// The minimum timeout after which upload entries waiting on data from
    /// their clients might be killed.
    pub pending_upload_timeout_delay: TimeDelta,
    /// The delay to retry a download when the download is failed.
    pub download_retry_delay: TimeDelta,
}

impl Default for Configuration {
    /// `Configuration::Configuration()`. The C++ constructor does not set
    /// `network_startup_delay_backgroud_task`, so it stays zero here.
    fn default() -> Self {
        Self {
            battery_query_interval: DEFAULT_BATTERY_QUERY_INTERVAL,
            download_battery_percentage: DEFAULT_DOWNLOAD_BATTERY_PERCENTAGE,
            max_concurrent_downloads: DEFAULT_MAX_CONCURRENT_DOWNLOADS,
            max_running_downloads: DEFAULT_MAX_RUNNING_DOWNLOADS,
            max_scheduled_downloads: DEFAULT_MAX_SCHEDULED_DOWNLOADS,
            max_retry_count: DEFAULT_MAX_RETRY_COUNT,
            max_resumption_count: DEFAULT_MAX_RESUMPTION_COUNT,
            file_keep_alive_time: DEFAULT_FILE_KEEP_ALIVE_TIME,
            max_file_keep_alive_time: DEFAULT_MAX_FILE_KEEP_ALIVE_TIME,
            file_cleanup_window: DEFAULT_FILE_CLEANUP_WINDOW,
            window_start_time: DEFAULT_WINDOW_START_TIME,
            window_end_time: DEFAULT_WINDOW_END_TIME,
            network_startup_delay: DEFAULT_NETWORK_STARTUP_DELAY,
            network_startup_delay_backgroud_task: TimeDelta::ZERO,
            network_change_delay: DEFAULT_NETWORK_CHANGE_DELAY,
            navigation_completion_delay: DEFAULT_NAVIGATION_COMPLETION_DELAY,
            navigation_timeout_delay: DEFAULT_NAVIGATION_TIMEOUT_DELAY,
            pending_upload_timeout_delay: DEFAULT_PENDING_UPLOAD_TIMEOUT_DELAY,
            download_retry_delay: DEFAULT_DOWNLOAD_RETRY_DELAY,
        }
    }
}

/// `base::saturated_cast<int>` of a `uint32_t`.
fn saturated_int(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// `GetFinchConfigUInt()`: the parameter `name` of the download service
/// feature, or `default_value` when the feature is off, the parameter is not
/// set, or its value is not a `uint32_t`.
///
/// The feature state is read from `features`, which the caller passes in
/// instead of the global feature list.
fn get_finch_config_u32(features: &FeatureList, name: &str, default_value: u32) -> u32 {
    features
        .param(&DOWNLOAD_SERVICE_FEATURE, name)
        .and_then(string_to_int::<u32>)
        .unwrap_or(default_value)
}

/// `Configuration::CreateFromFinch()`. Reads every setting from the parameters
/// of the download service feature in `features`. Each default is the value
/// that the C++ passes to `GetFinchConfigUInt()`, in the unit of the setting.
pub fn create_from_finch(features: &FeatureList) -> Box<Configuration> {
    let mut config = Box::new(Configuration::default());
    config.battery_query_interval = TimeDelta::from_secs(i64::from(saturated_int(
        get_finch_config_u32(features, BATTERY_QUERY_INTERVAL_CONFIG, 120),
    )));
    config.download_battery_percentage = saturated_int(get_finch_config_u32(
        features,
        DOWNLOAD_BATTERY_PERCENTAGE_CONFIG,
        DEFAULT_DOWNLOAD_BATTERY_PERCENTAGE as u32,
    ));
    config.max_concurrent_downloads = get_finch_config_u32(
        features,
        MAX_CONCURRENT_DOWNLOADS_CONFIG,
        DEFAULT_MAX_CONCURRENT_DOWNLOADS,
    );
    config.max_running_downloads = get_finch_config_u32(
        features,
        MAX_RUNNING_DOWNLOADS_CONFIG,
        DEFAULT_MAX_RUNNING_DOWNLOADS,
    );
    config.max_scheduled_downloads = get_finch_config_u32(
        features,
        MAX_SCHEDULED_DOWNLOADS_CONFIG,
        DEFAULT_MAX_SCHEDULED_DOWNLOADS,
    );
    config.max_retry_count =
        get_finch_config_u32(features, MAX_RETRY_COUNT_CONFIG, DEFAULT_MAX_RETRY_COUNT);
    config.max_resumption_count = get_finch_config_u32(
        features,
        MAX_RESUMPTION_COUNT_CONFIG,
        DEFAULT_MAX_RESUMPTION_COUNT,
    );
    config.file_keep_alive_time = TimeDelta::from_minutes(i64::from(saturated_int(
        get_finch_config_u32(features, FILE_KEEP_ALIVE_TIME_MINUTES_CONFIG, 720),
    )));
    config.max_file_keep_alive_time = TimeDelta::from_minutes(i64::from(saturated_int(
        get_finch_config_u32(features, MAX_FILE_KEEP_ALIVE_TIME_MINUTES_CONFIG, 10080),
    )));
    config.file_cleanup_window = TimeDelta::from_minutes(i64::from(saturated_int(
        get_finch_config_u32(features, FILE_CLEANUP_WINDOW_MINUTES_CONFIG, 1440),
    )));
    config.window_start_time = TimeDelta::from_secs(i64::from(saturated_int(
        get_finch_config_u32(features, WINDOW_START_TIME_SECONDS_CONFIG, 300),
    )));
    config.window_end_time = TimeDelta::from_secs(i64::from(saturated_int(get_finch_config_u32(
        features,
        WINDOW_END_TIME_SECONDS_CONFIG,
        28800,
    ))));
    config.network_startup_delay = TimeDelta::from_millis(i64::from(saturated_int(
        get_finch_config_u32(features, NETWORK_STARTUP_DELAY_MS_CONFIG, 2000),
    )));
    config.network_startup_delay_backgroud_task =
        TimeDelta::from_millis(i64::from(saturated_int(get_finch_config_u32(
            features,
            NETWORK_STARTUP_DELAY_BACKGROUND_TASK_MS_CONFIG,
            5000,
        ))));
    config.network_change_delay = TimeDelta::from_millis(i64::from(saturated_int(
        get_finch_config_u32(features, NETWORK_CHANGE_DELAY_MS_CONFIG, 5000),
    )));
    config.navigation_completion_delay = TimeDelta::from_secs(i64::from(saturated_int(
        get_finch_config_u32(features, NAVIGATION_COMPLETION_DELAY_SECONDS_CONFIG, 30),
    )));
    config.navigation_timeout_delay = TimeDelta::from_secs(i64::from(saturated_int(
        get_finch_config_u32(features, NAVIGATION_TIMEOUT_DELAY_SECONDS_CONFIG, 300),
    )));
    config.pending_upload_timeout_delay = TimeDelta::from_secs(i64::from(saturated_int(
        get_finch_config_u32(features, PENDING_UPLOAD_TIMEOUT_DELAY_SECONDS_CONFIG, 30),
    )));
    config.download_retry_delay = TimeDelta::from_millis(i64::from(saturated_int(
        get_finch_config_u32(features, DOWNLOAD_RETRY_DELAY_MS_CONFIG, 20000),
    )));
    config
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    fn features_with(params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&DOWNLOAD_SERVICE_FEATURE, true);
        for (name, value) in params {
            features.set_param(&DOWNLOAD_SERVICE_FEATURE, name, value);
        }
        features
    }

    #[test]
    fn default_constructor_values() {
        let config = Configuration::default();
        assert_eq!(config.battery_query_interval, TimeDelta::from_secs(120));
        assert_eq!(config.download_battery_percentage, 50);
        assert_eq!(config.max_concurrent_downloads, 4);
        assert_eq!(config.max_running_downloads, 2);
        assert_eq!(config.max_scheduled_downloads, 15);
        assert_eq!(config.max_retry_count, 5);
        assert_eq!(config.max_resumption_count, 15);
        assert_eq!(config.file_keep_alive_time, TimeDelta::from_hours(12));
        assert_eq!(config.max_file_keep_alive_time, TimeDelta::from_days(7));
        assert_eq!(config.file_cleanup_window, TimeDelta::from_hours(24));
        assert_eq!(config.window_start_time, TimeDelta::from_minutes(5));
        assert_eq!(config.window_end_time, TimeDelta::from_hours(8));
        assert_eq!(config.network_startup_delay, TimeDelta::from_secs(2));
        // The constructor does not set this field.
        assert_eq!(config.network_startup_delay_backgroud_task, TimeDelta::ZERO);
        assert_eq!(config.network_change_delay, TimeDelta::from_secs(5));
        assert_eq!(config.navigation_completion_delay, TimeDelta::from_secs(30));
        assert_eq!(config.navigation_timeout_delay, TimeDelta::from_secs(300));
        assert_eq!(
            config.pending_upload_timeout_delay,
            TimeDelta::from_secs(30)
        );
        assert_eq!(config.download_retry_delay, TimeDelta::from_secs(20));
    }

    #[test]
    fn finch_defaults_when_feature_is_off() {
        let config = create_from_finch(&FeatureList::default());
        // Finch sets this field; the constructor leaves it zero.
        let expected = Configuration {
            network_startup_delay_backgroud_task: TimeDelta::from_secs(5),
            ..Configuration::default()
        };
        assert_eq!(*config, expected);
    }

    #[test]
    fn finch_values_are_read() {
        let features = features_with(&[
            (MAX_CONCURRENT_DOWNLOADS_CONFIG, "7"),
            (DOWNLOAD_BATTERY_PERCENTAGE_CONFIG, "+60"),
            (NETWORK_STARTUP_DELAY_BACKGROUND_TASK_MS_CONFIG, "1234"),
            (FILE_KEEP_ALIVE_TIME_MINUTES_CONFIG, "90"),
        ]);
        let config = create_from_finch(&features);
        assert_eq!(config.max_concurrent_downloads, 7);
        assert_eq!(config.download_battery_percentage, 60);
        assert_eq!(
            config.network_startup_delay_backgroud_task,
            TimeDelta::from_millis(1234)
        );
        assert_eq!(config.file_keep_alive_time, TimeDelta::from_minutes(90));
        // Not set: the default.
        assert_eq!(config.max_running_downloads, 2);
    }

    #[test]
    fn finch_invalid_values_use_defaults() {
        let features = features_with(&[
            (MAX_RUNNING_DOWNLOADS_CONFIG, " 3"),
            (MAX_RETRY_COUNT_CONFIG, "-1"),
            (MAX_RESUMPTION_COUNT_CONFIG, "4294967296"),
            (WINDOW_END_TIME_SECONDS_CONFIG, ""),
        ]);
        let config = create_from_finch(&features);
        assert_eq!(config.max_running_downloads, 2);
        assert_eq!(config.max_retry_count, 5);
        assert_eq!(config.max_resumption_count, 15);
        assert_eq!(config.window_end_time, TimeDelta::from_hours(8));
    }

    #[test]
    fn finch_values_saturate_at_int_max() {
        let features = features_with(&[(WINDOW_START_TIME_SECONDS_CONFIG, "4000000000")]);
        let config = create_from_finch(&features);
        assert_eq!(
            config.window_start_time,
            TimeDelta::from_secs(i64::from(i32::MAX))
        );
    }

    #[test]
    fn finch_values_are_ignored_when_feature_is_off() {
        let mut features = FeatureList::default();
        features.set_param(
            &DOWNLOAD_SERVICE_FEATURE,
            MAX_CONCURRENT_DOWNLOADS_CONFIG,
            "9",
        );
        let config = create_from_finch(&features);
        assert_eq!(config.max_concurrent_downloads, 4);
    }
}
