// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`VulkanDriver`] for tests. It records every call as text, in order, and
//! returns the results that the test sets. Handles are numbers that it hands
//! out, starting at 1000.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::vk::{
    CrashKey, ExtensionNames, VkAllocateExtension, VkBuffer, VkBufferCreateInfo, VkDevice,
    VkDeviceCreateInfo, VkDeviceMemory, VkDeviceQueueInfo2, VkDeviceSize,
    VkDrmFormatModifierPropertiesEXT, VkExternalMemoryHandleTypeFlagBits,
    VkExternalMemoryProperties, VkExternalSemaphoreHandleTypeFlagBits,
    VkExternalSemaphoreHandleTypeFlags, VkExternalSemaphoreProperties, VkFence, VkFormat, VkImage,
    VkImageCreateInfo, VkImageSubresource, VkInstance, VkMemoryAllocateInfo, VkMemoryRequirements,
    VkPhysicalDevice, VkPhysicalDeviceDriverProperties, VkPhysicalDeviceExternalSemaphoreInfo,
    VkPhysicalDeviceFeatures2, VkPhysicalDeviceImageFormatInfo2, VkPhysicalDeviceMemoryProperties,
    VkPhysicalDeviceProperties, VkPlaneAspect, VkPresentInfoKHR, VkQueue, VkResult, VkSemaphore,
    VkSubmitInfo, VkSubresourceLayout, VmaAllocation, VmaAllocationCreateInfo, VmaAllocationInfo,
    VmaAllocator, VulkanDriver, VK_ERROR_OUT_OF_HOST_MEMORY, VK_SUCCESS,
};

/// The state that the fake driver answers from, and what it recorded.
#[derive(Debug)]
pub struct FakeState {
    /// Every call, as `"name args"`, in the order made.
    pub calls: Vec<String>,
    next_handle: u64,
    /// Properties per physical device.
    pub properties: HashMap<VkPhysicalDevice, VkPhysicalDeviceProperties>,
    /// Driver properties per physical device.
    pub driver_properties: HashMap<VkPhysicalDevice, VkPhysicalDeviceDriverProperties>,
    /// Memory properties per physical device.
    pub memory_properties: HashMap<VkPhysicalDevice, VkPhysicalDeviceMemoryProperties>,
    /// The features that `get_physical_device_features2` writes.
    pub features: VkPhysicalDeviceFeatures2,
    /// The features of the physical device in `features`, for `getPhysicalDeviceFeatures2`.
    pub external_semaphore_features: u32,
    /// The result of `get_physical_device_external_memory_properties`.
    pub external_memory_properties: Result<VkExternalMemoryProperties, VkResult>,
    /// The modifiers that `get_physical_device_format_drm_modifiers` returns.
    pub format_modifiers: Vec<VkDrmFormatModifierPropertiesEXT>,
    /// The result of `create_device`.
    pub create_device_result: Result<VkDevice, VkResult>,
    /// The result of `queue_submit`.
    pub queue_submit_result: VkResult,
    /// The result of `queue_wait_idle`.
    pub queue_wait_idle_result: VkResult,
    /// The result of `queue_present_khr`.
    pub queue_present_result: VkResult,
    /// The result of `create_fence`.
    pub create_fence_result: Result<VkFence, VkResult>,
    /// The result of `get_fence_status`.
    pub fence_status_result: VkResult,
    /// The result of `wait_for_fence`.
    pub wait_for_fence_result: VkResult,
    /// The result of `create_semaphore`.
    pub create_semaphore_result: Result<VkSemaphore, VkResult>,
    /// The result of `import_semaphore_fd`.
    pub import_semaphore_fd_result: VkResult,
    /// The result of `get_semaphore_fd`. Only a success gives a descriptor.
    pub get_semaphore_fd_result: VkResult,
    /// The result of `create_image`.
    pub create_image_result: Result<VkImage, VkResult>,
    /// The result of `bind_image_memory`.
    pub bind_image_memory_result: VkResult,
    /// The memory requirements of every image.
    pub memory_requirements: VkMemoryRequirements,
    /// The subresource layout that `get_image_subresource_layout` returns.
    pub subresource_layout: VkSubresourceLayout,
    /// The result of `allocate_memory`.
    pub allocate_memory_result: Result<VkDeviceMemory, VkResult>,
    /// The result of `vma_create_allocator`.
    pub create_allocator_result: Result<VmaAllocator, VkResult>,
    /// The result of `vma_create_buffer`.
    pub create_buffer_result: Result<(VkBuffer, VmaAllocation), VkResult>,
    /// The result of `vma_allocate_memory_for_image`.
    pub allocate_for_image_result: Result<(VmaAllocation, VmaAllocationInfo), VkResult>,
    /// The crash keys that were set, in order.
    pub crash_keys: Vec<(CrashKey, String)>,
    /// The sizes of the heaps that `vma_create_allocator` was given.
    pub last_heap_size_limit: Option<Vec<VkDeviceSize>>,
}

