// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_frame_layout.h` and `video_frame_layout.cc`.
//!
//! The factories, `NumPlanes`, `FitsInContiguousBufferOfSize` and the output
//! operator (here [`fmt::Display`]) are all here. The `VideoFrame` helpers that
//! the factories call (`PlaneSizeInSamples`, `Rows` and `RowBytes`) are the
//! trait [`VideoFrameGeometry`]. `VideoFrame` is in `media-base-s7`, which
//! depends on this crate, so this crate cannot name it.

use std::fmt;

use media_base_s1::limits::FFMPEG_BUFFER_ADDRESS_ALIGNMENT;
use media_base_s4::video_types::VideoPixelFormat;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::native_pixmap_handle::NativePixmapHandle;

use crate::color_plane_layout::ColorPlaneLayout;

/// `VideoFrame::kMaxPlanes`.
pub const MAX_PLANES: usize = 4;

/// `BUILDFLAG(IS_CHROMEOS)`. This crate builds the Linux desktop configuration,
/// so the ChromeOS branch of [`VideoFrameLayout::fits_in_contiguous_buffer_of_size`]
/// is not taken there. The branch itself is kept and tested through
/// `fits_in_contiguous_buffer_of_size_for_build`.
const BUILD_IS_CHROMEOS: bool = false;

/// The static helpers of `media::VideoFrame` that the layout code calls.
///
/// `VideoFrame` is in `media-base-s7`, which depends on this crate. The
/// implementation for `VideoFrame` belongs there. The tests of this crate use
/// a fake for the formats they need.
pub trait VideoFrameGeometry {
    /// `VideoFrame::PlaneSizeInSamples`.
    fn plane_size_in_samples(format: VideoPixelFormat, plane: usize, coded_size: &Size) -> Size;

    /// `VideoFrame::Rows`.
    fn rows(plane: usize, format: VideoPixelFormat, height: i32) -> usize;

    /// `VideoFrame::RowBytes`.
    fn row_bytes(plane: usize, format: VideoPixelFormat, width: i32) -> usize;
}

/// `media::VideoFrameLayout`: the format, size, and planes of a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoFrameLayout {
    format: VideoPixelFormat,
    coded_size: Size,
    planes: Vec<ColorPlaneLayout>,
    is_multi_planar: bool,
    buffer_addr_align: usize,
    modifier: u64,
}

/// `VideoFrameLayout::NumPlanes`: the number of planes of a format.
pub fn num_planes_for_format(format: VideoPixelFormat) -> usize {
    use VideoPixelFormat as F;
    match format {
        F::Uyvy
        | F::Yuy2
        | F::Argb
        | F::Bgra
        | F::Xrgb
        | F::Rgb24
        | F::Mjpeg
        | F::Y16
        | F::Abgr
        | F::Xbgr
        | F::Xr30
        | F::Xb30
        | F::Rgbaf16
        | F::Y410
        | F::Y210 => 1,
        F::Nv12 | F::Nv16 | F::Nv21 | F::Nv24 | F::P010Le | F::P210Le | F::P410Le => 2,
        F::I420
        | F::Yv12
        | F::I422
        | F::I444
        | F::Nv12A
        | F::Yuv420P10
        | F::Yuv422P10
        | F::Yuv444P10
        | F::Yuv420P12
        | F::Yuv422P12
        | F::Yuv444P12 => 3,
        F::I420A | F::I422A | F::I444A | F::Yuv420AP10 | F::Yuv422AP10 | F::Yuv444AP10 => 4,
        // The end-of-stream frame has no planes.
        F::Unknown => 0,
    }
}

/// `VideoFrameLayout::CreatePlanes` (anonymous namespace in the C++ file).
fn create_planes<G: VideoFrameGeometry>(
    format: VideoPixelFormat,
    strides: &[usize],
    coded_size: &Size,
) -> Vec<ColorPlaneLayout> {
    let mut offset: usize = 0;
    let mut planes = Vec::with_capacity(strides.len());
    for (i, &stride) in strides.iter().enumerate() {
        // The C++ converts the int height to size_t implicitly.
        let rows = G::plane_size_in_samples(format, i, coded_size).height() as usize;
        let size = stride.wrapping_mul(rows);
        planes.push(ColorPlaneLayout::new(stride, offset, size));
        offset = offset.wrapping_add(size);
    }
    planes
}

impl VideoFrameLayout {
    /// `VideoFrameLayout::kBufferAddressAlignment`.
    pub const BUFFER_ADDRESS_ALIGNMENT: usize = FFMPEG_BUFFER_ADDRESS_ALIGNMENT as usize;

    /// `VideoFrameLayout::modifier` when none is set: the value of
    /// `gfx::NativePixmapHandle::kNoModifier`.
    pub const NO_MODIFIER: u64 = NativePixmapHandle::NO_MODIFIER;

    /// The private constructor of the C++ class. The factories call it.
    pub fn from_parts(
        format: VideoPixelFormat,
        coded_size: Size,
        planes: Vec<ColorPlaneLayout>,
        is_multi_planar: bool,
        buffer_addr_align: usize,
        modifier: u64,
    ) -> Self {
        Self {
            format,
            coded_size,
            planes,
            is_multi_planar,
            buffer_addr_align,
            modifier,
        }
    }

    /// `VideoFrameLayout::Create`: a layout with all planes set to zero.
    pub fn create<G: VideoFrameGeometry>(
        format: VideoPixelFormat,
        coded_size: &Size,
    ) -> Option<Self> {
        Self::create_with_strides::<G>(
            format,
            coded_size,
            vec![0; num_planes_for_format(format)],
            Self::BUFFER_ADDRESS_ALIGNMENT,
            Self::NO_MODIFIER,
        )
    }

