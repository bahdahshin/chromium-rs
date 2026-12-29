// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/buffer_validation.{h,cc}`.
//!
//! `GetFileSize` takes a file descriptor in C++. Here the descriptor is an
//! `OwnedFd`. The size is read by seeking a duplicate of it. A duplicate shares
//! the file offset with the original, so, as in the C++, the offset is left at
//! the start of the file after a successful call.

use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::os::fd::OwnedFd;

use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

/// `GetFileSizeCBForTesting`: returns the size to use in place of `GetFileSize`.
pub type GetFileSizeCbForTesting<'a> = &'a dyn Fn() -> usize;

/// `GetFileSize(fd, size)`: the size of the file behind `fd`, from its end
/// position. `None` if the descriptor cannot be seeked, or if the size does
/// not fit in `usize`. On success the shared offset is reset to the start.
pub fn get_file_size(fd: &OwnedFd) -> Option<usize> {
    let mut file = File::from(fd.try_clone().ok()?);
    let fd_size = file.seek(SeekFrom::End(0)).ok()?;
    file.seek(SeekFrom::Start(0)).ok()?;
    usize::try_from(fd_size).ok()
}

/// `VerifyGpuMemoryBufferHandle(pixel_format, coded_size, gmb_handle, cb)`.
///
/// `file_size_cb_for_testing`, when given, replaces the size that
/// `GetFileSize` would read from each plane's descriptor.
pub fn verify_gpu_memory_buffer_handle(
    pixel_format: VideoPixelFormat,
    coded_size: &Size,
    gmb_handle: &GpuMemoryBufferHandle,
    file_size_cb_for_testing: Option<GetFileSizeCbForTesting<'_>>,
) -> bool {
    if gmb_handle.r#type != GpuMemoryBufferType::NativePixmap {
        return false;
    }
    if !VideoFrame::is_valid_coded_size(coded_size) {
        return false;
    }
    // YV12 is used by ARC++ on MTK8173. Consider removing it.
    const SUPPORTED_FORMATS: [VideoPixelFormat; 6] = [
        VideoPixelFormat::I420,
        VideoPixelFormat::Yv12,
        VideoPixelFormat::Nv12,
        VideoPixelFormat::P010Le,
        VideoPixelFormat::Argb,
        VideoPixelFormat::Xr30,
    ];
    if !SUPPORTED_FORMATS.contains(&pixel_format) {
        return false;
    }
    let num_planes = VideoFrame::num_planes(pixel_format);
    let Some(native_pixmap_handle) = gmb_handle.native_pixmap_handle() else {
        return false;
    };
    let planes = &native_pixmap_handle.planes;
    if num_planes != planes.len() || num_planes == 0 {
        return false;
    }

    // Strides monotonically decrease.
    for (previous, plane) in planes.iter().zip(planes.iter().skip(1)) {
        if previous.stride < plane.stride {
            return false;
        }
    }

    for (i, plane) in planes.iter().enumerate() {
        let file_size_in_bytes = match file_size_cb_for_testing {
            Some(cb) => cb(),
            None => match plane.fd.as_ref().and_then(get_file_size) {
                Some(size) => size,
                None => return false,
            },
        };

        let plane_height = VideoFrame::rows_of(i, pixel_format, coded_size.height());
        let Some(min_plane_size) = (plane.stride as usize).checked_mul(plane_height) else {
            return false;
        };
        let plane_pixel_width = VideoFrame::row_bytes_for(i, pixel_format, coded_size.width());
        let Ok(min_plane_size) = u64::try_from(min_plane_size) else {
            return false;
        };
        if min_plane_size > plane.size {
            return false;
        }
        if (plane.stride as usize) < plane_pixel_width {
            return false;
        }

        // Check that `offset` + (the size of a plane) on each plane is not
        // larger than `file_size_in_bytes`. This ensures the buffer referred
        // to by `fd` is not read out of bounds.
        let Some(min_buffer_size) = plane.offset.checked_add(plane.size) else {
            return false;
        };
        let Ok(file_size_in_bytes) = u64::try_from(file_size_in_bytes) else {
            return false;
        };
        if min_buffer_size > file_size_in_bytes {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::OwnedFd;
    use ui_gfx_s2::native_pixmap_handle::{NativePixmapHandle, NativePixmapPlane};

    fn dummy_fd() -> OwnedFd {
        OwnedFd::from(File::open("/dev/zero").expect("/dev/zero opens on Linux"))
    }

    fn plane(stride: u32, offset: u64, size: u64) -> NativePixmapPlane {
        NativePixmapPlane::new(stride, offset, size, Some(dummy_fd()))
    }

    fn handle(planes: Vec<NativePixmapPlane>) -> GpuMemoryBufferHandle {
        GpuMemoryBufferHandle::from_native_pixmap(NativePixmapHandle {
            planes,
            ..NativePixmapHandle::default()
        })
    }

    fn i420_planes() -> Vec<NativePixmapPlane> {
        vec![
            plane(50, 0, 2500),
            plane(25, 2500, 625),
            plane(25, 3125, 625),
        ]
    }

    #[test]
    fn verify_gmb_handle_passes() {
        let gmb_handle = handle(i420_planes());
        let buffer_size = 2500 + 2 * 625;
        let size = Size::new(50, 50);
        let cb = move || buffer_size;
        assert!(verify_gpu_memory_buffer_handle(
            VideoPixelFormat::I420,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }

    #[test]
    fn verify_gmb_handle_invalid_type() {
        let mut gmb_handle = GpuMemoryBufferHandle::default();
        gmb_handle.r#type = GpuMemoryBufferType::EmptyBuffer;
        let size = Size::new(50, 50);
        let cb = move || 50 * 50 * 2;
        assert!(!verify_gpu_memory_buffer_handle(
            VideoPixelFormat::I420,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }

    #[test]
    fn verify_gmb_handle_planes_count_matches() {
        // PIXEL_FORMAT_UYVY has only 1 plane. The handle has 3.
        let gmb_handle = handle(i420_planes());
        let buffer_size = 2500 + 2 * 625;
        let size = Size::new(50, 50);
        let cb = move || buffer_size;
        assert!(!verify_gpu_memory_buffer_handle(
            VideoPixelFormat::Uyvy,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }

    #[test]
    fn verify_gmb_handle_strides_monotonically_decrease() {
        // Strides increase. Normal expectation is that they monotonically decrease.
        let gmb_handle = handle(vec![
            plane(50, 0, 2500),
            plane(60, 2500, 1500),
            plane(70, 4000, 1750),
        ]);
        let buffer_size = 2500 + 1500 + 1750;
        let size = Size::new(50, 50);
        let cb = move || buffer_size;
        assert!(!verify_gpu_memory_buffer_handle(
            VideoPixelFormat::I420,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }

    #[test]
    fn verify_gmb_handle_invalid_plane_height() {
        // Make the height greater than the planes'.
        let gmb_handle = handle(i420_planes());
        let buffer_size = 2500 + 2 * 625;
        let size = Size::new(50, 100);
        let cb = move || buffer_size;
        assert!(!verify_gpu_memory_buffer_handle(
            VideoPixelFormat::I420,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }

    #[test]
    fn verify_gmb_handle_invalid_plane_width() {
        // Make the width greater than the planes'.
        let gmb_handle = handle(i420_planes());
        let buffer_size = 2500 + 2 * 625;
        let size = Size::new(100, 50);
        let cb = move || buffer_size;
        assert!(!verify_gpu_memory_buffer_handle(
            VideoPixelFormat::I420,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }

    #[test]
    fn verify_gmb_handle_offset_valid() {
        // Make the file size less than the plane size.
        let gmb_handle = handle(i420_planes());
        let size = Size::new(50, 50);
        let cb = || 2499;
        assert!(!verify_gpu_memory_buffer_handle(
            VideoPixelFormat::I420,
            &size,
            &gmb_handle,
            Some(&cb)
        ));
    }
}
