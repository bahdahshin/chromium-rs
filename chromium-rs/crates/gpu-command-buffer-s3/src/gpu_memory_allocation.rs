// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/gpu_memory_allocation.h`. The C++ header is in
//! namespace `content`, but it declares `gpu::MemoryAllocation` here.

/// `MemoryAllocation::PriorityCutoff`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PriorityCutoff {
    /// Allow no allocations.
    #[default]
    AllowNothing,
    /// Allow only allocations that are strictly required for correct
    /// rendering. For compositors, this is what is visible.
    AllowRequiredOnly,
    /// Allow allocations that are not strictly needed for correct rendering,
    /// but are nice to have for performance. For compositors, this includes
    /// textures that are a few screens away from being visible.
    AllowNiceToHave,
    /// Allow all allocations.
    AllowEverything,
}

impl PriorityCutoff {
    /// `CUTOFF_LAST`: the last value of the enum, which is `AllowEverything`.
    pub const LAST: PriorityCutoff = PriorityCutoff::AllowEverything;
}

/// `MemoryAllocation`: the limits of a renderer when it is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryAllocation {
    /// Limits when this renderer is visible.
    pub bytes_limit_when_visible: u64,
    pub priority_cutoff_when_visible: PriorityCutoff,
}

impl Default for MemoryAllocation {
    /// `MemoryAllocation()`: no bytes and no allocations.
    fn default() -> Self {
        Self {
            bytes_limit_when_visible: 0,
            priority_cutoff_when_visible: PriorityCutoff::AllowNothing,
        }
    }
}

impl MemoryAllocation {
    /// `MemoryAllocation(bytes_limit_when_visible)`: all allocations are
    /// allowed up to the byte limit.
    pub fn from_bytes_limit(bytes_limit_when_visible: u64) -> Self {
        Self {
            bytes_limit_when_visible,
            priority_cutoff_when_visible: PriorityCutoff::AllowEverything,
        }
    }

    /// `Equals(other)`.
    pub fn equals(&self, other: &MemoryAllocation) -> bool {
        self == other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_and_equality() {
        let none = MemoryAllocation::default();
        assert_eq!(none.bytes_limit_when_visible, 0);
        assert_eq!(
            none.priority_cutoff_when_visible,
            PriorityCutoff::AllowNothing
        );

        let limited = MemoryAllocation::from_bytes_limit(1024);
        assert_eq!(
            limited.priority_cutoff_when_visible,
            PriorityCutoff::AllowEverything
        );
        assert!(limited.equals(&MemoryAllocation::from_bytes_limit(1024)));
        assert!(!limited.equals(&none));
    }
}
