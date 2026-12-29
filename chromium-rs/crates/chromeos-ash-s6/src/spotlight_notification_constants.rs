// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/spotlight/spotlight_notification_constants.h`.

use chromium_base::time::TimeDelta;

/// `ash::boca::kSpotlightNotificationCountdownInterval`.
pub const SPOTLIGHT_NOTIFICATION_COUNTDOWN_INTERVAL: TimeDelta = TimeDelta::from_secs(1);

/// `ash::boca::kSpotlightNotificationDuration`.
pub const SPOTLIGHT_NOTIFICATION_DURATION: TimeDelta = TimeDelta::from_secs(3);

/// `ash::boca::kSpotlightNotifierId`.
pub const SPOTLIGHT_NOTIFIER_ID: &str = "boca.spotlight";

/// `ash::boca::kSpotlightStartedNotificationId`.
pub const SPOTLIGHT_STARTED_NOTIFICATION_ID: &str = "boca.spotlight.starting_notification";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(
            SPOTLIGHT_NOTIFICATION_COUNTDOWN_INTERVAL,
            TimeDelta::from_secs(1)
        );
        assert_eq!(SPOTLIGHT_NOTIFICATION_DURATION, TimeDelta::from_secs(3));
        assert_eq!(SPOTLIGHT_NOTIFIER_ID, "boca.spotlight");
        assert_eq!(
            SPOTLIGHT_STARTED_NOTIFICATION_ID,
            "boca.spotlight.starting_notification"
        );
    }
}
