// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Vulkan declarations that the files of this crate use, from
//! `vulkan/vulkan_core.h`, and the one trait through which the crate calls the
//! Vulkan driver and VMA.
//!
//! The C++ code passes `pNext` pointers. Here each Vulkan struct is a plain
//! Rust struct. A chain of extension structs is a `Vec` of
//! [`VkFeatureExtension`] or of the other `Vk*Extension` enums. A handle is a
//! plain number, and `VK_NULL_HANDLE` is `0`.
//!
//! The driver is [`VulkanDriver`]. The production implementation loads the
//! Vulkan loader and is not part of this crate. Tests use
//! [`crate::fake_driver::FakeDriver`].

use std::collections::BTreeSet;

pub use chromium_mojom::gpu::ipc::common::vulkan_types::{
    VkExtensionProperties, VkExtent3D, VkLayerProperties, VkPhysicalDeviceFeatures,
    VkPhysicalDeviceProperties, VkPhysicalDeviceType, VkQueueFamilyProperties,
};

/// `VkResult`.
pub type VkResult = i32;
/// `VK_SUCCESS`.
pub const VK_SUCCESS: VkResult = 0;
/// `VK_NOT_READY`.
pub const VK_NOT_READY: VkResult = 1;
/// `VK_TIMEOUT`.
pub const VK_TIMEOUT: VkResult = 2;
/// `VK_ERROR_OUT_OF_HOST_MEMORY`.
pub const VK_ERROR_OUT_OF_HOST_MEMORY: VkResult = -1;
/// `VK_ERROR_OUT_OF_DEVICE_MEMORY`.
pub const VK_ERROR_OUT_OF_DEVICE_MEMORY: VkResult = -2;
/// `VK_ERROR_INITIALIZATION_FAILED`.
pub const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3;
/// `VK_ERROR_DEVICE_LOST`.
pub const VK_ERROR_DEVICE_LOST: VkResult = -4;

/// `VK_TRUE`.
pub const VK_TRUE: u32 = 1;
/// `VK_FALSE`.
pub const VK_FALSE: u32 = 0;
/// `VK_WHOLE_SIZE`.
pub const VK_WHOLE_SIZE: u64 = u64::MAX;
/// `VK_MAX_MEMORY_HEAPS`.
pub const VK_MAX_MEMORY_HEAPS: usize = 16;
/// `VK_QUEUE_FAMILY_IGNORED`.
pub const VK_QUEUE_FAMILY_IGNORED: u32 = u32::MAX;

/// `VkQueueFlags`.
pub type VkQueueFlags = u32;
/// `VK_QUEUE_GRAPHICS_BIT`.
pub const VK_QUEUE_GRAPHICS_BIT: VkQueueFlags = 0x1;
/// `VK_QUEUE_COMPUTE_BIT`.
pub const VK_QUEUE_COMPUTE_BIT: VkQueueFlags = 0x2;
/// `VK_QUEUE_PROTECTED_BIT`.
pub const VK_QUEUE_PROTECTED_BIT: VkQueueFlags = 0x10;

/// `VkDeviceQueueCreateFlags`: `VK_DEVICE_QUEUE_CREATE_PROTECTED_BIT`.
pub const VK_DEVICE_QUEUE_CREATE_PROTECTED_BIT: u32 = 0x1;

/// A `VkPhysicalDevice` handle, as an opaque number.
pub type VkPhysicalDevice = u64;
/// A `VkInstance` handle, as an opaque number.
pub type VkInstance = u64;
/// A `VkDevice` handle, as an opaque number.
pub type VkDevice = u64;
/// A `VkQueue` handle, as an opaque number.
pub type VkQueue = u64;
/// A `VkFence` handle, as an opaque number.
pub type VkFence = u64;
/// A `VkSemaphore` handle, as an opaque number.
pub type VkSemaphore = u64;
/// A `VkImage` handle, as an opaque number.
pub type VkImage = u64;
/// A `VkBuffer` handle, as an opaque number.
pub type VkBuffer = u64;
/// A `VkDeviceMemory` handle, as an opaque number.
pub type VkDeviceMemory = u64;
/// A `VkSwapchainKHR` handle, as an opaque number.
pub type VkSwapchainKHR = u64;
/// A `VmaAllocator` handle, as an opaque number.
pub type VmaAllocator = u64;
/// A `VmaAllocation` handle, as an opaque number.
pub type VmaAllocation = u64;

