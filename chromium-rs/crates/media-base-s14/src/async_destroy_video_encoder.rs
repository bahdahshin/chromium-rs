// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/async_destroy_video_encoder.h`.
//!
//! A video encoder that hands the encoder it wraps to `DestroyAsync` when it
//! is dropped, instead of destroying it on the current thread.

use std::rc::Rc;

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_encoder::{
    EncodeOptions, EncoderInfoCb, EncoderStatusCb, Options, OutputCb, VideoEncoder,
    VideoEncoderBase,
};

/// The static part of the C++ contract: how a wrapped encoder is destroyed
/// asynchronously. The C++ calls `T::DestroyAsync`.
pub trait DestroyAsync: Sized {
    /// Destroys `encoder` asynchronously.
    fn destroy_async(encoder: Box<Self>);
}

/// Wraps an encoder and destroys it asynchronously. See the module
/// documentation.
pub struct AsyncDestroyVideoEncoder<T: VideoEncoder + DestroyAsync> {
    base: VideoEncoderBase,
    // `None` only while `drop` hands the encoder over.
    wrapped_encoder: Option<Box<T>>,
}

impl<T: VideoEncoder + DestroyAsync> AsyncDestroyVideoEncoder<T> {
    /// Wraps `wrapped_encoder`.
    pub fn new(wrapped_encoder: Box<T>) -> Self {
        Self {
            base: VideoEncoderBase::new(),
            wrapped_encoder: Some(wrapped_encoder),
        }
    }

    fn wrapped(&mut self) -> Option<&mut T> {
        self.wrapped_encoder.as_deref_mut()
    }
}

impl<T: VideoEncoder + DestroyAsync> Drop for AsyncDestroyVideoEncoder<T> {
    fn drop(&mut self) {
        if let Some(wrapped) = self.wrapped_encoder.take() {
            T::destroy_async(wrapped);
        }
    }
}

impl<T> VideoEncoder for AsyncDestroyVideoEncoder<T>
where
    T: VideoEncoder + DestroyAsync,
{
    type EncoderInfo = T::EncoderInfo;

    fn base(&self) -> &VideoEncoderBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut VideoEncoderBase {
        &mut self.base
    }

    fn initialize(
        &mut self,
        profile: VideoCodecProfile,
        options: &Options,
        info_cb: EncoderInfoCb<Self::EncoderInfo>,
        output_cb: OutputCb,
        done_cb: EncoderStatusCb,
    ) {
        if let Some(wrapped) = self.wrapped() {
            wrapped.initialize(profile, options, info_cb, output_cb, done_cb);
        }
    }

    fn encode(&mut self, frame: Rc<VideoFrame>, options: &EncodeOptions, done_cb: EncoderStatusCb) {
        if let Some(wrapped) = self.wrapped() {
            wrapped.encode(frame, options, done_cb);
        }
    }

    fn change_options(&mut self, options: &Options, output_cb: OutputCb, done_cb: EncoderStatusCb) {
        if let Some(wrapped) = self.wrapped() {
            wrapped.change_options(options, output_cb, done_cb);
        }
    }

    fn flush(&mut self, done_cb: EncoderStatusCb) {
        if let Some(wrapped) = self.wrapped() {
            wrapped.flush(done_cb);
        }
    }
}
