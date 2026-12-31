// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/drm_modifiers_filter_vulkan.{h,cc}`.
//!
//! The C++ `PopulateVkDrmFormatsAndModifiers` queries the modifiers only in its
//! `BUILDFLAG(IS_CHROMEOS)` branch. Its caller passes `chromeos` here, and
//! without it the function adds nothing, as the C++ does on other Linux builds.

use std::collections::{BTreeMap, BTreeSet};

use components_viz_s1::shared_image_format::SharedImageFormat;
use gpu_command_buffer_s13::shared_image_format_service_utils::{
    to_vk_format_external_sampler, to_vk_format_single_planar, VK_FORMAT_UNDEFINED,
};
use gpu_command_buffer_s14::drm_util_linux::{
    get_four_cc_format_from_shared_image_format, DRM_SHARED_IMAGE_FORMATS,
};
use gpu_vulkan_s1::vk::{VkFormat, VkPhysicalDevice};
use gpu_vulkan_s1::vulkan_device_queue::VulkanDeviceQueue;
use gpu_vulkan_s1::vulkan_implementation::VulkanImplementation;
use gpu_vulkan_s1::vulkan_util::query_vk_drm_format_modifier_properties_ext;

use crate::drm_modifiers_filter::DrmModifiersFilter;

/// `ToTextureVkFormat` of the anonymous namespace.
fn to_texture_vk_format(mut format: SharedImageFormat) -> VkFormat {
    if format.is_single_plane() {
        to_vk_format_single_planar(format)
    } else {
        // Format prefers external sampler.
        let _ = format.set_prefers_external_sampler();
        to_vk_format_external_sampler(format)
    }
}

/// `PopulateVkDrmFormatsAndModifiers`: adds to `drm_formats_and_modifiers` the
/// modifiers of each fourcc format that Vulkan supports on the device queue's
/// physical device. An entry that is already in the map is kept.
///
/// `chromeos` is `BUILDFLAG(IS_CHROMEOS)`. When it is false the function does
/// nothing, as the C++ function does outside ChromeOS.
pub fn populate_vk_drm_formats_and_modifiers(
    device_queue: &VulkanDeviceQueue,
    chromeos: bool,
    drm_formats_and_modifiers: &mut BTreeMap<u32, Vec<u64>>,
) {
    if !chromeos {
        return;
    }
    for si_format in DRM_SHARED_IMAGE_FORMATS {
        let vulkan_format = to_texture_vk_format(si_format);
        let fourcc_format = get_four_cc_format_from_shared_image_format(&si_format);
        if vulkan_format == VK_FORMAT_UNDEFINED || fourcc_format == 0 {
            continue;
        }

        let modifier_props = query_vk_drm_format_modifier_properties_ext(
            device_queue.driver(),
            device_queue.get_vulkan_physical_device(),
            vulkan_format,
        );
        if modifier_props.is_empty() {
            continue;
        }

        let modifiers: Vec<u64> = modifier_props
            .iter()
            .map(|props| props.drm_format_modifier)
            .collect();
        drm_formats_and_modifiers
            .entry(fourcc_format)
            .or_insert(modifiers);
    }
}

/// `DrmModifiersFilterVulkan`: lets clients filter out the modifiers that
/// Vulkan cannot import.
pub struct DrmModifiersFilterVulkan<'a> {
    /// Not owned: the implementation outlives the filter, as in the C++ code.
    vulkan_implementation: &'a dyn VulkanImplementation,
}

impl<'a> DrmModifiersFilterVulkan<'a> {
    /// `DrmModifiersFilterVulkan(raw_ptr<VulkanImplementation>)`.
    pub fn new(vulkan_implementation: &'a dyn VulkanImplementation) -> Self {
        Self {
            vulkan_implementation,
        }
    }
}