impl Default for FakeState {
    fn default() -> Self {
        Self {
            calls: Vec::new(),
            next_handle: 1000,
            properties: HashMap::new(),
            driver_properties: HashMap::new(),
            memory_properties: HashMap::new(),
            features: VkPhysicalDeviceFeatures2::default(),
            external_semaphore_features: 0,
            external_memory_properties: Ok(VkExternalMemoryProperties::default()),
            format_modifiers: Vec::new(),
            create_device_result: Ok(0),
            queue_submit_result: VK_SUCCESS,
            queue_wait_idle_result: VK_SUCCESS,
            queue_present_result: VK_SUCCESS,
            create_fence_result: Ok(0),
            fence_status_result: VK_SUCCESS,
            wait_for_fence_result: VK_SUCCESS,
            create_semaphore_result: Ok(0),
            import_semaphore_fd_result: VK_SUCCESS,
            get_semaphore_fd_result: VK_SUCCESS,
            create_image_result: Ok(0),
            bind_image_memory_result: VK_SUCCESS,
            memory_requirements: VkMemoryRequirements::default(),
            subresource_layout: VkSubresourceLayout::default(),
            allocate_memory_result: Ok(0),
            create_allocator_result: Ok(0),
            create_buffer_result: Ok((0, 0)),
            allocate_for_image_result: Ok((0, VmaAllocationInfo::default())),
            crash_keys: Vec::new(),
            last_heap_size_limit: None,
        }
    }
}

/// The fake driver. See the module documentation.
#[derive(Debug, Default)]
pub struct FakeDriver {
    state: Mutex<FakeState>,
}

impl FakeDriver {
    /// A fake driver with the default results.
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `f` on the state. A poisoned lock is still used, since the state
    /// is only read and written by tests.
    pub fn with_state<R>(&self, f: impl FnOnce(&mut FakeState) -> R) -> R {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    /// The calls made so far, in order.
    pub fn calls(&self) -> Vec<String> {
        self.with_state(|s| s.calls.clone())
    }

    fn record(&self, call: String) {
        self.with_state(|s| s.calls.push(call));
    }

    fn next_handle(&self) -> u64 {
        self.with_state(|s| {
            s.next_handle += 1;
            s.next_handle
        })
    }
}

fn names_text(names: &ExtensionNames) -> String {
    names.iter().cloned().collect::<Vec<_>>().join(",")
}

impl VulkanDriver for FakeDriver {
    fn get_physical_device_properties(
        &self,
        device: VkPhysicalDevice,
    ) -> VkPhysicalDeviceProperties {
        self.record(format!("get_physical_device_properties {device}"));
        self.with_state(|s| s.properties.get(&device).cloned().unwrap_or_default())
    }

    fn get_physical_device_driver_properties(
        &self,
        device: VkPhysicalDevice,
    ) -> VkPhysicalDeviceDriverProperties {
        self.record(format!("get_physical_device_driver_properties {device}"));
        self.with_state(|s| {
            s.driver_properties
                .get(&device)
                .cloned()
                .unwrap_or_default()
        })
    }

    fn get_physical_device_features2(
        &self,
        device: VkPhysicalDevice,
        features: &mut VkPhysicalDeviceFeatures2,
    ) {
        self.record(format!("get_physical_device_features2 {device}"));
        self.with_state(|s| features.features = s.features.features.clone());
    }

    fn get_physical_device_memory_properties(
        &self,
        device: VkPhysicalDevice,
    ) -> VkPhysicalDeviceMemoryProperties {
        self.record(format!("get_physical_device_memory_properties {device}"));
        self.with_state(|s| {
            s.memory_properties
                .get(&device)
                .cloned()
                .unwrap_or_default()
        })
    }

    fn get_physical_device_external_semaphore_properties(
        &self,
        device: VkPhysicalDevice,
        info: VkPhysicalDeviceExternalSemaphoreInfo,
    ) -> VkExternalSemaphoreProperties {
        self.record(format!(
            "get_physical_device_external_semaphore_properties {device} {}",
            info.handle_type
        ));
        VkExternalSemaphoreProperties {
            external_semaphore_features: self.with_state(|s| s.external_semaphore_features),
        }
    }

