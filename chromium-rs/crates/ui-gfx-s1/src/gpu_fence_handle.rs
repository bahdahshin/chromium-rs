// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A GPU fence, held as a file descriptor. Cloning, adopting, releasing and
//! peeking are defined in gpu_fence_handle.cc, which is not in this slice.

use std::os::fd::OwnedFd;
use std::sync::Arc;

/// A handle to a GPU fence. A null handle holds no fence. Copies share the
/// fence through `Arc`. The C++ move-only handle is not modeled here.
#[derive(Debug, Default)]
pub struct GpuFenceHandle {
    smart_fence: Option<Arc<OwnedFd>>,
}

impl GpuFenceHandle {
    /// True if the handle holds no fence.
    pub fn is_null(&self) -> bool {
        self.smart_fence.is_none()
    }
}
