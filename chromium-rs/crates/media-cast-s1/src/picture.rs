// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/picture.{h,cc}`.

use ui_gfx_s2::geometry::rect::Rect;

/// `media::PictureBuffer`: a buffer that the client gave to the decoder, with
/// the id that the client chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureBuffer {
    id: i32,
}

impl PictureBuffer {
    /// `PictureBuffer::PictureBuffer(int32_t id)`.
    pub fn new(id: i32) -> Self {
        Self { id }
    }

    /// `PictureBuffer::id`: the client-specified id of the buffer.
    pub fn id(&self) -> i32 {
        self.id
    }
}

/// `media::Picture`: a decoded frame that is contained in a picture buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    picture_buffer_id: i32,
    bitstream_buffer_id: i32,
    visible_rect: Rect,
}

impl Picture {
    /// `Picture::Picture(picture_buffer_id, bitstream_buffer_id, visible_rect)`.
    pub fn new(picture_buffer_id: i32, bitstream_buffer_id: i32, visible_rect: Rect) -> Self {
        Self {
            picture_buffer_id,
            bitstream_buffer_id,
            visible_rect,
        }
    }

    /// `Picture::picture_buffer_id`: the id of the picture buffer where this
    /// picture is contained.
    pub fn picture_buffer_id(&self) -> i32 {
        self.picture_buffer_id
    }

    /// `Picture::bitstream_buffer_id`: the id of the bitstream buffer from which
    /// this frame was decoded.
    pub fn bitstream_buffer_id(&self) -> i32 {
        self.bitstream_buffer_id
    }

    /// `Picture::visible_rect`: the visible part of the picture in its buffer.
    pub fn visible_rect(&self) -> Rect {
        self.visible_rect
    }
}
