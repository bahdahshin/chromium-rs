// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/modules/notifications/notification_metrics.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `blink::PersistentNotificationDisplayResult`. The values are recorded in
/// UMA, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PersistentNotificationDisplayResult {
    Ok = 0,
    RegistrationNotActive = 1,
    PermissionNotGranted = 2,
    SilentWithVibrate = 3,
    RenotifyWithoutTag = 4,
    FailedToSerializeData = 5,
    ButtonActionWithPlaceholder = 6,
    ShowTriggerDelayTooFarAhead = 7,
    TooMuchData = 8,
    InternalError = 9,
    PermissionDenied = 10,
}

impl PersistentNotificationDisplayResult {
    /// `kMaxValue`, which is `kPermissionDenied`.
    pub const K_MAX_VALUE: Self = Self::PermissionDenied;
}

/// `blink::RecordPersistentNotificationDisplayResult`: records the result in
/// `Notifications.PersistentNotificationDisplayResult`.
pub fn record_persistent_notification_display_result(
    histograms: &Histograms,
    reason: PersistentNotificationDisplayResult,
) {
    histograms.record(
        "Notifications.PersistentNotificationDisplayResult",
        reason as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_uma_value() {
        let histograms = Histograms::default();
        record_persistent_notification_display_result(
            &histograms,
            PersistentNotificationDisplayResult::TooMuchData,
        );
        assert_eq!(
            vec![8],
            histograms.samples("Notifications.PersistentNotificationDisplayResult")
        );
    }

    #[test]
    fn max_value_is_permission_denied() {
        assert_eq!(10, PersistentNotificationDisplayResult::K_MAX_VALUE as i32);
        assert_eq!(0, PersistentNotificationDisplayResult::Ok as i32);
    }
}
