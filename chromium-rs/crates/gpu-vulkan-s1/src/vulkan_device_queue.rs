// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_device_queue.h` and `.cc`.
//!
//! The device queue calls the driver through [`VulkanDriver`]. The C++ code
//! reads the instance through a pointer. Here the instance is passed to
//! `initialize` and `initialize_from_angle`, which are the only calls that
//! read it.
//!
//! The Android memory metric and the memory dump provider are not ported.

use std::collections::BTreeSet;
use std::sync::Arc;

use chromium_mojom::gpu::ipc::common::gpu_info::GpuInfo;
use chromium_mojom::gpu::ipc::common::vulkan_types::{
    VkPhysicalDeviceFeatures, VkPhysicalDeviceType, VkQueueFamilyProperties,
};

use crate::skia_vk_memory_allocator_impl::SkiaVulkanMemoryAllocator;
use crate::vk::{
    vk_version_text, CrashKey, ExtensionNames, VkDevice, VkDeviceCreateInfo,
    VkDeviceQueueCreateInfo, VkDeviceQueueInfo2, VkFeatureExtension, VkInstance, VkPhysicalDevice,
    VkPhysicalDeviceDriverProperties, VkPhysicalDeviceFeatures2, VkPhysicalDeviceProperties,
    VkQueue, VmaAllocator, VulkanDriver, VK_API_VERSION_1_1, VK_DEVICE_QUEUE_CREATE_PROTECTED_BIT,
    VK_MAX_MEMORY_HEAPS, VK_NULL_HANDLE, VK_QUEUE_GRAPHICS_BIT, VK_QUEUE_PROTECTED_BIT,
    VK_WHOLE_SIZE,
};
use crate::vma_wrapper;
use crate::vulkan_fence_helper::VulkanFenceHelper;
use crate::vulkan_instance::VulkanInstance;

/// `kVulkanRequiredApiVersion`: Vulkan 1.1.
pub const VULKAN_REQUIRED_API_VERSION: u32 = VK_API_VERSION_1_1;

/// `VulkanDeviceQueue::DeviceQueueOption`: `GRAPHICS_QUEUE_FLAG`.
pub const GRAPHICS_QUEUE_FLAG: u32 = 0x01;
/// `VulkanDeviceQueue::DeviceQueueOption`: `PRESENTATION_SUPPORT_QUEUE_FLAG`.
pub const PRESENTATION_SUPPORT_QUEUE_FLAG: u32 = 0x02;

/// The preferred block size of the large heap of VMA, 64 KiB.
const VULKAN_VMA_LARGE_HEAP_BLOCK_SIZE: u64 = 64 * 1024;

/// The score of each physical device type, indexed by the type's value. The
/// index is `VK_PHYSICAL_DEVICE_TYPE_*`, so the scores are 0 for other, 3 for
/// integrated, 4 for discrete, 2 for virtual and 1 for CPU.
const DEVICE_TYPE_SCORES: [i32; 5] = [0, 3, 4, 2, 1];

/// The names of the device types, indexed by the type's value.
const DEVICE_TYPE_NAMES: [&str; 5] = ["other", "integrated", "discrete", "virtual", "cpu"];

/// `GetPreferredVMALargeHeapBlockSize`.
pub fn get_preferred_vma_large_heap_block_size() -> u64 {
    VULKAN_VMA_LARGE_HEAP_BLOCK_SIZE
}

/// The callback that says whether a queue family can present. It gets the
/// physical device, the queue families and the family index.
pub type GetPresentationSupportCallback<'a> =
    &'a dyn Fn(VkPhysicalDevice, &[VkQueueFamilyProperties], u32) -> bool;

/// `VulkanDeviceQueue`.
pub struct VulkanDeviceQueue {
    driver: Arc<dyn VulkanDriver>,
    enabled_extensions: ExtensionNames,
    vk_physical_device: VkPhysicalDevice,
    vk_physical_device_properties: VkPhysicalDeviceProperties,
    vk_physical_device_driver_properties: VkPhysicalDeviceDriverProperties,
    drm_device_id: u64,
    owned_vk_device: VkDevice,
    vk_device: VkDevice,
    vk_queue: VkQueue,
    vk_queue_index: u32,
    vk_instance: VkInstance,
    owned_vma_allocator: VmaAllocator,
    vma_allocator: VmaAllocator,
    cleanup_helper: Option<VulkanFenceHelper>,
    enabled_device_features_2: VkPhysicalDeviceFeatures2,
    enabled_device_features_2_from_angle: Option<VkPhysicalDeviceFeatures2>,
    queue_lock_context: Option<u64>,
    skia_vk_memory_allocator: Option<Arc<SkiaVulkanMemoryAllocator>>,
    allow_protected_memory: bool,
}

