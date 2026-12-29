// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/scheduling_priority.h` and `.cc`.

/// `gpu::SchedulingPriority`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SchedulingPriority {
    /// The High priority can be used by privileged clients only. This priority
    /// is used for UI contexts and by the scheduler for prioritizing contexts
    /// which have outstanding sync token waits or client side waits.
    High,
    /// The following priorities can be used on unprivileged clients. This
    /// priority is used as the default priority for all contexts.
    Normal,
    /// This priority is used for worker contexts.
    Low,
}

/// `SchedulingPriority::kLast`.
pub const SCHEDULING_PRIORITY_LAST: SchedulingPriority = SchedulingPriority::Low;

/// `SchedulingPriorityToString()`.
pub fn scheduling_priority_to_string(priority: SchedulingPriority) -> &'static str {
    match priority {
        SchedulingPriority::High => "High",
        SchedulingPriority::Normal => "Normal",
        SchedulingPriority::Low => "Low",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_priorities() {
        assert_eq!(
            scheduling_priority_to_string(SchedulingPriority::High),
            "High"
        );
        assert_eq!(
            scheduling_priority_to_string(SchedulingPriority::Normal),
            "Normal"
        );
        assert_eq!(
            scheduling_priority_to_string(SchedulingPriority::Low),
            "Low"
        );
        assert_eq!(SCHEDULING_PRIORITY_LAST, SchedulingPriority::Low);
    }
}
