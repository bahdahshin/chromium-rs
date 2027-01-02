// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/safety_hub/safety_hub_result.{h,cc}`.
//!
//! `base::DictValue` is [`Dict`], and `std::u16string` is `Vec<u16>`, which can
//! hold the unpaired surrogates that a `u16string` can. `base::Time::Now()` is
//! not in `chromium-base`, so the caller gives the timestamp.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};

/// `kSafetyHubTimestampResultKey`.
pub const SAFETY_HUB_TIMESTAMP_RESULT_KEY: &str = "timestamp";
/// `kSafetyHubOriginKey`.
pub const SAFETY_HUB_ORIGIN_KEY: &str = "origin";

/// `base::TimeToValue`: the time as a string of microseconds since the
/// Windows epoch, which is the origin of [`Time`].
pub fn time_to_value(time: Time) -> Value {
    Value::String(time.since_origin().in_micros().to_string())
}

/// The data of `SafetyHubResult` that every result has: its timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SafetyHubResultBase {
    timestamp: Time,
}

impl SafetyHubResultBase {
    /// `SafetyHubResult(base::Time timestamp)`. The C++ default is
    /// `base::Time::Now()`, which the caller gives here.
    pub fn new(timestamp: Time) -> Self {
        Self { timestamp }
    }

    /// `timestamp()`.
    pub fn timestamp(&self) -> Time {
        self.timestamp
    }

    /// `BaseToDictValue()`: a dictionary with only the timestamp.
    pub fn base_to_dict_value(&self) -> Dict {
        let mut result = Dict::new();
        result.insert(
            SAFETY_HUB_TIMESTAMP_RESULT_KEY.to_owned(),
            time_to_value(self.timestamp),
        );
        result
    }
}

/// `SafetyHubResult`: the result of one Safety Hub check.
pub trait SafetyHubResult {
    /// The data that every result has.
    fn base(&self) -> &SafetyHubResultBase;

    /// `timestamp()`.
    fn timestamp(&self) -> Time {
        self.base().timestamp()
    }

    /// `ToDictValue()`.
    fn to_dict_value(&self) -> Dict;

    /// Whether the current result meets the bar for showing a notification to
    /// the user in the Chrome menu.
    fn is_trigger_for_menu_notification(&self) -> bool;

    /// Whether the previous result is sufficiently different that for the
    /// current result a new notification should be shown. This is based only on
    /// the comparison of the two results.
    fn warrants_new_menu_notification(&self, previous_result_dict: &Dict) -> bool;

    /// The string for the notification that is shown in the three-dot menu.
    fn get_notification_string(&self) -> Vec<u16>;

    /// The command ID that runs when the user clicks the notification.
    fn get_notification_command_id(&self) -> i32;

    /// `Clone()`: a copy of this result, for a caller that does not know the
    /// derived class.
    fn clone_result(&self) -> Box<dyn SafetyHubResult>;
}
