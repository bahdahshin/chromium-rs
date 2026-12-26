// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_implementation.h` and `.cc`.
//!
//! The C++ class is an interface with pure virtual methods, which the
//! platforms implement. Here it is the [`VulkanImplementation`] trait. The
//! defaults are the methods that have a body in the C++ class. The three
//! flags are in [`VulkanImplementationOptions`], which the implementation keeps.
//!
//! `CreateVulkanDeviceQueue` is not ported: its ANGLE branch needs the ANGLE
//! query functions, which are not ported.

use std::sync::Arc;

use chromium_mojom::gpu::ipc::common::vulkan_types::VkQueueFamilyProperties;
use ui_gfx_s2::gpu_fence::GpuFence;

use crate::vk::{
    VkDevice, VkExternalSemaphoreHandleTypeFlagBits, VkFence, VkPhysicalDevice, VkSemaphore,
    VulkanDriver,
};
use crate::vulkan_device_queue::VulkanDeviceQueue;
use crate::vulkan_instance::VulkanInstance;
use crate::vulkan_util::{
    create_external_vk_semaphore, is_vk_external_semaphore_handle_type_supported,
};

/// The flags that the C++ base class `VulkanImplementation` holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VulkanImplementationOptions {
    use_swiftshader: bool,
    allow_protected_memory: bool,
    force_native: bool,
}

impl VulkanImplementationOptions {
    /// `VulkanImplementation(use_swiftshader, allow_protected_memory, force_native)`.
    pub fn new(use_swiftshader: bool, allow_protected_memory: bool, force_native: bool) -> Self {
        Self {
            use_swiftshader,
            allow_protected_memory,
            force_native,
        }
    }

    /// `use_swiftshader()`.
    pub fn use_swiftshader(&self) -> bool {
        self.use_swiftshader
    }

    /// `allow_protected_memory()`.
    pub fn allow_protected_memory(&self) -> bool {
        self.allow_protected_memory
    }

    /// `force_native()`.
    pub fn force_native(&self) -> bool {
        self.force_native
    }
}

/// `VulkanImplementation`: the interface that each platform implements.
///
/// The methods that the platform must implement have no default. The methods
/// with a default body are the ones that the C++ class implements.
pub trait VulkanImplementation {
    /// The flags given at construction.
    fn options(&self) -> &VulkanImplementationOptions;

    /// The driver that the implementation makes its calls through.
    fn driver(&self) -> Arc<dyn VulkanDriver>;

    /// `InitializeVulkanInstance`.
    fn initialize_vulkan_instance(&mut self, using_surface: bool) -> bool;

    /// `GetVulkanInstance`: the instance, if it was made.
    fn get_vulkan_instance(&self) -> Option<&VulkanInstance>;

    /// `GetPhysicalDevicePresentationSupport`.
    fn get_physical_device_presentation_support(
        &self,
        device: VkPhysicalDevice,
        queue_family_properties: &[VkQueueFamilyProperties],
        queue_family_index: u32,
    ) -> bool;

    /// `GetRequiredDeviceExtensions`.
    fn get_required_device_extensions(&self) -> Vec<String>;

    /// `GetOptionalDeviceExtensions`.
    fn get_optional_device_extensions(&self) -> Vec<String>;

    /// `CreateVkFenceForGpuFence`: an export fence for the GPU fence.
    fn create_vk_fence_for_gpu_fence(&self, vk_device: VkDevice) -> VkFence;

    /// `ExportVkFenceToGpuFence`: the GPU fence of an export fence.
    fn export_vk_fence_to_gpu_fence(
        &self,
        vk_device: VkDevice,
        vk_fence: VkFence,
    ) -> Option<Box<GpuFence>>;

    /// `GetExternalSemaphoreHandleType`.
    fn get_external_semaphore_handle_type(&self) -> VkExternalSemaphoreHandleTypeFlagBits;

    /// `CreateExternalSemaphore`: a semaphore that can be exported.
    fn create_external_semaphore(&self, vk_device: VkDevice) -> VkSemaphore {
        create_external_vk_semaphore(
            &*self.driver(),
            vk_device,
            self.get_external_semaphore_handle_type(),
        )
    }

    /// `IsExternalSemaphoreSupported`.
    fn is_external_semaphore_supported(&self, device_queue: &VulkanDeviceQueue) -> bool {
        is_vk_external_semaphore_handle_type_supported(
            device_queue,
            self.get_external_semaphore_handle_type(),
        )
    }

    /// `use_swiftshader()`.
    fn use_swiftshader(&self) -> bool {
        self.options().use_swiftshader()
    }

    /// `allow_protected_memory()`.
    fn allow_protected_memory(&self) -> bool {
        self.options().allow_protected_memory()
    }

    /// `force_native()`.
    fn force_native(&self) -> bool {
        self.options().force_native()
    }
}