/// `VK_NULL_HANDLE`.
pub const VK_NULL_HANDLE: u64 = 0;

/// `VkDeviceSize`.
pub type VkDeviceSize = u64;
/// `VkFormat`, as the value of the enum.
pub type VkFormat = i32;
/// `VkImageTiling`, as the value of the enum.
pub type VkImageTiling = i32;
/// `VK_IMAGE_TILING_OPTIMAL`.
pub const VK_IMAGE_TILING_OPTIMAL: VkImageTiling = 0;
/// `VK_IMAGE_TILING_LINEAR`.
pub const VK_IMAGE_TILING_LINEAR: VkImageTiling = 1;
/// `VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT`.
pub const VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT: VkImageTiling = 1000158000;
/// `VkImageUsageFlags`.
pub type VkImageUsageFlags = u32;
/// `VkImageCreateFlags`.
pub type VkImageCreateFlags = u32;
/// `VkImageType`, as the value of the enum.
pub type VkImageType = i32;
/// `VK_IMAGE_TYPE_2D`.
pub const VK_IMAGE_TYPE_2D: VkImageType = 1;
/// `VkSharingMode`, as the value of the enum.
pub type VkSharingMode = i32;
/// `VK_SHARING_MODE_EXCLUSIVE`.
pub const VK_SHARING_MODE_EXCLUSIVE: VkSharingMode = 0;
/// `VK_SAMPLE_COUNT_1_BIT`.
pub const VK_SAMPLE_COUNT_1_BIT: u32 = 0x1;
/// `VkMemoryPropertyFlags`.
pub type VkMemoryPropertyFlags = u32;
/// `VkBufferUsageFlags`.
pub type VkBufferUsageFlags = u32;
/// `VkPipelineStageFlags`.
pub type VkPipelineStageFlags = u32;
/// `VK_PIPELINE_STAGE_ALL_COMMANDS_BIT`.
pub const VK_PIPELINE_STAGE_ALL_COMMANDS_BIT: VkPipelineStageFlags = 0x0001_0000;

/// `VkImageAspectFlagBits`.
pub type VkImageAspectFlagBits = u32;
/// `VK_IMAGE_ASPECT_COLOR_BIT`.
pub const VK_IMAGE_ASPECT_COLOR_BIT: VkImageAspectFlagBits = 0x1;
/// `VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT`.
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT: VkImageAspectFlagBits = 0x80;
/// `VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT`.
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT: VkImageAspectFlagBits = 0x100;
/// `VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT`.
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT: VkImageAspectFlagBits = 0x200;
/// `VK_IMAGE_ASPECT_MEMORY_PLANE_3_BIT_EXT`.
pub const VK_IMAGE_ASPECT_MEMORY_PLANE_3_BIT_EXT: VkImageAspectFlagBits = 0x400;

/// `VkExternalMemoryHandleTypeFlagBits`, one bit of the flags.
pub type VkExternalMemoryHandleTypeFlagBits = u32;
/// `VkExternalMemoryHandleTypeFlags`.
pub type VkExternalMemoryHandleTypeFlags = u32;
/// `VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT`.
pub const VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT: VkExternalMemoryHandleTypeFlagBits = 0x1;
/// `VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_WIN32_BIT`.
pub const VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_WIN32_BIT: VkExternalMemoryHandleTypeFlagBits = 0x2;
/// `VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT`.
pub const VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT: u32 = 0x2;

/// `VkExternalSemaphoreHandleTypeFlagBits`, one bit of the flags.
pub type VkExternalSemaphoreHandleTypeFlagBits = u32;
/// `VkExternalSemaphoreHandleTypeFlags`.
pub type VkExternalSemaphoreHandleTypeFlags = u32;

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

/// `VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT`.
pub const VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT: u32 = 0x1;
/// `VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT`.
pub const VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT: u32 = 0x2;

/// `VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME`.
pub const VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME: &str = "VK_KHR_external_semaphore_fd";