    fn get_physical_device_external_memory_properties(
        &self,
        device: VkPhysicalDevice,
        info: VkPhysicalDeviceImageFormatInfo2,
    ) -> Result<VkExternalMemoryProperties, VkResult> {
        self.record(format!(
            "get_physical_device_external_memory_properties {device} {}",
            info.format
        ));
        self.with_state(|s| s.external_memory_properties)
    }

    fn get_physical_device_format_drm_modifiers(
        &self,
        device: VkPhysicalDevice,
        format: VkFormat,
    ) -> Vec<VkDrmFormatModifierPropertiesEXT> {
        self.record(format!(
            "get_physical_device_format_drm_modifiers {device} {format}"
        ));
        self.with_state(|s| s.format_modifiers.clone())
    }

    fn create_device(
        &self,
        device: VkPhysicalDevice,
        info: &VkDeviceCreateInfo,
    ) -> Result<VkDevice, VkResult> {
        self.record(format!(
            "create_device {device} queues={} extensions={}",
            info.queue_create_infos.len(),
            info.enabled_extension_names.join(",")
        ));
        let result = self.with_state(|s| s.create_device_result);
        match result {
            Ok(0) => Ok(self.next_handle()),
            other => other,
        }
    }

    fn destroy_device(&self, device: VkDevice) {
        self.record(format!("destroy_device {device}"));
    }

    fn get_device_queue(
        &self,
        device: VkDevice,
        queue_family_index: u32,
        queue_index: u32,
    ) -> VkQueue {
        self.record(format!(
            "get_device_queue {device} {queue_family_index} {queue_index}"
        ));
        self.next_handle()
    }

    fn get_device_queue2(&self, device: VkDevice, info: VkDeviceQueueInfo2) -> VkQueue {
        self.record(format!(
            "get_device_queue2 {device} flags={} {} {}",
            info.flags, info.queue_family_index, info.queue_index
        ));
        self.next_handle()
    }

    fn queue_submit(&self, queue: VkQueue, submits: &[VkSubmitInfo], fence: VkFence) -> VkResult {
        self.record(format!(
            "queue_submit {queue} submits={} fence={fence}",
            submits.len()
        ));
        self.with_state(|s| s.queue_submit_result)
    }

    fn queue_wait_idle(&self, queue: VkQueue) -> VkResult {
        self.record(format!("queue_wait_idle {queue}"));
        self.with_state(|s| s.queue_wait_idle_result)
    }

    fn queue_present_khr(&self, queue: VkQueue, info: &VkPresentInfoKHR) -> VkResult {
        self.record(format!(
            "queue_present_khr {queue} swapchains={}",
            info.swapchains.len()
        ));
        self.with_state(|s| s.queue_present_result)
    }

    fn create_fence(&self, device: VkDevice, flags: u32) -> Result<VkFence, VkResult> {
        self.record(format!("create_fence {device} flags={flags}"));
        match self.with_state(|s| s.create_fence_result) {
            Ok(0) => Ok(self.next_handle()),
            other => other,
        }
    }

    fn destroy_fence(&self, device: VkDevice, fence: VkFence) {
        self.record(format!("destroy_fence {device} {fence}"));
    }

    fn get_fence_status(&self, device: VkDevice, fence: VkFence) -> VkResult {
        self.record(format!("get_fence_status {device} {fence}"));
        self.with_state(|s| s.fence_status_result)
    }

    fn wait_for_fence(&self, device: VkDevice, fence: VkFence, timeout_ns: u64) -> VkResult {
        self.record(format!(
            "wait_for_fence {device} {fence} timeout={timeout_ns}"
        ));
        self.with_state(|s| s.wait_for_fence_result)
    }

    fn create_semaphore(
        &self,
        device: VkDevice,
        export_handle_types: Option<VkExternalSemaphoreHandleTypeFlags>,
    ) -> Result<VkSemaphore, VkResult> {
        self.record(format!(
            "create_semaphore {device} export={export_handle_types:?}"
        ));
        match self.with_state(|s| s.create_semaphore_result) {
            Ok(0) => Ok(self.next_handle()),
            other => other,
        }
    }

    fn destroy_semaphore(&self, device: VkDevice, semaphore: VkSemaphore) {
        self.record(format!("destroy_semaphore {device} {semaphore}"));
    }

    fn create_image(
        &self,
        device: VkDevice,
        info: &VkImageCreateInfo,
    ) -> Result<VkImage, VkResult> {
        self.record(format!(
            "create_image {device} {}x{} format={} usage={}",
            info.extent.width, info.extent.height, info.format, info.usage
        ));
        match self.with_state(|s| s.create_image_result) {
            Ok(0) => Ok(self.next_handle()),
            other => other,
        }
    }

