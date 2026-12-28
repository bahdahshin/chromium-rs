// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/metric_default_utils.{h,cc}`.
//!
//! The C++ `base::FeatureList::IsEnabled` is global. Here the feature list is
//! passed to the functions that read it.

use chromeos_ash_s10::metric_rate_controller::ENABLE_TELEMETRY_TESTING_RATES;
use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;

// IMPORTANT: If you are updating any of the values in this file please
// make sure you keep it in sync with the comments in the proto:
// components/reporting/proto/synced/metric_data.proto

/// Default app telemetry collection rate.
pub const DEFAULT_APP_USAGE_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(15);

/// Default audio telemetry collection rate.
pub const DEFAULT_AUDIO_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(15);

/// Default runtime counters telemetry collection rate.
pub const DEFAULT_RUNTIME_COUNTERS_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_days(1);

/// Default metric collection rate used for testing purposes.
pub const DEFAULT_COLLECTION_RATE_FOR_TESTING: TimeDelta = TimeDelta::from_minutes(2);

/// Default device activity heartbeat collection rate.
pub const DEFAULT_DEVICE_ACTIVITY_HEARTBEAT_COLLECTION_RATE: TimeDelta =
    TimeDelta::from_minutes(15);

/// Default Kiosk Heartbeat activity collection rate
pub const DEFAULT_HEARTBEAT_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(2);

/// Default Kiosk Vision telemetry collection rate
pub const DEFAULT_KIOSK_VISION_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(2);

/// Default event checking rate for testing purposes.
pub const DEFAULT_EVENT_CHECKING_RATE_FOR_TESTING: TimeDelta = TimeDelta::from_minutes(1);

/// Default network telemetry collection rate.
pub const DEFAULT_NETWORK_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(60);

/// Default network telemetry event checking rate.
pub const DEFAULT_NETWORK_TELEMETRY_EVENT_CHECKING_RATE: TimeDelta = TimeDelta::from_minutes(10);

/// Default record upload frequency.
pub const DEFAULT_REPORT_UPLOAD_FREQUENCY: TimeDelta = TimeDelta::from_hours(3);

/// Default record upload frequency used for testing purposes.
pub const DEFAULT_REPORT_UPLOAD_FREQUENCY_FOR_TESTING: TimeDelta = TimeDelta::from_minutes(5);

/// Default record upload frequency for KioskHeartbeats.
pub const DEFAULT_KIOSK_HEARTBEAT_UPLOAD_FREQUENCY: TimeDelta = TimeDelta::from_minutes(2);

/// Default record upload frequency for KioskHeartbeats.
pub const DEFAULT_KIOSK_HEARTBEAT_UPLOAD_FREQUENCY_FOR_TESTING: TimeDelta =
    TimeDelta::from_minutes(1);

/// Default website telemetry collection rate.
pub const DEFAULT_WEBSITE_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(15);

/// Initial metric reporting collection delay.
pub const INITIAL_COLLECTION_DELAY: TimeDelta = TimeDelta::from_minutes(1);

/// Peripheral collection delay to mitigate the race
/// condition where CrosHealthD may query fwupd before it has a chance to read
/// all of the USB devices that are plugged into the machine.
pub const PERIPHERAL_COLLECTION_DELAY: TimeDelta = TimeDelta::from_secs(5);

/// Initial metric reporting upload delay.
pub const INITIAL_UPLOAD_DELAY: TimeDelta = TimeDelta::from_minutes(3);

/// Minimum usage time threshold for app usage reporting.
pub const MINIMUM_APP_USAGE_TIME: TimeDelta = TimeDelta::from_millis(1);

/// Minimum usage time threshold for website usage reporting.
pub const MINIMUM_WEBSITE_USAGE_TIME: TimeDelta = TimeDelta::from_millis(1);

/// App event reporting rate limiter configuration.
pub const APP_EVENTS_TOTAL_SIZE: usize = 4 * 1024 * 1024; // 4 MiB
/// App event reporting rate limiter window.
pub const APP_EVENTS_WINDOW: TimeDelta = TimeDelta::from_secs(10);
/// App event reporting rate limiter bucket count.
pub const APP_EVENTS_BUCKET_COUNT: usize = 10;

/// Website event reporting rate limiter configuration.
pub const WEBSITE_EVENTS_TOTAL_SIZE: usize = 10 * 1024 * 1024; // 10 MiB
/// Website event reporting rate limiter window.
pub const WEBSITE_EVENTS_WINDOW: TimeDelta = TimeDelta::from_secs(10);
/// Website event reporting rate limiter bucket count.
pub const WEBSITE_EVENTS_BUCKET_COUNT: usize = 10;

/// Default value that controls app inventory reporting. Set to false even though
/// the corresponding user policy is a list type to signify reporting is
/// disallowed by default.
pub const REPORT_APP_INVENTORY_ENABLED_DEFAULT_VALUE: bool = false;

/// Default value for reporting Class Tools session events.
pub const REPORT_CLASS_TOOLS_SESSIONS_ENABLED_DEFAULT_VALUE: bool = false;

