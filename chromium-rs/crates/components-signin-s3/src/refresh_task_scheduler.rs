// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/refresh_task_scheduler.h`: the
//! interface that schedules the background task that refreshes the feed.
//!
//! The C++ class has only pure virtual methods, so it is a trait. The platform
//! code implements it. The default constructor and destructor are Rust's own.

use chromium_base::time::TimeDelta;

/// `feed::RefreshTaskScheduler`. When the scheduled task runs, the feed stream
/// calls `ExecuteRefreshTask()`, and the implementation calls
/// [`RefreshTaskScheduler::refresh_task_complete`] when the work is done.
pub trait RefreshTaskScheduler {
    /// Schedules the task to run after `delay`. Overrides any previous schedule.
    fn ensure_scheduled(&mut self, delay: TimeDelta);
    /// Cancels the task if it was previously scheduled.
    fn cancel(&mut self);
    /// After `ExecuteRefreshTask` is called, the callee must call this function to
    /// indicate the work is complete.
    fn refresh_task_complete(&mut self);
}
