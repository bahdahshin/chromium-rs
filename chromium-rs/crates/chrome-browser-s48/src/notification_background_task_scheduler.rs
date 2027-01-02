// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `notifications::NotificationBackgroundTaskScheduler`, from
//! `chrome/browser/notifications/scheduler/public/notification_background_task_scheduler.h`.

use chromium_base::time::TimeDelta;

/// `NotificationBackgroundTaskScheduler::Handler`: receives the events of a
/// background task.
pub trait Handler {
    /// Called when the background task is started. The `callback` is called
    /// with whether the task finished.
    fn on_start_task(&mut self, callback: Box<dyn FnOnce(bool)>);

    /// Called when the background task is stopped by the OS when it wants to
    /// reallocate resources. The task is not finished yet in this case. The
    /// handler decides whether the task should be rescheduled and run later.
    fn on_stop_task(&mut self);
}

/// `notifications::NotificationBackgroundTaskScheduler`.
pub trait NotificationBackgroundTaskScheduler {
    /// Schedules a background task in a time window between `window_start` and
    /// `window_end`. This updates the current background task. Only one
    /// background task exists for the notification scheduler.
    fn schedule(&mut self, window_start: TimeDelta, window_end: TimeDelta);

    /// Cancels the background task.
    fn cancel(&mut self);
}
