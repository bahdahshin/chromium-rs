// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/native_pixmap_handle.h`. Only the Linux and ChromeOS fields are
//! here. The Fuchsia fields (`zx::eventpair`, `zx::vmo`, the sysmem
//! buffer collection) are left out.
//!
//! `CloneHandleForIPC` is here as [`clone_handle_for_ipc`], for the Linux
//! fields. `CanFitImageForSizeAndFormat` is declared in the header and defined
//! in `native_pixmap_handle.cc`, which is not in this slice.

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

/// `CloneHandleForIPC`: a copy of `handle` whose file descriptors are
/// duplicated. The clone is empty if a descriptor cannot be duplicated. A plane
/// without a descriptor also gives an empty clone, as `dup` of an invalid
/// descriptor fails in C++.
///
/// The copies are made with `F_DUPFD_CLOEXEC`, which `std` uses, where the C++
/// code uses `dup`.
pub fn clone_handle_for_ipc(handle: &NativePixmapHandle) -> NativePixmapHandle {
    let mut clone = NativePixmapHandle::default();
    for plane in &handle.planes {
        let Some(fd) = plane.fd.as_ref().and_then(|fd| fd.try_clone().ok()) else {
            return NativePixmapHandle::default();
        };
        clone.planes.push(NativePixmapPlane {
            stride: plane.stride,
            offset: plane.offset,
            size: plane.size,
            fd: Some(fd),
        });
    }
    clone.modifier = handle.modifier;
    clone.supports_zero_copy_webgpu_import = handle.supports_zero_copy_webgpu_import;
    clone
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::os::fd::AsRawFd;

    #[test]
    fn clone_duplicates_the_planes() {
        let fd: OwnedFd = File::open("/dev/null").expect("/dev/null opens").into();
        let raw = fd.as_raw_fd();
        let handle = NativePixmapHandle {
            planes: vec![NativePixmapPlane::new(16, 4, 64, Some(fd))],
            modifier: NativePixmapHandle::LINEAR_MODIFIER,
            supports_zero_copy_webgpu_import: true,
        };
        let clone = clone_handle_for_ipc(&handle);
        assert_eq!(1, clone.planes.len());
        let plane = &clone.planes[0];
        assert_eq!((16, 4, 64), (plane.stride, plane.offset, plane.size));
        assert!(plane.fd.as_ref().is_some_and(|fd| fd.as_raw_fd() != raw));
        assert_eq!(NativePixmapHandle::LINEAR_MODIFIER, clone.modifier);
        assert!(clone.supports_zero_copy_webgpu_import);
    }

    #[test]
    fn plane_without_descriptor_gives_an_empty_clone() {
        let handle = NativePixmapHandle {
            planes: vec![NativePixmapPlane::new(1, 0, 1, None)],
            modifier: NativePixmapHandle::LINEAR_MODIFIER,
            supports_zero_copy_webgpu_import: true,
        };
        let clone = clone_handle_for_ipc(&handle);
        assert!(clone.planes.is_empty());
        assert_eq!(NativePixmapHandle::NO_MODIFIER, clone.modifier);
        assert!(!clone.supports_zero_copy_webgpu_import);
    }
}
