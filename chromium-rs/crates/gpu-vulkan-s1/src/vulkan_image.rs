// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_image.h` and `vulkan_image.cc`, except the
//! creation from a GPU memory buffer handle, which is in the platform files
//! that are not in this slice.
//!
//! An image holds no reference to its device queue. Each call that needs the
//! device takes the device queue as a parameter.

use chromium_mojom::gpu::ipc::common::vulkan_ycbcr_info::VulkanYCbCrInfo;
use ui_gfx_s1::geometry::Size;

use crate::vk::{
    VkAllocateExtension, VkDeviceMemory, VkDeviceSize, VkExternalMemoryHandleTypeFlagBits,
    VkExternalMemoryHandleTypeFlags, VkFormat, VkImage, VkImageAspectFlagBits, VkImageCreateFlags,
    VkImageCreateInfo, VkImageSubresource, VkImageTiling, VkImageUsageFlags, VkMemoryRequirements,
    VkPlaneAspect, VkSubresourceLayout, VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT,
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT, VK_IMAGE_ASPECT_COLOR_BIT,
    VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT, VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT,
    VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT, VK_IMAGE_ASPECT_MEMORY_PLANE_3_BIT_EXT,
    VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_LINEAR, VK_IMAGE_TYPE_2D, VK_NULL_HANDLE,
    VK_QUEUE_FAMILY_IGNORED, VK_SHARING_MODE_EXCLUSIVE, VK_SUCCESS,
};
use crate::vulkan_device_queue::VulkanDeviceQueue;
use crate::vulkan_memory::VulkanMemory;
use crate::vulkan_util::query_vk_external_memory_properties;

/// `to_plane_aspect`: the aspect of memory plane `plane`.
fn to_plane_aspect(plane: usize) -> VkImageAspectFlagBits {
    const PLANE_ASPECTS: [VkImageAspectFlagBits; 4] = [
        VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT,
        VK_IMAGE_ASPECT_MEMORY_PLANE_1_BIT_EXT,
        VK_IMAGE_ASPECT_MEMORY_PLANE_2_BIT_EXT,
        VK_IMAGE_ASPECT_MEMORY_PLANE_3_BIT_EXT,
    ];
    PLANE_ASPECTS[plane]
}

/// `VulkanImage::InitializeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitializeResult {
    FailedBeforeAllocateMemory,
    FailedAfterAllocateMemory,
    Success,
}

/// `VulkanImage`.
#[derive(Debug)]
pub struct VulkanImage {
    active: bool,
    create_info: VkImageCreateInfo,
    disjoint_planes: bool,
    queue_family_index: u32,
    ycbcr_info: Option<VulkanYCbCrInfo>,
    image: VkImage,
    memories: [Option<Box<VulkanMemory>>; 4],
    handle_types: VkExternalMemoryHandleTypeFlags,
    modifier: u64,
    plane_count: usize,
    layouts: [VkSubresourceLayout; 4],
}

/// `gfx::NativePixmapHandle::kNoModifier`.
pub const NO_MODIFIER: u64 = ui_gfx_s2::native_pixmap_handle::NativePixmapHandle::NO_MODIFIER;

impl Default for VulkanImage {
    fn default() -> Self {
        Self {
            active: false,
            create_info: VkImageCreateInfo::default(),
            disjoint_planes: false,
            queue_family_index: VK_QUEUE_FAMILY_IGNORED,
            ycbcr_info: None,
            image: VK_NULL_HANDLE,
            memories: [None, None, None, None],
            handle_types: 0,
            modifier: NO_MODIFIER,
            plane_count: 1,
            layouts: [VkSubresourceLayout::default(); 4],
        }
    }
}

impl VulkanImage {
    /// `Create`: an image with its own memory.
    pub fn create(
        device_queue: &VulkanDeviceQueue,
        size: Size,
        format: VkFormat,
        usage: VkImageUsageFlags,
        flags: VkImageCreateFlags,
        image_tiling: VkImageTiling,
    ) -> Option<Box<Self>> {
        let mut image = Box::<Self>::default();
        match image.initialize_single_or_joint_planes(
            device_queue,
            size,
            format,
            usage,
            flags,
            image_tiling,
            None,
            None,
            None,
        ) {
            InitializeResult::Success => Some(image),
            _ => None,
        }
    }

    /// `CreateWithExternalMemory`: an image whose memory can be exported.
    pub fn create_with_external_memory(
        device_queue: &VulkanDeviceQueue,
        size: Size,
        format: VkFormat,
        usage: VkImageUsageFlags,
        flags: VkImageCreateFlags,
        image_tiling: VkImageTiling,
    ) -> Option<Box<Self>> {
        let mut image = Box::<Self>::default();
        match image.initialize_with_external_memory(
            device_queue,
            size,
            format,
            usage,
            flags,
            image_tiling,
        ) {
            InitializeResult::Success => Some(image),
            _ => None,
        }
    }

