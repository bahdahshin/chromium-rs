// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/fcm/fcm_activity.{h,cc}`: the records of the FCM
//! activities that chrome://gcm-internals/ shows.
//!
//! The C++ structs derive from `Activity`. Each struct here holds the
//! [`Activity`] in its `base` field.

use chromium_base::time::{Clock, Time};

use crate::device_event_log_impl::SystemClock;

/// `fcm::Activity`: the data that all activity kinds have. The default time
/// is the time of the construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    pub time: Time,
    /// A short description of the event.
    pub event: String,
    /// Any additional detail about the event.
    pub details: String,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            time: SystemClock.now(),
            event: String::new(),
            details: String::new(),
        }
    }
}

/// `fcm::ConnectionActivity`: a connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionActivity {
    pub base: Activity,
}

/// `fcm::CheckinActivity`: a check-in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckinActivity {
    pub base: Activity,
}

/// `fcm::RegistrationActivity`: a registration or unregistration step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistrationActivity {
    pub base: Activity,
    pub app_id: String,
    /// For GCM, comma separated sender ids. For Instance ID, authorized entity.
    pub source: String,
}

/// `fcm::ReceivingActivity`: a message that was received.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReceivingActivity {
    pub base: Activity,
    pub app_id: String,
    pub from: String,
    pub message_byte_size: i32,
}

/// `fcm::SendingActivity`: a message that was sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendingActivity {
    pub base: Activity,
    pub app_id: String,
    pub receiver_id: String,
    pub message_id: String,
}

/// `fcm::DecryptionFailureActivity`: a message that could not be decrypted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecryptionFailureActivity {
    pub base: Activity,
    pub app_id: String,
}

/// `fcm::RecordedActivities`: the activities that were recorded, by kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordedActivities {
    pub checkin_activities: Vec<CheckinActivity>,
    pub connection_activities: Vec<ConnectionActivity>,
    pub registration_activities: Vec<RegistrationActivity>,
    pub receiving_activities: Vec<ReceivingActivity>,
    pub sending_activities: Vec<SendingActivity>,
    pub decryption_failure_activities: Vec<DecryptionFailureActivity>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_default_time_is_now() {
        let before = SystemClock.now();
        let activity = Activity::default();
        let after = SystemClock.now();
        assert!(before <= activity.time);
        assert!(activity.time <= after);
        assert!(activity.event.is_empty());
        assert!(activity.details.is_empty());
    }

    #[test]
    fn derived_activities_start_with_the_base_defaults() {
        let before = SystemClock.now();
        let receiving = ReceivingActivity::default();
        assert_eq!(0, receiving.message_byte_size);
        assert!(receiving.app_id.is_empty());
        assert!(receiving.from.is_empty());
        assert!(before <= receiving.base.time);

        let connection = ConnectionActivity::default();
        assert!(connection.base.event.is_empty());
        assert!(before <= connection.base.time);
    }

    #[test]
    fn recorded_activities_copy() {
        let mut recorded = RecordedActivities::default();
        recorded.sending_activities.push(SendingActivity {
            app_id: "app".to_owned(),
            receiver_id: "receiver".to_owned(),
            message_id: "1".to_owned(),
            ..SendingActivity::default()
        });
        let copy = recorded.clone();
        assert_eq!(recorded, copy);
        assert_eq!(1, copy.sending_activities.len());
    }
}
