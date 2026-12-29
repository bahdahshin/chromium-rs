// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_memory.h` and `vulkan_memory.cc`, except the
//! POSIX, Windows and Fuchsia handle exports.
//!
//! A memory holds no reference to its device queue, so `destroy` takes the
//! device queue as a parameter.

use std::os::fd::OwnedFd;

use crate::vk::{
    VkAllocateExtension, VkDeviceMemory, VkDeviceSize, VkExternalMemoryHandleTypeFlagBits,
    VkMemoryAllocateInfo, VkMemoryRequirements, VK_NULL_HANDLE,
};
use crate::vulkan_device_queue::VulkanDeviceQueue;

/// `VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT`.
const VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT: u32 = 0x1;

/// `VulkanMemory`.
#[derive(Debug)]
pub struct VulkanMemory {
    active: bool,
    device_memory: VkDeviceMemory,
    size: VkDeviceSize,
    type_index: u32,
}

/// `FindMemoryTypeIndex`: the first memory type that the requirements allow
/// and that has all of `flags`.
fn find_memory_type_index(
    device_queue: &VulkanDeviceQueue,
    requirements: &VkMemoryRequirements,
    flags: u32,
) -> Option<u32> {
    let properties = device_queue
        .driver()
        .get_physical_device_memory_properties(device_queue.get_vulkan_physical_device());
    const MAX_INDEX: u32 = 31;
    for i in 0..=MAX_INDEX {
        if (1u32 << i) & requirements.memory_type_bits == 0 {
            continue;
        }
        let Some(memory_type) = properties.memory_types.get(i as usize) else {
            continue;
        };
        if memory_type.property_flags & flags != flags {
            continue;
        }
        return Some(i);
    }
    None
}

impl VulkanMemory {
    /// `VulkanMemory::Create` for a device memory that already exists.
    pub fn create(device_memory: VkDeviceMemory, size: VkDeviceSize, type_index: u32) -> Box<Self> {
        Box::new(Self {
            active: true,
            device_memory,
            size,
            type_index,
        })
    }

    /// `VulkanMemory::Create` with requirements: allocates the memory. The
    /// memory type is device local if possible. `extra` is the chain of the
    /// allocate info. Returns `None` if no memory type fits or the allocation
    /// fails.
    pub fn create_from_requirements(
        device_queue: &VulkanDeviceQueue,
        requirements: &VkMemoryRequirements,
        extra: &[VkAllocateExtension],
    ) -> Option<Box<Self>> {
        let index = find_memory_type_index(
            device_queue,
            requirements,
            VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
        )
        .or_else(|| find_memory_type_index(device_queue, requirements, 0))?;
        let allocate_info = VkMemoryAllocateInfo {
            allocation_size: requirements.size,
            memory_type_index: index,
            extensions: extra.to_vec(),
        };
        let device_memory = device_queue
            .driver()
            .allocate_memory(device_queue.get_vulkan_device(), &allocate_info)
            .ok()?;
        Some(Box::new(Self {
            active: true,
            device_memory,
            size: requirements.size,
            type_index: index,
        }))
    }

    /// `Destroy`: frees the device memory, through `device_queue`.
    pub fn destroy(&mut self, device_queue: &VulkanDeviceQueue) {
        if !self.active {
            return;
        }
        if self.device_memory != VK_NULL_HANDLE {
            device_queue
                .driver()
                .free_memory(device_queue.get_vulkan_device(), self.device_memory);
            self.device_memory = VK_NULL_HANDLE;
        }
        self.active = false;
    }

    /// `GetMemoryFd`: exports the memory as a file descriptor. `None` if the
    /// driver gives no descriptor.
    pub fn get_memory_fd(
        &self,
        device_queue: &VulkanDeviceQueue,
        handle_type: VkExternalMemoryHandleTypeFlagBits,
    ) -> Option<OwnedFd> {
        device_queue.driver().get_memory_fd(
            device_queue.get_vulkan_device(),
            self.device_memory,
            handle_type,
        )
    }

    /// `size()`.
    pub fn size(&self) -> VkDeviceSize {
        self.size
    }

    /// `type_index()`.
    pub fn type_index(&self) -> u32 {
        self.type_index
    }

    /// `device_memory()`.
    pub fn device_memory(&self) -> VkDeviceMemory {
        self.device_memory
    }
}