/// Default value for reporting device activity heartbeats.
pub const DEVICE_ACTIVITY_HEARTBEAT_ENABLED_DEFAULT_VALUE: bool = false;

/// Default value for reporting device audio status.
pub const REPORT_DEVICE_AUDIO_STATUS_DEFAULT_VALUE: bool = true;

/// Default value for reporting device network status.
pub const REPORT_DEVICE_NETWORK_STATUS_DEFAULT_VALUE: bool = true;

/// Default value for reporting device network events.
pub const DEVICE_REPORT_NETWORK_EVENTS_DEFAULT_VALUE: bool = false;

/// Default value for reporting device peripheral status.
pub const REPORT_DEVICE_PERIPHERALS_DEFAULT_VALUE: bool = false;

/// Default value for reporting runtime counters.
pub const DEVICE_REPORT_RUNTIME_COUNTERS_DEFAULT_VALUE: bool = false;

/// Default value for reporting device graphics status.
pub const REPORT_DEVICE_GRAPHICS_STATUS_DEFAULT_VALUE: bool = false;

/// Default value for reporting device app info and usage.
pub const REPORT_DEVICE_APP_INFO_DEFAULT_VALUE: bool = false;

/// Default value for reporting fatal crashes.
pub const REPORT_DEVICE_CRASH_REPORT_INFO_DEFAULT_VALUE: bool = false;

/// Default value that controls website activity event reporting. Set to false
/// even though the corresponding user policy is an allowlist to signify
/// reporting is disabled by default.
pub const REPORT_WEBSITE_ACTIVITY_ENABLED_DEFAULT_VALUE: bool = false;

/// Default value for kHeartbeatTelemetry heartbeats to be sent.
pub const HEARTBEAT_TELEMETRY_DEFAULT_VALUE: bool = false;

/// Default value for kKioskVisionTelemetry data to be sent.
pub const KIOSK_VISION_TELEMETRY_DEFAULT_VALUE: bool = false;

/// `GetDefaultRate`: the testing rate if the telemetry testing rates feature
/// is enabled, else the default rate.
fn get_default_rate(
    features: &FeatureList,
    default_rate: TimeDelta,
    testing_rate: TimeDelta,
) -> TimeDelta {
    if features.is_enabled(&ENABLE_TELEMETRY_TESTING_RATES) {
        testing_rate
    } else {
        default_rate
    }
}

/// Returns the default report upload frequency for the current environment.
pub fn get_default_report_upload_frequency(features: &FeatureList) -> TimeDelta {
    get_default_rate(
        features,
        DEFAULT_REPORT_UPLOAD_FREQUENCY,
        DEFAULT_REPORT_UPLOAD_FREQUENCY_FOR_TESTING,
    )
}

/// Returns the default event checking rate for KioskHeartbeats and the current
/// environment.
pub fn get_default_kiosk_heartbeat_upload_frequency(features: &FeatureList) -> TimeDelta {
    get_default_rate(
        features,
        DEFAULT_KIOSK_HEARTBEAT_UPLOAD_FREQUENCY,
        DEFAULT_KIOSK_HEARTBEAT_UPLOAD_FREQUENCY_FOR_TESTING,
    )
}

/// Returns the default metric collection rate for the current environment.
pub fn get_default_collection_rate(features: &FeatureList, default_rate: TimeDelta) -> TimeDelta {
    get_default_rate(features, default_rate, DEFAULT_COLLECTION_RATE_FOR_TESTING)
}

/// Returns the default event checking rate for the current environment.
pub fn get_default_event_checking_rate(
    features: &FeatureList,
    default_rate: TimeDelta,
) -> TimeDelta {
    get_default_rate(
        features,
        default_rate,
        DEFAULT_EVENT_CHECKING_RATE_FOR_TESTING,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rates_without_testing_feature() {
        let features = FeatureList::default();
        assert_eq!(
            get_default_report_upload_frequency(&features),
            TimeDelta::from_hours(3)
        );
        assert_eq!(
            get_default_kiosk_heartbeat_upload_frequency(&features),
            TimeDelta::from_minutes(2)
        );
        assert_eq!(
            get_default_collection_rate(&features, DEFAULT_APP_USAGE_TELEMETRY_COLLECTION_RATE),
            TimeDelta::from_minutes(15)
        );
        assert_eq!(
            get_default_event_checking_rate(&features, TimeDelta::from_minutes(10)),
            TimeDelta::from_minutes(10)
        );
    }

    #[test]
    fn testing_rates_with_testing_feature() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_TELEMETRY_TESTING_RATES, true);
        assert_eq!(
            get_default_report_upload_frequency(&features),
            TimeDelta::from_minutes(5)
        );
        assert_eq!(
            get_default_kiosk_heartbeat_upload_frequency(&features),
            TimeDelta::from_minutes(1)
        );
        assert_eq!(
            get_default_collection_rate(&features, DEFAULT_APP_USAGE_TELEMETRY_COLLECTION_RATE),
            TimeDelta::from_minutes(2)
        );
        assert_eq!(
            get_default_event_checking_rate(&features, TimeDelta::from_minutes(10)),
            TimeDelta::from_minutes(1)
        );
    }
}
