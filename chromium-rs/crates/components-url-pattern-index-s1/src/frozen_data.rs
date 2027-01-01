// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/performance_manager/freezing/frozen_data.h and .cc.

use chromium_base::value::{Dict, Value};
use components_performance_manager_s1::node_inline_data::NodeInlineData;

/// `performance_manager::mojom::LifecycleState`, from
/// components/performance_manager/public/mojom/lifecycle.mojom. The enum is
/// small, so it is written here instead of in a mojom crate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum LifecycleState {
    /// `kRunning`.
    #[default]
    Running = 0,
    /// `kFrozen`.
    Frozen = 1,
}

/// The frozen state of the frames of a page or a process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrozenData {
    /// The number of active frames associated with a given page or process.
    active_frame_count: u32,
    /// The number of frozen active frames. Always at most `active_frame_count`.
    frozen_frame_count: u32,
}

impl FrozenData {
    /// Creates a value with no frames.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns whether the collection of frames is frozen: it is not empty, and
    /// all of its frames are frozen.
    pub fn is_frozen(&self) -> bool {
        self.active_frame_count > 0 && self.frozen_frame_count == self.active_frame_count
    }

    /// Returns the state as an equivalent `LifecycleState`.
    pub fn as_lifecycle_state(&self) -> LifecycleState {
        if self.is_frozen() {
            LifecycleState::Frozen
        } else {
            LifecycleState::Running
        }
    }

    /// Applies a change to the frame counts. Returns true if that changes the
    /// frozen state.
    ///
    /// Each delta is expected to be -1, 0 or 1, and never (-1, 1) or (1, -1).
    /// Counts are wrapped on overflow, as the C++ unsigned arithmetic does.
    pub fn change_frame_counts(
        &mut self,
        active_frame_delta: i32,
        frozen_frame_delta: i32,
    ) -> bool {
        // Each delta should be -1, 0 or 1.
        debug_assert!(active_frame_delta != 0 || frozen_frame_delta != 0);
        debug_assert!(active_frame_delta.unsigned_abs() <= 1);
        debug_assert!(frozen_frame_delta.unsigned_abs() <= 1);
        // We should never have (-1, 1) or (1, -1).
        debug_assert_ne!(-active_frame_delta, frozen_frame_delta);
        // If the deltas are negative, the counts need to be positive.
        debug_assert!(active_frame_delta >= 0 || self.active_frame_count > 0);
        debug_assert!(frozen_frame_delta >= 0 || self.frozen_frame_count > 0);

        let was_frozen = self.is_frozen();
        self.active_frame_count = self
            .active_frame_count
            .wrapping_add_signed(active_frame_delta);
        self.frozen_frame_count = self
            .frozen_frame_count
            .wrapping_add_signed(frozen_frame_delta);
        self.is_frozen() != was_frozen
    }

    /// Returns the counts as a dictionary, as `Describe()` does.
    pub fn describe(&self) -> Dict {
        let mut ret = Dict::new();
        ret.insert(
            "active_frame_count".to_string(),
            Value::Int(self.active_frame_count as i32),
        );
        ret.insert(
            "frozen_frame_count".to_string(),
            Value::Int(self.frozen_frame_count as i32),
        );
        ret
    }

    /// Returns the number of active frames.
    pub fn active_frame_count(&self) -> u32 {
        self.active_frame_count
    }

    /// Returns the number of frozen frames.
    pub fn frozen_frame_count(&self) -> u32 {
        self.frozen_frame_count
    }
}

impl NodeInlineData for FrozenData {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_is_not_frozen() {
        let data = FrozenData::new();
        assert!(!data.is_frozen());
        assert_eq!(data.as_lifecycle_state(), LifecycleState::Running);
        assert_eq!(data.active_frame_count(), 0);
        assert_eq!(data.frozen_frame_count(), 0);
    }

    #[test]
    fn frozen_only_when_all_active_frames_are_frozen() {
        let mut data = FrozenData::new();
        assert!(!data.change_frame_counts(1, 0));
        assert!(!data.is_frozen());
        assert!(data.change_frame_counts(0, 1));
        assert!(data.is_frozen());
        assert_eq!(data.as_lifecycle_state(), LifecycleState::Frozen);
        // A new active frame that is not frozen unfreezes the collection.
        assert!(data.change_frame_counts(1, 0));
        assert!(!data.is_frozen());
        assert!(data.change_frame_counts(0, 1));
        assert!(data.is_frozen());
        // Removing one active and one frozen frame keeps it frozen.
        assert!(!data.change_frame_counts(-1, -1));
        assert!(data.is_frozen());
    }

    #[test]
    fn describe_lists_the_counts() {
        let mut data = FrozenData::new();
        data.change_frame_counts(1, 0);
        data.change_frame_counts(0, 1);
        let dict = data.describe();
        assert_eq!(dict.get("active_frame_count"), Some(&Value::Int(1)));
        assert_eq!(dict.get("frozen_frame_count"), Some(&Value::Int(1)));
    }
}
