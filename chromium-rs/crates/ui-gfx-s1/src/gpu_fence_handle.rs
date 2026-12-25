// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A GPU fence, held as a file descriptor. This is the Linux and ChromeOS side
//! of `gpu_fence_handle.h`. The bodies of `Clone`, `Release` and
//! `GetAndClearNumberOfClones` are in gpu_fence_handle.cc, which is not in this
//! slice, so they are not ported here.

use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::sync::Arc;

/// A handle to a GPU fence. A null handle holds no fence. The C++ move-only
/// handle is not modeled here.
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
}
