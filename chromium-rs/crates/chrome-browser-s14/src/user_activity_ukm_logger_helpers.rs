// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/ml/user_activity_ukm_logger_helpers.{h,cc}`.
//!
//! The UKM metrics of the user activity events are bucketized: each value is
//! rounded down to a multiple of the rounding of its bucket.
//!
//! Differences from the C++:
//! - The event is [`crate::user_activity_event::UserActivityEvent`], which has
//!   the fields that the bucketizer reads.
//! - `std::floor` of a float and its conversion to `int` are `f32::floor` and
//!   `as i32`. A NaN battery percent gives 0.
//! - `CHECK`s are `assert!`s, and panic.

use std::collections::BTreeMap;

use crate::user_activity_event::{Features, UserActivityEvent};

/// `kBatteryPercent`.
pub const BATTERY_PERCENT: &str = "BatteryPercent";
/// `kEventLogDuration`.
pub const EVENT_LOG_DURATION: &str = "EventLogDuration";
/// `kKeyEventsInLastHour`.
pub const KEY_EVENTS_IN_LAST_HOUR: &str = "KeyEventsInLastHour";
/// `kLastActivityTime`.
pub const LAST_ACTIVITY_TIME: &str = "LastActivityTime";
/// `kLastUserActivityTime`.
pub const LAST_USER_ACTIVITY_TIME: &str = "LastUserActivityTime";
/// `kMouseEventsInLastHour`.
pub const MOUSE_EVENTS_IN_LAST_HOUR: &str = "MouseEventsInLastHour";
/// `kRecentVideoPlayingTime`.
pub const RECENT_VIDEO_PLAYING_TIME: &str = "RecentVideoPlayingTime";
/// `kTimeSinceLastVideoEnded`.
pub const TIME_SINCE_LAST_VIDEO_ENDED: &str = "TimeSinceLastVideoEnded";
/// `kTouchEventsInLastHour`.
pub const TOUCH_EVENTS_IN_LAST_HOUR: &str = "TouchEventsInLastHour";

/// `Bucket`: the values below `boundary_end` are rounded down to a multiple of
/// `rounding`. Both must be positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub boundary_end: i32,
    pub rounding: i32,
}

/// `Bucketize(original_value, buckets)`. `buckets` must be sorted in ascending
/// order of `boundary_end`, and `original_value` must not be negative.
///
/// # Panics
///
/// Panics if `original_value` is negative, or if there are no buckets.
pub fn bucketize<const N: usize>(original_value: i32, buckets: &[Bucket; N]) -> i32 {
    assert!(original_value >= 0, "the value to bucketize is negative");
    assert!(N > 0, "there are no buckets");
    for bucket in buckets {
        if original_value < bucket.boundary_end {
            return bucket.rounding * (original_value / bucket.rounding);
        }
    }
    buckets.last().map_or(0, |bucket| bucket.boundary_end)
}

const BATTERY_PERCENT_BUCKETS: [Bucket; 1] = [Bucket {
    boundary_end: 100,
    rounding: 5,
}];

const EVENT_LOG_DURATION_BUCKETS: [Bucket; 3] = [
    Bucket {
        boundary_end: 600,
        rounding: 1,
    },
    Bucket {
        boundary_end: 1200,
        rounding: 10,
    },
    Bucket {
        boundary_end: 1800,
        rounding: 20,
    },
];

const USER_INPUT_EVENT_BUCKETS: [Bucket; 3] = [
    Bucket {
        boundary_end: 100,
        rounding: 1,
    },
    Bucket {
        boundary_end: 1000,
        rounding: 100,
    },
    Bucket {
        boundary_end: 10000,
        rounding: 1000,
    },
];

const RECENT_VIDEO_PLAYING_TIME_BUCKETS: [Bucket; 4] = [
    Bucket {
        boundary_end: 60,
        rounding: 1,
    },
    Bucket {
        boundary_end: 1200,
        rounding: 300,
    },
    Bucket {
        boundary_end: 3600,
        rounding: 600,
    },
    Bucket {
        boundary_end: 18000,
        rounding: 1800,
    },
];

const TIME_SINCE_LAST_VIDEO_ENDED_BUCKETS: [Bucket; 5] = [
    Bucket {
        boundary_end: 60,
        rounding: 1,
    },
    Bucket {
        boundary_end: 600,
        rounding: 60,
    },
    Bucket {
        boundary_end: 1200,
        rounding: 300,
    },
    Bucket {
        boundary_end: 3600,
        rounding: 600,
    },
    Bucket {
        boundary_end: 18000,
        rounding: 1800,
    },
];

