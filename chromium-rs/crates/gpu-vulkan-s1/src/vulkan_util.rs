// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_util.h` and `.cc`. The conversions of device
//! properties, version strings and image layouts need no driver. The
//! submit, semaphore and query functions call the driver through
//! [`VulkanDriver`]. The UMA samples and the GPU compatibility check are not
//! ported.

use crate::semaphore_handle::SemaphoreHandle;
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
use crate::vk::{
    VkDevice, VkDrmFormatModifierPropertiesEXT, VkExternalMemoryHandleTypeFlagBits,
    VkExternalMemoryProperties, VkExternalSemaphoreHandleTypeFlagBits,
    VkExternalSemaphoreHandleTypeFlags, VkFence, VkFormat, VkImageCreateFlags, VkImageTiling,
    VkImageType, VkImageUsageFlags, VkPhysicalDevice, VkPhysicalDeviceExternalSemaphoreInfo,
    VkPhysicalDeviceImageDrmFormatModifierInfo, VkPhysicalDeviceImageFormatInfo2,
    VkPipelineStageFlags, VkPresentInfoKHR, VkQueue, VkResult, VkSemaphore, VkSharingMode,
    VkSubmitInfo, VulkanDriver, VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT,
    VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT, VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
    VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT,
    VK_SHARING_MODE_EXCLUSIVE, VK_SUCCESS,
};
use crate::vk::{
    VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
    VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR, VK_NULL_HANDLE,
};
use crate::vulkan_device_queue::VulkanDeviceQueue;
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

/// `SubmitSignalVkSemaphores`: submits a signal of `vk_semaphores`. Returns
/// true if the submit succeeded.
pub fn submit_signal_vk_semaphores(
    driver: &dyn VulkanDriver,
    vk_queue: VkQueue,
    vk_semaphores: &[VkSemaphore],
    vk_fence: VkFence,
) -> bool {
    let submit_info = VkSubmitInfo {
        signal_semaphores: vk_semaphores.to_vec(),
        ..VkSubmitInfo::default()
    };
    driver.queue_submit(vk_queue, &[submit_info], vk_fence) == VK_SUCCESS
}

/// `SubmitSignalVkSemaphore`.
pub fn submit_signal_vk_semaphore(
    driver: &dyn VulkanDriver,
    vk_queue: VkQueue,
    vk_semaphore: VkSemaphore,
    vk_fence: VkFence,
) -> bool {
    submit_signal_vk_semaphores(driver, vk_queue, &[vk_semaphore], vk_fence)
}

/// `SubmitWaitVkSemaphores`: submits a wait for `vk_semaphores` before all
/// commands. Returns true if the submit succeeded.
pub fn submit_wait_vk_semaphores(
    driver: &dyn VulkanDriver,
    vk_queue: VkQueue,
    vk_semaphores: &[VkSemaphore],
    vk_fence: VkFence,
) -> bool {
    let stages: Vec<VkPipelineStageFlags> =
        vec![VK_PIPELINE_STAGE_ALL_COMMANDS_BIT; vk_semaphores.len()];
    let submit_info = VkSubmitInfo {
        wait_semaphores: vk_semaphores.to_vec(),
        wait_dst_stage_masks: stages,
        ..VkSubmitInfo::default()
    };
    driver.queue_submit(vk_queue, &[submit_info], vk_fence) == VK_SUCCESS
}

/// `SubmitWaitVkSemaphore`.
pub fn submit_wait_vk_semaphore(
    driver: &dyn VulkanDriver,
    vk_queue: VkQueue,
    vk_semaphore: VkSemaphore,
    vk_fence: VkFence,
) -> bool {
    submit_wait_vk_semaphores(driver, vk_queue, &[vk_semaphore], vk_fence)
}

/// `CreateExternalVkSemaphore`: a semaphore that can be exported as
/// `handle_types`. Returns 0 if the semaphore cannot be made.
pub fn create_external_vk_semaphore(
    driver: &dyn VulkanDriver,
    vk_device: VkDevice,
    handle_types: VkExternalSemaphoreHandleTypeFlags,
) -> VkSemaphore {
    driver
        .create_semaphore(vk_device, Some(handle_types))
        .unwrap_or(0)
}

/// `VulkanQueueWaitIdleHook`: forwards to `vkQueueWaitIdle`.
pub fn vulkan_queue_wait_idle_hook(driver: &dyn VulkanDriver, queue: VkQueue) -> VkResult {
    driver.queue_wait_idle(queue)
}

