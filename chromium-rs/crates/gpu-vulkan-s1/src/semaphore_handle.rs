// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/semaphore_handle.h` and `.cc`, for Linux and ChromeOS.

use std::os::fd::OwnedFd;

use crate::vk::{
    VkExternalSemaphoreHandleTypeFlagBits, VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR,
};
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;

/// `SemaphoreHandle::PlatformHandle` on POSIX: `base::ScopedFD`. An empty
/// `Option` is an invalid handle.
pub type PlatformHandle = Option<OwnedFd>;

/// A semaphore that is shared with Vulkan through a platform handle.
#[derive(Debug, Default)]
pub struct SemaphoreHandle {
    type_: VkExternalSemaphoreHandleTypeFlagBits,
    handle: PlatformHandle,
}

impl SemaphoreHandle {
    /// Holds `handle` of the given type.
    pub fn new(type_: VkExternalSemaphoreHandleTypeFlagBits, handle: PlatformHandle) -> Self {
        let mut semaphore = Self::default();
        semaphore.init(type_, handle);
        semaphore
    }

    /// Sets the type and the platform handle.
    fn init(&mut self, type_: VkExternalSemaphoreHandleTypeFlagBits, handle: PlatformHandle) {
        self.type_ = type_;
        self.handle = handle;
    }

    /// The external handle type.
    pub fn vk_handle_type(&self) -> VkExternalSemaphoreHandleTypeFlagBits {
        self.type_
    }

    /// True if the handle holds a platform handle.
    pub fn is_valid(&self) -> bool {
        self.handle.is_some()
    }

    /// Moves the platform handle out. The semaphore handle becomes invalid.
    pub fn take_handle(&mut self) -> PlatformHandle {
        self.handle.take()
    }

    /// The `SemaphoreHandle(gfx::GpuFenceHandle)` constructor, for Linux: the
    /// fence's file descriptor becomes a sync file descriptor handle.
    pub fn from_gpu_fence_handle(mut fence_handle: GpuFenceHandle) -> Self {
        Self::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR,
            fence_handle.release(),
        )
    }

    /// Converts the handle to a GPU fence. Only a sync file descriptor can be
    /// converted. Other types leave the fence null.
    pub fn to_gpu_fence_handle(mut self) -> GpuFenceHandle {
        let mut fence_handle = GpuFenceHandle::default();
        if self.type_ == VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR {
            if let Some(fd) = self.take_handle() {
                fence_handle.adopt(fd);
            }
        }
        fence_handle
    }

    /// A new semaphore handle for the same file. An invalid handle gives an
    /// invalid handle. If the duplication fails, the copy is invalid too.
    pub fn duplicate(&self) -> SemaphoreHandle {
        if !self.is_valid() {
            return SemaphoreHandle::default();
        }
        SemaphoreHandle {
            type_: self.type_,
            handle: self.handle.as_ref().and_then(|fd| fd.try_clone().ok()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk::VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT;
    use std::fs::File;

    fn descriptor() -> OwnedFd {
        let file = File::open("/dev/null").expect("/dev/null opens");
        file.into()
    }

    #[test]
    fn default_handle_is_invalid() {
        let handle = SemaphoreHandle::default();
        assert!(!handle.is_valid());
        assert_eq!(0, handle.vk_handle_type());
    }

    #[test]
    fn take_handle_leaves_the_semaphore_invalid() {
        let mut handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            Some(descriptor()),
        );
        assert!(handle.is_valid());
        assert_eq!(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            handle.vk_handle_type()
        );
        assert!(handle.take_handle().is_some());
        assert!(!handle.is_valid());
        assert!(handle.take_handle().is_none());
    }

    #[test]
    fn duplicate_of_invalid_handle_is_invalid() {
        let handle = SemaphoreHandle::default();
        assert!(!handle.duplicate().is_valid());
    }

    #[test]
    fn duplicate_keeps_the_type_and_is_valid() {
        let handle = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            Some(descriptor()),
        );
        let copy = handle.duplicate();
        assert!(copy.is_valid());
        assert_eq!(handle.vk_handle_type(), copy.vk_handle_type());
        assert!(handle.is_valid());
    }

    #[test]
    fn only_sync_fd_converts_to_a_fence() {
        let not_sync = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT,
            Some(descriptor()),
        );
        assert!(not_sync.to_gpu_fence_handle().is_null());

        let sync = SemaphoreHandle::new(
            VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT_KHR,
            Some(descriptor()),
        );
        assert!(!sync.to_gpu_fence_handle().is_null());
    }
}
