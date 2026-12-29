// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/d3d_video_decoder_client.h`: the interface that
//! the D3D video accelerators use to reach the decoder.

use std::sync::Arc;

use media_gpu_s1::codec_picture::CodecPicture;

use crate::d3d_video_decoder_wrapper::D3DVideoDecoderWrapper;

/// `D3DVideoDecoderClient`: exposes the methods that the D3D video accelerators
/// need.
pub trait D3DVideoDecoderClient {
    /// The picture buffers. `D3DPictureBuffer` in C++.
    type PictureBuffer;

    /// The wrapper that the client returns from `get_wrapper`.
    type Wrapper: D3DVideoDecoderWrapper<PictureBuffer = Self::PictureBuffer>;

    /// `GetPicture`: returns a picture buffer, or `None` if there is none.
    fn get_picture(&mut self) -> Option<Arc<Self::PictureBuffer>>;

    /// `UpdateTimestamp`: updates the timestamp of `picture_buffer`.
    fn update_timestamp(&mut self, picture_buffer: &Self::PictureBuffer);

    /// `OutputResult`: outputs the decoded `picture` into `picture_buffer`.
    /// Returns whether this succeeds.
    fn output_result(
        &mut self,
        picture: &CodecPicture,
        picture_buffer: &Self::PictureBuffer,
    ) -> bool;

    /// `GetWrapper`: the wrapper, or `None`. Callers should not keep the result,
    /// since the wrapper may change over time.
    fn get_wrapper(&mut self) -> Option<&mut Self::Wrapper>;
}
