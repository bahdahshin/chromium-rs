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
//! `VulkanSurface` is in no crate, so [`VulkanSurface`] is a marker trait.
//! `CreateVulkanDeviceQueue` takes the ANGLE initialization as a parameter,
//! because `VulkanDeviceQueue::InitializeFromANGLE` is not ported yet.

use std::sync::Arc;

use chromium_mojom::gpu::ipc::common::vulkan_types::VkQueueFamilyProperties;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::native_ui_types::AcceleratedWidget;
use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

use crate::semaphore_handle::SemaphoreHandle;
use crate::vk::{
    VkDevice, VkExternalSemaphoreHandleTypeFlagBits, VkFence, VkFormat, VkPhysicalDevice,
    VkSemaphore, VulkanDriver,
};
use crate::vulkan_device_queue::{GpuInfoRef, VulkanDeviceQueue};
use crate::vulkan_image::VulkanImage;
use crate::vulkan_instance::VulkanInstance;
use crate::vulkan_util::{
    create_external_vk_semaphore, get_vk_semaphore_handle, import_vk_semaphore_handle,
    is_vk_external_semaphore_handle_type_supported,
};

/// `gpu::VulkanSurface`. The class is in no crate, and this file calls none
/// of its methods, so the trait has none. The platforms return their surfaces
/// as `Box<dyn VulkanSurface>` from [`VulkanImplementation::create_view_surface`].
pub trait VulkanSurface {}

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

    /// `CreateViewSurface`: the surface for a window, or `None`.
    fn create_view_surface(&self, window: AcceleratedWidget) -> Option<Box<dyn VulkanSurface>>;

    /// `CanImportGpuMemoryBuffer`: true if a buffer of this type can be
    /// imported with [`VulkanImplementation::create_image_from_gpu_memory_handle`].
    fn can_import_gpu_memory_buffer(
        &self,
        device_queue: &VulkanDeviceQueue,
        memory_buffer_type: GpuMemoryBufferType,
    ) -> bool;

    /// `CreateImageFromGpuMemoryHandle`: an image of the buffer. The
    /// implementation checks that `size` fits the buffer's allocation.
    fn create_image_from_gpu_memory_handle(
        &self,
        device_queue: &VulkanDeviceQueue,
        gmb_handle: GpuMemoryBufferHandle,
        size: Size,
        vk_format: VkFormat,
        color_space: &ColorSpace,
    ) -> Option<Box<VulkanImage>>;

    /// `ImportSemaphoreHandle`: imports a semaphore from a platform handle.
    /// Returns `VK_NULL_HANDLE` on failure.
    fn import_semaphore_handle(&self, vk_device: VkDevice, handle: SemaphoreHandle) -> VkSemaphore {
        import_vk_semaphore_handle(&*self.driver(), vk_device, handle)
    }

    /// `GetSemaphoreHandle`: exports a platform handle of a semaphore. The
    /// handle is empty on failure.
    fn get_semaphore_handle(
        &self,
        vk_device: VkDevice,
        vk_semaphore: VkSemaphore,
    ) -> SemaphoreHandle {
        get_vk_semaphore_handle(
            &*self.driver(),
            vk_device,
            vk_semaphore,
            self.get_external_semaphore_handle_type(),
        )
    }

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

