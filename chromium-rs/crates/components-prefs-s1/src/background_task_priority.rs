// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `unexportable_keys::BackgroundTaskPriority`, from
//! `components/unexportable_keys/background_task_priority.h` and `.cc`.
//!
//! The enum is the one generated from the Mojo definition, which is the
//! same enum as in the C++ header.

pub use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::BackgroundTaskPriority;

/// The number of priorities: `kMaxValue + 1`.
pub const NUM_TASK_PRIORITIES: usize = BackgroundTaskPriority::kMaxValue as usize + 1;

/// The suffix that histogram names get for `priority`.
pub fn get_background_task_priority_suffix_for_histograms(
    priority: BackgroundTaskPriority,
) -> &'static str {
    match priority {
        BackgroundTaskPriority::kMinPriorityInternalUseOnly => ".MinPriorityInternalUseOnly",
        BackgroundTaskPriority::kBestEffort => ".BestEffort",
        BackgroundTaskPriority::kUserVisible => ".UserVisible",
        BackgroundTaskPriority::kUserBlocking => ".UserBlocking",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_priority_has_a_suffix() {
        assert_eq!(4, NUM_TASK_PRIORITIES);
        assert_eq!(
            ".BestEffort",
            get_background_task_priority_suffix_for_histograms(BackgroundTaskPriority::kBestEffort)
        );
        assert_eq!(
            ".MinPriorityInternalUseOnly",
            get_background_task_priority_suffix_for_histograms(
                BackgroundTaskPriority::kMinPriorityInternalUseOnly
            )
        );
    }
}
