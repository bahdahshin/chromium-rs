// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `notifications::ClientOverview`, from
//! `chrome/browser/notifications/scheduler/public/client_overview.{h,cc}`.

use chrome_browser_s36::impression_detail::ImpressionDetail;

use crate::notification_entry::NotificationEntry;

/// `notifications::ClientOverview`. The scheduled notifications are not owned,
/// as `raw_ptr` is in C++.
#[derive(Clone, Debug, Default)]
pub struct ClientOverview<'a> {
    /// Details of impression.
    pub impression_detail: ImpressionDetail,
    /// A list of notifications cached in the scheduler but not displayed yet.
    pub scheduled_notifications: Vec<&'a NotificationEntry>,
}

impl<'a> ClientOverview<'a> {
    /// `ClientOverview(impression_detail, scheduled_notifications)`.
    pub fn new(
        impression_detail: ImpressionDetail,
        scheduled_notifications: Vec<&'a NotificationEntry>,
    ) -> Self {
        Self {
            impression_detail,
            scheduled_notifications,
        }
    }
}

/// `ClientOverview::operator==`: the details are compared by value, and the
/// notifications by address, as `raw_ptr` compares.
impl PartialEq for ClientOverview<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.impression_detail == other.impression_detail
            && self.scheduled_notifications.len() == other.scheduled_notifications.len()
            && self
                .scheduled_notifications
                .iter()
                .zip(other.scheduled_notifications.iter())
                .all(|(a, b)| std::ptr::eq(*a, *b))
    }
}