impl std::fmt::Debug for VulkanDeviceQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanDeviceQueue")
            .field("vk_device", &self.vk_device)
            .field("vk_queue", &self.vk_queue)
            .field("vk_queue_index", &self.vk_queue_index)
            .field("vma_allocator", &self.vma_allocator)
            .finish_non_exhaustive()
    }
}

/// The GPU that the queue is made for. Only its presence is used on Linux.
pub type GpuInfoRef<'a> = Option<&'a GpuInfo>;

impl VulkanDeviceQueue {
    /// `VulkanDeviceQueue(VkInstance)`.
    pub fn new(vk_instance: VkInstance, driver: Arc<dyn VulkanDriver>) -> Self {
        Self {
            driver,
            enabled_extensions: BTreeSet::new(),
            vk_physical_device: VK_NULL_HANDLE,
            vk_physical_device_properties: VkPhysicalDeviceProperties::default(),
            vk_physical_device_driver_properties: VkPhysicalDeviceDriverProperties::default(),
            drm_device_id: 0,
            owned_vk_device: VK_NULL_HANDLE,
            vk_device: VK_NULL_HANDLE,
            vk_queue: VK_NULL_HANDLE,
            vk_queue_index: 0,
            vk_instance,
            owned_vma_allocator: VK_NULL_HANDLE,
            vma_allocator: VK_NULL_HANDLE,
            cleanup_helper: None,
            enabled_device_features_2: VkPhysicalDeviceFeatures2::default(),
            enabled_device_features_2_from_angle: None,
            queue_lock_context: None,
            skia_vk_memory_allocator: None,
            allow_protected_memory: false,
        }
    }

    /// `VulkanDeviceQueue(VulkanInstance*)`: the instance handle is taken from
    /// `instance`. The instance is passed again to `initialize`.
    pub fn from_instance(instance: &VulkanInstance, driver: Arc<dyn VulkanDriver>) -> Self {
        Self::new(instance.vk_instance(), driver)
    }

    /// The driver that the queue calls.
    pub fn driver(&self) -> &dyn VulkanDriver {
        &*self.driver
    }

