// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_allocation_callbacks.h`.
//!
//! The C++ class builds a `VkAllocationCallbacks` whose functions are C
//! function pointers that allocate raw memory. Safe Rust cannot give those to
//! the loader, so the callbacks are not made. The settings are kept, and the
//! instance reports no callbacks.

/// `VulkanAllocationCallbacks`: the settings of the allocation callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VulkanAllocationCallbacks {
    crash_on_oom: bool,
    zero_init: bool,
}

impl VulkanAllocationCallbacks {
    /// Keeps the settings of the callbacks.
    pub fn new(crash_on_oom: bool, zero_init: bool) -> Self {
        Self {
            crash_on_oom,
            zero_init,
        }
    }

    /// True if an allocation failure crashes the process.
    pub fn crash_on_oom(&self) -> bool {
        self.crash_on_oom
    }

    /// True if allocated memory is zeroed.
    pub fn zero_init(&self) -> bool {
        self.zero_init
    }
}
