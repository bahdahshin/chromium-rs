// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/native_pixmap_handle.h`. Only the Linux and ChromeOS fields are
//! here. The Fuchsia fields (`zx::eventpair`, `zx::vmo`, the sysmem
//! buffer collection) are left out.
//!
//! `CloneHandleForIPC` and `CanFitImageForSizeAndFormat` are declared in the
//! header and defined in `native_pixmap_handle.cc`, which is not in this
//! slice.

use std::os::fd::OwnedFd;

/// Plane metadata for one plane of a GBM buffer.
#[derive(Debug, Default)]
pub struct NativePixmapPlane {
    /// The stride in bytes, for a memory mapping.
    pub stride: u32,
    /// The offset in bytes, for a memory mapping.
    pub offset: u64,
    /// The size of the plane in bytes.
    pub size: u64,
    /// The file descriptor of the memory object, usually a dma-buf.
    pub fd: Option<OwnedFd>,
}

impl NativePixmapPlane {
    /// `NativePixmapPlane(stride, offset, size, fd)`.
    pub fn new(stride: u32, offset: u64, size: u64, fd: Option<OwnedFd>) -> Self {
        NativePixmapPlane {
            stride,
            offset,
            size,
            fd,
        }
    }
}

/// The handle of a native pixmap, which can be sent over IPC.
#[derive(Debug)]
pub struct NativePixmapHandle {
    pub planes: Vec<NativePixmapPlane>,
    /// The modifier. It is `kNoModifier` when the layout is sent out of band.
    pub modifier: u64,
    /// Whether WebGPU can import the handle directly.
    pub supports_zero_copy_webgpu_import: bool,
}

impl NativePixmapHandle {
    /// This is the same value as `DRM_FORMAT_MOD_INVALID`, which is not a
    /// valid modifier. It says that the layout is sent out of band.
    pub const NO_MODIFIER: u64 = 0x00ff_ffff_ffff_ffff;

    /// The linear layout.
    pub const LINEAR_MODIFIER: u64 = 0x0;
}

impl Default for NativePixmapHandle {
    fn default() -> Self {
        NativePixmapHandle {
            planes: Vec::new(),
            modifier: Self::NO_MODIFIER,
            supports_zero_copy_webgpu_import: false,
        }
    }
}
