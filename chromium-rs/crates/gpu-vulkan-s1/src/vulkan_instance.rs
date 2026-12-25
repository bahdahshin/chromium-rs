// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_instance.h`.
//!
//! The instance is created through the Vulkan loader, which is not ported. This
//! type holds the instance and what was found out about it, and gives it to
//! the device queue. The Skia feature selection is passed in as a
//! [`SkiaPreferredFeatures`].

use crate::vk::{VkExtensionProperties, VkInstance, VkPhysicalDeviceFeatures2};
use crate::vulkan_allocation_callbacks::VulkanAllocationCallbacks;
use crate::vulkan_info::VulkanInfo;

/// The part of `skgpu::VulkanPreferredFeatures` that the device queue uses.
pub trait SkiaPreferredFeatures {
    /// `addFeaturesToQuery`: adds the feature structs that the device
    /// extensions support to `features`.
    fn add_features_to_query(
        &self,
        extensions: &[VkExtensionProperties],
        features: &mut VkPhysicalDeviceFeatures2,
    );

    /// `addFeaturesToEnable`: adds the feature structs for the enabled
    /// extensions to `features`.
    fn add_features_to_enable(
        &self,
        enabled_extensions: &[String],
        features: &mut VkPhysicalDeviceFeatures2,
    );
}

/// `VulkanInstance`.
pub struct VulkanInstance {
    vulkan_info: VulkanInfo,
    skia_features: Box<dyn SkiaPreferredFeatures>,
    vk_instance: VkInstance,
    vk_allocation_callbacks: Option<VulkanAllocationCallbacks>,
    is_from_angle: bool,
    force_native: bool,
}

impl std::fmt::Debug for VulkanInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanInstance")
            .field("vk_instance", &self.vk_instance)
            .field("is_from_angle", &self.is_from_angle)
            .field("force_native", &self.force_native)
            .finish_non_exhaustive()
    }
}

impl VulkanInstance {
    /// Makes an instance from what the loader reported.
    pub fn new(
        vulkan_info: VulkanInfo,
        skia_features: Box<dyn SkiaPreferredFeatures>,
        vk_instance: VkInstance,
        vk_allocation_callbacks: Option<VulkanAllocationCallbacks>,
        is_from_angle: bool,
        force_native: bool,
    ) -> Self {
        Self {
            vulkan_info,
            skia_features,
            vk_instance,
            vk_allocation_callbacks,
            is_from_angle,
            force_native,
        }
    }

    /// `vulkan_info()`.
    pub fn vulkan_info(&self) -> &VulkanInfo {
        &self.vulkan_info
    }

    /// `skia_features()`.
    pub fn skia_features(&self) -> &dyn SkiaPreferredFeatures {
        &*self.skia_features
    }

    /// `vk_instance()`.
    pub fn vk_instance(&self) -> VkInstance {
        self.vk_instance
    }

    /// `vk_allocation_callbacks()`: the settings of the callbacks, if any.
    pub fn vk_allocation_callbacks(&self) -> Option<&VulkanAllocationCallbacks> {
        self.vk_allocation_callbacks.as_ref()
    }

    /// `is_from_angle()`.
    pub fn is_from_angle(&self) -> bool {
        self.is_from_angle
    }

    /// True if the instance was asked to be native.
    pub fn force_native(&self) -> bool {
        self.force_native
    }
}
