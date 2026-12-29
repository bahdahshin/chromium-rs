// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_fence_helper.h` and `.cc`.
//!
//! The C++ helper keeps a pointer to its device queue. Here the device queue
//! is passed to each call that needs it, since the device queue owns the
//! helper. The cleanup tasks receive the device queue and a `device_lost` flag.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use crate::vk::{
    VkBuffer, VkDeviceMemory, VkFence, VkImage, VkResult, VkSemaphore, VmaAllocation,
    VK_ERROR_DEVICE_LOST, VK_NOT_READY, VK_SUCCESS,
};
use crate::vulkan_device_queue::VulkanDeviceQueue;

/// A cleanup task. It runs with the device queue and whether the device was lost.
pub type CleanupTask = Box<dyn FnOnce(&VulkanDeviceQueue, bool)>;

/// A Vulkan object that is destroyed by a cleanup task.
pub trait VulkanObject {
    /// Destroys the object, through `device_queue`.
    fn destroy(&mut self, device_queue: &VulkanDeviceQueue);
}

/// `VulkanFenceHelper::FenceHandle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FenceHandle {
    fence: VkFence,
    generation_id: u64,
}

impl FenceHandle {
    fn new(fence: VkFence, generation_id: u64) -> Self {
        Self {
            fence,
            generation_id,
        }
    }

    /// True if the handle has a fence.
    pub fn is_valid(&self) -> bool {
        self.fence != 0
    }
}

/// The callback that `create_external_callback` returns. It holds the
/// generation of the tasks, and a weak reference to the helper.
#[derive(Debug)]
pub struct ExternalCallback {
    generation_id: u64,
    alive: Weak<()>,
}

impl ExternalCallback {
    /// Runs the callback. It does nothing if the helper that made it is gone.
    pub fn run(self, device_queue: &VulkanDeviceQueue) {
        let Some(helper) = device_queue.fence_helper() else {
            return;
        };
        match self.alive.upgrade() {
            Some(token) if Arc::ptr_eq(&token, &helper.alive) => {}
            _ => return,
        }
        if self.generation_id > helper.state.borrow().current_generation {
            helper.process_cleanup_tasks(device_queue, self.generation_id);
        }
    }
}

/// `TasksForFence`: the tasks that wait for one fence, or for a callback when
/// `fence` is 0.
struct TasksForFence {
    fence: VkFence,
    generation_id: u64,
    tasks: Vec<CleanupTask>,
}

impl TasksForFence {
    fn using_callback(&self) -> bool {
        self.fence == 0
    }
}

struct State {
    tasks_pending_fence: Vec<CleanupTask>,
    next_generation: u64,
    current_generation: u64,
    cleanup_tasks: VecDeque<TasksForFence>,
}

/// `VulkanFenceHelper`.
pub struct VulkanFenceHelper {
    state: RefCell<State>,
    alive: Arc<()>,
}

impl Default for VulkanFenceHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for VulkanFenceHelper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanFenceHelper").finish_non_exhaustive()
    }
}

impl VulkanFenceHelper {
    /// Makes a helper with no pending work.
    pub fn new() -> Self {
        Self {
            state: RefCell::new(State {
                tasks_pending_fence: Vec::new(),
                next_generation: 1,
                current_generation: 0,
                cleanup_tasks: VecDeque::new(),
            }),
            alive: Arc::new(()),
        }
    }

    /// `Destroy`: runs all the cleanup tasks now.
    pub fn destroy(&self, device_queue: &VulkanDeviceQueue) {
        self.perform_immediate_cleanup(device_queue);
    }

    /// `GetFence`: creates a new fence for the device.
    pub fn get_fence(&self, device_queue: &VulkanDeviceQueue) -> Result<VkFence, VkResult> {
        device_queue
            .driver()
            .create_fence(device_queue.get_vulkan_device(), 0)
    }

    /// `EnqueueFence`: the pending tasks now wait for `fence`.
    pub fn enqueue_fence(&self, fence: VkFence) -> FenceHandle {
        let mut state = self.state.borrow_mut();
        let handle = FenceHandle::new(fence, state.next_generation);
        state.next_generation += 1;
        let tasks = std::mem::take(&mut state.tasks_pending_fence);
        state.cleanup_tasks.push_back(TasksForFence {
            fence,
            generation_id: handle.generation_id,
            tasks,
        });
        handle
    }

