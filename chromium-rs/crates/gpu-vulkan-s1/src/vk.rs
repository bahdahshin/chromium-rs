// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Vulkan declarations that the files of this crate use, from
//! `vulkan/vulkan_core.h`. The Vulkan loader and the drivers are not ported.
//! A handle is a plain number here, and only the values that the code
//! compares or stores are given.

/// `VK_MAKE_VERSION`.
pub const fn vk_make_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// `VK_NULL_HANDLE`.
pub const VK_NULL_HANDLE: u64 = 0;

/// A `VkPhysicalDevice` handle, as an opaque number.
pub type VkPhysicalDevice = u64;

/// `VkExternalSemaphoreHandleTypeFlagBits`, one bit of the flags.
pub type VkExternalSemaphoreHandleTypeFlagBits = u32;

/// `VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT`.
pub const VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT: VkExternalSemaphoreHandleTypeFlagBits =
    0x1;

/// `VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_WIN32_BIT`.
pub const VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_WIN32_BIT:
    VkExternalSemaphoreHandleTypeFlagBits = 0x2;

/// `VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR`.
pub const VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR: VkExternalSemaphoreHandleTypeFlagBits =
    0x10;

/// `VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_ZIRCON_EVENT_BIT_FUCHSIA`.
pub const VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_ZIRCON_EVENT_BIT_FUCHSIA:
    VkExternalSemaphoreHandleTypeFlagBits = 0x80;

/// `VkConformanceVersion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkConformanceVersion {
    pub major: u8,
    pub minor: u8,
    pub subminor: u8,
    pub patch: u8,
}

/// `VkPhysicalDeviceDriverProperties`. The name and info are the text of the
/// fixed-size C arrays, up to the first NUL.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkPhysicalDeviceDriverProperties {
    pub driver_id: u32,
    pub driver_name: String,
    pub driver_info: String,
    pub conformance_version: VkConformanceVersion,
}

/// `VK_VERSION_MAJOR`.
pub const fn vk_version_major(version: u32) -> u32 {
    version >> 22
}

/// `VK_VERSION_MINOR`.
pub const fn vk_version_minor(version: u32) -> u32 {
    (version >> 12) & 0x3FF
}

/// `VK_VERSION_PATCH`.
pub const fn vk_version_patch(version: u32) -> u32 {
    version & 0xFFF
}

/// `VkImageLayout`, as the value of the enum.
pub type VkImageLayout = i32;

/// `VK_IMAGE_LAYOUT_UNDEFINED`.
pub const VK_IMAGE_LAYOUT_UNDEFINED: VkImageLayout = 0;
/// `VK_IMAGE_LAYOUT_GENERAL`.
pub const VK_IMAGE_LAYOUT_GENERAL: VkImageLayout = 1;
/// `VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL`.
pub const VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: VkImageLayout = 2;
/// `VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL`.
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL: VkImageLayout = 3;
/// `VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL`.
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL: VkImageLayout = 4;
/// `VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL`.
pub const VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL: VkImageLayout = 5;
/// `VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL`.
pub const VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: VkImageLayout = 6;
/// `VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL`.
pub const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: VkImageLayout = 7;
/// `VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL_KHR`.
pub const VK_IMAGE_LAYOUT_DEPTH_READ_ONLY_STENCIL_ATTACHMENT_OPTIMAL_KHR: VkImageLayout =
    1000117000;
/// `VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL_KHR`.
pub const VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_STENCIL_READ_ONLY_OPTIMAL_KHR: VkImageLayout =
    1000117001;
