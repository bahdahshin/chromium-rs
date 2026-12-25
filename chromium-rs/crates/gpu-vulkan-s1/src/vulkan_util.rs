// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the functions of `gpu/vulkan/vulkan_util.h` and `.cc` that do not
//! call the Vulkan driver: the conversions of device properties, version
//! strings and image layouts. The functions that submit work, create
//! semaphores or query the driver are not ported.

use crate::vk::{
    vk_version_major, vk_version_minor, vk_version_patch, VkImageLayout,
    VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL_KHR,
    VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL_KHR,
    VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL, VK_IMAGE_LAYOUT_GENERAL,
    VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
    VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, VK_IMAGE_LAYOUT_UNDEFINED,
};
use chromium_mojom::gpu::ipc::common::vulkan_types::VkPhysicalDeviceProperties;
use ui_gl_s1::gl_switches::VulkanPhysicalDeviceProperties;

// The GL layout values, from the GL headers. `GL_NONE` is 0.
const GL_NONE: u32 = 0;
const GL_LAYOUT_GENERAL_EXT: u32 = 0x958D;
const GL_LAYOUT_COLOR_ATTACHMENT_EXT: u32 = 0x958E;
const GL_LAYOUT_DEPTH_STENCIL_ATTACHMENT_EXT: u32 = 0x958F;
const GL_LAYOUT_DEPTH_STENCIL_READ_ONLY_EXT: u32 = 0x9590;
const GL_LAYOUT_SHADER_READ_ONLY_EXT: u32 = 0x9591;
const GL_LAYOUT_TRANSFER_SRC_EXT: u32 = 0x9592;
const GL_LAYOUT_TRANSFER_DST_EXT: u32 = 0x9593;
const GL_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_EXT: u32 = 0x9530;
const GL_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_EXT: u32 = 0x9531;

/// `MakeVulkanPhysicalDeviceProperties`: the fields of the properties that
/// are kept.
pub fn make_vulkan_physical_device_properties(
    properties: &VkPhysicalDeviceProperties,
) -> VulkanPhysicalDeviceProperties {
    VulkanPhysicalDeviceProperties {
        driver_version: properties.driverVersion,
        vendor_id: properties.vendorID,
        device_id: properties.deviceID,
        device_name: properties.deviceName.clone(),
    }
}

/// `VkVersionToString`: "major.minor.patch" of a Vulkan version.
pub fn vk_version_to_string(version: u32) -> String {
    format!(
        "{}.{}.{}",
        vk_version_major(version),
        vk_version_minor(version),
        vk_version_patch(version)
    )
}

/// `GLImageLayoutToVkImageLayout`. Returns `None` for a layout that has no
/// Vulkan equivalent. C++ ends the process on it.
pub fn gl_image_layout_to_vk_image_layout(layout: u32) -> Option<VkImageLayout> {
    Some(match layout {
        GL_NONE => VK_IMAGE_LAYOUT_UNDEFINED,
        GL_LAYOUT_GENERAL_EXT => VK_IMAGE_LAYOUT_GENERAL,
        GL_LAYOUT_COLOR_ATTACHMENT_EXT => VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
        GL_LAYOUT_DEPTH_STENCIL_ATTACHMENT_EXT => VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        GL_LAYOUT_DEPTH_STENCIL_READ_ONLY_EXT => VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL,
        GL_LAYOUT_SHADER_READ_ONLY_EXT => VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
        GL_LAYOUT_TRANSFER_SRC_EXT => VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
        GL_LAYOUT_TRANSFER_DST_EXT => VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
        GL_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_EXT => {
            VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL_KHR
        }
        GL_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_EXT => {
            VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL_KHR
        }
        _ => return None,
    })
}