    fn destroy_image(&self, device: VkDevice, image: VkImage) {
        self.record(format!("destroy_image {device} {image}"));
    }

    fn get_image_memory_requirements(
        &self,
        device: VkDevice,
        image: VkImage,
        plane: VkPlaneAspect,
    ) -> VkMemoryRequirements {
        self.record(format!(
            "get_image_memory_requirements {device} {image} plane={plane:?}"
        ));
        self.with_state(|s| s.memory_requirements)
    }

    fn bind_image_memory(
        &self,
        device: VkDevice,
        image: VkImage,
        plane: VkPlaneAspect,
        memory: VkDeviceMemory,
    ) -> VkResult {
        self.record(format!(
            "bind_image_memory {device} {image} plane={plane:?} {memory}"
        ));
        self.with_state(|s| s.bind_image_memory_result)
    }

    fn get_image_subresource_layout(
        &self,
        device: VkDevice,
        image: VkImage,
        subresource: VkImageSubresource,
    ) -> VkSubresourceLayout {
        self.record(format!(
            "get_image_subresource_layout {device} {image} aspect={}",
            subresource.aspect_mask
        ));
        self.with_state(|s| s.subresource_layout)
    }

    fn allocate_memory(
        &self,
        device: VkDevice,
        info: &VkMemoryAllocateInfo,
    ) -> Result<VkDeviceMemory, VkResult> {
        let dedicated = info
            .extensions
            .iter()
            .any(|e| matches!(e, VkAllocateExtension::DedicatedImage { .. }));
        self.record(format!(
            "allocate_memory {device} size={} type={} dedicated={dedicated}",
            info.allocation_size, info.memory_type_index
        ));
        match self.with_state(|s| s.allocate_memory_result) {
            Ok(0) => Ok(self.next_handle()),
            other => other,
        }
    }

    fn get_memory_fd(
        &self,
        device: VkDevice,
        memory: VkDeviceMemory,
        handle_type: VkExternalMemoryHandleTypeFlagBits,
    ) -> Option<std::os::fd::OwnedFd> {
        self.record(format!("get_memory_fd {device} {memory} {handle_type}"));
        std::fs::File::open("/dev/null")
            .ok()
            .map(std::os::fd::OwnedFd::from)
    }

    fn import_semaphore_fd(
        &self,
        device: VkDevice,
        semaphore: VkSemaphore,
        handle_type: VkExternalSemaphoreHandleTypeFlagBits,
        is_temporary: bool,
        fd: std::os::fd::OwnedFd,
    ) -> VkResult {
        self.record(format!(
            "import_semaphore_fd {device} {semaphore} {handle_type} temporary={is_temporary}"
        ));
        // The fake takes the descriptor and closes it when it is dropped here,
        // on success and on failure alike.
        drop(fd);
        self.with_state(|s| s.import_semaphore_fd_result)
    }

    fn get_semaphore_fd(
        &self,
        device: VkDevice,
        semaphore: VkSemaphore,
        handle_type: VkExternalSemaphoreHandleTypeFlagBits,
    ) -> Result<std::os::fd::OwnedFd, VkResult> {
        self.record(format!(
            "get_semaphore_fd {device} {semaphore} {handle_type}"
        ));
        match self.with_state(|s| s.get_semaphore_fd_result) {
            VK_SUCCESS => std::fs::File::open("/dev/null")
                .map(std::os::fd::OwnedFd::from)
                .map_err(|_| VK_ERROR_OUT_OF_HOST_MEMORY),
            other => Err(other),
        }
    }

    fn free_memory(&self, device: VkDevice, memory: VkDeviceMemory) {
        self.record(format!("free_memory {device} {memory}"));
    }

    fn vma_create_buffer(
        &self,
        allocator: VmaAllocator,
        info: &VkBufferCreateInfo,
        required_flags: u32,
        preferred_flags: u32,
    ) -> Result<(VkBuffer, VmaAllocation), VkResult> {
        self.record(format!(
            "vma_create_buffer {allocator} size={} usage={} required={required_flags} preferred={preferred_flags}",
            info.size, info.usage
        ));
        match self.with_state(|s| s.create_buffer_result) {
            Ok((0, 0)) => Ok((self.next_handle(), self.next_handle())),
            other => other,
        }
    }

    fn vma_destroy_buffer(
        &self,
        allocator: VmaAllocator,
        buffer: VkBuffer,
        allocation: VmaAllocation,
    ) {
        self.record(format!(
            "vma_destroy_buffer {allocator} {buffer} {allocation}"
        ));
    }

