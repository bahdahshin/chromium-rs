// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vma_wrapper.h`. The VMA library is reached through the
//! VMA calls of [`VulkanDriver`]. The VMA handles are plain numbers.

use crate::vk::{
    ExtensionNames, VkBuffer, VkBufferCreateInfo, VkDevice, VkDeviceSize, VkInstance,
    VkMemoryPropertyFlags, VkPhysicalDevice, VkResult, VmaAllocation, VmaAllocationCreateInfo,
    VmaAllocationInfo, VmaAllocator, VulkanDriver,
};

/// `vma::CreateAllocator`.
#[allow(clippy::too_many_arguments)]
pub fn create_allocator(
    driver: &dyn VulkanDriver,
    physical_device: VkPhysicalDevice,
    device: VkDevice,
    instance: VkInstance,
    enabled_extensions: &ExtensionNames,
    preferred_large_heap_block_size: VkDeviceSize,
    heap_size_limit: Option<&[VkDeviceSize]>,
    is_thread_safe: bool,
) -> Result<VmaAllocator, VkResult> {
    driver.vma_create_allocator(
        physical_device,
        device,
        instance,
        enabled_extensions,
        preferred_large_heap_block_size,
        heap_size_limit,
        is_thread_safe,
    )
}

/// `vma::DestroyAllocator`.
pub fn destroy_allocator(driver: &dyn VulkanDriver, allocator: VmaAllocator) {
    driver.vma_destroy_allocator(allocator);
}

/// `vma::AllocateMemoryForImage`.
pub fn allocate_memory_for_image(
    driver: &dyn VulkanDriver,
    allocator: VmaAllocator,
    image: u64,
    create_info: &VmaAllocationCreateInfo,
) -> Result<(VmaAllocation, VmaAllocationInfo), VkResult> {
    driver.vma_allocate_memory_for_image(allocator, image, create_info)
}

/// `vma::CreateBuffer`.
pub fn create_buffer(
    driver: &dyn VulkanDriver,
    allocator: VmaAllocator,
    buffer_create_info: &VkBufferCreateInfo,
    required_flags: VkMemoryPropertyFlags,
    preferred_flags: VkMemoryPropertyFlags,
) -> Result<(VkBuffer, VmaAllocation), VkResult> {
    driver.vma_create_buffer(
        allocator,
        buffer_create_info,
        required_flags,
        preferred_flags,
    )
}

/// `vma::DestroyBuffer`.
pub fn destroy_buffer(
    driver: &dyn VulkanDriver,
    allocator: VmaAllocator,
    buffer: VkBuffer,
    allocation: VmaAllocation,
) {
    driver.vma_destroy_buffer(allocator, buffer, allocation);
}

/// `vma::FreeMemory`.
pub fn free_memory(driver: &dyn VulkanDriver, allocator: VmaAllocator, allocation: VmaAllocation) {
    driver.vma_free_memory(allocator, allocation);
}