    /// `Wait`: waits until the work of `handle` is done, or until the timeout.
    /// Returns true if the fence signalled.
    pub fn wait(
        &self,
        device_queue: &VulkanDeviceQueue,
        handle: FenceHandle,
        timeout_in_nanoseconds: u64,
    ) -> bool {
        if self.has_passed(device_queue, handle) {
            return true;
        }
        let result = device_queue.driver().wait_for_fence(
            device_queue.get_vulkan_device(),
            handle.fence,
            timeout_in_nanoseconds,
        );
        self.process_cleanup_tasks(device_queue, 0);
        result == VK_SUCCESS
    }

    /// `HasPassed`: true if the work of `handle` is done.
    pub fn has_passed(&self, device_queue: &VulkanDeviceQueue, handle: FenceHandle) -> bool {
        self.process_cleanup_tasks(device_queue, 0);
        self.state.borrow().current_generation >= handle.generation_id
    }

    /// `EnqueueCleanupTaskForSubmittedWork`: the task runs when the submitted
    /// work is done.
    pub fn enqueue_cleanup_task_for_submitted_work(&self, task: CleanupTask) {
        self.state.borrow_mut().tasks_pending_fence.push(task);
    }

    /// `ProcessCleanupTasks`: runs the tasks whose work is done. A nonzero
    /// `retired_generation_id` retires that generation as well.
    pub fn process_cleanup_tasks(
        &self,
        device_queue: &VulkanDeviceQueue,
        retired_generation_id: u64,
    ) {
        let device = device_queue.get_vulkan_device();
        let driver = device_queue.driver();
        let mut retired = if retired_generation_id == 0 {
            self.state.borrow().current_generation
        } else {
            retired_generation_id
        };
        let mut tasks_to_run = Vec::new();
        {
            let mut state = self.state.borrow_mut();
            let mut failed = false;
            for tasks_for_fence in state.cleanup_tasks.iter() {
                if tasks_for_fence.using_callback() {
                    continue;
                }
                let result = driver.get_fence_status(device, tasks_for_fence.fence);
                if result == VK_NOT_READY {
                    retired = retired.min(tasks_for_fence.generation_id.saturating_sub(1));
                    break;
                }
                if result == VK_SUCCESS {
                    retired = tasks_for_fence.generation_id.max(retired);
                    continue;
                }
                failed = true;
                break;
            }
            if failed {
                drop(state);
                self.perform_immediate_cleanup(device_queue);
                return;
            }
            state.current_generation = retired;
            while let Some(front) = state.cleanup_tasks.front() {
                if front.generation_id > state.current_generation {
                    break;
                }
                let Some(tasks_for_fence) = state.cleanup_tasks.pop_front() else {
                    break;
                };
                if tasks_for_fence.fence != 0 {
                    driver.destroy_fence(device, tasks_for_fence.fence);
                }
                tasks_to_run.extend(tasks_for_fence.tasks);
            }
        }
        for task in tasks_to_run {
            task(device_queue, false);
        }
    }

    /// `GenerateCleanupFence`: submits an empty batch with a new fence, so that
    /// the pending tasks wait for it. Returns an empty handle if there is nothing
    /// pending or the fence cannot be made.
    pub fn generate_cleanup_fence(&self, device_queue: &VulkanDeviceQueue) -> FenceHandle {
        if self.state.borrow().tasks_pending_fence.is_empty() {
            return FenceHandle::default();
        }
        let fence = match self.get_fence(device_queue) {
            Ok(fence) => fence,
            Err(_) => {
                self.perform_immediate_cleanup(device_queue);
                return FenceHandle::default();
            }
        };
        let result =
            device_queue
                .driver()
                .queue_submit(device_queue.get_vulkan_queue(), &[], fence);
        if result != VK_SUCCESS {
            device_queue
                .driver()
                .destroy_fence(device_queue.get_vulkan_device(), fence);
            self.perform_immediate_cleanup(device_queue);
            return FenceHandle::default();
        }
        self.enqueue_fence(fence)
    }

    /// `CreateExternalCallback`: the pending tasks run when the returned
    /// callback runs, instead of waiting for a fence. Returns `None` if nothing
    /// is pending.
    pub fn create_external_callback(&self) -> Option<ExternalCallback> {
        let mut state = self.state.borrow_mut();
        if state.tasks_pending_fence.is_empty() {
            return None;
        }
        let generation_id = state.next_generation;
        state.next_generation += 1;
        let tasks = std::mem::take(&mut state.tasks_pending_fence);
        state.cleanup_tasks.push_back(TasksForFence {
            fence: 0,
            generation_id,
            tasks,
        });
        Some(ExternalCallback {
            generation_id,
            alive: Arc::downgrade(&self.alive),
        })
    }

