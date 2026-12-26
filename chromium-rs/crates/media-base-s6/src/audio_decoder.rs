// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_decoder.h` and `audio_decoder.cc`.
//!
//! [`AudioDecoder`] is the trait for audio decoders. The C++ class has only
//! pure virtual methods, except `NeedsBitstreamConversion`, which has a
//! default.
//!
//! The C++ `CdmContext` is in `media/base/cdm_context.h`, which no crate has.
//! [`CdmContext`] here is a marker that the caller implements. The caller
//! supplies the real context.

use crate::decoder_status::DecoderStatus;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder::{AudioDecoderType, Decoder};
use media_base_s5::decoder_buffer::DecoderBuffer;
use std::rc::Rc;
use std::sync::Arc;

/// Stands in for `media::CdmContext`. See the module documentation.
pub trait CdmContext {}

/// `AudioDecoder::InitCB`. Called with the result of the initialization.
pub type InitCb = Box<dyn FnOnce(DecoderStatus)>;

/// `AudioDecoder::OutputCB`. Called for each decoded audio buffer. Only
/// non-EOS buffers are returned here.
pub type OutputCb = Rc<dyn Fn(Arc<AudioBuffer>)>;

/// `AudioDecoder::DecodeCB`. Called once the decoder has completed decoding a
/// buffer. `Ok` means success. `Aborted` means the decode was aborted, which
/// is not necessarily an error, for example after a reset. Any other code is
/// an error, and the decoder must be reset.
pub type DecodeCb = Box<dyn FnOnce(DecoderStatus)>;

/// The C++ `AudioDecoder`, an interface for audio decoders.
pub trait AudioDecoder: Decoder {
    /// Initializes the decoder with `config`, and calls `init_cb` with the
    /// result.
    ///
    /// `cdm_context` handles encrypted buffers. It may be `None` if the stream
    /// is not encrypted. `output_cb` is called for decoded buffers, see
    /// [`AudioDecoder::decode`]. `waiting_cb` is called when the decoder is
    /// stalled, for example waiting for a decryption key. It may be called at
    /// any time after `initialize`.
    fn initialize(
        &mut self,
        config: &AudioDecoderConfig,
        cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        waiting_cb: WaitingCb,
    );

    /// Requests that `buffer` be decoded. Only one decode may be in flight at a
    /// time. After the buffer is decoded, `decode_cb` is called.
    ///
    /// `output_cb` from `initialize` is called for each decoded buffer, before
    /// or after `decode_cb`. Implementations do not call the callbacks from
    /// within this method.
    ///
    /// An end-of-stream buffer flushes the decoder: `output_cb` is called for
    /// each frame in the queue, and then `decode_cb` is called.
    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb);

    /// Resets the decoder. All pending decodes finish or are aborted before
    /// `closure` is called.
    fn reset(&mut self, closure: Box<dyn FnOnce()>);

    /// Returns true if the decoder needs bitstream conversion before decoding.
    fn needs_bitstream_conversion(&self) -> bool {
        false
    }

    /// Returns the type of the decoder, for statistics recording.
    fn get_decoder_type(&self) -> AudioDecoderType;
}
