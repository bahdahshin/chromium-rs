// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `notifications::NotificationParams`, from
//! `chrome/browser/notifications/scheduler/public/notification_params.{h,cc}`.

use chrome_browser_s26::notification_data::NotificationData;
use chrome_browser_s43::schedule_params::ScheduleParams;
use chrome_browser_s7::notification_scheduler_types::SchedulerClientType;

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
pub trait UuidGenerator {
    /// Returns a new random version 4 UUID in lowercase.
    fn generate_random_v4_lowercase(&self) -> String;
}

/// `notifications::NotificationParams`: a notification that a client asks the
/// scheduler to show.
#[derive(Clone, Debug)]
pub struct NotificationParams {
    pub type_: SchedulerClientType,
    pub guid: String,
    pub enable_ihnr_buttons: bool,
    pub notification_data: NotificationData,
    pub schedule_params: ScheduleParams,
}

impl NotificationParams {
    /// `NotificationParams(type, notification_data, schedule_params)`. The guid
    /// is a new random version 4 UUID from `uuids`.
    pub fn new(
        type_: SchedulerClientType,
        notification_data: NotificationData,
        schedule_params: ScheduleParams,
        uuids: &dyn UuidGenerator,
    ) -> Self {
        Self {
            type_,
            guid: uuids.generate_random_v4_lowercase(),
            enable_ihnr_buttons: false,
            notification_data,
            schedule_params,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedUuid;

    impl UuidGenerator for FixedUuid {
        fn generate_random_v4_lowercase(&self) -> String {
            "0f1e2d3c-4b5a-4968-8778-695a4b3c2d1e".to_string()
        }
    }

    #[test]
    fn new_sets_guid_and_disables_ihnr_buttons() {
        let params = NotificationParams::new(
            SchedulerClientType::Unknown,
            NotificationData::default(),
            ScheduleParams::default(),
            &FixedUuid,
        );
        assert_eq!(params.guid, "0f1e2d3c-4b5a-4968-8778-695a4b3c2d1e");
        assert!(!params.enable_ihnr_buttons);
        assert_eq!(params.type_, SchedulerClientType::Unknown);
    }
}