impl DrmModifiersFilter for DrmModifiersFilterVulkan<'_> {
    /// `Filter`.
    ///
    /// # Panics
    ///
    /// Panics if the implementation has no instance, or if the instance has no
    /// physical device, as the C++ `CHECK` does. The C++ code also dereferences
    /// the instance without a check.
    fn filter(&self, format: SharedImageFormat, modifiers: &[u64]) -> Vec<u64> {
        let vulkan_format = to_texture_vk_format(format);
        let Some(instance) = self.vulkan_implementation.get_vulkan_instance() else {
            panic!("DrmModifiersFilterVulkan: the implementation has no Vulkan instance");
        };
        let Some(physical_device) = instance.vulkan_info().physical_devices.first() else {
            panic!("DrmModifiersFilterVulkan: the instance has no physical device");
        };
        let phys_dev: VkPhysicalDevice = physical_device.device;
        let driver = self.vulkan_implementation.driver();
        let modifier_props =
            query_vk_drm_format_modifier_properties_ext(&*driver, phys_dev, vulkan_format);

        let vulkan_modifiers: BTreeSet<u64> = modifier_props
            .iter()
            .map(|props| props.drm_format_modifier)
            .collect();
        modifiers
            .iter()
            .copied()
            .filter(|modifier| vulkan_modifiers.contains(modifier))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use components_viz_s1::shared_image_format::SinglePlaneFormat;
    use gpu_command_buffer_s14::drm_util_linux::get_four_cc_format_from_shared_image_format;
    use gpu_vulkan_s1::fake_driver::FakeDriver;
    use gpu_vulkan_s1::vk::{
        VkDevice, VkDrmFormatModifierPropertiesEXT, VkExternalSemaphoreHandleTypeFlagBits, VkFence,
        VkInstance, VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
    };
    use gpu_vulkan_s1::vk::{VkExtensionProperties, VkPhysicalDeviceFeatures2};
    use gpu_vulkan_s1::vulkan_device_queue::VulkanDeviceQueue;
    use gpu_vulkan_s1::vulkan_implementation::{VulkanImplementation, VulkanImplementationOptions};
    use gpu_vulkan_s1::vulkan_info::{VulkanInfo, VulkanPhysicalDeviceInfo};
    use gpu_vulkan_s1::vulkan_instance::{SkiaPreferredFeatures, VulkanInstance};

    use super::*;

    /// The physical device of the fake instance.
    const TEST_PHYSICAL_DEVICE: u64 = 1;

    /// Features that add nothing.
    struct NoFeatures;

    impl SkiaPreferredFeatures for NoFeatures {
        fn add_features_to_query(
            &self,
            _extensions: &[VkExtensionProperties],
            _features: &mut VkPhysicalDeviceFeatures2,
        ) {
        }

        fn add_features_to_enable(
            &self,
            _enabled_extensions: &[String],
            _features: &mut VkPhysicalDeviceFeatures2,
        ) {
        }
    }

    /// An implementation with one instance, which has one physical device, and
    /// the fake driver. The driver answers every modifier query with the same
    /// list.
    struct FakeImplementation {
        options: VulkanImplementationOptions,
        driver: Arc<FakeDriver>,
        instance: VulkanInstance,
    }

    impl FakeImplementation {
        fn new(modifiers: &[u64]) -> Self {
            let driver = Arc::new(FakeDriver::new());
            let format_modifiers = modifiers
                .iter()
                .map(|&drm_format_modifier| VkDrmFormatModifierPropertiesEXT {
                    drm_format_modifier,
                    drm_format_modifier_plane_count: 1,
                    drm_format_modifier_tiling_features: 0,
                })
                .collect();
            driver.with_state(|s| s.format_modifiers = format_modifiers);
            let info = VulkanInfo {
                physical_devices: vec![VulkanPhysicalDeviceInfo {
                    device: TEST_PHYSICAL_DEVICE,
                    ..VulkanPhysicalDeviceInfo::default()
                }],
                ..VulkanInfo::default()
            };
            let instance = VulkanInstance::new(
                info,
                Box::new(NoFeatures),
                1 as VkInstance,
                None,
                false,
                false,
            );
            Self {
                options: VulkanImplementationOptions::new(false, false, false),
                driver,
                instance,
            }
        }
    }

    impl VulkanImplementation for FakeImplementation {
        fn options(&self) -> &VulkanImplementationOptions {
            &self.options
        }

        fn driver(&self) -> Arc<dyn gpu_vulkan_s1::vk::VulkanDriver> {
            self.driver.clone()
        }

        fn initialize_vulkan_instance(&mut self, _using_surface: bool) -> bool {
            true
        }

        fn get_vulkan_instance(&self) -> Option<&VulkanInstance> {
            Some(&self.instance)
        }

        fn get_physical_device_presentation_support(
            &self,
            _device: gpu_vulkan_s1::vk::VkPhysicalDevice,
            _queue_family_properties: &[chromium_mojom::gpu::ipc::common::vulkan_types::VkQueueFamilyProperties],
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
        ) -> Option<Box<ui_gfx_s2::gpu_fence::GpuFence>> {
            None
        }

        fn get_external_semaphore_handle_type(&self) -> VkExternalSemaphoreHandleTypeFlagBits {
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT
        }

        fn create_view_surface(
            &self,
            _window: ui_gfx_s1::native_ui_types::AcceleratedWidget,
        ) -> Option<Box<dyn gpu_vulkan_s1::vulkan_implementation::VulkanSurface>> {
            None
        }

        fn can_import_gpu_memory_buffer(
            &self,
            _device_queue: &VulkanDeviceQueue,
            _memory_buffer_type: ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferType,
        ) -> bool {
            false
        }

        fn create_image_from_gpu_memory_handle(
            &self,
            _device_queue: &VulkanDeviceQueue,
            _gmb_handle: ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle,
            _size: ui_gfx_s1::geometry::Size,
            _vk_format: VkFormat,
            _color_space: &ui_gfx_s3::color_space::ColorSpace,
        ) -> Option<Box<gpu_vulkan_s1::vulkan_image::VulkanImage>> {
            None
        }
    }

    #[test]
    fn filter_unsupported() {
        let implementation = FakeImplementation::new(&[1, 2]);
        let filter = DrmModifiersFilterVulkan::new(&implementation);

        let filtered_modifiers = filter.filter(SinglePlaneFormat::BGRX_8888, &[1, 3]);

        assert_eq!(filtered_modifiers, vec![1]);
    }

    #[test]
    fn filter_keeps_order_of_input() {
        let implementation = FakeImplementation::new(&[1, 2]);
        let filter = DrmModifiersFilterVulkan::new(&implementation);

        assert_eq!(
            filter.filter(SinglePlaneFormat::BGRX_8888, &[2, 9, 1, 2]),
            vec![2, 1, 2]
        );
    }

    #[test]
    fn populate_maps_supported_formats_by_fourcc() {
        let driver = Arc::new(FakeDriver::new());
        driver.with_state(|s| {
            s.format_modifiers = vec![VkDrmFormatModifierPropertiesEXT {
                drm_format_modifier: 5,
                drm_format_modifier_plane_count: 1,
                drm_format_modifier_tiling_features: 0,
            }];
        });
        let queue = VulkanDeviceQueue::new(1 as VkInstance, driver);
        let mut map = BTreeMap::new();
        populate_vk_drm_formats_and_modifiers(&queue, true, &mut map);

        let fourcc = get_four_cc_format_from_shared_image_format(&SinglePlaneFormat::RGBA_8888);
        assert_eq!(map.get(&fourcc), Some(&vec![5]));
        assert!(map.values().all(|modifiers| modifiers == &vec![5]));
    }

    #[test]
    fn populate_outside_chromeos_adds_nothing() {
        let driver = Arc::new(FakeDriver::new());
        driver.with_state(|s| {
            s.format_modifiers = vec![VkDrmFormatModifierPropertiesEXT {
                drm_format_modifier: 5,
                drm_format_modifier_plane_count: 1,
                drm_format_modifier_tiling_features: 0,
            }];
        });
        let queue = VulkanDeviceQueue::new(1 as VkInstance, driver);
        let mut map = BTreeMap::new();
        populate_vk_drm_formats_and_modifiers(&queue, false, &mut map);
        assert!(map.is_empty());
    }
}
