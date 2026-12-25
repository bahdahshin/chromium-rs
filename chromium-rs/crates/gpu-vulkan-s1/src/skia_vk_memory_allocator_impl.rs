// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/skia_vk_memory_allocator_impl.h`.
//!
//! The Skia `VulkanMemoryAllocator` interface, which the overrides implement,
//! is not ported. This type keeps the VMA allocator and the lazily allocated
//! memory total, which the device queue reads.

use crate::vk::{VkDeviceSize, VmaAllocator};

/// `gpu::SkiaVulkanMemoryAllocator`.
#[derive(Debug)]
pub struct SkiaVulkanMemoryAllocator {
    allocator: VmaAllocator,
    lazy_allocated_size: VkDeviceSize,
}

impl SkiaVulkanMemoryAllocator {
    /// Makes an allocator for the VMA allocator `allocator`.
    pub fn new(allocator: VmaAllocator) -> Self {
        Self {
            allocator,
            lazy_allocated_size: 0,
        }
    }

    /// The VMA allocator.
    pub fn allocator(&self) -> VmaAllocator {
        self.allocator
    }

    /// `totalLazyAllocatedMemory`.
    pub fn total_lazy_allocated_memory(&self) -> u64 {
        self.lazy_allocated_size
    }
}
