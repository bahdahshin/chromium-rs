// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/vp8_picture.h` and `vp8_picture.cc`.
//!
//! `VP8Picture` is a decoded VP8 frame. The C++ subclasses `V4L2VP8Picture`
//! and `VaapiVP8Picture` live in other slices. Here the two downcasts of the
//! base class always answer no, as the C++ base class does.

use media_gpu_s1::codec_picture::CodecPicture;
use net_url_request_s2::video_encode_accelerator::Vp8Metadata;
use std::convert::Infallible;
use std::ops::{Deref, DerefMut};
use vp8_parser::FrameHeader;

/// `media::VP8Picture`. It derefs to the `CodecPicture` base.
#[derive(Debug)]
pub struct VP8Picture {
    codec_picture: CodecPicture,
    /// `frame_hdr`: the header of the frame. The C++ allocates a new one.
    pub frame_hdr: Box<FrameHeader>,
    /// `metadata_for_encoding`: set only by the encoder.
    pub metadata_for_encoding: Option<Vp8Metadata>,
}

impl VP8Picture {
    /// `VP8Picture::VP8Picture()`.
    pub fn new() -> Self {
        Self {
            codec_picture: CodecPicture::default(),
            frame_hdr: Box::new(FrameHeader::default()),
            metadata_for_encoding: None,
        }
    }

    /// `AsV4L2VP8Picture()`. The base class returns nullptr. The subclass in
    /// another slice overrides it, so this is always `None` here.
    pub fn as_v4l2_vp8_picture(&self) -> Option<Infallible> {
        None
    }

    /// `AsVaapiVP8Picture()`. The base class returns nullptr. The subclass in
    /// another slice overrides it, so this is always `None` here.
    pub fn as_vaapi_vp8_picture(&self) -> Option<Infallible> {
        None
    }
}

impl Default for VP8Picture {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for VP8Picture {
    type Target = CodecPicture;

    fn deref(&self) -> &CodecPicture {
        &self.codec_picture
    }
}

impl DerefMut for VP8Picture {
    fn deref_mut(&mut self) -> &mut CodecPicture {
        &mut self.codec_picture
    }
}