/// `VulkanQueuePresentKHRHook`: forwards to `vkQueuePresentKHR`.
pub fn vulkan_queue_present_khr_hook(
    driver: &dyn VulkanDriver,
    queue: VkQueue,
    present_info: &VkPresentInfoKHR,
) -> VkResult {
    driver.queue_present_khr(queue, present_info)
}

/// `IsVkExternalSemaphoreHandleTypeSupported`: true if the device has the
/// external semaphore extension for Linux, and the handle type can be
/// exported and imported.
pub fn is_vk_external_semaphore_handle_type_supported(
    device_queue: &VulkanDeviceQueue,
    handle_type: VkExternalSemaphoreHandleTypeFlagBits,
) -> bool {
    if !device_queue
        .enabled_extensions()
        .contains(VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME)
    {
        return false;
    }
    let semaphore_info = VkPhysicalDeviceExternalSemaphoreInfo { handle_type };
    let properties = device_queue
        .driver()
        .get_physical_device_external_semaphore_properties(
            device_queue.get_vulkan_physical_device(),
            semaphore_info,
        );
    let features = properties.external_semaphore_features;
    (features & VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT) != 0
        && (features & VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT) != 0
}

/// `ImportVkSemaphoreHandle` (vulkan_util_posix.cc): creates a semaphore and
/// imports the sync or opaque file descriptor of `handle` into it. Returns
/// `VK_NULL_HANDLE` on failure. The handle's descriptor is taken in every case
/// where the import is attempted.
pub fn import_vk_semaphore_handle(
    driver: &dyn VulkanDriver,
    vk_device: VkDevice,
    mut handle: SemaphoreHandle,
) -> VkSemaphore {
    let handle_type = handle.vk_handle_type();
    if !handle.is_valid()
        || (handle_type != VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR
            && handle_type != VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT)
    {
        return VK_NULL_HANDLE;
    }

    let semaphore = match driver.create_semaphore(vk_device, None) {
        Ok(semaphore) => semaphore,
        Err(_) => return VK_NULL_HANDLE,
    };
    let Some(fd) = handle.take_handle() else {
        // Not reached: the handle was checked to be valid above.
        driver.destroy_semaphore(vk_device, semaphore);
        return VK_NULL_HANDLE;
    };
    let is_sync_fd = handle_type == VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR;
    let result = driver.import_semaphore_fd(vk_device, semaphore, handle_type, is_sync_fd, fd);
    if result != VK_SUCCESS {
        driver.destroy_semaphore(vk_device, semaphore);
        return VK_NULL_HANDLE;
    }
    semaphore
}

/// `GetVkSemaphoreHandle` (vulkan_util_posix.cc): exports the file descriptor
/// of `vk_semaphore`. Returns an empty handle on failure.
pub fn get_vk_semaphore_handle(
    driver: &dyn VulkanDriver,
    vk_device: VkDevice,
    vk_semaphore: VkSemaphore,
    handle_type: VkExternalSemaphoreHandleTypeFlagBits,
) -> SemaphoreHandle {
    match driver.get_semaphore_fd(vk_device, vk_semaphore, handle_type) {
        Ok(fd) => SemaphoreHandle::new(handle_type, Some(fd)),
        Err(_) => SemaphoreHandle::default(),
    }
}

/// `IsVkOpaqueExternalSemaphoreSupported` (vulkan_util_posix.cc).
pub fn is_vk_opaque_external_semaphore_supported(device_queue: &VulkanDeviceQueue) -> bool {
    is_vk_external_semaphore_handle_type_supported(
        device_queue,
        VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
    )
}

/// `CreateVkOpaqueExternalSemaphore` (vulkan_util_posix.cc).
pub fn create_vk_opaque_external_semaphore(
    driver: &dyn VulkanDriver,
    vk_device: VkDevice,
) -> VkSemaphore {
    create_external_vk_semaphore(
        driver,
        vk_device,
        VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
    )
}

/// `ExportVkOpaqueExternalSemaphore` (vulkan_util_posix.cc).
pub fn export_vk_opaque_external_semaphore(
    driver: &dyn VulkanDriver,
    vk_device: VkDevice,
    vk_semaphore: VkSemaphore,
) -> SemaphoreHandle {
    get_vk_semaphore_handle(
        driver,
        vk_device,
        vk_semaphore,
        VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
    )
}