/// `VK_MAKE_VERSION`.
pub const fn vk_make_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// `VK_API_VERSION_1_1`.
pub const VK_API_VERSION_1_1: u32 = vk_make_version(1, 1, 0);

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

/// The extension structs that can be in the `pNext` chain of
/// `VkPhysicalDeviceFeatures2` or `VkDeviceCreateInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VkFeatureExtension {
    /// `VkPhysicalDeviceSamplerYcbcrConversionFeatures`.
    SamplerYcbcrConversion { sampler_ycbcr_conversion: bool },
    /// `VkPhysicalDeviceProtectedMemoryFeatures`.
    ProtectedMemory { protected_memory: bool },
}

/// `VkPhysicalDeviceFeatures2`, with the extension structs as a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkPhysicalDeviceFeatures2 {
    pub features: VkPhysicalDeviceFeatures,
    pub extensions: Vec<VkFeatureExtension>,
}

/// `VkDeviceQueueCreateInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VkDeviceQueueCreateInfo {
    pub queue_family_index: u32,
    pub queue_priorities: Vec<f32>,
    pub flags: u32,
}

/// `VkDeviceCreateInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VkDeviceCreateInfo {
    pub queue_create_infos: Vec<VkDeviceQueueCreateInfo>,
    pub enabled_extension_names: Vec<String>,
    pub enabled_features: VkPhysicalDeviceFeatures,
    pub extensions: Vec<VkFeatureExtension>,
}

/// `VkDeviceQueueInfo2`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkDeviceQueueInfo2 {
    pub flags: u32,
    pub queue_family_index: u32,
    pub queue_index: u32,
}

/// `VkSubmitInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkSubmitInfo {
    pub wait_semaphores: Vec<VkSemaphore>,
    pub wait_dst_stage_masks: Vec<VkPipelineStageFlags>,
    pub signal_semaphores: Vec<VkSemaphore>,
}

/// `VkPresentInfoKHR`, without the results array.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkPresentInfoKHR {
    pub wait_semaphores: Vec<VkSemaphore>,
    pub swapchains: Vec<VkSwapchainKHR>,
    pub image_indices: Vec<u32>,
}

/// `VkImageSubresource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkImageSubresource {
    pub aspect_mask: VkImageAspectFlagBits,
    pub mip_level: u32,
    pub array_layer: u32,
}

/// `VkSubresourceLayout`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkSubresourceLayout {
    pub offset: VkDeviceSize,
    pub size: VkDeviceSize,
    pub row_pitch: VkDeviceSize,
    pub array_pitch: VkDeviceSize,
    pub depth_pitch: VkDeviceSize,
}

/// `VkImageCreateInfo`, for a 2D image with one mip level and one layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkImageCreateInfo {
    /// `VkExternalMemoryImageCreateInfo`, when the image is external.
    pub external_handle_types: Option<VkExternalMemoryHandleTypeFlags>,
    pub flags: VkImageCreateFlags,
    pub image_type: VkImageType,
    pub format: VkFormat,
    pub extent: VkExtent3D,
    pub tiling: VkImageTiling,
    pub usage: VkImageUsageFlags,
    pub sharing_mode: VkSharingMode,
    pub initial_layout: VkImageLayout,
}

/// `VkMemoryRequirements`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkMemoryRequirements {
    pub size: VkDeviceSize,
    pub alignment: VkDeviceSize,
    pub memory_type_bits: u32,
}

/// `VkImagePlaneMemoryRequirementsInfo` with `VkImageMemoryRequirementsInfo2`:
/// the plane aspect, or `None` for the whole image.
pub type VkPlaneAspect = Option<VkImageAspectFlagBits>;

/// One extension struct that can be chained to `VkMemoryAllocateInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VkAllocateExtension {
    /// `VkMemoryDedicatedAllocateInfoKHR` for `image`.
    DedicatedImage { image: VkImage },
    /// `VkExportMemoryAllocateInfoKHR`.
    Export {
        handle_types: VkExternalMemoryHandleTypeFlags,
    },
}

/// `VkMemoryAllocateInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkMemoryAllocateInfo {
    pub allocation_size: VkDeviceSize,
    pub memory_type_index: u32,
    pub extensions: Vec<VkAllocateExtension>,
}

/// `VkMemoryType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkMemoryType {
    pub property_flags: VkMemoryPropertyFlags,
    pub heap_index: u32,
}