    /// `EnqueueSemaphoreCleanupForSubmittedWork`.
    pub fn enqueue_semaphore_cleanup_for_submitted_work(&self, semaphore: VkSemaphore) {
        if semaphore == 0 {
            return;
        }
        self.enqueue_semaphores_cleanup_for_submitted_work(vec![semaphore]);
    }

    /// `EnqueueSemaphoresCleanupForSubmittedWork`.
    pub fn enqueue_semaphores_cleanup_for_submitted_work(&self, semaphores: Vec<VkSemaphore>) {
        if semaphores.is_empty() {
            return;
        }
        self.enqueue_cleanup_task_for_submitted_work(Box::new(move |device_queue, _is_lost| {
            for semaphore in semaphores {
                device_queue
                    .driver()
                    .destroy_semaphore(device_queue.get_vulkan_device(), semaphore);
            }
        }));
    }

    /// `EnqueueImageCleanupForSubmittedWork`.
    pub fn enqueue_image_cleanup_for_submitted_work(&self, image: VkImage, memory: VkDeviceMemory) {
        if image == 0 && memory == 0 {
            return;
        }
        self.enqueue_cleanup_task_for_submitted_work(Box::new(move |device_queue, _is_lost| {
            let device = device_queue.get_vulkan_device();
            if image != 0 {
                device_queue.driver().destroy_image(device, image);
            }
            if memory != 0 {
                device_queue.driver().free_memory(device, memory);
            }
        }));
    }

    /// `EnqueueBufferCleanupForSubmittedWork`.
    pub fn enqueue_buffer_cleanup_for_submitted_work(
        &self,
        buffer: VkBuffer,
        allocation: VmaAllocation,
    ) {
        if buffer == 0 && allocation == 0 {
            return;
        }
        self.enqueue_cleanup_task_for_submitted_work(Box::new(move |device_queue, _is_lost| {
            device_queue.driver().vma_destroy_buffer(
                device_queue.vma_allocator(),
                buffer,
                allocation,
            );
        }));
    }

