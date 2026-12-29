// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decryptor.h` and `.cc`: the interface of a decryptor
//! that decrypts and, optionally, decodes encrypted buffers.

use std::rc::Rc;

use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s7::video_frame::VideoFrame;

/// `Decryptor::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptorStatus {
    /// Decryption successfully completed. Decrypted buffer ready.
    Success,
    /// No key is available to decrypt.
    NoKey,
    /// The decoder needs more data to produce a frame.
    NeedMoreData,
    /// A key is available but an error occurred during decryption.
    Error,
}

/// `Decryptor::GetStatusName`: the name of a status, as used in logs.
pub fn decryptor_status_name(status: DecryptorStatus) -> &'static str {
    match status {
        DecryptorStatus::Success => "success",
        DecryptorStatus::NoKey => "no_key",
        DecryptorStatus::NeedMoreData => "need_more_data",
        DecryptorStatus::Error => "error",
    }
}

/// `Decryptor::StreamType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamType {
    Audio,
    Video,
}

/// `Decryptor::kStatusMax`: the last status.
pub const STATUS_MAX: DecryptorStatus = DecryptorStatus::Error;

/// `Decryptor::kStreamTypeMax`: the last stream type.
pub const STREAM_TYPE_MAX: StreamType = StreamType::Video;

/// `Decryptor::DecryptCB`. The decrypted buffer is `None` unless the status is
/// `Success`. Its metadata (timestamp, duration, is_key_frame, side data) is
/// copied from the encrypted buffer.
pub type DecryptCb = Box<dyn FnOnce(DecryptorStatus, Option<Rc<DecoderBuffer>>)>;

/// `Decryptor::DecoderInitCB`: `true` when the initialization succeeded.
pub type DecoderInitCb = Box<dyn FnOnce(bool)>;

/// `Decryptor::AudioFrames`: the decoded buffers of one input. The C++ uses a
/// `std::list`.
pub type AudioFrames = Vec<Rc<AudioBuffer>>;

/// `Decryptor::AudioDecodeCB`.
pub type AudioDecodeCb = Box<dyn FnOnce(DecryptorStatus, AudioFrames)>;

/// `Decryptor::VideoDecodeCB`.
pub type VideoDecodeCb = Box<dyn FnOnce(DecryptorStatus, Option<Rc<VideoFrame>>)>;

/// `Decryptor`: decrypts buffers, and may also decode them.
pub trait Decryptor {
    /// `Decryptor::Decrypt`: decrypts `encrypted` and reports the status and
    /// the decrypted buffer to `decrypt_cb`. Only one `DecryptCb` may be
    /// pending for a given stream type.
    fn decrypt(
        &mut self,
        stream_type: StreamType,
        encrypted: Rc<DecoderBuffer>,
        decrypt_cb: DecryptCb,
    );

    /// `Decryptor::CancelDecrypt`: cancels the scheduled decryption for
    /// `stream_type` and fires the pending `DecryptCb` with `Success` and no
    /// buffer.
    fn cancel_decrypt(&mut self, stream_type: StreamType);

    /// `Decryptor::InitializeAudioDecoder`.
    fn initialize_audio_decoder(&mut self, config: &AudioDecoderConfig, init_cb: DecoderInitCb);

    /// `Decryptor::InitializeVideoDecoder`.
    fn initialize_video_decoder(&mut self, config: &VideoDecoderConfig, init_cb: DecoderInitCb);

    /// `Decryptor::DecryptAndDecodeAudio`. At end of stream, this is called
    /// repeatedly with an end-of-stream buffer until no buffer is produced.
    fn decrypt_and_decode_audio(
        &mut self,
        encrypted: Rc<DecoderBuffer>,
        audio_decode_cb: AudioDecodeCb,
    );

    /// `Decryptor::DecryptAndDecodeVideo`. See `decrypt_and_decode_audio()`.
    fn decrypt_and_decode_video(
        &mut self,
        encrypted: Rc<DecoderBuffer>,
        video_decode_cb: VideoDecodeCb,
    );

    /// `Decryptor::ResetDecoder`: resets the decoder to an initialized, clean
    /// state. Cancels the scheduled operations, and fires any pending decode
    /// callback with `Error` and no frame.
    fn reset_decoder(&mut self, stream_type: StreamType);

    /// `Decryptor::DeinitializeDecoder`: releases the decoder, cancels the
    /// scheduled work, and fires the pending callbacks: the init callback with
    /// `false`, and the decode callbacks with `Error`. The decoder can be
    /// initialized again afterwards.
    fn deinitialize_decoder(&mut self, stream_type: StreamType);

    /// `Decryptor::CanAlwaysDecrypt`: whether the decryptor supports
    /// decrypt-only operation. False by default.
    fn can_always_decrypt(&mut self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_names() {
        assert_eq!(decryptor_status_name(DecryptorStatus::Success), "success");
        assert_eq!(decryptor_status_name(DecryptorStatus::NoKey), "no_key");
        assert_eq!(
            decryptor_status_name(DecryptorStatus::NeedMoreData),
            "need_more_data"
        );
        assert_eq!(decryptor_status_name(DecryptorStatus::Error), "error");
    }
}
