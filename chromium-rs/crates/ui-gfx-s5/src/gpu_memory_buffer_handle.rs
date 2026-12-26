// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Linux and Ozone parts of `ui/gfx/gpu_memory_buffer_handle.h`
//! and `.cc`.
//!
//! The shared memory region of a buffer is `base::UnsafeSharedMemoryRegion`,
//! which is [`chromium_base::shared_memory::UnsafeSharedMemoryRegion`]. The
//! Windows, Apple and Android parts are not ported.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use ui_gfx_s2::native_pixmap_handle::{clone_handle_for_ipc, NativePixmapHandle};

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
    /// The shared memory region, when `r#type` is `SharedMemoryBuffer`.
    region: UnsafeSharedMemoryRegion,
}

impl GpuMemoryBufferHandle {
    /// A handle of a shared memory buffer. `None` if `region` is not valid,
    /// where the C++ constructor CHECKs.
    pub fn from_shared_memory_region(region: UnsafeSharedMemoryRegion) -> Option<Self> {
        if !region.is_valid() {
            return None;
        }
        Some(Self {
            r#type: GpuMemoryBufferType::SharedMemoryBuffer,
            offset: 0,
            stride: 0,
            native_pixmap_handle: NativePixmapHandle::default(),
            region,
        })
    }

    /// The shared memory region. `None` for any other kind, where the C++ code
    /// CHECKs.
    pub fn region(&self) -> Option<&UnsafeSharedMemoryRegion> {
        match self.r#type {
            GpuMemoryBufferType::SharedMemoryBuffer => Some(&self.region),
            _ => None,
        }
    }

    /// Takes the shared memory region out of a shared memory buffer, and makes
    /// the handle empty. `None` for any other kind, where the C++ code CHECKs.
    pub fn into_region(mut self) -> Option<UnsafeSharedMemoryRegion> {
        if self.r#type != GpuMemoryBufferType::SharedMemoryBuffer {
            return None;
        }
        self.r#type = GpuMemoryBufferType::EmptyBuffer;
        Some(std::mem::take(&mut self.region))
    }

    /// `GpuMemoryBufferHandle::Clone`: the same buffer, with duplicated file
    /// descriptors. The region is duplicated as `Duplicate()` does.
    pub fn clone_handle(&self) -> Self {
        Self {
            r#type: self.r#type,
            offset: self.offset,
            stride: self.stride,
            native_pixmap_handle: clone_handle_for_ipc(&self.native_pixmap_handle),
            region: self.region.duplicate(),
        }
    }

    /// A handle of a native pixmap. The C++ constructor takes the pixmap by
    /// value, as this one does.
    pub fn from_native_pixmap(native_pixmap_handle: NativePixmapHandle) -> Self {
        Self {
            r#type: GpuMemoryBufferType::NativePixmap,
            offset: 0,
            stride: 0,
            native_pixmap_handle,
            region: UnsafeSharedMemoryRegion::default(),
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
    fn shared_memory_region_needs_a_valid_region() {
        assert!(GpuMemoryBufferHandle::from_shared_memory_region(
            UnsafeSharedMemoryRegion::default()
        )
        .is_none());
    }

    #[test]
    fn region_is_moved_out_and_leaves_the_handle_empty() {
        let fd: std::os::fd::OwnedFd = std::fs::File::open("/dev/null")
            .expect("/dev/null opens")
            .into();
        let region = UnsafeSharedMemoryRegion::new(fd, 16, chromium_base::token::Token::default());
        let handle =
            GpuMemoryBufferHandle::from_shared_memory_region(region).expect("the region is valid");
        assert_eq!(handle.r#type, GpuMemoryBufferType::SharedMemoryBuffer);
        assert!(handle.region().is_some_and(|r| r.is_valid()));
        let cloned = handle.clone_handle();
        assert!(cloned.region().is_some_and(|r| r.is_valid()));
        let region = handle.into_region().expect("it is a shared memory buffer");
        assert_eq!(16, region.size());
        assert!(GpuMemoryBufferHandle::default().into_region().is_none());
    }

    #[test]
    fn clone_keeps_the_kind_and_the_pixmap() {
        let handle = GpuMemoryBufferHandle::from_native_pixmap(NativePixmapHandle::default());
        let cloned = handle.clone_handle();
        assert_eq!(cloned.r#type, GpuMemoryBufferType::NativePixmap);
        assert!(cloned.region().is_none());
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
