// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feed/core/v2/scheduling.h` and `scheduling.cc`.
//!
//! The C++ field `RequestSchedule::type` is named `schedule_type` here, since
//! `type` is a keyword in Rust. The C++ `RequestSchedule::Type` enum is
//! [`RequestScheduleType`].

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use chromium_proto::components::feed::core::proto::v2::store::Metadata;
use components_feed_s1::feedstore_util::find_metadata_for_stream;
use components_prefs_s2::value_conv::{
    time_delta_to_value, time_to_value, value_to_time, value_to_time_delta,
};
use components_signin_s6::config::get_feed_config;
use components_signin_s6::stream_type::StreamType;

/// `RequestSchedule::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum RequestScheduleType {
    #[default]
    ScheduledRefresh = 0,
    FeedCloseRefresh = 1,
}

impl RequestScheduleType {
    /// `RequestSchedule::Type::kMaxValue`.
    pub const MAX_VALUE: RequestScheduleType = RequestScheduleType::FeedCloseRefresh;
}

/// `RequestSchedule`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestSchedule {
    pub anchor_time: Time,
    pub refresh_offsets: Vec<TimeDelta>,
    /// The C++ field `type`.
    pub schedule_type: RequestScheduleType,
}

/// `VectorToList`.
fn vector_to_list(values: &[TimeDelta]) -> List {
    values
        .iter()
        .map(|&delta| time_delta_to_value(delta))
        .collect()
}

/// `ListToVector`. Appends the deltas to `result`, and returns false at the
/// first entry that is not a delta. The entries before it stay in `result`.
fn list_to_vector(value: &List, result: &mut Vec<TimeDelta>) -> bool {
    for entry in value {
        let Some(delta) = value_to_time_delta(entry) else {
            return false;
        };
        result.push(delta);
    }
    true
}

/// `GetThresholdTime`: the server threshold, unless it is zero or negative, or
/// larger than the default.
fn get_threshold_time(default_threshold: TimeDelta, server_threshold: TimeDelta) -> TimeDelta {
    if server_threshold <= TimeDelta::ZERO || server_threshold > default_threshold {
        return default_threshold;
    }
    server_threshold
}

/// `GetScheduleType`: the type stored as an int, or `ScheduledRefresh` when the
/// value is missing, is not an int, or is out of range.
fn get_schedule_type(value: Option<&Value>) -> RequestScheduleType {
    if let Some(Value::Int(int_value)) = value {
        if *int_value >= 0 && *int_value <= RequestScheduleType::MAX_VALUE as i32 {
            return match *int_value {
                0 => RequestScheduleType::ScheduledRefresh,
                _ => RequestScheduleType::FeedCloseRefresh,
            };
        }
    }
    RequestScheduleType::ScheduledRefresh
}

/// `RequestScheduleToDict`.
pub fn request_schedule_to_dict(schedule: &RequestSchedule) -> Dict {
    let mut result = Dict::new();
    result.insert("anchor".to_string(), time_to_value(schedule.anchor_time));
    result.insert(
        "offsets".to_string(),
        Value::List(vector_to_list(&schedule.refresh_offsets)),
    );
    result.insert(
        "type".to_string(),
        Value::Int(schedule.schedule_type as i32),
    );
    result
}

/// `RequestScheduleFromDict`. Returns the default schedule when the anchor or
/// the offsets are missing or invalid.
pub fn request_schedule_from_dict(value: &Dict) -> RequestSchedule {
    let mut result = RequestSchedule::default();
    let anchor = value.get("anchor").and_then(value_to_time);
    let offsets = value.get("offsets").and_then(Value::as_list);
    result.schedule_type = get_schedule_type(value.get("type"));
    let (Some(anchor), Some(offsets)) = (anchor, offsets) else {
        return RequestSchedule::default();
    };
    if !list_to_vector(offsets, &mut result.refresh_offsets) {
        return RequestSchedule::default();
    }
    result.anchor_time = anchor;
    result
}

/// `NextScheduledRequestTime`. Drops the offsets that are in the past, and
/// resets the anchor time when the clock has changed.
pub fn next_scheduled_request_time(now: Time, schedule: &mut RequestSchedule) -> Time {
    if schedule.refresh_offsets.is_empty() {
        return now + get_feed_config().default_background_refresh_interval;
    }
    // Attempt to detect system clock changes. If |anchor_time| is in the future,
    // or too far in the past, we reset |anchor_time| to now.
    if now < schedule.anchor_time || schedule.anchor_time + TimeDelta::from_days(7) < now {
        schedule.anchor_time = now;
    }
    while let Some(&offset) = schedule.refresh_offsets.first() {
        let request_time = schedule.anchor_time + offset;
        if request_time <= now {
            // The schedule time is in the past. This can happen if the scheduled
            // request already ran, or if the scheduled task was missed. Just ignore
            // this fetch so that we don't risk multiple fetches at a time.
            schedule.refresh_offsets.remove(0);
            continue;
        }
        return request_time;
    }
    now + get_feed_config().default_background_refresh_interval
}

/// `ShouldWaitForNewContent`.
pub fn should_wait_for_new_content(
    metadata: &Metadata,
    stream_type: &StreamType,
    content_age: TimeDelta,
) -> bool {
    let stream_metadata = find_metadata_for_stream(metadata, stream_type);
    if stream_metadata.is_some_and(|sm| sm.is_known_stale) {
        return true;
    }
    let config = get_feed_config();
    let mut staleness_threshold = config.get_staleness_threshold(stream_type);
    if let Some(sm) = stream_metadata.filter(|sm| sm.has_content_lifetime()) {
        staleness_threshold = get_threshold_time(
            staleness_threshold,
            TimeDelta::from_millis(sm.content_lifetime().stale_age_ms),
        );
    }
    content_age > staleness_threshold
}

/// `ContentInvalidFromAge`.
pub fn content_invalid_from_age(
    metadata: &Metadata,
    stream_type: &StreamType,
    content_age: TimeDelta,
) -> bool {
    let stream_metadata = find_metadata_for_stream(metadata, stream_type);
    let config = get_feed_config();
    let mut content_expiration_threshold = config.content_expiration_threshold;
    if let Some(sm) = stream_metadata.filter(|sm| sm.has_content_lifetime()) {
        content_expiration_threshold = get_threshold_time(
            content_expiration_threshold,
            TimeDelta::from_millis(sm.content_lifetime().invalid_age_ms),
        );
    }
    content_age > content_expiration_threshold
}

#[cfg(test)]
#[path = "scheduling_tests.rs"]
mod tests;