/// `CreateVulkanDeviceQueue`: makes a device queue on the implementation's
/// instance and initializes it. Returns `None` on failure, and then the queue
/// is destroyed.
///
/// `initialize_from_angle` is the C++ `InitializeFromANGLE(is_thread_safe)`
/// branch, used when the instance comes from ANGLE. The caller supplies it, as
/// that function is not ported yet. Without an
/// instance the result is `None`.
pub fn create_vulkan_device_queue(
    vulkan_implementation: &dyn VulkanImplementation,
    option: u32,
    gpu_info: GpuInfoRef<'_>,
    heap_memory_limit: u32,
    is_thread_safe: bool,
    initialize_from_angle: impl FnOnce(&mut VulkanDeviceQueue, bool) -> bool,
) -> Option<Box<VulkanDeviceQueue>> {
    let instance = vulkan_implementation.get_vulkan_instance()?;
    let mut device_queue =
        VulkanDeviceQueue::from_instance(instance, vulkan_implementation.driver());
    let required_owned = vulkan_implementation.get_required_device_extensions();
    let optional_owned = vulkan_implementation.get_optional_device_extensions();
    let required: Vec<&str> = required_owned.iter().map(String::as_str).collect();
    let optional: Vec<&str> = optional_owned.iter().map(String::as_str).collect();
    let presentation_support = |device: VkPhysicalDevice,
                                queue_family_properties: &[VkQueueFamilyProperties],
                                queue_family_index: u32| {
        vulkan_implementation.get_physical_device_presentation_support(
            device,
            queue_family_properties,
            queue_family_index,
        )
    };

    let initialized = if instance.is_from_angle() {
        initialize_from_angle(&mut device_queue, is_thread_safe)
    } else {
        device_queue.initialize(
            instance,
            option,
            gpu_info,
            &required,
            &optional,
            vulkan_implementation.allow_protected_memory(),
            &presentation_support,
            u64::from(heap_memory_limit),
            is_thread_safe,
        )
    };
    if !initialized {
        device_queue.destroy();
        return None;
    }
    Some(Box::new(device_queue))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::fake_driver::FakeDriver;
    use crate::vk::VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT;
    use crate::vk::{VkExternalSemaphoreHandleTypeFlagBits, VK_ERROR_DEVICE_LOST};

    /// An implementation with no instance, which is what a platform without
    /// Vulkan support returns.
    struct NoInstance {
        options: VulkanImplementationOptions,
        driver: Arc<FakeDriver>,
    }

    impl VulkanImplementation for NoInstance {
        fn options(&self) -> &VulkanImplementationOptions {
            &self.options
        }

        fn driver(&self) -> Arc<dyn VulkanDriver> {
            self.driver.clone()
        }

        fn initialize_vulkan_instance(&mut self, _using_surface: bool) -> bool {
            false
        }

        fn get_vulkan_instance(&self) -> Option<&VulkanInstance> {
            None
        }

        fn get_physical_device_presentation_support(
            &self,
            _device: VkPhysicalDevice,
            _queue_family_properties: &[VkQueueFamilyProperties],
            _queue_family_index: u32,
        ) -> bool {
            false
        }

        fn get_required_device_extensions(&self) -> Vec<String> {
            Vec::new()
        }

        fn get_optional_device_extensions(&self) -> Vec<String> {
            Vec::new()
        }

        fn create_vk_fence_for_gpu_fence(&self, _vk_device: VkDevice) -> VkFence {
            0
        }

        fn export_vk_fence_to_gpu_fence(
            &self,
            _vk_device: VkDevice,
            _vk_fence: VkFence,
        ) -> Option<Box<GpuFence>> {
            None
        }

        fn get_external_semaphore_handle_type(&self) -> VkExternalSemaphoreHandleTypeFlagBits {
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT
        }

        fn create_view_surface(
            &self,
            _window: AcceleratedWidget,
        ) -> Option<Box<dyn VulkanSurface>> {
            None
        }

        fn can_import_gpu_memory_buffer(
            &self,
            _device_queue: &VulkanDeviceQueue,
            _memory_buffer_type: GpuMemoryBufferType,
        ) -> bool {
            false
        }

        fn create_image_from_gpu_memory_handle(
            &self,
            _device_queue: &VulkanDeviceQueue,
            _gmb_handle: GpuMemoryBufferHandle,
            _size: Size,
            _vk_format: VkFormat,
            _color_space: &ColorSpace,
        ) -> Option<Box<VulkanImage>> {
            None
        }
    }

    fn implementation(driver: Arc<FakeDriver>) -> NoInstance {
        NoInstance {
            options: VulkanImplementationOptions::new(true, false, true),
            driver,
        }
    }

    #[test]
    fn options_are_kept() {
        let implementation = implementation(Arc::new(FakeDriver::new()));
        assert!(implementation.use_swiftshader());
        assert!(!implementation.allow_protected_memory());
        assert!(implementation.force_native());
    }

    #[test]
    fn device_queue_needs_an_instance() {
        let driver = Arc::new(FakeDriver::new());
        let implementation = implementation(driver.clone());
        let queue = create_vulkan_device_queue(&implementation, 0, None, 0, false, |_, _| {
            panic!("the ANGLE branch is not taken without an instance")
        });
        assert!(queue.is_none());
        assert!(driver.calls().is_empty());
    }

    #[test]
    fn default_import_and_export_use_the_driver() {
        let driver = Arc::new(FakeDriver::new());
        let implementation = implementation(driver.clone());
        let handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            Some(std::os::fd::OwnedFd::from(
                std::fs::File::open("/dev/null").unwrap_or_else(|e| panic!("{e}")),
            )),
        );
        assert_ne!(implementation.import_semaphore_handle(7, handle), 0);
        let exported = implementation.get_semaphore_handle(7, 9);
        assert!(exported.is_valid());
        driver.with_state(|s| s.get_semaphore_fd_result = VK_ERROR_DEVICE_LOST);
        assert!(!implementation.get_semaphore_handle(7, 9).is_valid());
    }
}
