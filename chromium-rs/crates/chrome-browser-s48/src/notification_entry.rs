// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `notifications::NotificationEntry`, from
//! `chrome/browser/notifications/scheduler/public/notification_entry.{h,cc}`.

use std::collections::HashMap;

use chrome_browser_s26::notification_data::NotificationData;
use chrome_browser_s43::schedule_params::ScheduleParams;
use chrome_browser_s7::notification_scheduler_types::{IconType, SchedulerClientType};
use chromium_base::time::{Clock, Time};

/// `notifications::NotificationEntry`: a notification that the scheduler keeps.
#[derive(Clone, Debug)]
pub struct NotificationEntry {
    pub type_: SchedulerClientType,
    pub guid: String,
    pub create_time: Time,
    pub notification_data: NotificationData,
    /// `std::map<IconType, std::string>`. The map is only looked up, never
    /// walked in order, so a hash map is used.
    pub icons_uuid: HashMap<IconType, String>,
    pub schedule_params: ScheduleParams,
}

impl NotificationEntry {
    /// `NotificationEntry(SchedulerClientType type, const std::string& guid)`:
    /// `create_time` is the time that `clock` gives now.
    pub fn new(type_: SchedulerClientType, guid: &str, clock: &dyn Clock) -> Self {
        Self {
            type_,
            guid: guid.to_string(),
            create_time: clock.now(),
            notification_data: NotificationData::default(),
            icons_uuid: HashMap::new(),
            schedule_params: ScheduleParams::default(),
        }
    }

    /// `NotificationEntry()`: an entry of the unknown client type with an empty
    /// guid. `create_time` is the time that `clock` gives now.
    pub fn new_unknown(clock: &dyn Clock) -> Self {
        Self::new(SchedulerClientType::Unknown, "", clock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn new_takes_create_time_from_clock() {
        let clock = TestClock::default();
        let now = Time::from_time_t(1_700_000_000);
        clock.set_now(now);
        let entry = NotificationEntry::new(SchedulerClientType::Unknown, "guid-1", &clock);
        assert_eq!(entry.type_, SchedulerClientType::Unknown);
        assert_eq!(entry.guid, "guid-1");
        assert_eq!(entry.create_time, now);
        assert!(entry.icons_uuid.is_empty());
    }

    #[test]
    fn unknown_has_empty_guid() {
        let clock = TestClock::default();
        let entry = NotificationEntry::new_unknown(&clock);
        assert_eq!(entry.type_, SchedulerClientType::Unknown);
        assert!(entry.guid.is_empty());
    }
}
