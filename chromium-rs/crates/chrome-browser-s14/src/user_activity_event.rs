// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `chrome/browser/ash/power/ml/user_activity_event.proto` that the
//! UKM bucketizer reads. The generated message is not in any crate.
//!
//! An optional proto field is `Option`, and its `has_` test is `is_some()`. A
//! message field that is not set is its default value, as `event()` and
//! `features()` give in C++.

/// `UserActivityEvent::Event`, with the fields that are read here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub log_duration_sec: Option<i32>,
}

/// `UserActivityEvent::Features`, with the fields that are read here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    pub battery_percent: Option<f32>,
    pub key_events_in_last_hour: Option<i32>,
    pub last_activity_time_sec: Option<i32>,
    pub last_user_activity_time_sec: Option<i32>,
    pub mouse_events_in_last_hour: Option<i32>,
    pub video_playing_time_sec: Option<i32>,
    pub time_since_video_ended_sec: Option<i32>,
    pub touch_events_in_last_hour: Option<i32>,
}

impl Features {
    /// `features.last_activity_time_sec()`: 0 if not set.
    pub fn last_activity_time_sec(&self) -> i32 {
        self.last_activity_time_sec.unwrap_or(0)
    }
}

/// `UserActivityEvent`, with the parts that the bucketizer reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserActivityEvent {
    pub event: Event,
    pub features: Features,
}
