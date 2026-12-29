// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/on_task/notification_constants.h` and
//! `.cc`.

use crate::spotlight_notification_constants::SPOTLIGHT_STARTED_NOTIFICATION_ID;
use chromium_base::time::TimeDelta;
use std::collections::BTreeSet;

/// `ash::boca::kDefaultOnTaskNotificationCountdownDuration`.
pub const DEFAULT_ON_TASK_NOTIFICATION_COUNTDOWN_DURATION: TimeDelta = TimeDelta::from_secs(0);

/// `ash::boca::kOnTaskNotificationCountdownInterval`.
pub const ON_TASK_NOTIFICATION_COUNTDOWN_INTERVAL: TimeDelta = TimeDelta::from_secs(1);

/// `ash::boca::kOnTaskNotifierId`.
pub const ON_TASK_NOTIFIER_ID: &str = "boca.on_task";

/// `ash::boca::kOnTaskEnterLockedModeNotificationId`.
pub const ON_TASK_ENTER_LOCKED_MODE_NOTIFICATION_ID: &str =
    "boca.on_task.enter_locked_mode_notification";

/// `ash::boca::kOnTaskSessionEndNotificationId`.
pub const ON_TASK_SESSION_END_NOTIFICATION_ID: &str = "boca.on_task.session_end_notification";

/// `ash::boca::kOnTaskUrlBlockedToastId`.
pub const ON_TASK_URL_BLOCKED_TOAST_ID: &str = "OnTaskURLBlockedToast";

/// `ash::boca::kOnTaskBundleContentAddedNotificationId`.
pub const ON_TASK_BUNDLE_CONTENT_ADDED_NOTIFICATION_ID: &str =
    "boca.on_task.bundle_content_added_notification";

/// `ash::boca::kOnTaskBundleContentRemovedNotificationId`.
pub const ON_TASK_BUNDLE_CONTENT_REMOVED_NOTIFICATION_ID: &str =
    "boca.on_task.bundle_content_removed_notification";

/// `ash::boca::GetAllowlistedNotificationIdsForLockedMode`.
pub fn get_allowlisted_notification_ids_for_locked_mode() -> BTreeSet<String> {
    [
        ON_TASK_ENTER_LOCKED_MODE_NOTIFICATION_ID,
        ON_TASK_SESSION_END_NOTIFICATION_ID,
        ON_TASK_BUNDLE_CONTENT_ADDED_NOTIFICATION_ID,
        ON_TASK_BUNDLE_CONTENT_REMOVED_NOTIFICATION_ID,
        SPOTLIGHT_STARTED_NOTIFICATION_ID,
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_has_the_five_ids() {
        let ids = get_allowlisted_notification_ids_for_locked_mode();
        assert_eq!(ids.len(), 5);
        assert!(ids.contains(ON_TASK_ENTER_LOCKED_MODE_NOTIFICATION_ID));
        assert!(ids.contains(SPOTLIGHT_STARTED_NOTIFICATION_ID));
        assert!(!ids.contains(ON_TASK_URL_BLOCKED_TOAST_ID));
    }

    #[test]
    fn countdown_values() {
        assert_eq!(
            DEFAULT_ON_TASK_NOTIFICATION_COUNTDOWN_DURATION,
            TimeDelta::from_secs(0)
        );
        assert_eq!(
            ON_TASK_NOTIFICATION_COUNTDOWN_INTERVAL,
            TimeDelta::from_secs(1)
        );
        assert_eq!(ON_TASK_NOTIFIER_ID, "boca.on_task");
    }
}
