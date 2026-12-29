// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::GpuMemoryBufferHandleInfo`: a buffer handle with its usage.
//! From `gpu/ipc/common/gpu_memory_buffer_handle_info.h`.

use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;

/// A GPU memory buffer handle and how the buffer is used.
///
/// The C++ copy constructor and copy assignment clone the handle, so this type
/// implements `Clone` with `clone_handle`.
#[derive(Debug)]
pub struct GpuMemoryBufferHandleInfo {
    pub handle: GpuMemoryBufferHandle,
    pub buffer_usage: BufferUsage,
}

impl Default for GpuMemoryBufferHandleInfo {
    /// `GpuMemoryBufferHandleInfo() = default`. The C++ usage is not set, so
    /// this port uses `BufferUsage::GpuRead`, the first value.
    fn default() -> Self {
        Self {
            handle: GpuMemoryBufferHandle::default(),
            buffer_usage: BufferUsage::GpuRead,
        }
    }
}

impl GpuMemoryBufferHandleInfo {
    /// `GpuMemoryBufferHandleInfo(handle, buffer_usage)`.
    pub fn new(handle: GpuMemoryBufferHandle, buffer_usage: BufferUsage) -> Self {
        Self {
            handle,
            buffer_usage,
        }
    }
}

impl Clone for GpuMemoryBufferHandleInfo {
    /// The copy constructor: the handle is duplicated with `Clone()`.
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone_handle(),
            buffer_usage: self.buffer_usage,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_keeps_usage() {
        let info =
            GpuMemoryBufferHandleInfo::new(GpuMemoryBufferHandle::default(), BufferUsage::Scanout);
        assert_eq!(info.buffer_usage, BufferUsage::Scanout);
    }

    #[test]
    fn clone_keeps_usage_and_handle_type() {
        let info = GpuMemoryBufferHandleInfo::new(
            GpuMemoryBufferHandle::default(),
            BufferUsage::ScanoutCpuReadWrite,
        );
        let copy = info.clone();
        assert_eq!(copy.buffer_usage, BufferUsage::ScanoutCpuReadWrite);
        assert_eq!(copy.handle.r#type, info.handle.r#type);
    }
}
