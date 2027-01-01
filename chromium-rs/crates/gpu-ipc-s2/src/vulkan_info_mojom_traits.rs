// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/vulkan_info_mojom_traits.h`.
//!
//! The C++ `StructTraits` map `gpu::VulkanPhysicalDeviceInfo` and `gpu::VulkanInfo`
//! to their mojom structs. The getters of the C++ traits are the public fields
//! of the Rust types, so the serializer reads them directly, except where the
//! C++ getter converts a value: the enabled instance extensions are sent as
//! names. The `Read` functions copy the decoded mojom fields into the output.
//!
//! The mojom values are decoded before they reach this code, so the C++
//! `Read` functions, which return `false` when a nested value cannot be
//! decoded, have nothing to reject here and return the value directly.
//! `device`, `driver_properties` and `drm_device_id` are not in the mojom
//! struct: `Read` leaves them at their defaults, as the C++ does for a fresh
//! `out`.

use chromium_mojom::gpu::ipc::common::vulkan_info as mojom;
use gpu_vulkan_s1::vulkan_info::{VulkanInfo, VulkanPhysicalDeviceInfo};

/// `StructTraits<gpu::mojom::VulkanPhysicalDeviceInfoDataView,
/// gpu::VulkanPhysicalDeviceInfo>`: the getters, as one conversion to the mojom
/// struct.
pub fn physical_device_info_to_mojom(
    input: &VulkanPhysicalDeviceInfo,
) -> mojom::VulkanPhysicalDeviceInfo {
    mojom::VulkanPhysicalDeviceInfo {
        properties: input.properties.clone(),
        extensions: input.extensions.clone(),
        features: input.features.clone(),
        feature_sampler_ycbcr_conversion: input.feature_sampler_ycbcr_conversion,
        feature_protected_memory: input.feature_protected_memory,
        queue_families: input.queue_families.clone(),
    }
}

/// `StructTraits<gpu::mojom::VulkanPhysicalDeviceInfoDataView,
/// gpu::VulkanPhysicalDeviceInfo>::Read`.
pub fn physical_device_info_read(
    data: mojom::VulkanPhysicalDeviceInfo,
) -> VulkanPhysicalDeviceInfo {
    VulkanPhysicalDeviceInfo {
        properties: data.properties,
        extensions: data.extensions,
        features: data.features,
        feature_sampler_ycbcr_conversion: data.feature_sampler_ycbcr_conversion,
        feature_protected_memory: data.feature_protected_memory,
        queue_families: data.queue_families,
        ..VulkanPhysicalDeviceInfo::default()
    }
}

/// `StructTraits<gpu::mojom::VulkanInfoDataView, gpu::VulkanInfo>`: the getters,
/// as one conversion to the mojom struct. `enabled_instance_extensions` is sent
/// as the names of the enabled extensions, as the C++ getter does.
pub fn vulkan_info_to_mojom(input: &VulkanInfo) -> mojom::VulkanInfo {
    mojom::VulkanInfo {
        api_version: input.api_version,
        used_api_version: input.used_api_version,
        instance_extensions: input.instance_extensions.clone(),
        enabled_instance_extensions: input.enabled_instance_extensions.clone(),
        instance_layers: input.instance_layers.clone(),
        physical_devices: input
            .physical_devices
            .iter()
            .map(physical_device_info_to_mojom)
            .collect(),
    }
}

/// `StructTraits<gpu::mojom::VulkanInfoDataView, gpu::VulkanInfo>::Read`.
///
/// The enabled instance extensions go through `SetEnabledInstanceExtensions`:
/// a name that is not in `instance_extensions` is left out.
pub fn vulkan_info_read(data: mojom::VulkanInfo) -> VulkanInfo {
    let mut out = VulkanInfo {
        api_version: data.api_version,
        used_api_version: data.used_api_version,
        instance_extensions: data.instance_extensions,
        instance_layers: data.instance_layers,
        physical_devices: data
            .physical_devices
            .into_iter()
            .map(physical_device_info_read)
            .collect(),
        ..VulkanInfo::default()
    };
    let names: Vec<&str> = data
        .enabled_instance_extensions
        .iter()
        .map(String::as_str)
        .collect();
    out.set_enabled_instance_extensions(&names);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::gpu::ipc::common::vulkan_types::VkExtensionProperties;

    fn extension(name: &str) -> VkExtensionProperties {
        VkExtensionProperties {
            extensionName: name.to_owned(),
            ..VkExtensionProperties::default()
        }
    }

    #[test]
    fn round_trip_keeps_enabled_extensions_in_instance_list() {
        let mut info = VulkanInfo {
            api_version: 0x0040_0000,
            used_api_version: 0x0040_1000,
            instance_extensions: vec![
                extension("VK_KHR_surface"),
                extension("VK_KHR_xlib_surface"),
            ],
            ..VulkanInfo::default()
        };
        info.set_enabled_instance_extensions(&["VK_KHR_surface"]);
        let mojom_info = vulkan_info_to_mojom(&info);
        assert_eq!(
            mojom_info.enabled_instance_extensions,
            vec!["VK_KHR_surface".to_owned()]
        );
        let read = vulkan_info_read(mojom_info);
        assert_eq!(read.api_version, 0x0040_0000);
        assert_eq!(read.used_api_version, 0x0040_1000);
        assert_eq!(
            read.enabled_instance_extensions,
            vec!["VK_KHR_surface".to_owned()]
        );
        assert_eq!(read.instance_extensions.len(), 2);
    }

    #[test]
    fn enabled_name_missing_from_instance_list_is_left_out() {
        let mojom_info = mojom::VulkanInfo {
            api_version: 1,
            used_api_version: 1,
            instance_extensions: vec![extension("VK_KHR_surface")],
            enabled_instance_extensions: vec![
                "VK_KHR_missing".to_owned(),
                "VK_KHR_surface".to_owned(),
            ],
            instance_layers: Vec::new(),
            physical_devices: Vec::new(),
        };
        let read = vulkan_info_read(mojom_info);
        assert_eq!(
            read.enabled_instance_extensions,
            vec!["VK_KHR_surface".to_owned()]
        );
    }

    #[test]
    fn physical_device_read_leaves_unmapped_fields_at_default() {
        let device = VulkanPhysicalDeviceInfo {
            feature_protected_memory: true,
            feature_sampler_ycbcr_conversion: true,
            drm_device_id: 7,
            ..VulkanPhysicalDeviceInfo::default()
        };
        let mojom_device = physical_device_info_to_mojom(&device);
        assert!(mojom_device.feature_protected_memory);
        let read = physical_device_info_read(mojom_device);
        assert!(read.feature_protected_memory);
        assert!(read.feature_sampler_ycbcr_conversion);
        assert_eq!(read.drm_device_id, 0);
    }
}