/// `QueryVkExternalMemoryProperties`: the external memory properties of an
/// image with these parameters. `Err` holds the `VkResult` of the query.
#[allow(clippy::too_many_arguments)]
pub fn query_vk_external_memory_properties(
    driver: &dyn VulkanDriver,
    physical_device: VkPhysicalDevice,
    format: VkFormat,
    image_type: VkImageType,
    tiling: VkImageTiling,
    usage: VkImageUsageFlags,
    flags: VkImageCreateFlags,
    handle_type: VkExternalMemoryHandleTypeFlagBits,
) -> Result<VkExternalMemoryProperties, VkResult> {
    let drm_modifier = (tiling == VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT).then_some(
        VkPhysicalDeviceImageDrmFormatModifierInfo {
            drm_format_modifier: 0,
            sharing_mode: VK_SHARING_MODE_EXCLUSIVE as VkSharingMode,
        },
    );
    let info = VkPhysicalDeviceImageFormatInfo2 {
        format,
        image_type,
        tiling,
        usage,
        flags,
        external_handle_type: Some(handle_type),
        drm_modifier,
    };
    driver.get_physical_device_external_memory_properties(physical_device, info)
}

/// `QueryVkDrmFormatModifierPropertiesEXT`: all the DRM format modifiers of
/// `format` on `physical_device`.
pub fn query_vk_drm_format_modifier_properties_ext(
    driver: &dyn VulkanDriver,
    physical_device: VkPhysicalDevice,
    format: VkFormat,
) -> Vec<VkDrmFormatModifierPropertiesEXT> {
    driver.get_physical_device_format_drm_modifiers(physical_device, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk::{
        vk_make_version, VK_ERROR_DEVICE_LOST, VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_WIN32_BIT,
    };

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

    fn descriptor() -> std::os::fd::OwnedFd {
        match std::fs::File::open("/dev/null") {
            Ok(file) => std::os::fd::OwnedFd::from(file),
            Err(error) => panic!("cannot open /dev/null: {error}"),
        }
    }

    #[test]
    fn import_of_an_empty_handle_makes_no_calls() {
        let driver = crate::fake_driver::FakeDriver::new();
        let semaphore = import_vk_semaphore_handle(&driver, 7, SemaphoreHandle::default());
        assert_eq!(semaphore, VK_NULL_HANDLE);
        assert!(driver.calls().is_empty());
    }

    #[test]
    fn import_of_another_handle_type_makes_no_calls() {
        let driver = crate::fake_driver::FakeDriver::new();
        let handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_WIN32_BIT,
            Some(descriptor()),
        );
        assert_eq!(
            import_vk_semaphore_handle(&driver, 7, handle),
            VK_NULL_HANDLE
        );
        assert!(driver.calls().is_empty());
    }

    #[test]
    fn import_of_an_opaque_handle_is_not_temporary() {
        let driver = crate::fake_driver::FakeDriver::new();
        let handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            Some(descriptor()),
        );
        let semaphore = import_vk_semaphore_handle(&driver, 7, handle);
        assert_ne!(semaphore, VK_NULL_HANDLE);
        let calls = driver.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(calls[1].ends_with("temporary=false"), "{calls:?}");
    }

    #[test]
    fn import_of_a_sync_handle_is_temporary() {
        let driver = crate::fake_driver::FakeDriver::new();
        let handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR,
            Some(descriptor()),
        );
        assert_ne!(
            import_vk_semaphore_handle(&driver, 7, handle),
            VK_NULL_HANDLE
        );
        let calls = driver.calls();
        assert!(calls[1].ends_with("temporary=true"), "{calls:?}");
    }

    #[test]
    fn failed_import_destroys_the_semaphore() {
        let driver = crate::fake_driver::FakeDriver::new();
        driver.with_state(|s| s.import_semaphore_fd_result = VK_ERROR_DEVICE_LOST);
        let handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            Some(descriptor()),
        );
        assert_eq!(
            import_vk_semaphore_handle(&driver, 7, handle),
            VK_NULL_HANDLE
        );
        let calls = driver.calls();
        assert!(
            calls
                .last()
                .is_some_and(|c| c.starts_with("destroy_semaphore")),
            "{calls:?}"
        );
    }

    #[test]
    fn failed_export_gives_an_empty_handle() {
        let driver = crate::fake_driver::FakeDriver::new();
        driver.with_state(|s| s.get_semaphore_fd_result = VK_ERROR_DEVICE_LOST);
        let handle = get_vk_semaphore_handle(
            &driver,
            7,
            9,
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
        );
        assert!(!handle.is_valid());
    }

    #[test]
    fn export_gives_a_handle_of_the_requested_type() {
        let driver = crate::fake_driver::FakeDriver::new();
        let handle = export_vk_opaque_external_semaphore(&driver, 7, 9);
        assert!(handle.is_valid());
        assert_eq!(
            handle.vk_handle_type(),
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT
        );
    }
}
