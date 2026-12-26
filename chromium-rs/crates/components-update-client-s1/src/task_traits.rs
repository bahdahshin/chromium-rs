// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/task_traits.h`. `base::TaskTraits` has no
//! crate, so the three traits are kept as values of a local type.

/// `base::TaskPriority`, for the values used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPriority {
    UserVisible,
    BestEffort,
}

/// `base::TaskShutdownBehavior`, for the values used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskShutdownBehavior {
    SkipOnShutdown,
    ContinueOnShutdown,
}

/// `base::TaskTraits`, for the traits used here. All of them may block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskTraits {
    pub may_block: bool,
    pub priority: TaskPriority,
    pub shutdown_behavior: TaskShutdownBehavior,
}

/// `kTaskTraits`.
pub const TASK_TRAITS: TaskTraits = TaskTraits {
    may_block: true,
    priority: TaskPriority::UserVisible,
    shutdown_behavior: TaskShutdownBehavior::SkipOnShutdown,
};

/// `kTaskTraitsBackgroundDownloader`.
pub const TASK_TRAITS_BACKGROUND_DOWNLOADER: TaskTraits = TaskTraits {
    may_block: true,
    priority: TaskPriority::BestEffort,
    shutdown_behavior: TaskShutdownBehavior::ContinueOnShutdown,
};

/// `kTaskTraitsBackgroundDecompression`.
pub const TASK_TRAITS_BACKGROUND_DECOMPRESSION: TaskTraits = TaskTraits {
    may_block: true,
    priority: TaskPriority::BestEffort,
    shutdown_behavior: TaskShutdownBehavior::ContinueOnShutdown,
};