    /// `Create` from an image and memory that already exist. The image takes
    /// the memory as its first plane.
    #[allow(clippy::too_many_arguments)]
    pub fn create_from_existing(
        vk_image: VkImage,
        vk_device_memory: VkDeviceMemory,
        size: Size,
        format: VkFormat,
        image_tiling: VkImageTiling,
        device_size: VkDeviceSize,
        memory_type_index: u32,
        usage: VkImageUsageFlags,
        flags: VkImageCreateFlags,
    ) -> Box<Self> {
        let mut image = Box::<Self>::default();
        image.active = true;
        image.image = vk_image;
        image.memories[0] = Some(VulkanMemory::create(
            vk_device_memory,
            device_size,
            memory_type_index,
        ));
        image.create_info.extent = crate::vk::VkExtent3D {
            width: size.width() as u32,
            height: size.height() as u32,
            depth: 1,
        };
        image.create_info.format = format;
        image.create_info.tiling = image_tiling;
        image.create_info.usage = usage;
        image.create_info.flags = flags;
        image
    }

    /// `Destroy`: destroys the image and its memory, through `device_queue`.
    pub fn destroy(&mut self, device_queue: &VulkanDeviceQueue) {
        if !self.active {
            return;
        }
        let device = device_queue.get_vulkan_device();
        if self.image != VK_NULL_HANDLE {
            device_queue.driver().destroy_image(device, self.image);
            self.image = VK_NULL_HANDLE;
        }
        for memory in self.memories.iter_mut() {
            if let Some(mut memory) = memory.take() {
                memory.destroy(device_queue);
            }
        }
        self.active = false;
    }

    /// `GetMemoryFd`: exports the memory of the first plane as a file
    /// descriptor. The C++ default handle type is the opaque file descriptor.
    pub fn get_memory_fd(
        &self,
        device_queue: &VulkanDeviceQueue,
        handle_type: VkExternalMemoryHandleTypeFlagBits,
    ) -> Option<std::os::fd::OwnedFd> {
        self.memories[0]
            .as_ref()?
            .get_memory_fd(device_queue, handle_type)
    }

    /// `create_info()`.
    pub fn create_info(&self) -> &VkImageCreateInfo {
        &self.create_info
    }

    /// `size()`: the width and height of the image.
    pub fn size(&self) -> Size {
        Size::new(
            self.create_info.extent.width as i32,
            self.create_info.extent.height as i32,
        )
    }

    /// `format()`.
    pub fn format(&self) -> VkFormat {
        self.create_info.format
    }

    /// `flags()`.
    pub fn flags(&self) -> VkImageCreateFlags {
        self.create_info.flags
    }

    /// `usage()`.
    pub fn usage(&self) -> VkImageUsageFlags {
        self.create_info.usage
    }

    /// `device_size()`. The C++ code reads the first memory for every plane.
    pub fn device_size(&self) -> VkDeviceSize {
        self.memories[0].as_ref().map_or(0, |m| m.size())
    }

    /// `memory_type_index()`. The C++ code reads the first memory for every plane.
    pub fn memory_type_index(&self) -> u32 {
        self.memories[0].as_ref().map_or(0, |m| m.type_index())
    }

    /// `image_tiling()`.
    pub fn image_tiling(&self) -> VkImageTiling {
        self.create_info.tiling
    }

    /// `queue_family_index()`.
    pub fn queue_family_index(&self) -> u32 {
        self.queue_family_index
    }

    /// `set_queue_family_index()`.
    pub fn set_queue_family_index(&mut self, index: u32) {
        self.queue_family_index = index;
    }

    /// `ycbcr_info()`.
    pub fn ycbcr_info(&self) -> Option<&VulkanYCbCrInfo> {
        self.ycbcr_info.as_ref()
    }

    /// `image()`.
    pub fn image(&self) -> VkImage {
        self.image
    }

    /// `device_memory(i)`. The C++ code reads the first memory for every plane.
    pub fn device_memory(&self) -> VkDeviceMemory {
        self.memories[0]
            .as_ref()
            .map_or(VK_NULL_HANDLE, |m| m.device_memory())
    }

    /// `handle_types()`.
    pub fn handle_types(&self) -> VkExternalMemoryHandleTypeFlags {
        self.handle_types
    }

    /// `modifier()`.
    pub fn modifier(&self) -> u64 {
        self.modifier
    }

    /// `plane_count()`.
    pub fn plane_count(&self) -> usize {
        self.plane_count
    }

    /// `layouts()`.
    pub fn layouts(&self) -> &[VkSubresourceLayout; 4] {
        &self.layouts
    }