    /// `Initialize`: picks a physical device and queue family, and creates the
    /// logical device.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize(
        &mut self,
        instance: &VulkanInstance,
        options: u32,
        gpu_info: GpuInfoRef<'_>,
        required_extensions: &[&str],
        optional_extensions: &[&str],
        allow_protected_memory: bool,
        get_presentation_support: GetPresentationSupportCallback<'_>,
        heap_memory_limit: u64,
        is_thread_safe: bool,
    ) -> bool {
        if VK_NULL_HANDLE == self.vk_instance {
            return false;
        }
        let driver = Arc::clone(&self.driver);
        let info = instance.vulkan_info().clone();
        let mut queue_flags: u32 = 0;
        if options & GRAPHICS_QUEUE_FLAG != 0 {
            queue_flags |= VK_QUEUE_GRAPHICS_BIT;
        }
        if allow_protected_memory {
            queue_flags |= VK_QUEUE_PROTECTED_BIT;
        }

        let mut device_index: Option<usize> = None;
        let mut queue_index: Option<u32> = None;
        let mut device_score: i32 = -1;
        for (i, device_info) in info.physical_devices.iter().enumerate() {
            let properties = &device_info.properties;
            if properties.apiVersion < info.used_api_version {
                continue;
            }
            // On Linux the vendor and device checks are not made.
            let Some(type_index) = device_type_index(properties.deviceType) else {
                continue;
            };
            let mut found = false;
            for (n, family) in device_info.queue_families.iter().enumerate() {
                if family.queueFlags & queue_flags != queue_flags {
                    continue;
                }
                let n = n as u32;
                if options & PRESENTATION_SUPPORT_QUEUE_FLAG != 0
                    && !get_presentation_support(device_info.device, &device_info.queue_families, n)
                {
                    continue;
                }
                if DEVICE_TYPE_SCORES[type_index] > device_score {
                    device_index = Some(i);
                    queue_index = Some(n);
                    device_score = DEVICE_TYPE_SCORES[type_index];
                    found = true;
                    break;
                }
            }
            if !found {
                continue;
            }
            if gpu_info.is_some() {
                break;
            }
            if properties.deviceType == VkPhysicalDeviceType::DISCRETE_GPU {
                break;
            }
        }
        let (Some(device_index), Some(queue_index)) = (device_index, queue_index) else {
            return false;
        };
        let Some(physical_device_info) = info.physical_devices.get(device_index) else {
            return false;
        };

        self.vk_physical_device = physical_device_info.device;
        self.vk_physical_device_properties = physical_device_info.properties.clone();
        self.vk_physical_device_driver_properties = physical_device_info.driver_properties.clone();
        self.drm_device_id = physical_device_info.drm_device_id;
        self.vk_queue_index = queue_index;

        let queue_create_info = VkDeviceQueueCreateInfo {
            queue_family_index: queue_index,
            queue_priorities: vec![0.0],
            flags: if allow_protected_memory {
                VK_DEVICE_QUEUE_CREATE_PROTECTED_BIT
            } else {
                0
            },
        };

        let device_extensions = |name: &str| {
            physical_device_info
                .extensions
                .iter()
                .any(|p| p.extensionName == name)
        };
        let mut enabled_extensions: Vec<String> = Vec::new();
        for extension in required_extensions {
            if !device_extensions(extension) {
                return false;
            }
            enabled_extensions.push(extension.to_string());
        }
        for extension in optional_extensions {
            if device_extensions(extension) {
                enabled_extensions.push(extension.to_string());
            }
        }

        driver.set_crash_key(
            CrashKey::VulkanDeviceApiVersion,
            &vk_version_text(self.vk_physical_device_properties.apiVersion),
        );
        if self.vk_physical_device_properties.vendorID == 0x10DE {
            let version = self.vk_physical_device_properties.driverVersion;
            let major = (version >> 22) & 0x3ff;
            let minor = (version >> 14) & 0x0ff;
            let secondary_branch = (version >> 6) & 0x0ff;
            let tertiary_branch = version & 0x003f;
            driver.set_crash_key(
                CrashKey::VulkanDeviceDriverVersion,
                &format!("{major}.{minor}.{secondary_branch}.{tertiary_branch}"),
            );
        } else {
            driver.set_crash_key(
                CrashKey::VulkanDeviceDriverVersion,
                &vk_version_text(self.vk_physical_device_properties.driverVersion),
            );
        }
        driver.set_crash_key(
            CrashKey::VulkanDeviceVendorId,
            &format!("0x{:04x}", self.vk_physical_device_properties.vendorID),
        );
        driver.set_crash_key(
            CrashKey::VulkanDeviceId,
            &format!("0x{:04x}", self.vk_physical_device_properties.deviceID),
        );
        let gpu_type =
            device_type_index(self.vk_physical_device_properties.deviceType).unwrap_or(0);
        driver.set_crash_key(CrashKey::VulkanDeviceType, DEVICE_TYPE_NAMES[gpu_type]);
        driver.set_crash_key(
            CrashKey::VulkanDeviceName,
            &self.vk_physical_device_properties.deviceName,
        );

        self.enabled_device_features_2 = VkPhysicalDeviceFeatures2::default();

        // Linux (and ChromeOS) need the sampler YCbCr conversion feature. Each
        // new extension struct goes to the front of the chain, as in the C++.
        if !physical_device_info.feature_sampler_ycbcr_conversion {
            return false;
        }
        self.enabled_device_features_2.extensions.insert(
            0,
            VkFeatureExtension::SamplerYcbcrConversion {
                sampler_ycbcr_conversion: true,
            },
        );

        if allow_protected_memory {
            if !physical_device_info.feature_protected_memory {
                return false;
            }
            self.enabled_device_features_2.extensions.insert(
                0,
                VkFeatureExtension::ProtectedMemory {
                    protected_memory: true,
                },
            );
        }

        instance.skia_features().add_features_to_query(
            &physical_device_info.extensions,
            &mut self.enabled_device_features_2,
        );
        driver.get_physical_device_features2(
            self.vk_physical_device,
            &mut self.enabled_device_features_2,
        );
        instance
            .skia_features()
            .add_features_to_enable(&enabled_extensions, &mut self.enabled_device_features_2);

        let device_create_info = VkDeviceCreateInfo {
            queue_create_infos: vec![queue_create_info],
            enabled_extension_names: enabled_extensions.clone(),
            enabled_features: self.enabled_device_features_2.features.clone(),
            extensions: self.enabled_device_features_2.extensions.clone(),
        };
        let owned_vk_device =
            match driver.create_device(self.vk_physical_device, &device_create_info) {
                Ok(device) => device,
                Err(_) => return false,
            };
        self.owned_vk_device = owned_vk_device;
        self.enabled_extensions = enabled_extensions.into_iter().collect();

        self.vk_device = self.owned_vk_device;
        if allow_protected_memory {
            self.vk_queue = driver.get_device_queue2(
                self.vk_device,
                VkDeviceQueueInfo2 {
                    flags: VK_DEVICE_QUEUE_CREATE_PROTECTED_BIT,
                    queue_family_index: queue_index,
                    queue_index: 0,
                },
            );
        } else {
            self.vk_queue = driver.get_device_queue(self.vk_device, queue_index, 0);
        }

        let heap_size_limit = vec![
            if heap_memory_limit != 0 {
                heap_memory_limit
            } else {
                VK_WHOLE_SIZE
            };
            VK_MAX_MEMORY_HEAPS
        ];
        self.owned_vma_allocator = vma_wrapper::create_allocator(
            &*driver,
            self.vk_physical_device,
            self.vk_device,
            self.vk_instance,
            &self.enabled_extensions,
            get_preferred_vma_large_heap_block_size(),
            Some(&heap_size_limit),
            is_thread_safe,
        )
        .unwrap_or(VK_NULL_HANDLE);
        self.vma_allocator = self.owned_vma_allocator;
        self.skia_vk_memory_allocator =
            Some(Arc::new(SkiaVulkanMemoryAllocator::new(self.vma_allocator)));
        self.cleanup_helper = Some(VulkanFenceHelper::new());
        self.allow_protected_memory = allow_protected_memory;
        true
    }

    /// `InitCommon`: the device, queue and allocator are already known.
    fn init_common(
        &mut self,
        vk_physical_device: VkPhysicalDevice,
        vk_device: VkDevice,
        vk_queue: VkQueue,
        vk_queue_index: u32,
        enabled_extensions: ExtensionNames,
        is_thread_safe: bool,
    ) -> bool {
        self.vk_physical_device = vk_physical_device;
        self.vk_device = vk_device;
        self.vk_queue = vk_queue;
        self.vk_queue_index = vk_queue_index;
        self.enabled_extensions = enabled_extensions;

        if self.vma_allocator == VK_NULL_HANDLE {
            self.owned_vma_allocator = vma_wrapper::create_allocator(
                self.driver(),
                self.vk_physical_device,
                self.vk_device,
                self.vk_instance,
                &self.enabled_extensions,
                get_preferred_vma_large_heap_block_size(),
                None,
                is_thread_safe,
            )
            .unwrap_or(VK_NULL_HANDLE);
            self.vma_allocator = self.owned_vma_allocator;
        }
        self.skia_vk_memory_allocator =
            Some(Arc::new(SkiaVulkanMemoryAllocator::new(self.vma_allocator)));
        self.cleanup_helper = Some(VulkanFenceHelper::new());
        true
    }

    /// `InitializeForWebView`: the caller made the device.
    pub fn initialize_for_webview(
        &mut self,
        vk_physical_device: VkPhysicalDevice,
        vk_device: VkDevice,
        vk_queue: VkQueue,
        vk_queue_index: u32,
        enabled_extensions: ExtensionNames,
    ) -> bool {
        if vk_physical_device == VK_NULL_HANDLE {
            return false;
        }
        self.vk_physical_device_properties = self
            .driver()
            .get_physical_device_properties(vk_physical_device);
        if self.vk_physical_device_properties.apiVersion < VULKAN_REQUIRED_API_VERSION {
            return false;
        }
        self.vk_physical_device_driver_properties = self
            .driver()
            .get_physical_device_driver_properties(vk_physical_device);
        self.init_common(
            vk_physical_device,
            vk_device,
            vk_queue,
            vk_queue_index,
            enabled_extensions,
            false,
        )
    }

    /// `Destroy`: destroys what the queue owns. The caller's device and
    /// allocator are not destroyed.
    pub fn destroy(&mut self) {
        if let Some(helper) = self.cleanup_helper.take() {
            helper.destroy(self);
        }
        if self.owned_vma_allocator != VK_NULL_HANDLE {
            self.driver()
                .vma_destroy_allocator(self.owned_vma_allocator);
            self.owned_vma_allocator = VK_NULL_HANDLE;
        }
        if self.owned_vk_device != VK_NULL_HANDLE {
            self.driver().destroy_device(self.owned_vk_device);
            self.owned_vk_device = VK_NULL_HANDLE;
        }
        self.vk_device = VK_NULL_HANDLE;
        self.vk_queue = VK_NULL_HANDLE;
        self.vk_queue_index = 0;
        self.vk_physical_device = VK_NULL_HANDLE;
        self.vma_allocator = VK_NULL_HANDLE;
    }

    /// `enabled_extensions()`.
    pub fn enabled_extensions(&self) -> &ExtensionNames {
        &self.enabled_extensions
    }

    /// `GetVulkanPhysicalDevice()`.
    pub fn get_vulkan_physical_device(&self) -> VkPhysicalDevice {
        self.vk_physical_device
    }

    /// `vk_physical_device_properties()`.
    pub fn vk_physical_device_properties(&self) -> &VkPhysicalDeviceProperties {
        &self.vk_physical_device_properties
    }

    /// `vk_physical_device_driver_properties()`.
    pub fn vk_physical_device_driver_properties(&self) -> &VkPhysicalDeviceDriverProperties {
        &self.vk_physical_device_driver_properties
    }

    /// `drm_device_id()`.
    pub fn drm_device_id(&self) -> u64 {
        self.drm_device_id
    }

    /// `GetVulkanDevice()`.
    pub fn get_vulkan_device(&self) -> VkDevice {
        self.vk_device
    }

    /// `GetVulkanQueue()`.
    pub fn get_vulkan_queue(&self) -> VkQueue {
        self.vk_queue
    }

    /// `GetVulkanQueueLockContext()`: the opaque context of the queue lock.
    pub fn get_vulkan_queue_lock_context(&self) -> Option<u64> {
        self.queue_lock_context
    }

    /// `GetVulkanInstance()`.
    pub fn get_vulkan_instance(&self) -> VkInstance {
        self.vk_instance
    }

    /// `GetVulkanQueueIndex()`.
    pub fn get_vulkan_queue_index(&self) -> u32 {
        self.vk_queue_index
    }

    /// `vma_allocator()`.
    pub fn vma_allocator(&self) -> VmaAllocator {
        self.vma_allocator
    }

    /// `GetFenceHelper()`.
    pub fn fence_helper(&self) -> Option<&VulkanFenceHelper> {
        self.cleanup_helper.as_ref()
    }

    /// `GetSkiaVkMemoryAllocator()`.
    pub fn get_skia_vk_memory_allocator(&self) -> Option<Arc<SkiaVulkanMemoryAllocator>> {
        self.skia_vk_memory_allocator.clone()
    }

    /// `enabled_device_features_2()`.
    pub fn enabled_device_features_2(&self) -> &VkPhysicalDeviceFeatures2 {
        self.enabled_device_features_2_from_angle
            .as_ref()
            .unwrap_or(&self.enabled_device_features_2)
    }

    /// `enabled_device_features()`.
    pub fn enabled_device_features(&self) -> &VkPhysicalDeviceFeatures {
        &self.enabled_device_features_2().features
    }

    /// `allow_protected_memory()`.
    pub fn allow_protected_memory(&self) -> bool {
        self.allow_protected_memory
    }
}

/// The index of a physical device type in `DEVICE_TYPE_SCORES`, or `None`
/// for a type that is not known.
fn device_type_index(device_type: VkPhysicalDeviceType) -> Option<usize> {
    match device_type {
        VkPhysicalDeviceType::OTHER => Some(0),
        VkPhysicalDeviceType::INTEGRATED_GPU => Some(1),
        VkPhysicalDeviceType::DISCRETE_GPU => Some(2),
        VkPhysicalDeviceType::VIRTUAL_GPU => Some(3),
        VkPhysicalDeviceType::CPU => Some(4),
        VkPhysicalDeviceType::INVALID_VALUE => None,
    }
}