    /// `EnqueueVulkanObjectCleanupForSubmittedWork`: the object is destroyed
    /// when the submitted work is done.
    pub fn enqueue_vulkan_object_cleanup_for_submitted_work<T: VulkanObject + 'static>(
        &self,
        mut obj: Box<T>,
    ) {
        self.enqueue_cleanup_task_for_submitted_work(Box::new(move |device_queue, _is_lost| {
            obj.destroy(device_queue);
        }));
    }

    /// `PerformImmediateCleanup`: waits for the device to be idle, then runs
    /// all the pending tasks.
    pub fn perform_immediate_cleanup(&self, device_queue: &VulkanDeviceQueue) {
        {
            let state = self.state.borrow();
            if state.cleanup_tasks.is_empty() && state.tasks_pending_fence.is_empty() {
                return;
            }
        }
        let driver = device_queue.driver();
        let device = device_queue.get_vulkan_device();
        // The C++ code aborts on any other result. Here the tasks run as if
        // the device was not lost.
        let result = driver.queue_wait_idle(device_queue.get_vulkan_queue());
        let device_lost = result == VK_ERROR_DEVICE_LOST;
        let mut tasks_to_run = Vec::new();
        {
            let mut state = self.state.borrow_mut();
            state.current_generation = state.next_generation.saturating_sub(1);
            while let Some(tasks_for_fence) = state.cleanup_tasks.pop_front() {
                if tasks_for_fence.fence != 0 {
                    driver.destroy_fence(device, tasks_for_fence.fence);
                }
                tasks_to_run.extend(tasks_for_fence.tasks);
            }
            tasks_to_run.append(&mut state.tasks_pending_fence);
        }
        for task in tasks_to_run {
            task(device_queue, device_lost);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::fake_driver::initialized_queue;
    use crate::vk::{VkFence, VK_SUCCESS as SUCCESS};

    #[test]
    fn basic_fence_usage() {
        let (driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let fence: VkFence = fence_helper.get_fence(&queue).expect("a fence");
        assert_ne!(fence, 0);
        assert_eq!(
            queue
                .driver()
                .queue_submit(queue.get_vulkan_queue(), &[], fence),
            SUCCESS
        );
        let fence_handle = fence_helper.enqueue_fence(fence);
        assert!(fence_helper.wait(&queue, fence_handle, u64::MAX));
        assert!(fence_helper.has_passed(&queue, fence_handle));
        assert!(driver
            .calls()
            .iter()
            .any(|c| c.starts_with("get_fence_status")));
    }

    #[test]
    fn test_basic_callback() {
        let (_driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let cleanup_run = Rc::new(Cell::new(false));
        let flag = cleanup_run.clone();
        fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, _| {
            flag.set(true);
        }));
        let fence_handle = fence_helper.generate_cleanup_fence(&queue);
        assert!(fence_handle.is_valid());
        fence_helper.wait(&queue, fence_handle, u64::MAX);
        assert!(cleanup_run.get());
    }

    #[test]
    fn test_basic_callback_external_submission() {
        let (_driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let cleanup_run = Rc::new(Cell::new(false));
        let flag = cleanup_run.clone();
        fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, _| {
            flag.set(true);
        }));
        let fence = fence_helper.get_fence(&queue).expect("a fence");
        assert_eq!(
            queue
                .driver()
                .queue_submit(queue.get_vulkan_queue(), &[], fence),
            SUCCESS
        );
        let fence_handle = fence_helper.enqueue_fence(fence);
        assert!(fence_handle.is_valid());
        fence_helper.wait(&queue, fence_handle, u64::MAX);
        assert!(cleanup_run.get());
    }

    #[test]
    fn test_multiple_callbacks() {
        let (_driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let cleanups_run = Rc::new(Cell::new(0u32));
        let enqueue = |i: u32| {
            let counter = cleanups_run.clone();
            fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, _| {
                assert_eq!(i, counter.get());
                counter.set(counter.get() + 1);
            }));
        };
        for i in 0..5 {
            enqueue(i);
        }
        let _first = fence_helper.generate_cleanup_fence(&queue);
        for i in 5..10 {
            enqueue(i);
        }
        let fence_handle = fence_helper.generate_cleanup_fence(&queue);
        assert!(fence_handle.is_valid());
        fence_helper.wait(&queue, fence_handle, u64::MAX);
        assert_eq!(cleanups_run.get(), 10);
    }

    #[test]
    fn test_skia_callback() {
        let (_driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let cleanup_run = Rc::new(Cell::new(false));
        let flag = cleanup_run.clone();
        fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, _| {
            flag.set(true);
        }));
        let cleanup_closure = fence_helper.create_external_callback();
        assert!(!cleanup_run.get());
        cleanup_closure.expect("a callback").run(&queue);
        assert!(cleanup_run.get());
    }

    #[test]
    fn skia_callback_before_fences() {
        let (_driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let cleanups_run = Rc::new(Cell::new(0u32));
        let enqueue = |i: u32| {
            let counter = cleanups_run.clone();
            fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, _| {
                assert_eq!(i, counter.get());
                counter.set(counter.get() + 1);
            }));
        };
        for i in 0..5 {
            enqueue(i);
        }
        let cleanup_closure = fence_helper.create_external_callback();
        for i in 5..10 {
            enqueue(i);
        }
        let fence_handle = fence_helper.generate_cleanup_fence(&queue);
        assert!(fence_handle.is_valid());
        assert!(fence_helper.wait(&queue, fence_handle, u64::MAX));
        assert_eq!(cleanups_run.get(), 10);
        // Running the callback now is a no-op.
        cleanup_closure.expect("a callback").run(&queue);
        assert_eq!(cleanups_run.get(), 10);
    }

    #[test]
    fn skia_callback_after_fences() {
        let (driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let cleanups_run = Rc::new(Cell::new(0u32));
        let enqueue = |i: u32| {
            let counter = cleanups_run.clone();
            fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, _| {
                assert_eq!(i, counter.get());
                counter.set(counter.get() + 1);
            }));
        };
        for i in 0..5 {
            enqueue(i);
        }
        let fence_handle = fence_helper.generate_cleanup_fence(&queue);
        assert!(fence_handle.is_valid());
        // vkQueueWaitIdle makes sure that the fence has passed.
        assert_eq!(
            queue.driver().queue_wait_idle(queue.get_vulkan_queue()),
            SUCCESS
        );
        for i in 5..10 {
            enqueue(i);
        }
        let cleanup_closure = fence_helper.create_external_callback();
        cleanup_closure.expect("a callback").run(&queue);
        assert_eq!(cleanups_run.get(), 10);
        assert!(driver
            .calls()
            .iter()
            .any(|c| c.starts_with("queue_wait_idle")));
    }

    #[test]
    fn destroy_runs_pending_tasks_after_waiting_for_idle() {
        let (driver, queue) = initialized_queue();
        let fence_helper = queue.fence_helper().expect("the queue has a fence helper");
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        fence_helper.enqueue_cleanup_task_for_submitted_work(Box::new(move |_, device_lost| {
            assert!(!device_lost);
            flag.set(true);
        }));
        fence_helper.destroy(&queue);
        assert!(ran.get());
        assert!(driver
            .calls()
            .iter()
            .any(|c| c.starts_with("queue_wait_idle")));
    }
}
