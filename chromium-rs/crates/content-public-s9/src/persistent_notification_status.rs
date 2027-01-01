// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/persistent_notification_status.h`: the
//! result of a notification event. The values are the C++ values.

/// `content::PersistentNotificationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PersistentNotificationStatus {
    /// The notificationclick event has been delivered successfully.
    Success = 0,
    ServiceWorkerMissing = 1,
    ServiceWorkerError = 2,
    WaitUntilRejected = 3,
    DatabaseError = 4,
    PermissionMissing = 5,
    CanceledByAppTerminating = 6,
}

impl PersistentNotificationStatus {
    /// `kMaxValue`, which is the last enumerator.
    pub const MAX_VALUE: Self = Self::CanceledByAppTerminating;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(PersistentNotificationStatus::Success as i32, 0);
        assert_eq!(PersistentNotificationStatus::ServiceWorkerMissing as i32, 1);
        assert_eq!(PersistentNotificationStatus::ServiceWorkerError as i32, 2);
        assert_eq!(PersistentNotificationStatus::WaitUntilRejected as i32, 3);
        assert_eq!(PersistentNotificationStatus::DatabaseError as i32, 4);
        assert_eq!(PersistentNotificationStatus::PermissionMissing as i32, 5);
        assert_eq!(
            PersistentNotificationStatus::CanceledByAppTerminating as i32,
            6
        );
        assert_eq!(
            PersistentNotificationStatus::MAX_VALUE,
            PersistentNotificationStatus::CanceledByAppTerminating
        );
    }
}