/// `VkMemoryHeap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkMemoryHeap {
    pub size: VkDeviceSize,
    pub flags: u32,
}

/// `VkPhysicalDeviceMemoryProperties`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VkPhysicalDeviceMemoryProperties {
    pub memory_types: Vec<VkMemoryType>,
    pub memory_heaps: Vec<VkMemoryHeap>,
}

/// `VkPhysicalDeviceExternalSemaphoreInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkPhysicalDeviceExternalSemaphoreInfo {
    pub handle_type: VkExternalSemaphoreHandleTypeFlagBits,
}

/// `VkExternalSemaphoreProperties`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkExternalSemaphoreProperties {
    pub external_semaphore_features: u32,
}

/// `VkPhysicalDeviceImageDrmFormatModifierInfoEXT`, the part the code sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkPhysicalDeviceImageDrmFormatModifierInfo {
    pub drm_format_modifier: u64,
    pub sharing_mode: VkSharingMode,
}

/// `VkPhysicalDeviceImageFormatInfo2`, with the extension structs it can
/// carry. `drm_modifier` is set only for the DRM format modifier tiling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkPhysicalDeviceImageFormatInfo2 {
    pub format: VkFormat,
    pub image_type: VkImageType,
    pub tiling: VkImageTiling,
    pub usage: VkImageUsageFlags,
    pub flags: VkImageCreateFlags,
    pub external_handle_type: Option<VkExternalMemoryHandleTypeFlagBits>,
    pub drm_modifier: Option<VkPhysicalDeviceImageDrmFormatModifierInfo>,
}

/// `VkExternalMemoryProperties`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkExternalMemoryProperties {
    pub external_memory_features: u32,
    pub export_from_imported_handle_types: VkExternalMemoryHandleTypeFlags,
    pub compatible_handle_types: VkExternalMemoryHandleTypeFlags,
}

/// `VkDrmFormatModifierPropertiesEXT`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkDrmFormatModifierPropertiesEXT {
    pub drm_format_modifier: u64,
    pub drm_format_modifier_plane_count: u32,
    pub drm_format_modifier_tiling_features: u32,
}

/// `VkBufferCreateInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkBufferCreateInfo {
    pub size: VkDeviceSize,
    pub usage: VkBufferUsageFlags,
}

/// `VmaAllocationCreateInfo`, the fields the code sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmaAllocationCreateInfo {
    pub required_flags: VkMemoryPropertyFlags,
    pub preferred_flags: VkMemoryPropertyFlags,
}

/// `VmaAllocationInfo`, the fields the code reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmaAllocationInfo {
    pub memory_type: u32,
    pub device_memory: VkDeviceMemory,
    pub offset: VkDeviceSize,
    pub size: VkDeviceSize,
}

/// The crash keys that the device queue sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashKey {
    VulkanDeviceApiVersion,
    VulkanDeviceDriverVersion,
    VulkanDeviceVendorId,
    VulkanDeviceId,
    VulkanDeviceType,
    VulkanDeviceName,
}

/// The extension names of a device, as a set of owned strings.
pub type ExtensionNames = BTreeSet<String>;

