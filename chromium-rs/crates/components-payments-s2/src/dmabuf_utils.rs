// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/chromeos_camera/dmabuf_utils.{h,cc}`.
//!
//! `ConstructVideoFrame` takes the file descriptors of the planes from the
//! Mojo message. A Mojo handle is a number here, so the conversion from a
//! handle to its file descriptor is the trait [`PlatformHandleSource`], which
//! the caller supplies.
//!
//! The `DLOG` and `PLOG` messages of the C++ are not written.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::Handle;
use chromium_mojom::components::chromeos_camera::common::dmabuf::DmaBufPlane;
use components_optimization_guide_s15::buffer_validation::{
    get_file_size, verify_gpu_memory_buffer_handle,
};
use media_base_s3::color_plane_layout::ColorPlaneLayout;
use media_base_s3::video_frame_layout::VideoFrameLayout;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::native_pixmap_handle::{NativePixmapHandle, NativePixmapPlane};
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;

/// Turns the Mojo handle of a DMA buf plane into its file descriptor.
pub trait PlatformHandleSource {
    /// `mojo::PlatformHandle::is_valid()` followed by `TakeFD()`. Returns `None`
    /// when the handle is not valid. The handle is consumed, as the C++ moves it.
    fn take_fd(&mut self, handle: &Handle) -> Option<std::os::fd::OwnedFd>;
}

/// `chromeos_camera::VerifyMjpegBufferHandle`: the checks for a buffer of
/// MJPEG data, which is not checked by the generic validation.
pub fn verify_mjpeg_buffer_handle(gmb_handle: &GpuMemoryBufferHandle) -> bool {
    let Some(native) = gmb_handle.native_pixmap_handle() else {
        return false;
    };
    let Some(plane) = native.planes.first() else {
        return false;
    };
    if plane.offset != 0 {
        return false;
    }

    // For MJPEG, we expect the byte size to be at least as large as the stride
    // (see b/142105578).
    if u64::from(plane.stride) > plane.size {
        return false;
    }

    // The size of the dma-buf is the end of the file. `get_file_size` also
    // resets the file offset to the start, as the C++ does.
    let Some(fd) = plane.fd.as_ref() else {
        return false;
    };
    let Some(data_size) = get_file_size(fd) else {
        return false;
    };

    // The size must be at least the size of the plane.
    if (data_size as u64) < plane.size {
        return false;
    }
    true
}

/// `chromeos_camera::ConstructVideoFrame`. Takes the planes and makes a
/// `VideoFrame` of the dma-bufs. Returns `None` when a plane is not valid, the
/// number of planes does not match the format, or the layout is not valid.
///
/// `modifier` is the `NativePixmapHandle::kNoModifier` value by default in the
/// C++; the caller passes it.
pub fn construct_video_frame(
    dma_buf_planes: Vec<DmaBufPlane>,
    pixel_format: VideoPixelFormat,
    coded_size: Size,
    modifier: u64,
    handles: &mut dyn PlatformHandleSource,
) -> Option<Rc<VideoFrame>> {
    let num_planes = VideoFrame::num_planes(pixel_format);
    if num_planes != dma_buf_planes.len() {
        return None;
    }
    if coded_size.is_empty() {
        return None;
    }

    let visible_rect = Rect::from_size(coded_size);

    let mut native_pixmap_handle = NativePixmapHandle {
        planes: (0..num_planes)
            .map(|_| NativePixmapPlane::default())
            .collect(),
        modifier,
        ..NativePixmapHandle::default()
    };
    for (i, plane) in dma_buf_planes.iter().enumerate() {
        let fd = handles.take_fd(&plane.fd_handle)?;
        let stride = u32::try_from(plane.stride)
            .ok()
            .filter(|&stride| stride > 0)?;
        *native_pixmap_handle.planes.get_mut(i)? = NativePixmapPlane::new(
            stride,
            u64::from(plane.offset),
            u64::from(plane.size),
            Some(fd),
        );
    }

    // The handle is moved into a GpuMemoryBufferHandle only so that it can be
    // verified, and then taken out again.
    let gmb_handle = GpuMemoryBufferHandle::from_native_pixmap(native_pixmap_handle);
    if pixel_format == VideoPixelFormat::Mjpeg {
        if !verify_mjpeg_buffer_handle(&gmb_handle) {
            return None;
        }
    } else if !verify_gpu_memory_buffer_handle(pixel_format, &coded_size, &gmb_handle, None) {
        return None;
    }
    let mut native_pixmap_handle = gmb_handle.into_native_pixmap_handle()?;

    let mut dma_buf_fds = Vec::with_capacity(num_planes);
    let mut planes = Vec::with_capacity(num_planes);
    for (i, plane) in dma_buf_planes.iter().enumerate() {
        let native_plane = native_pixmap_handle.planes.get_mut(i)?;
        dma_buf_fds.push(native_plane.fd.take()?);
        planes.push(ColorPlaneLayout::new(
            usize::try_from(plane.stride).ok()?,
            usize::try_from(plane.offset).ok()?,
            usize::try_from(plane.size).ok()?,
        ));
    }

    let layout = VideoFrameLayout::create_with_planes(
        pixel_format,
        &coded_size,
        planes,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        modifier,
    )?;

    VideoFrame::wrap_external_dmabufs(
        &layout,
        &visible_rect,
        &coded_size,
        dma_buf_fds,
        TimeDelta::ZERO,
    )
}
