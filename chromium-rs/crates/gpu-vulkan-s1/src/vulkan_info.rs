// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_info.h` and `.cc`: what the Vulkan instance and
//! its physical devices support.

use crate::vk::{
    vk_make_version, VkPhysicalDevice, VkPhysicalDeviceDriverProperties, VK_NULL_HANDLE,
};
use chromium_mojom::gpu::ipc::common::vulkan_types::{
    VkExtensionProperties, VkLayerProperties, VkPhysicalDeviceFeatures, VkPhysicalDeviceProperties,
    VkQueueFamilyProperties,
};

/// One physical device, with what was found out about it.
#[derive(Clone, Debug, PartialEq)]
pub struct VulkanPhysicalDeviceInfo {
    pub device: VkPhysicalDevice,
    pub properties: VkPhysicalDeviceProperties,
    pub driver_properties: VkPhysicalDeviceDriverProperties,
    pub drm_device_id: u64,
    pub extensions: Vec<VkExtensionProperties>,
    pub features: VkPhysicalDeviceFeatures,
    pub feature_sampler_ycbcr_conversion: bool,
    pub feature_protected_memory: bool,
    pub queue_families: Vec<VkQueueFamilyProperties>,
}

impl Default for VulkanPhysicalDeviceInfo {
    fn default() -> Self {
        Self {
            device: VK_NULL_HANDLE,
            properties: VkPhysicalDeviceProperties::default(),
            driver_properties: VkPhysicalDeviceDriverProperties::default(),
            drm_device_id: 0,
            extensions: Vec::new(),
            features: VkPhysicalDeviceFeatures::default(),
            feature_sampler_ycbcr_conversion: false,
            feature_protected_memory: false,
            queue_families: Vec::new(),
        }
    }
}

/// What the Vulkan instance and its devices support.
#[derive(Debug, PartialEq)]
pub struct VulkanInfo {
    pub api_version: u32,
    pub used_api_version: u32,
    pub instance_extensions: Vec<VkExtensionProperties>,
    /// Names of the enabled instance extensions. Each one is also in
    /// `instance_extensions`.
    pub enabled_instance_extensions: Vec<String>,
    pub instance_layers: Vec<VkLayerProperties>,
    pub physical_devices: Vec<VulkanPhysicalDeviceInfo>,
}

impl Default for VulkanInfo {
    fn default() -> Self {
        Self {
            api_version: vk_make_version(1, 0, 0),
            used_api_version: vk_make_version(1, 0, 0),
            instance_extensions: Vec::new(),
            enabled_instance_extensions: Vec::new(),
            instance_layers: Vec::new(),
            physical_devices: Vec::new(),
        }
    }
}

impl VulkanInfo {
    /// Sets the enabled instance extensions. An extension that is not in
    /// `instance_extensions` is left out. The C++ logs an error for it.
    pub fn set_enabled_instance_extensions(&mut self, extensions: &[&str]) {
        self.enabled_instance_extensions.clear();
        for extension in extensions {
            let found = self
                .instance_extensions
                .iter()
                .find(|instance_extension| *extension == instance_extension.extensionName);
            if let Some(instance_extension) = found {
                let name = instance_extension.extensionName.clone();
                self.enabled_instance_extensions.push(name);
            }
        }
    }
}

impl Clone for VulkanInfo {
    fn clone(&self) -> Self {
        let mut info = VulkanInfo::default();
        info.clone_from(self);
        info
    }

    /// The C++ `operator=`. The enabled extensions are checked again against
    /// the copied `instance_extensions`.
    fn clone_from(&mut self, other: &Self) {
        self.api_version = other.api_version;
        self.used_api_version = other.used_api_version;
        self.instance_extensions = other.instance_extensions.clone();
        self.instance_layers = other.instance_layers.clone();
        self.physical_devices = other.physical_devices.clone();
        let names: Vec<&str> = other
            .enabled_instance_extensions
            .iter()
            .map(String::as_str)
            .collect();
        self.set_enabled_instance_extensions(&names);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extension(name: &str) -> VkExtensionProperties {
        VkExtensionProperties {
            extensionName: name.to_string(),
            specVersion: 1,
        }
    }

    #[test]
    fn default_versions_are_1_0_0() {
        let info = VulkanInfo::default();
        assert_eq!(vk_make_version(1, 0, 0), info.api_version);
        assert_eq!(vk_make_version(1, 0, 0), info.used_api_version);
        assert!(info.enabled_instance_extensions.is_empty());
    }

    #[test]
    fn set_enabled_keeps_only_known_extensions() {
        let mut info = VulkanInfo {
            instance_extensions: vec![extension("VK_KHR_a"), extension("VK_KHR_b")],
            ..VulkanInfo::default()
        };
        info.set_enabled_instance_extensions(&["VK_KHR_b", "VK_KHR_missing", "VK_KHR_a"]);
        assert_eq!(
            vec!["VK_KHR_b".to_string(), "VK_KHR_a".to_string()],
            info.enabled_instance_extensions
        );
    }

    #[test]
    fn clone_checks_enabled_extensions_again() {
        let mut info = VulkanInfo {
            instance_extensions: vec![extension("VK_KHR_a"), extension("VK_KHR_b")],
            ..VulkanInfo::default()
        };
        info.set_enabled_instance_extensions(&["VK_KHR_a", "VK_KHR_b"]);
        info.instance_extensions.truncate(1);
        let copy = info.clone();
        assert_eq!(
            vec!["VK_KHR_a".to_string()],
            copy.enabled_instance_extensions
        );
        assert_eq!(1, copy.instance_extensions.len());
    }

    #[test]
    fn clone_from_copies_versions() {
        let source = VulkanInfo {
            api_version: vk_make_version(1, 3, 0),
            used_api_version: vk_make_version(1, 2, 0),
            ..VulkanInfo::default()
        };
        let mut target = VulkanInfo::default();
        target.clone_from(&source);
        assert_eq!(source, target);
    }
}