/// The calls to the Vulkan driver and to VMA. Every call returns the
/// `VkResult` of the C call as a `Result`, or the value it produces. Handles
/// are plain numbers. The production driver loads the Vulkan loader. The fake
/// driver in [`crate::fake_driver`] records the calls.
///
/// Methods take `&self` so that one driver can be shared by the device queue,
/// the fence helper and the images. An implementation keeps any state it needs
/// behind its own lock.
pub trait VulkanDriver: Send + Sync {
    /// `vkGetPhysicalDeviceProperties`.
    fn get_physical_device_properties(
        &self,
        device: VkPhysicalDevice,
    ) -> VkPhysicalDeviceProperties;
    /// `vkGetPhysicalDeviceProperties2` with a `VkPhysicalDeviceDriverProperties`
    /// in the chain.
    fn get_physical_device_driver_properties(
        &self,
        device: VkPhysicalDevice,
    ) -> VkPhysicalDeviceDriverProperties;
    /// `vkGetPhysicalDeviceFeatures2`. The driver fills `features`, and the
    /// extension structs that are already in its list.
    fn get_physical_device_features2(
        &self,
        device: VkPhysicalDevice,
        features: &mut VkPhysicalDeviceFeatures2,
    );
    /// `vkGetPhysicalDeviceMemoryProperties`.
    fn get_physical_device_memory_properties(
        &self,
        device: VkPhysicalDevice,
    ) -> VkPhysicalDeviceMemoryProperties;
    /// `vkGetPhysicalDeviceExternalSemaphoreProperties`.
    fn get_physical_device_external_semaphore_properties(
        &self,
        device: VkPhysicalDevice,
        info: VkPhysicalDeviceExternalSemaphoreInfo,
    ) -> VkExternalSemaphoreProperties;
    /// `vkGetPhysicalDeviceImageFormatProperties2`, returning the external
    /// memory properties.
    fn get_physical_device_external_memory_properties(
        &self,
        device: VkPhysicalDevice,
        info: VkPhysicalDeviceImageFormatInfo2,
    ) -> Result<VkExternalMemoryProperties, VkResult>;
    /// `vkGetPhysicalDeviceFormatProperties2` with a
    /// `VkDrmFormatModifierPropertiesListEXT`. Returns all modifiers.
    fn get_physical_device_format_drm_modifiers(
        &self,
        device: VkPhysicalDevice,
        format: VkFormat,
    ) -> Vec<VkDrmFormatModifierPropertiesEXT>;
    /// `vkCreateDevice`.
    fn create_device(
        &self,
        device: VkPhysicalDevice,
        info: &VkDeviceCreateInfo,
    ) -> Result<VkDevice, VkResult>;
    /// `vkDestroyDevice`.
    fn destroy_device(&self, device: VkDevice);
    /// `vkGetDeviceQueue`.
    fn get_device_queue(
        &self,
        device: VkDevice,
        queue_family_index: u32,
        queue_index: u32,
    ) -> VkQueue;
    /// `vkGetDeviceQueue2`.
    fn get_device_queue2(&self, device: VkDevice, info: VkDeviceQueueInfo2) -> VkQueue;
    /// `vkQueueSubmit`.
    fn queue_submit(&self, queue: VkQueue, submits: &[VkSubmitInfo], fence: VkFence) -> VkResult;
    /// `vkQueueWaitIdle`.
    fn queue_wait_idle(&self, queue: VkQueue) -> VkResult;
    /// `vkQueuePresentKHR`.
    fn queue_present_khr(&self, queue: VkQueue, info: &VkPresentInfoKHR) -> VkResult;
    /// `vkCreateFence` with the flags, or `Err` with the result.
    fn create_fence(&self, device: VkDevice, flags: u32) -> Result<VkFence, VkResult>;
    /// `vkDestroyFence`.
    fn destroy_fence(&self, device: VkDevice, fence: VkFence);
    /// `vkGetFenceStatus`.
    fn get_fence_status(&self, device: VkDevice, fence: VkFence) -> VkResult;
    /// `vkWaitForFences` for one fence.
    fn wait_for_fence(&self, device: VkDevice, fence: VkFence, timeout_ns: u64) -> VkResult;
    /// `vkCreateSemaphore`, with `VkExportSemaphoreCreateInfo` when
    /// `export_handle_types` is set.
    fn create_semaphore(
        &self,
        device: VkDevice,
        export_handle_types: Option<VkExternalSemaphoreHandleTypeFlags>,
    ) -> Result<VkSemaphore, VkResult>;
    /// `vkDestroySemaphore`.
    fn destroy_semaphore(&self, device: VkDevice, semaphore: VkSemaphore);
    /// `vkCreateImage`.
    fn create_image(&self, device: VkDevice, info: &VkImageCreateInfo)
        -> Result<VkImage, VkResult>;
    /// `vkDestroyImage`.
    fn destroy_image(&self, device: VkDevice, image: VkImage);
    /// `vkGetImageMemoryRequirements`, or `vkGetImageMemoryRequirements2` for
    /// one plane when `plane` is set.
    fn get_image_memory_requirements(
        &self,
        device: VkDevice,
        image: VkImage,
        plane: VkPlaneAspect,
    ) -> VkMemoryRequirements;
    /// `vkBindImageMemory`, or `vkBindImageMemory2` for one plane when `plane`
    /// is set.
    fn bind_image_memory(
        &self,
        device: VkDevice,
        image: VkImage,
        plane: VkPlaneAspect,
        memory: VkDeviceMemory,
    ) -> VkResult;
    /// `vkGetImageSubresourceLayout`.
    fn get_image_subresource_layout(
        &self,
        device: VkDevice,
        image: VkImage,
        subresource: VkImageSubresource,
    ) -> VkSubresourceLayout;
    /// `vkGetMemoryFdKHR`. `None` if the driver returns a negative descriptor.
    fn get_memory_fd(
        &self,
        device: VkDevice,
        memory: VkDeviceMemory,
        handle_type: VkExternalMemoryHandleTypeFlagBits,
    ) -> Option<std::os::fd::OwnedFd>;
    /// `vkImportSemaphoreFdKHR`. `is_temporary` is
    /// `VK_SEMAPHORE_IMPORT_TEMPORARY_BIT_KHR`. The driver owns `fd` when the
    /// call succeeds. When it fails, the driver closes `fd`, as the C++ code does.
    fn import_semaphore_fd(
        &self,
        device: VkDevice,
        semaphore: VkSemaphore,
        handle_type: VkExternalSemaphoreHandleTypeFlagBits,
        is_temporary: bool,
        fd: std::os::fd::OwnedFd,
    ) -> VkResult;
    /// `vkGetSemaphoreFdKHR`. `Err` holds the result of a failed call.
    fn get_semaphore_fd(
        &self,
        device: VkDevice,
        semaphore: VkSemaphore,
        handle_type: VkExternalSemaphoreHandleTypeFlagBits,
    ) -> Result<std::os::fd::OwnedFd, VkResult>;
    /// `vkAllocateMemory`.
    fn allocate_memory(
        &self,
        device: VkDevice,
        info: &VkMemoryAllocateInfo,
    ) -> Result<VkDeviceMemory, VkResult>;
    /// `vkFreeMemory`.
    fn free_memory(&self, device: VkDevice, memory: VkDeviceMemory);
    /// `vkCreateBuffer` through VMA. Returns the buffer and its allocation.
    fn vma_create_buffer(
        &self,
        allocator: VmaAllocator,
        info: &VkBufferCreateInfo,
        required_flags: VkMemoryPropertyFlags,
        preferred_flags: VkMemoryPropertyFlags,
    ) -> Result<(VkBuffer, VmaAllocation), VkResult>;
    /// `vmaDestroyBuffer`.
    fn vma_destroy_buffer(
        &self,
        allocator: VmaAllocator,
        buffer: VkBuffer,
        allocation: VmaAllocation,
    );
    /// `vmaAllocateMemoryForImage`.
    fn vma_allocate_memory_for_image(
        &self,
        allocator: VmaAllocator,
        image: VkImage,
        create_info: &VmaAllocationCreateInfo,
    ) -> Result<(VmaAllocation, VmaAllocationInfo), VkResult>;
    /// `vmaFreeMemory`.
    fn vma_free_memory(&self, allocator: VmaAllocator, allocation: VmaAllocation);
    /// `vmaCreateAllocator`. `heap_size_limit` is `None` when there is no limit.
    #[allow(clippy::too_many_arguments)]
    fn vma_create_allocator(
        &self,
        physical_device: VkPhysicalDevice,
        device: VkDevice,
        instance: VkInstance,
        enabled_extensions: &ExtensionNames,
        preferred_large_heap_block_size: VkDeviceSize,
        heap_size_limit: Option<&[VkDeviceSize]>,
        is_thread_safe: bool,
    ) -> Result<VmaAllocator, VkResult>;
    /// `vmaDestroyAllocator`.
    fn vma_destroy_allocator(&self, allocator: VmaAllocator);
    /// Reports a crash key to the crash reporter.
    fn set_crash_key(&self, key: CrashKey, value: &str);
}

/// `VkVersion` text, as `"major.minor.patch"`. Used by the crash keys.
pub fn vk_version_text(version: u32) -> String {
    format!(
        "{}.{}.{}",
        vk_version_major(version),
        vk_version_minor(version),
        vk_version_patch(version)
    )
}
