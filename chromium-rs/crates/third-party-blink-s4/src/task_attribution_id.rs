// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/scheduler/task_attribution_id.h`.

use std::sync::atomic::{AtomicU64, Ordering};

/// The type of the value of a [`TaskAttributionId`].
pub type TaskAttributionIdType = u64;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Identifies a task for attribution. The value 0 and values above `i64::MAX`
/// are not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TaskAttributionId {
    value: TaskAttributionIdType,
}

impl TaskAttributionId {
    /// Reserves 0 and values above `i64::MAX`, so IDs never collide with the
    /// empty and deleted sentinels of hash tables, stay non-negative in signed
    /// 64-bit tracing fields, and leave a large guard band against wrap.
    pub const MAX_VALID_ID: TaskAttributionIdType = i64::MAX as u64;

    /// Returns true if `value` is a valid ID value.
    pub const fn is_valid_value(value: TaskAttributionIdType) -> bool {
        value > 0 && value <= Self::MAX_VALID_ID
    }

    /// Creates an ID with `value`. The ID may be invalid.
    pub const fn new(value: TaskAttributionIdType) -> Self {
        Self { value }
    }

    pub const fn value(&self) -> TaskAttributionIdType {
        self.value
    }

    pub const fn is_valid(&self) -> bool {
        Self::is_valid_value(self.value)
    }

    /// Returns the next ID. Panics if the IDs are exhausted, as `CHECK` does in C++.
    pub fn next_id() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        assert!(Self::is_valid_value(id), "task attribution ID out of range");
        Self::new(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_values() {
        assert!(!TaskAttributionId::is_valid_value(0));
        assert!(TaskAttributionId::is_valid_value(1));
        assert!(TaskAttributionId::is_valid_value(i64::MAX as u64));
        assert!(!TaskAttributionId::is_valid_value(i64::MAX as u64 + 1));
        assert!(!TaskAttributionId::default().is_valid());
    }

    #[test]
    fn next_ids_increase() {
        let first = TaskAttributionId::next_id();
        let second = TaskAttributionId::next_id();
        assert!(first.is_valid());
        assert!(second > first);
    }
}