/// `VkImageLayoutToGLImageLayout`. Returns `None` for a layout that has no GL
/// equivalent. C++ ends the process on it.
pub fn vk_image_layout_to_gl_image_layout(layout: VkImageLayout) -> Option<u32> {
    Some(match layout {
        VK_IMAGE_LAYOUT_UNDEFINED => GL_NONE,
        VK_IMAGE_LAYOUT_GENERAL => GL_LAYOUT_GENERAL_EXT,
        VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL => GL_LAYOUT_COLOR_ATTACHMENT_EXT,
        VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL => GL_LAYOUT_DEPTH_STENCIL_ATTACHMENT_EXT,
        VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL => GL_LAYOUT_DEPTH_STENCIL_READ_ONLY_EXT,
        VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL => GL_LAYOUT_SHADER_READ_ONLY_EXT,
        VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL => GL_LAYOUT_TRANSFER_SRC_EXT,
        VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL => GL_LAYOUT_TRANSFER_DST_EXT,
        VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL_KHR => {
            GL_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_EXT
        }
        VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL_KHR => {
            GL_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_EXT
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk::vk_make_version;

    #[test]
    fn version_string_has_three_numbers() {
        assert_eq!(vk_version_to_string(vk_make_version(1, 2, 3)), "1.2.3");
        assert_eq!(vk_version_to_string(vk_make_version(1, 3, 275)), "1.3.275");
        assert_eq!(vk_version_to_string(0), "0.0.0");
    }

    #[test]
    fn physical_device_properties_keep_four_fields() {
        let properties = VkPhysicalDeviceProperties {
            driverVersion: 7,
            vendorID: 0x10DE,
            deviceID: 0x1CB1,
            deviceName: "Test GPU".to_string(),
            ..VkPhysicalDeviceProperties::default()
        };
        let kept = make_vulkan_physical_device_properties(&properties);
        assert_eq!(kept.driver_version, 7);
        assert_eq!(kept.vendor_id, 0x10DE);
        assert_eq!(kept.device_id, 0x1CB1);
        assert_eq!(kept.device_name, "Test GPU");
    }

    #[test]
    fn gl_layouts_map_to_vulkan_layouts() {
        assert_eq!(
            gl_image_layout_to_vk_image_layout(GL_NONE),
            Some(VK_IMAGE_LAYOUT_UNDEFINED)
        );
        assert_eq!(
            gl_image_layout_to_vk_image_layout(0x958D),
            Some(VK_IMAGE_LAYOUT_GENERAL)
        );
        assert_eq!(
            gl_image_layout_to_vk_image_layout(0x9593),
            Some(VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL)
        );
        assert_eq!(
            gl_image_layout_to_vk_image_layout(0x9530),
            Some(VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL_KHR)
        );
        assert_eq!(gl_image_layout_to_vk_image_layout(0x1234), None);
    }

    #[test]
    fn vulkan_layouts_map_back_to_gl_layouts() {
        assert_eq!(
            vk_image_layout_to_gl_image_layout(VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL),
            Some(0x9591)
        );
        assert_eq!(
            vk_image_layout_to_gl_image_layout(VK_IMAGE_LAYOUT_UNDEFINED),
            Some(GL_NONE)
        );
        assert_eq!(
            vk_image_layout_to_gl_image_layout(
                VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL_KHR
            ),
            Some(0x9531)
        );
        // A layout with no GL layout, such as the present layout.
        assert_eq!(vk_image_layout_to_gl_image_layout(1000001002), None);
    }

    #[test]
    fn layouts_round_trip() {
        for gl in [
            GL_NONE,
            GL_LAYOUT_GENERAL_EXT,
            GL_LAYOUT_COLOR_ATTACHMENT_EXT,
            GL_LAYOUT_DEPTH_STENCIL_ATTACHMENT_EXT,
            GL_LAYOUT_DEPTH_STENCIL_READ_ONLY_EXT,
            GL_LAYOUT_SHADER_READ_ONLY_EXT,
            GL_LAYOUT_TRANSFER_SRC_EXT,
            GL_LAYOUT_TRANSFER_DST_EXT,
            GL_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_EXT,
            GL_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_EXT,
        ] {
            let vk = gl_image_layout_to_vk_image_layout(gl);
            assert_eq!(vk.and_then(vk_image_layout_to_gl_image_layout), Some(gl));
        }
    }
}
