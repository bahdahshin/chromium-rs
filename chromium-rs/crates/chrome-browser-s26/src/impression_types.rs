// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/internal/impression_types.{h,cc}`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};

use chrome_browser_s7::notification_scheduler_types::{
    ImpressionResult, SchedulerClientType, UserFeedback,
};
use chromium_base::time::{Time, TimeDelta};

/// `std::map<UserFeedback, ImpressionResult>` keys are ordered by the C++ value
/// of the enum. `UserFeedback` has no `Ord`, so this wrapper gives the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserFeedbackKey(pub UserFeedback);

impl PartialOrd for UserFeedbackKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for UserFeedbackKey {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.0 as i32).cmp(&(other.0 as i32))
    }
}

/// `Impression::ImpressionResultMap`.
pub type ImpressionResultMap = BTreeMap<UserFeedbackKey, ImpressionResult>;

/// `Impression::CustomData`.
pub type CustomData = BTreeMap<String, String>;

/// `notifications::Impression`: one notification shown to the user and what
/// the user did with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Impression {
    /// Creation timestamp.
    pub create_time: Time,
    /// The user feedback on the notification. Each notification has at most
    /// one feedback. Set after the user interacts with the notification.
    pub feedback: UserFeedback,
    /// The impression type, which affects the rate of notification delivery.
    pub impression: ImpressionResult,
    /// True if the user feedback is used in computing the current delivery rate.
    pub integrated: bool,
    /// The unique identifier of the notification.
    pub guid: String,
    /// The type of the notification. Not persisted to disk, set after the
    /// database is initialized.
    pub type_: SchedulerClientType,
    /// Used to override the default impression result.
    pub impression_mapping: ImpressionResultMap,
    /// Custom data associated with a notification. Sent back to the client when
    /// the user interacts with the notification.
    pub custom_data: CustomData,
    /// Duration to mark a notification without feedback as ignored.
    pub ignore_timeout_duration: Option<TimeDelta>,
}

impl Default for Impression {
    /// `Impression()`.
    fn default() -> Self {
        Impression {
            create_time: Time::default(),
            feedback: UserFeedback::NoFeedback,
            impression: ImpressionResult::Invalid,
            integrated: false,
            guid: String::new(),
            type_: SchedulerClientType::Unknown,
            impression_mapping: ImpressionResultMap::new(),
            custom_data: CustomData::new(),
            ignore_timeout_duration: None,
        }
    }
}

impl Impression {
    /// `Impression(SchedulerClientType type, const std::string& guid,
    /// const base::Time& create_time)`.
    pub fn new(type_: SchedulerClientType, guid: &str, create_time: Time) -> Impression {
        Impression {
            create_time,
            guid: guid.to_string(),
            type_,
            ..Impression::default()
        }
    }
}

/// `notifications::SuppressionInfo`: a suppression that ends at `ReleaseTime()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuppressionInfo {
    /// The last suppression trigger time.
    pub last_trigger_time: Time,
    /// The duration of the suppression.
    pub duration: TimeDelta,
    /// `current_max_daily_show` changes to this after the suppression expired.
    pub recover_goal: i32,
}

impl SuppressionInfo {
    /// `SuppressionInfo(const base::Time& last_trigger, const base::TimeDelta&
    /// duration)`. `recover_goal` is 1.
    pub fn new(last_trigger: Time, duration: TimeDelta) -> SuppressionInfo {
        SuppressionInfo {
            last_trigger_time: last_trigger,
            duration,
            recover_goal: 1,
        }
    }

    /// `ReleaseTime()`: the time the suppression should release.
    pub fn release_time(&self) -> Time {
        self.last_trigger_time + self.duration
    }
}

/// `ClientState::Impressions`: the impression history, oldest first.
pub type Impressions = VecDeque<Impression>;

/// `notifications::ClientState`: the scheduler state of one client type.
#[derive(Clone, Debug)]
pub struct ClientState {
    /// The type of notification using the scheduler.
    pub type_: SchedulerClientType,
    /// The maximum number of notifications shown to the user for this type.
    /// May change if the user interacts with the notification.
    pub current_max_daily_show: i32,
    /// A list of user impression history, sorted by creation time.
    pub impressions: Impressions,
    /// Suppression details. `None` if there is no suppression.
    pub suppression_info: Option<SuppressionInfo>,
    /// The number of negative events caused by consecutive dismiss or not
    /// helpful button clicks, in all time. Persisted in protodb.
    pub negative_events_count: usize,
    /// Timestamp of the last negative event. Persisted in protodb.
    pub last_negative_event_ts: Option<Time>,
    /// Timestamp of the last shown notification. Persisted in protodb.
    pub last_shown_ts: Option<Time>,
}

impl Default for ClientState {
    /// `ClientState()`.
    fn default() -> Self {
        ClientState {
            type_: SchedulerClientType::Unknown,
            current_max_daily_show: 0,
            impressions: Impressions::new(),
            suppression_info: None,
            negative_events_count: 0,
            last_negative_event_ts: None,
            last_shown_ts: None,
        }
    }
}

impl PartialEq for ClientState {
    /// `ClientState::operator==`. The impressions are compared in order, and
    /// the impression mapping, custom data and guid of each are compared too.
    fn eq(&self, other: &Self) -> bool {
        if self.impressions.len() != other.impressions.len() {
            return false;
        }
        for (a, b) in self.impressions.iter().zip(other.impressions.iter()) {
            if a != b {
                return false;
            }
        }
        self.type_ == other.type_
            && self.current_max_daily_show == other.current_max_daily_show
            && self.suppression_info == other.suppression_info
            && self.negative_events_count == other.negative_events_count
            && self.last_negative_event_ts == other.last_negative_event_ts
            && self.last_shown_ts == other.last_shown_ts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_state_equal() {
        let mut client_state0 = ClientState::default();
        let mut client_state1 = ClientState::default();
        assert!(client_state0 == client_state1);
        client_state0.impressions.push_back(Impression::default());
        assert!(!(client_state0 == client_state1));
        client_state1.impressions.push_back(Impression::default());
        assert!(client_state0 == client_state1);
        client_state0.impressions.front_mut().unwrap().guid = "guid".to_string();
        assert!(!(client_state0 == client_state1));
    }
}