    /// `CreateVkImage`: creates the image from the parameters.
    #[allow(clippy::too_many_arguments)]
    fn create_vk_image(
        &mut self,
        device_queue: &VulkanDeviceQueue,
        size: Size,
        format: VkFormat,
        usage: VkImageUsageFlags,
        flags: VkImageCreateFlags,
        image_tiling: VkImageTiling,
        external_handle_types: Option<VkExternalMemoryHandleTypeFlags>,
    ) -> bool {
        let info = VkImageCreateInfo {
            external_handle_types,
            flags,
            image_type: VK_IMAGE_TYPE_2D,
            format,
            extent: crate::vk::VkExtent3D {
                width: size.width() as u32,
                height: size.height() as u32,
                depth: 1,
            },
            tiling: image_tiling,
            usage,
            sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
            initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
        };
        let device = device_queue.get_vulkan_device();
        let result = device_queue.driver().create_image(device, &info);
        // The C++ code clears pNext after the call, so the stored info has no
        // external handle types.
        self.create_info = VkImageCreateInfo {
            external_handle_types: None,
            ..info
        };
        match result {
            Ok(image) => {
                self.image = image;
                true
            }
            Err(_) => false,
        }
    }

    /// `GetMemoryRequirements`: the requirements of `plane`, or of the whole
    /// image when the planes are not disjoint.
    fn get_memory_requirements(
        &self,
        device_queue: &VulkanDeviceQueue,
        plane: usize,
    ) -> VkMemoryRequirements {
        let plane_aspect: VkPlaneAspect = self.disjoint_planes.then(|| to_plane_aspect(plane));
        device_queue.driver().get_image_memory_requirements(
            device_queue.get_vulkan_device(),
            self.image,
            plane_aspect,
        )
    }

    /// `BindMemory`: binds `memory` to `plane`. On failure the memory is
    /// destroyed.
    fn bind_memory(
        &mut self,
        device_queue: &VulkanDeviceQueue,
        plane: usize,
        mut memory: Box<VulkanMemory>,
    ) -> bool {
        let plane_aspect: VkPlaneAspect = self.disjoint_planes.then(|| to_plane_aspect(plane));
        let result = device_queue.driver().bind_image_memory(
            device_queue.get_vulkan_device(),
            self.image,
            plane_aspect,
            memory.device_memory(),
        );
        if result != VK_SUCCESS {
            memory.destroy(device_queue);
            return false;
        }
        self.memories[plane] = Some(memory);
        true
    }

    /// `AllocateAndBindMemory`: allocates memory for `plane` (or uses
    /// `requirements`), with the dedicated allocation for the image and
    /// `extra` in the chain, then binds it.
    fn allocate_and_bind_memory(
        &mut self,
        device_queue: &VulkanDeviceQueue,
        plane: usize,
        requirements: Option<VkMemoryRequirements>,
        export_handle_types: Option<VkExternalMemoryHandleTypeFlags>,
    ) -> InitializeResult {
        let requirements = match requirements {
            Some(requirements) => requirements,
            None => {
                let requirements = self.get_memory_requirements(device_queue, plane);
                if requirements.memory_type_bits == 0 {
                    return InitializeResult::FailedBeforeAllocateMemory;
                }
                requirements
            }
        };
        let mut extra = vec![VkAllocateExtension::DedicatedImage { image: self.image }];
        if let Some(handle_types) = export_handle_types {
            extra.push(VkAllocateExtension::Export { handle_types });
        }
        let Some(memory) =
            VulkanMemory::create_from_requirements(device_queue, &requirements, &extra)
        else {
            return InitializeResult::FailedBeforeAllocateMemory;
        };
        if !self.bind_memory(device_queue, plane, memory) {
            return InitializeResult::FailedAfterAllocateMemory;
        }
        InitializeResult::Success
    }

    /// `InitializeSingleOrJointPlanes`. `image_external_handle_types` is the
    /// external memory of the image, and `export_handle_types` the export of
    /// its memory.
    #[allow(clippy::too_many_arguments)]
    fn initialize_single_or_joint_planes(
        &mut self,
        device_queue: &VulkanDeviceQueue,
        size: Size,
        format: VkFormat,
        usage: VkImageUsageFlags,
        flags: VkImageCreateFlags,
        image_tiling: VkImageTiling,
        image_external_handle_types: Option<VkExternalMemoryHandleTypeFlags>,
        export_handle_types: Option<VkExternalMemoryHandleTypeFlags>,
        requirements: Option<VkMemoryRequirements>,
    ) -> InitializeResult {
        self.active = true;
        self.disjoint_planes = false;
        let result = if !self.create_vk_image(
            device_queue,
            size,
            format,
            usage,
            flags,
            image_tiling,
            image_external_handle_types,
        ) {
            InitializeResult::FailedBeforeAllocateMemory
        } else {
            let result =
                self.allocate_and_bind_memory(device_queue, 0, requirements, export_handle_types);
            if result != InitializeResult::Success {
                result
            } else if image_tiling != VK_IMAGE_TILING_LINEAR {
                return InitializeResult::Success;
            } else {
                let subresource = VkImageSubresource {
                    aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                    mip_level: 0,
                    array_layer: 0,
                };
                self.layouts[0] = device_queue.driver().get_image_subresource_layout(
                    device_queue.get_vulkan_device(),
                    self.image,
                    subresource,
                );
                return InitializeResult::Success;
            }
        };
        self.destroy(device_queue);
        result
    }

