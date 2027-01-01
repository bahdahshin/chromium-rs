// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/async_destroy_video_decoder.h`: a video decoder that
//! hands the decoder it wraps to `T::destroy_async` when it is dropped, so that
//! the decoder is torn down later rather than inside the drop.
//!
//! The wrapped decoder is only taken out in `Drop`, so every method finds it.
//! The methods of the C++ code `DCHECK` that it is there; the Rust methods
//! report a failure where it would be missing.

use std::sync::Arc;

use media_base_s2::waiting::WaitingCb;
use media_base_s5::decoder::{Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::audio_decoder::CdmContext;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s8::video_decoder::{DecodeCb, InitCb, OutputCb, VideoDecoder};

/// The C++ static `T::DestroyAsync(std::unique_ptr<T>)` that the wrapper calls
/// from its destructor.
pub trait DestroyAsync: Sized {
    /// Destroys `decoder` later, for example on another task.
    fn destroy_async(decoder: Box<Self>);
}

/// `media::AsyncDestroyVideoDecoder<T>`.
pub struct AsyncDestroyVideoDecoder<T: VideoDecoder + DestroyAsync> {
    wrapped_decoder: Option<Box<T>>,
}

impl<T: VideoDecoder + DestroyAsync> AsyncDestroyVideoDecoder<T> {
    /// Wraps `wrapped_decoder`.
    pub fn new(wrapped_decoder: Box<T>) -> Self {
        Self {
            wrapped_decoder: Some(wrapped_decoder),
        }
    }

    fn wrapped(&self) -> Option<&T> {
        self.wrapped_decoder.as_deref()
    }

    fn wrapped_mut(&mut self) -> Option<&mut T> {
        self.wrapped_decoder.as_deref_mut()
    }
}

impl<T: VideoDecoder + DestroyAsync> Drop for AsyncDestroyVideoDecoder<T> {
    /// `~AsyncDestroyVideoDecoder`: passes the wrapped decoder to
    /// `T::destroy_async`.
    fn drop(&mut self) {
        if let Some(wrapped) = self.wrapped_decoder.take() {
            T::destroy_async(wrapped);
        }
    }
}

impl<T: VideoDecoder + DestroyAsync> Decoder for AsyncDestroyVideoDecoder<T> {
    fn is_platform_decoder(&self) -> bool {
        self.wrapped()
            .is_some_and(|wrapped| wrapped.is_platform_decoder())
    }
}

impl<T: VideoDecoder + DestroyAsync> VideoDecoder for AsyncDestroyVideoDecoder<T> {
    fn get_decoder_type(&self) -> VideoDecoderType {
        self.wrapped().map_or(VideoDecoderType::Unknown, |wrapped| {
            wrapped.get_decoder_type()
        })
    }

    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        low_delay: bool,
        cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        waiting_cb: WaitingCb,
    ) {
        match self.wrapped_mut() {
            Some(wrapped) => wrapped.initialize(
                config,
                low_delay,
                cdm_context,
                init_cb,
                output_cb,
                waiting_cb,
            ),
            None => init_cb(DecoderStatus::from_code(DecoderStatusCodes::Failed)),
        }
    }

    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        match self.wrapped_mut() {
            Some(wrapped) => wrapped.decode(buffer, decode_cb),
            None => decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Failed)),
        }
    }

    fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        match self.wrapped_mut() {
            Some(wrapped) => wrapped.reset(closure),
            None => closure(),
        }
    }

    fn needs_bitstream_conversion(&self) -> bool {
        self.wrapped()
            .is_some_and(|wrapped| wrapped.needs_bitstream_conversion())
    }

    fn can_read_without_stalling(&self) -> bool {
        self.wrapped()
            .is_some_and(|wrapped| wrapped.can_read_without_stalling())
    }

    fn get_max_decode_requests(&self) -> i32 {
        self.wrapped()
            .map_or(1, |wrapped| wrapped.get_max_decode_requests())
    }

    fn frames_hold_external_resources(&self) -> bool {
        self.wrapped()
            .is_some_and(|wrapped| wrapped.frames_hold_external_resources())
    }
}
