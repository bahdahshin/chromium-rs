// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/public/impression_detail.{h,cc}`.

use chromium_base::time::Time;

/// Impression statistics of one notification type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImpressionDetail {
    /// The maximum number of notifications shown to the user for this type.
    /// May change if the user interacts with the notification per day.
    pub current_max_daily_show: usize,
    /// The current number of notifications shown to the user for this type today.
    pub num_shown_today: usize,
    /// The number of negative events caused by concecutive dismiss or not
    /// helpful button clicking in all time.
    /// Persisted in protodb.
    pub num_negative_events: usize,
    /// Timestamp of last negative event.
    /// Persisted in protodb.
    pub last_negative_event_ts: Option<Time>,
    /// Timestamp of last shown notification.
    /// Persisted in protodb.
    pub last_shown_ts: Option<Time>,
}

impl ImpressionDetail {
    /// `ImpressionDetail(current_max_daily_show, num_shown_today,
    /// num_negative_events, last_negative_event_ts, last_shown_ts)`.
    pub fn new(
        current_max_daily_show: usize,
        num_shown_today: usize,
        num_negative_events: usize,
        last_negative_event_ts: Option<Time>,
        last_shown_ts: Option<Time>,
    ) -> Self {
        Self {
            current_max_daily_show,
            num_shown_today,
            num_negative_events,
            last_negative_event_ts,
            last_shown_ts,
        }
    }
}
