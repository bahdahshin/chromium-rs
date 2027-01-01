// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/task_category.h`.

/// `cc::TaskCategory`. The value is the category number that a task graph node carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum TaskCategory {
    /// Cannot run at the same time as another non-concurrent task.
    NonconcurrentForeground = 0,
    /// Can run concurrently with other tasks.
    Foreground = 1,
    /// Can only start running when there are no foreground tasks to run. May run
    /// at background thread priority, which means that it may take time to
    /// complete once it starts running.
    Background = 2,
    /// Can only start running when there are no foreground tasks to run. Cannot
    /// run at background thread priority, so it takes a normal time to complete
    /// once it starts running.
    BackgroundWithNormalThreadPriority = 3,
}

/// `LAST_TASK_CATEGORY`.
pub const LAST_TASK_CATEGORY: TaskCategory = TaskCategory::BackgroundWithNormalThreadPriority;