    /// `VideoFrameLayout::CreateWithStrides`: offsets are packed one plane
    /// after another, and each size is `stride * rows`.
    pub fn create_with_strides<G: VideoFrameGeometry>(
        format: VideoPixelFormat,
        coded_size: &Size,
        strides: Vec<usize>,
        buffer_addr_align: usize,
        modifier: u64,
    ) -> Option<Self> {
        let planes = create_planes::<G>(format, &strides, coded_size);
        Self::create_with_planes(format, coded_size, planes, buffer_addr_align, modifier)
    }

    /// `VideoFrameLayout::CreateWithPlanes`.
    pub fn create_with_planes(
        format: VideoPixelFormat,
        coded_size: &Size,
        planes: Vec<ColorPlaneLayout>,
        buffer_addr_align: usize,
        modifier: u64,
    ) -> Option<Self> {
        Some(Self::from_parts(
            format,
            *coded_size,
            planes,
            false,
            buffer_addr_align,
            modifier,
        ))
    }

    /// `VideoFrameLayout::CreateMultiPlanar`: the planes are in separate
    /// buffers.
    pub fn create_multi_planar(
        format: VideoPixelFormat,
        coded_size: &Size,
        planes: Vec<ColorPlaneLayout>,
        buffer_addr_align: usize,
        modifier: u64,
    ) -> Option<Self> {
        Some(Self::from_parts(
            format,
            *coded_size,
            planes,
            true,
            buffer_addr_align,
            modifier,
        ))
    }

    /// `VideoFrameLayout::format`.
    pub fn format(&self) -> VideoPixelFormat {
        self.format
    }

    /// `VideoFrameLayout::coded_size`.
    pub fn coded_size(&self) -> &Size {
        &self.coded_size
    }

    /// `VideoFrameLayout::num_planes`.
    pub fn num_planes(&self) -> usize {
        self.planes.len()
    }

    /// `VideoFrameLayout::planes`.
    pub fn planes(&self) -> &[ColorPlaneLayout] {
        &self.planes
    }

    /// `VideoFrameLayout::is_multi_planar`.
    pub fn is_multi_planar(&self) -> bool {
        self.is_multi_planar
    }

    /// `VideoFrameLayout::buffer_addr_align`.
    pub fn buffer_addr_align(&self) -> usize {
        self.buffer_addr_align
    }

    /// `VideoFrameLayout::modifier`.
    pub fn modifier(&self) -> u64 {
        self.modifier
    }

    /// `VideoFrameLayout::FitsInContiguousBufferOfSize`.
    pub fn fits_in_contiguous_buffer_of_size<G: VideoFrameGeometry>(
        &self,
        data_size: usize,
    ) -> bool {
        self.fits_in_contiguous_buffer_of_size_for_build::<G>(data_size, BUILD_IS_CHROMEOS)
    }

    /// [`Self::fits_in_contiguous_buffer_of_size`] with the ChromeOS flag given
    /// by the caller, so that both branches can be tested.
    ///
    /// # Panics
    ///
    /// If the layout has more planes than [`MAX_PLANES`]. The C++ code checks
    /// this with `CHECK_LE`.
    fn fits_in_contiguous_buffer_of_size_for_build<G: VideoFrameGeometry>(
        &self,
        data_size: usize,
        is_chromeos: bool,
    ) -> bool {
        if self.is_multi_planar {
            return false;
        }

        if is_chromeos && self.format == VideoPixelFormat::Mjpeg {
            let plane = match self.planes.as_slice() {
                [plane] => plane,
                _ => return false,
            };
            return match plane.size.checked_add(plane.offset) {
                Some(plane_end) => plane_end <= data_size,
                None => false,
            };
        }

        if self.planes.len() != num_planes_for_format(self.format) {
            return false;
        }

        let num_planes = self.planes.len();
        assert!(num_planes <= MAX_PLANES, "too many planes: {num_planes}");

        // Each plane is checked on its own, so the order of the planes does
        // not change the result. The C++ code sorts the planes by offset first.
        let coded_height = self.coded_size.height();
        let coded_width = self.coded_size.width();
        for (plane_idx, plane) in self.planes.iter().enumerate() {
            if plane.offset > data_size || plane.size > data_size {
                return false;
            }

            // No individual plane should have a size + offset > data_size.
            match plane.size.checked_add(plane.offset) {
                Some(plane_end) if plane_end <= data_size => {}
                _ => return false,
            }

            let rows = G::rows(plane_idx, self.format, coded_height);
            if rows > 0 {
                let row_bytes = G::row_bytes(plane_idx, self.format, coded_width);
                if plane.stride < row_bytes {
                    return false;
                }
                // Offset + stride * (rows - 1) + row_bytes: the furthest byte
                // that can be read while the plane is copied or converted.
                let read_end = plane
                    .stride
                    .checked_mul(rows - 1)
                    .and_then(|end| end.checked_add(row_bytes))
                    .and_then(|end| end.checked_add(plane.offset));
                match read_end {
                    Some(read_end) if read_end <= data_size => {}
                    _ => return false,
                }
            }
        }

        true
    }
}

/// `operator<<` of `VideoFrameLayout`.
impl fmt::Display for VideoFrameLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "VideoFrameLayout(format: {}, coded_size: {}, planes (stride, offset, size): [",
            self.format, self.coded_size
        )?;
        for (i, plane) in self.planes.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{plane}")?;
        }
        write!(
            f,
            "], is_multi_planar: {}, buffer_addr_align: {}, modifier: 0x{:x})",
            u8::from(self.is_multi_planar),
            self.buffer_addr_align,
            self.modifier
        )
    }
}

#[cfg(test)]
#[path = "video_frame_layout_tests.rs"]
mod tests;
