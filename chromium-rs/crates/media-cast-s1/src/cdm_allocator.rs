// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cdm/cdm_allocator.{h,cc}`.
//!
//! The C++ `cdm::Buffer` and `VideoFrameImpl` are not in any crate, so the
//! trait takes them as associated types. The C++ caller calls `Destroy()` on
//! the buffer; here the buffer is dropped.

use std::rc::Rc;

/// `media::CdmAllocator`: creates the buffers and the video frames that a CDM
/// needs.
pub trait CdmAllocator {
    /// `cdm::Buffer`: a buffer with at least the requested capacity.
    type Buffer;
    /// `VideoFrameImpl`: a video frame of the CDM.
    type VideoFrame;

    /// `CdmAllocator::CreateCdmBuffer`: a buffer with at least `capacity` bytes.
    /// The caller owns it until it is dropped.
    fn create_cdm_buffer(&mut self, capacity: usize) -> Self::Buffer;

    /// `CdmAllocator::CreateCdmVideoFrame`: a new video frame.
    fn create_cdm_video_frame(&mut self) -> Box<Self::VideoFrame>;
}

/// `media::CdmAllocator::CreationCB`: creates the allocator for a created CDM.
pub type CreationCb<B, F> = Rc<dyn Fn() -> Box<dyn CdmAllocator<Buffer = B, VideoFrame = F>>>;