/// `UserActivityUkmLoggerBucketizer::BucketizeUserActivityEventFeatures`:
/// bucketizes the features that are present.
pub fn bucketize_user_activity_event_features(features: &Features) -> BTreeMap<String, i32> {
    let mut buckets = BTreeMap::new();
    if let Some(battery_percent) = features.battery_percent {
        // The float is floored, then converted to int.
        buckets.insert(
            BATTERY_PERCENT.to_string(),
            bucketize(battery_percent.floor() as i32, &BATTERY_PERCENT_BUCKETS),
        );
    }
    if let Some(key_events) = features.key_events_in_last_hour {
        buckets.insert(
            KEY_EVENTS_IN_LAST_HOUR.to_string(),
            bucketize(key_events, &USER_INPUT_EVENT_BUCKETS),
        );
    }
    buckets.insert(
        LAST_ACTIVITY_TIME.to_string(),
        features.last_activity_time_sec() / 3600,
    );
    if let Some(last_user_activity_time_sec) = features.last_user_activity_time_sec {
        buckets.insert(
            LAST_USER_ACTIVITY_TIME.to_string(),
            last_user_activity_time_sec / 3600,
        );
    }
    if let Some(mouse_events) = features.mouse_events_in_last_hour {
        buckets.insert(
            MOUSE_EVENTS_IN_LAST_HOUR.to_string(),
            bucketize(mouse_events, &USER_INPUT_EVENT_BUCKETS),
        );
    }
    if let Some(video_playing_time_sec) = features.video_playing_time_sec {
        buckets.insert(
            RECENT_VIDEO_PLAYING_TIME.to_string(),
            bucketize(video_playing_time_sec, &RECENT_VIDEO_PLAYING_TIME_BUCKETS),
        );
    }
    if let Some(time_since_video_ended_sec) = features.time_since_video_ended_sec {
        buckets.insert(
            TIME_SINCE_LAST_VIDEO_ENDED.to_string(),
            bucketize(
                time_since_video_ended_sec,
                &TIME_SINCE_LAST_VIDEO_ENDED_BUCKETS,
            ),
        );
    }
    if let Some(touch_events) = features.touch_events_in_last_hour {
        buckets.insert(
            TOUCH_EVENTS_IN_LAST_HOUR.to_string(),
            bucketize(touch_events, &USER_INPUT_EVENT_BUCKETS),
        );
    }
    buckets
}

/// `UserActivityUkmLoggerBucketizer::BucketizeUserActivityEventData`:
/// bucketizes the features and the log duration of `event`.
pub fn bucketize_user_activity_event_data(event: &UserActivityEvent) -> BTreeMap<String, i32> {
    let mut buckets = bucketize_user_activity_event_features(&event.features);
    if let Some(log_duration_sec) = event.event.log_duration_sec {
        buckets.insert(
            EVENT_LOG_DURATION.to_string(),
            bucketize(log_duration_sec, &EVENT_LOG_DURATION_BUCKETS),
        );
    }
    buckets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user_activity_event::Event;

    #[test]
    fn bucket_every_five_percents() {
        let original_values = [0, 14, 15, 100];
        let results = [0, 10, 15, 100];
        let buckets = [Bucket {
            boundary_end: 100,
            rounding: 5,
        }];
        for (original_value, result) in original_values.into_iter().zip(results) {
            assert_eq!(result, super::bucketize(original_value, &buckets));
        }
    }

    #[test]
    fn bucketize_rounds_down_to_the_rounding() {
        let original_values = [0, 18, 59, 60, 62, 69, 72, 299, 300, 306, 316, 599, 600, 602];
        let results = [0, 18, 59, 60, 60, 60, 70, 290, 300, 300, 300, 580, 600, 600];
        let buckets = [
            Bucket {
                boundary_end: 60,
                rounding: 1,
            },
            Bucket {
                boundary_end: 300,
                rounding: 10,
            },
            Bucket {
                boundary_end: 600,
                rounding: 20,
            },
        ];
        for (original_value, result) in original_values.into_iter().zip(results) {
            assert_eq!(result, super::bucketize(original_value, &buckets));
        }
    }

    #[test]
    fn bucketize_user_activity_event_data() {
        let event = UserActivityEvent {
            event: Event {
                log_duration_sec: Some(395),
            },
            features: Features {
                battery_percent: Some(96.0),
                key_events_in_last_hour: Some(20000),
                last_activity_time_sec: Some(7300),
                last_user_activity_time_sec: Some(3800),
                mouse_events_in_last_hour: Some(89),
                touch_events_in_last_hour: Some(1890),
                video_playing_time_sec: Some(800),
                time_since_video_ended_sec: Some(400),
            },
        };

        let buckets = super::bucketize_user_activity_event_data(&event);

        assert_eq!(9, buckets.len());
        assert_eq!(95, buckets["BatteryPercent"]);
        assert_eq!(395, buckets["EventLogDuration"]);
        assert_eq!(10000, buckets["KeyEventsInLastHour"]);
        assert_eq!(2, buckets["LastActivityTime"]);
        assert_eq!(1, buckets["LastUserActivityTime"]);
        assert_eq!(89, buckets["MouseEventsInLastHour"]);
        assert_eq!(600, buckets["RecentVideoPlayingTime"]);
        assert_eq!(360, buckets["TimeSinceLastVideoEnded"]);
        assert_eq!(1000, buckets["TouchEventsInLastHour"]);
    }
}
