// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/gpu_fence_handle.h` and `gpu_fence_handle.cc`: a GPU fence, held as a
//! file descriptor. This is the Linux and ChromeOS side.

use std::sync::atomic::{AtomicU32, Ordering};

use chromium_base::feature::{Feature, FeatureList};

use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::sync::Arc;

/// `features::kUseSmartRefForGPUFenceHandle`.
pub const USE_SMART_REF_FOR_GPU_FENCE_HANDLE: Feature = Feature {
    name: "UseSmartRefForGPUFenceHandle",
    enabled_by_default: true,
};

static NUM_CLONES_COUNTER: AtomicU32 = AtomicU32::new(0);

/// `PlatformDuplicate`: counts the call, also if it fails.
fn platform_duplicate(fence: &OwnedFd) -> Option<OwnedFd> {
    NUM_CLONES_COUNTER.fetch_add(1, Ordering::SeqCst);
    fence.try_clone().ok()
}

/// A handle to a GPU fence. A null handle holds no fence.
#[derive(Debug, Default)]
pub struct GpuFenceHandle {
    smart_fence: Option<Arc<OwnedFd>>,
}

impl GpuFenceHandle {
    /// True if the handle holds no fence.
    pub fn is_null(&self) -> bool {
        self.smart_fence.is_none()
    }

    /// Takes ownership of `fence`. Any fence the handle held is dropped.
    pub fn adopt(&mut self, fence: OwnedFd) {
        self.smart_fence = Some(Arc::new(fence));
    }

    /// Drops the fence, if any. The handle becomes null.
    pub fn reset(&mut self) {
        self.smart_fence = None;
    }

    /// `Release`: gives the descriptor away, and makes the handle null. Another
    /// descriptor for the same fence is made if a clone still uses this one.
    pub fn release(&mut self) -> Option<OwnedFd> {
        let fence = self.smart_fence.take()?;
        Arc::try_unwrap(fence)
            .or_else(|shared| platform_duplicate(&shared).ok_or(()))
            .ok()
    }

    /// `Clone`: shares the descriptor, or makes another one if the feature
    /// [`USE_SMART_REF_FOR_GPU_FENCE_HANDLE`] is off.
    pub fn clone_handle(&self, features: &FeatureList) -> Self {
        let share = features.is_enabled(&USE_SMART_REF_FOR_GPU_FENCE_HANDLE);
        let smart_fence = self.smart_fence.as_ref().and_then(|fence| {
            if share {
                Some(Arc::clone(fence))
            } else {
                platform_duplicate(fence).map(Arc::new)
            }
        });
        Self { smart_fence }
    }

    /// `GetAndClearNumberOfClones`: how many descriptors were duplicated.
    pub fn get_and_clear_number_of_clones() -> u32 {
        NUM_CLONES_COUNTER.swap(0, Ordering::SeqCst)
    }

    /// The file descriptor of the fence, or `None` for a null handle. The C++
    /// `Peek` returns -1 there, and does not transfer ownership.
    pub fn peek(&self) -> Option<RawFd> {
        self.smart_fence.as_ref().map(|fence| fence.as_raw_fd())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn null_handle_has_no_fence() {
        let handle = GpuFenceHandle::default();
        assert!(handle.is_null());
        assert_eq!(None, handle.peek());
    }

    #[test]
    fn adopt_and_reset() {
        let file = File::open("/dev/null").expect("/dev/null opens");
        let fd: OwnedFd = file.into();
        let raw = fd.as_raw_fd();
        let mut handle = GpuFenceHandle::default();
        handle.adopt(fd);
        assert!(!handle.is_null());
        assert_eq!(Some(raw), handle.peek());
        handle.reset();
        assert!(handle.is_null());
        assert_eq!(None, handle.peek());
    }

    #[test]
    fn clone_and_release() {
        let mut features = FeatureList::default();
        let mut handle = GpuFenceHandle::default();
        assert!(handle.clone_handle(&features).is_null());
        assert!(handle.release().is_none());
        handle.adopt(File::open("/dev/null").expect("/dev/null opens").into());
        let raw = handle.peek();
        GpuFenceHandle::get_and_clear_number_of_clones();

        let mut shared = handle.clone_handle(&features);
        assert_eq!(raw, shared.peek());
        // The other handle still uses the descriptor, so this is a new one.
        let released = shared.release().map(|fd| fd.as_raw_fd());
        assert!(released.is_some() && released != raw && shared.is_null());

        features.set_enabled(&USE_SMART_REF_FOR_GPU_FENCE_HANDLE, false);
        assert_ne!(raw, handle.clone_handle(&features).peek());
        assert_eq!(2, GpuFenceHandle::get_and_clear_number_of_clones());
        assert_eq!(raw, handle.release().map(|fd| fd.as_raw_fd()));
        assert!(handle.is_null());
    }
}
