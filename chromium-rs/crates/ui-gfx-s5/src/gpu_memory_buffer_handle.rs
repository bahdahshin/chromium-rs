// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Linux and Ozone parts of `ui/gfx/gpu_memory_buffer_handle.h`
//! and `.cc`.
//!
//! The shared memory region of a buffer is `base::UnsafeSharedMemoryRegion`.
//! That class is not ported, and the mojom type of the same name only holds a
//! mojo handle, so the region is not here: its constructor, `region()`, `Clone`
//! and the move out of the region are not ported. The Windows, Apple and
//! Android parts are not ported either.

use ui_gfx_s2::native_pixmap_handle::NativePixmapHandle;

/// `GpuMemoryBufferType`. The Linux kinds are the empty buffer, the shared
/// memory buffer and the native pixmap, in the C++ order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GpuMemoryBufferType {
    /// No buffer.
    #[default]
    EmptyBuffer = 0,
    /// A buffer in shared memory.
    SharedMemoryBuffer = 1,
    /// A native pixmap, as on Ozone.
    NativePixmap = 2,
}

/// `gfx::GpuMemoryBufferHandle`, for the Linux and Ozone kinds of buffer.
#[derive(Debug, Default)]
pub struct GpuMemoryBufferHandle {
    /// The kind of the buffer. `EmptyBuffer` when there is none.
    pub r#type: GpuMemoryBufferType,
    /// The offset of the buffer in its memory.
    pub offset: u32,
    /// The stride of the buffer.
    pub stride: u32,
    /// The native pixmap, when `r#type` is `NativePixmap`.
    native_pixmap_handle: NativePixmapHandle,
}

impl GpuMemoryBufferHandle {
    /// A handle of a native pixmap. The C++ constructor takes the pixmap by
    /// value, as this one does.
    pub fn from_native_pixmap(native_pixmap_handle: NativePixmapHandle) -> Self {
        Self {
            r#type: GpuMemoryBufferType::NativePixmap,
            offset: 0,
            stride: 0,
            native_pixmap_handle,
        }
    }

    /// Whether the handle has no buffer: `type == EMPTY_BUFFER`.
    pub fn is_null(&self) -> bool {
        self.r#type == GpuMemoryBufferType::EmptyBuffer
    }

    /// The native pixmap of a native pixmap buffer. `None` for any other kind,
    /// where the C++ code CHECKs.
    pub fn native_pixmap_handle(&self) -> Option<&NativePixmapHandle> {
        match self.r#type {
            GpuMemoryBufferType::NativePixmap => Some(&self.native_pixmap_handle),
            _ => None,
        }
    }

    /// Takes the native pixmap out of a native pixmap buffer, and leaves the
    /// handle empty. `None` for any other kind, where the C++ code CHECKs.
    pub fn into_native_pixmap_handle(mut self) -> Option<NativePixmapHandle> {
        if self.r#type != GpuMemoryBufferType::NativePixmap {
            return None;
        }
        self.r#type = GpuMemoryBufferType::EmptyBuffer;
        Some(std::mem::take(&mut self.native_pixmap_handle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_handle_is_null() {
        let handle = GpuMemoryBufferHandle::default();
        assert!(handle.is_null());
        assert_eq!(handle.r#type, GpuMemoryBufferType::EmptyBuffer);
        assert!(handle.native_pixmap_handle().is_none());
    }

    #[test]
    fn native_pixmap_handle_is_not_null() {
        let handle = GpuMemoryBufferHandle::from_native_pixmap(NativePixmapHandle::default());
        assert!(!handle.is_null());
        assert_eq!(handle.r#type, GpuMemoryBufferType::NativePixmap);
        assert!(handle.native_pixmap_handle().is_some());
    }

    #[test]
    fn moving_the_pixmap_out_leaves_the_handle_empty() {
        let handle = GpuMemoryBufferHandle::from_native_pixmap(NativePixmapHandle::default());
        assert!(handle.into_native_pixmap_handle().is_some());
        // An empty handle has no pixmap to move out.
        assert!(GpuMemoryBufferHandle::default()
            .into_native_pixmap_handle()
            .is_none());
    }
}
