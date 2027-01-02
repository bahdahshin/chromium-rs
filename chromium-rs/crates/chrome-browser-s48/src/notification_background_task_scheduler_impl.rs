// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `NotificationBackgroundTaskSchedulerImpl`, from
//! `chrome/browser/notifications/scheduler/notification_background_task_scheduler_impl.{h,cc}`.
//!
//! The C++ implementation is only for Android and calls `NOTIMPLEMENTED()` on
//! the other platforms. The Rust version does nothing for both calls, and does
//! not write the log message.

use chromium_base::time::TimeDelta;

use crate::notification_background_task_scheduler::NotificationBackgroundTaskScheduler;

/// `NotificationBackgroundTaskSchedulerImpl`.
#[derive(Debug, Default)]
pub struct NotificationBackgroundTaskSchedulerImpl;

impl NotificationBackgroundTaskScheduler for NotificationBackgroundTaskSchedulerImpl {
    fn schedule(&mut self, _window_start: TimeDelta, _window_end: TimeDelta) {}

    fn cancel(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_do_nothing() {
        let mut scheduler = NotificationBackgroundTaskSchedulerImpl;
        scheduler.schedule(TimeDelta::from_secs(1), TimeDelta::from_secs(2));
        scheduler.cancel();
    }
}
