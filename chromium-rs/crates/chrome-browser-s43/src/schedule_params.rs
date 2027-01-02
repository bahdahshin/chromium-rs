// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/public/schedule_params.{h,cc}`.

use std::collections::HashMap;

use chrome_browser_s7::notification_scheduler_types::{ImpressionResult, UserFeedback};
use chromium_base::time::{Time, TimeDelta};

/// `ScheduleParams::Priority`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    /// Notification may be delivered if picked by display decision layer. Most
    /// notification types should use this priority.
    #[default]
    Low,
    /// No notification throttling logic is applied, every notification
    /// scheduled will be delivered.
    NoThrottle,
}

/// Specifies when to show the scheduled notification, and throttling details.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScheduleParams {
    pub priority: Priority,
    /// Overrides the default mapping from a user action to an impression
    /// result. Only put a value here when the default mapping must change.
    /// Unordered: the C++ `std::map` is only looked up, never walked.
    pub impression_mapping: HashMap<UserFeedback, ImpressionResult>,
    /// The start time of the deliver time window of the notification.
    pub deliver_time_start: Option<Time>,
    /// The end time of the deliver time window. Use in pair with
    /// `deliver_time_start`.
    pub deliver_time_end: Option<Time>,
    /// Duration to mark a notification without feedback as ignored when
    /// analyzing the impressions.
    pub ignore_timeout_duration: Option<TimeDelta>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let params = ScheduleParams::default();
        assert_eq!(Priority::Low, params.priority);
        assert!(params.impression_mapping.is_empty());
        assert_eq!(None, params.deliver_time_start);
        assert_eq!(None, params.deliver_time_end);
        assert_eq!(None, params.ignore_timeout_duration);
    }

    #[test]
    fn equality_compares_every_field() {
        let a = ScheduleParams::default();
        let mut b = a.clone();
        assert_eq!(a, b);
        b.priority = Priority::NoThrottle;
        assert_ne!(a, b);
        let mut c = a.clone();
        c.ignore_timeout_duration = Some(TimeDelta::from_secs(5));
        assert_ne!(a, c);
    }
}