    fn vma_allocate_memory_for_image(
        &self,
        allocator: VmaAllocator,
        image: VkImage,
        create_info: &VmaAllocationCreateInfo,
    ) -> Result<(VmaAllocation, VmaAllocationInfo), VkResult> {
        self.record(format!(
            "vma_allocate_memory_for_image {allocator} {image} required={}",
            create_info.required_flags
        ));
        match self.with_state(|s| s.allocate_for_image_result) {
            Ok((0, _)) => Ok((self.next_handle(), VmaAllocationInfo::default())),
            other => other,
        }
    }

    fn vma_free_memory(&self, allocator: VmaAllocator, allocation: VmaAllocation) {
        self.record(format!("vma_free_memory {allocator} {allocation}"));
    }

    fn vma_create_allocator(
        &self,
        physical_device: VkPhysicalDevice,
        device: VkDevice,
        instance: VkInstance,
        enabled_extensions: &ExtensionNames,
        preferred_large_heap_block_size: VkDeviceSize,
        heap_size_limit: Option<&[VkDeviceSize]>,
        is_thread_safe: bool,
    ) -> Result<VmaAllocator, VkResult> {
        self.record(format!(
            "vma_create_allocator {physical_device} {device} {instance} [{}] block={preferred_large_heap_block_size} thread_safe={is_thread_safe}",
            names_text(enabled_extensions)
        ));
        let limits = heap_size_limit.map(|l| l.to_vec());
        self.with_state(|s| s.last_heap_size_limit = limits);
        match self.with_state(|s| s.create_allocator_result) {
            Ok(0) => Ok(self.next_handle()),
            other => other,
        }
    }

    fn vma_destroy_allocator(&self, allocator: VmaAllocator) {
        self.record(format!("vma_destroy_allocator {allocator}"));
    }

    fn set_crash_key(&self, key: CrashKey, value: &str) {
        self.record(format!("set_crash_key {key:?} {value}"));
        self.with_state(|s| s.crash_keys.push((key, value.to_string())));
    }
}

#[cfg(test)]
pub use test_support::initialized_queue;
#[cfg(test)]
pub use test_support::{TEST_DEVICE, TEST_PHYSICAL_DEVICE, TEST_QUEUE};

#[cfg(test)]
mod test_support {
    use std::sync::Arc;

    use crate::vk::{
        ExtensionNames, VkDevice, VkMemoryPropertyFlags, VkMemoryRequirements, VkMemoryType,
        VkPhysicalDevice, VkPhysicalDeviceMemoryProperties, VkQueue, VK_API_VERSION_1_1,
    };
    use chromium_mojom::gpu::ipc::common::vulkan_types::VkPhysicalDeviceProperties;

    use super::FakeDriver;

    /// The physical device that [`initialized_queue`] uses.
    pub const TEST_PHYSICAL_DEVICE: VkPhysicalDevice = 1;
    /// The logical device that [`initialized_queue`] uses.
    pub const TEST_DEVICE: VkDevice = 7;
    /// The queue that [`initialized_queue`] uses.
    pub const TEST_QUEUE: VkQueue = 8;

    /// A fake driver with one physical device that has API version 1.1 and one
    /// device-local memory type, and a device queue initialized for web view on it.
    pub fn initialized_queue() -> (
        Arc<FakeDriver>,
        crate::vulkan_device_queue::VulkanDeviceQueue,
    ) {
        let driver = Arc::new(FakeDriver::new());
        driver.with_state(|s| {
            s.properties.insert(
                TEST_PHYSICAL_DEVICE,
                VkPhysicalDeviceProperties {
                    apiVersion: VK_API_VERSION_1_1,
                    ..Default::default()
                },
            );
            s.memory_properties.insert(
                TEST_PHYSICAL_DEVICE,
                VkPhysicalDeviceMemoryProperties {
                    memory_types: vec![VkMemoryType {
                        property_flags: 1 as VkMemoryPropertyFlags,
                        heap_index: 0,
                    }],
                    memory_heaps: Vec::new(),
                },
            );
            s.memory_requirements = VkMemoryRequirements {
                size: 4096,
                alignment: 4,
                memory_type_bits: 1,
            };
        });
        let mut queue = crate::vulkan_device_queue::VulkanDeviceQueue::new(0, driver.clone());
        let initialized = queue.initialize_for_webview(
            TEST_PHYSICAL_DEVICE,
            TEST_DEVICE,
            TEST_QUEUE,
            0,
            ExtensionNames::new(),
        );
        assert!(initialized, "the fake device queue must initialize");
        (driver, queue)
    }
}
