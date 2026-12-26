// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/vulkan_context_provider.h`: the interface that
//! gives the GPU service its Vulkan and Skia contexts.
//!
//! The C++ class is an abstract interface with reference counting. Here it is a
//! trait. The Skia, Graphite, Vulkan and presentation types are not ported, so
//! they are associated types that the implementation names. The Vulkan
//! `VkSemaphore` is [`VulkanContextProvider::Semaphore`] for the same reason.

/// A presentation callback, which receives the feedback of the presentation.
pub type PresentationCallback<F> = Box<dyn FnOnce(&F)>;

/// `gpu::VulkanContextProvider`.
pub trait VulkanContextProvider {
    /// `GrContextOptions`.
    type GrContextOptions;
    /// `skgpu::graphite::ContextOptions`.
    type GraphiteContextOptions;
    /// `gpu::VulkanImplementation`.
    type VulkanImplementation;
    /// `gpu::VulkanDeviceQueue`.
    type VulkanDeviceQueue;
    /// `GrDirectContext`.
    type GrDirectContext;
    /// `gpu::GraphiteSharedContext`.
    type GraphiteSharedContext;
    /// `GrVkSecondaryCBDrawContext`.
    type GrVkSecondaryCBDrawContext;
    /// `VkSemaphore`.
    type Semaphore;
    /// `gfx::PresentationFeedback`.
    type PresentationFeedback;

    /// `InitializeGrContext(options)`.
    fn initialize_gr_context(&mut self, context_options: &Self::GrContextOptions) -> bool;

    /// `InitializeGraphiteContext(options)`.
    fn initialize_graphite_context(&mut self, options: &Self::GraphiteContextOptions) -> bool;

    /// `GetVulkanImplementation()`. `None` is the null pointer of the C++.
    fn get_vulkan_implementation(&mut self) -> Option<&mut Self::VulkanImplementation>;

    /// `GetDeviceQueue()`.
    fn get_device_queue(&mut self) -> Option<&mut Self::VulkanDeviceQueue>;

    /// `GetGrContext()`.
    fn get_gr_context(&mut self) -> Option<&mut Self::GrDirectContext>;

    /// `GetGraphiteContext()`.
    fn get_graphite_context(&mut self) -> Option<&mut Self::GraphiteSharedContext>;

    /// `GetGrSecondaryCBDrawContext()`: the context for the default render
    /// target.
    fn get_gr_secondary_cb_draw_context(&mut self)
        -> Option<&mut Self::GrVkSecondaryCBDrawContext>;

    /// `EnqueueSecondaryCBSemaphores(semaphores)`: the semaphores are submitted
    /// with the secondary command buffer, to signal on the device queue.
    fn enqueue_secondary_cb_semaphores(&mut self, semaphores: Vec<Self::Semaphore>);

    /// `EnqueueSecondaryCBPostSubmitTask(closure)`: runs after the secondary
    /// command buffer and the post submit semaphores are submitted.
    fn enqueue_secondary_cb_post_submit_task(&mut self, closure: Box<dyn FnOnce()>);

    /// `EnqueueSecondaryCBPresentationCallback(callback)`. The default does
    /// nothing, as the C++ does.
    fn enqueue_secondary_cb_presentation_callback(
        &mut self,
        callback: PresentationCallback<Self::PresentationFeedback>,
    ) {
        drop(callback);
    }

    /// `GetSyncCpuMemoryLimit()`: the limit in MB above which GPU work is
    /// synchronized with the CPU, so that released memory is freed at once. It
    /// is `None` when there is no such limit.
    fn get_sync_cpu_memory_limit(&self) -> Option<u32>;
}