    /// `InitializeWithExternalMemory`: the image memory can be exported as a
    /// file descriptor.
    fn initialize_with_external_memory(
        &mut self,
        device_queue: &VulkanDeviceQueue,
        size: Size,
        format: VkFormat,
        usage: VkImageUsageFlags,
        flags: VkImageCreateFlags,
        image_tiling: VkImageTiling,
    ) -> InitializeResult {
        // The opaque file descriptor is the handle type on Linux.
        let handle_type: VkExternalMemoryHandleTypeFlagBits =
            VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT;
        let external_format_properties = match query_vk_external_memory_properties(
            device_queue.driver(),
            device_queue.get_vulkan_physical_device(),
            format,
            VK_IMAGE_TYPE_2D,
            image_tiling,
            usage,
            flags,
            handle_type,
        ) {
            Ok(properties) => properties,
            Err(_) => return InitializeResult::FailedBeforeAllocateMemory,
        };
        if external_format_properties.external_memory_features
            & VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT
            == 0
        {
            return InitializeResult::FailedBeforeAllocateMemory;
        }
        self.handle_types = external_format_properties.compatible_handle_types;
        self.initialize_single_or_joint_planes(
            device_queue,
            size,
            format,
            usage,
            flags,
            image_tiling,
            Some(self.handle_types),
            Some(self.handle_types),
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_driver::initialized_queue;
    use crate::vk::{VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT, VK_IMAGE_TILING_OPTIMAL};

    const FORMATS: [VkFormat; 2] = [37, 44];
    const USAGE: VkImageUsageFlags = 0x1 | 0x2 | 0x4 | 0x10;

    #[test]
    fn create() {
        let (_driver, queue) = initialized_queue();
        let size = Size::new(100, 100);
        for format in FORMATS {
            let mut image =
                VulkanImage::create(&queue, size, format, USAGE, 0, VK_IMAGE_TILING_OPTIMAL)
                    .expect("an image");
            assert_eq!(image.size(), size);
            assert_eq!(image.format(), format);
            assert!(image.device_size() > 0);
            assert_eq!(image.image_tiling(), VK_IMAGE_TILING_OPTIMAL);
            assert_ne!(image.image(), 0);
            assert_ne!(image.device_memory(), 0);
            assert_eq!(image.handle_types(), 0);
            image.destroy(&queue);
        }
    }

    #[test]
    fn create_with_external_memory() {
        let (driver, queue) = initialized_queue();
        driver.with_state(|s| {
            s.external_memory_properties = Ok(crate::vk::VkExternalMemoryProperties {
                external_memory_features: crate::vk::VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT,
                export_from_imported_handle_types: 0,
                compatible_handle_types: VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
            });
        });
        let size = Size::new(100, 100);
        for format in FORMATS {
            let mut image = VulkanImage::create_with_external_memory(
                &queue,
                size,
                format,
                USAGE,
                0,
                VK_IMAGE_TILING_OPTIMAL,
            )
            .expect("an image");
            assert_eq!(image.size(), size);
            assert_eq!(image.format(), format);
            assert!(image.device_size() > 0);
            assert_eq!(image.image_tiling(), VK_IMAGE_TILING_OPTIMAL);
            assert_ne!(image.image(), 0);
            assert_ne!(image.device_memory(), 0);
            assert_ne!(
                image.handle_types() & VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT,
                0
            );
            image.destroy(&queue);
        }
        let calls = driver.calls();
        assert!(calls.iter().any(|c| c.contains("dedicated=true")));
    }

    #[test]
    fn create_fails_when_external_memory_is_not_exportable() {
        let (driver, queue) = initialized_queue();
        driver.with_state(|s| {
            s.external_memory_properties = Ok(crate::vk::VkExternalMemoryProperties::default());
        });
        let image = VulkanImage::create_with_external_memory(
            &queue,
            Size::new(10, 10),
            37,
            USAGE,
            0,
            VK_IMAGE_TILING_OPTIMAL,
        );
        assert!(image.is_none());
        assert!(!driver.calls().iter().any(|c| c.starts_with("create_image")));
    }
}
