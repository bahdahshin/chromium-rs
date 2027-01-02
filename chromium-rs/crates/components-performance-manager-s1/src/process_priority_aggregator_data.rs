// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/decorators/process_priority_aggregator_data.h`
//! and `.cc`.

use chromium_base::value::{Dict, Value};

use crate::node_inline_data::NodeInlineData;

/// `base::Process::Priority`. The class is in `base/process`, which no crate
/// has, so the three levels are defined here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessPriority {
    MinValue,
    UserVisible,
    UserBlocking,
}

/// `ProcessPriorityAggregatorData`: counts the frames of a process at each
/// priority level, and gives the priority that the process should have.
#[derive(Debug, Default)]
pub struct ProcessPriorityAggregatorData {
    /// The number of frames at the lowest priority. The lowest level is the
    /// default, so it is only used as a sanity check, in debug builds (as in C++
    /// with DCHECK_IS_ON). It is counted in all builds.
    lowest_count: u32,
    user_visible_count: u32,
    user_blocking_count: u32,
}

impl NodeInlineData for ProcessPriorityAggregatorData {}

impl ProcessPriorityAggregatorData {
    /// `ProcessPriorityAggregatorData()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Decrement(priority)`. Debug builds check that the count is not zero.
    /// Release builds wrap, as the unsigned C++ count does.
    pub fn decrement(&mut self, priority: ProcessPriority) {
        match priority {
            ProcessPriority::MinValue => {
                debug_assert!(0 < self.lowest_count);
                self.lowest_count = self.lowest_count.wrapping_sub(1);
            }
            ProcessPriority::UserVisible => {
                debug_assert!(0 < self.user_visible_count);
                self.user_visible_count = self.user_visible_count.wrapping_sub(1);
            }
            ProcessPriority::UserBlocking => {
                debug_assert!(0 < self.user_blocking_count);
                self.user_blocking_count = self.user_blocking_count.wrapping_sub(1);
            }
        }
    }

    /// `Increment(priority)`.
    pub fn increment(&mut self, priority: ProcessPriority) {
        match priority {
            ProcessPriority::MinValue => {
                self.lowest_count = self.lowest_count.wrapping_add(1);
            }
            ProcessPriority::UserVisible => {
                self.user_visible_count = self.user_visible_count.wrapping_add(1);
            }
            ProcessPriority::UserBlocking => {
                self.user_blocking_count = self.user_blocking_count.wrapping_add(1);
            }
        }
    }

    /// `IsEmpty()`: true if all the priority counts are zero. The lowest count is
    /// only looked at in debug builds.
    pub fn is_empty(&self) -> bool {
        if cfg!(debug_assertions) && self.lowest_count != 0 {
            return false;
        }
        self.user_blocking_count == 0 && self.user_visible_count == 0
    }

    /// `GetPriority()`: the priority that should be passed up, given the counts.
    pub fn get_priority(&self) -> ProcessPriority {
        if self.user_blocking_count > 0 {
            return ProcessPriority::UserBlocking;
        }
        if self.user_visible_count > 0 {
            return ProcessPriority::UserVisible;
        }
        ProcessPriority::MinValue
    }

    /// `user_visible_count_for_testing()`.
    pub fn user_visible_count_for_testing(&self) -> u32 {
        self.user_visible_count
    }

    /// `user_blocking_count_for_testing()`.
    pub fn user_blocking_count_for_testing(&self) -> u32 {
        self.user_blocking_count
    }

    /// `Describe()`. Counts above `i32::MAX` are saturated. The lowest count
    /// is only described in debug builds.
    pub fn describe(&self) -> Dict {
        let mut ret = Dict::new();
        ret.insert(
            "user_visible_count".to_string(),
            Value::Int(saturated_int(self.user_visible_count)),
        );
        ret.insert(
            "user_blocking_count".to_string(),
            Value::Int(saturated_int(self.user_blocking_count)),
        );
        if cfg!(debug_assertions) {
            ret.insert(
                "lowest_count".to_string(),
                Value::Int(saturated_int(self.lowest_count)),
            );
        }
        ret
    }
}

/// `base::saturated_cast<int>`.
fn saturated_int(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}
