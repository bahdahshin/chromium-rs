// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_frame_layout.h`.
//!
//! The factories (`Create`, `CreateWithStrides`, `CreateWithPlanes`,
//! `CreateMultiPlanar`), `NumPlanes`, `FitsInContiguousBufferOfSize` and the
//! output operator are in `video_frame_layout.cc`, which is not in this
//! slice. They need `VideoFrame` (`media-base-s7`). They are not ported here.
//! [`VideoFrameLayout::from_parts`] is the private constructor of the C++
//! class, for those factories.

use media_base_s1::limits::FFMPEG_BUFFER_ADDRESS_ALIGNMENT;
use media_base_s4::video_types::VideoPixelFormat;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::native_pixmap_handle::NativePixmapHandle;

use crate::color_plane_layout::ColorPlaneLayout;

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

impl VideoFrameLayout {
    /// `VideoFrameLayout::kBufferAddressAlignment`.
    pub const BUFFER_ADDRESS_ALIGNMENT: usize = FFMPEG_BUFFER_ADDRESS_ALIGNMENT as usize;

    /// `VideoFrameLayout::modifier` when none is set: the value of
    /// `gfx::NativePixmapHandle::kNoModifier`.
    pub const NO_MODIFIER: u64 = NativePixmapHandle::NO_MODIFIER;

    /// The private constructor of the C++ class. The factories of
    /// `video_frame_layout.cc` call it.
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
}
