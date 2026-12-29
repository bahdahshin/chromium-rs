// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/passthrough_dts_audio_decoder.h` and
//! `passthrough_dts_audio_decoder.cc`.
//!
//! `PassthroughDTSAudioDecoder` does not decode DTS audio. Each DTS frame is
//! wrapped in an IEC 61937 frame, which an HDMI or S/PDIF sink decodes.
//!
//! The C++ decoder posts all its callbacks to the task runner that it is
//! given, so no locks are needed. This port does the same with
//! `TaskQueue::post`. The C++ `BindPostTaskToCurrentDefault` posts to the
//! sequence of the caller, which is that task runner, as the class comment
//! says.

use chromium_base::task::TaskQueue;
use media_base_s1::channel_layout::ChannelLayout;
use media_base_s1::sample_format::SampleFormat;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferSpec};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder::{AudioDecoderType, Decoder};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::audio_decoder::{AudioDecoder, CdmContext, DecodeCb, InitCb, OutputCb};
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_formats_s4::dts_util::{get_dts_samples_per_frame, wrap_dts_with_iec61937};
use std::rc::Rc;
use std::sync::Arc;

/// `media::PassthroughDTSAudioDecoder`.
pub struct PassthroughDTSAudioDecoder {
    task_runner: Rc<TaskQueue>,
    output_cb: Option<OutputCb>,
    config: AudioDecoderConfig,
    // The C++ keeps a clone of the log, which this decoder never reads.
    _media_log: Option<MediaLog>,
}

impl PassthroughDTSAudioDecoder {
    /// `PassthroughDTSAudioDecoder(task_runner, media_log)`.
    ///
    /// `media_log` is cloned, as `MediaLog::CloneSafely` does.
    pub fn new(task_runner: Rc<TaskQueue>, media_log: Option<&MediaLog>) -> Self {
        Self {
            task_runner,
            output_cb: None,
            config: AudioDecoderConfig::default(),
            _media_log: MediaLog::clone_safely(media_log),
        }
    }

    /// `BindPostTaskToCurrentDefault()`: a callback that runs as a task on the
    /// task runner.
    fn bind_post<F>(&self, cb: F) -> Box<dyn FnOnce(DecoderStatus)>
    where
        F: FnOnce(DecoderStatus) + 'static,
    {
        let task_runner = Rc::clone(&self.task_runner);
        Box::new(move |status| {
            task_runner.post(move || cb(status));
        })
    }

    /// `ProcessBuffer()`. Processes an unencrypted buffer that holds a DTS
    /// audio frame.
    fn process_buffer(&mut self, buffer: &DecoderBuffer, decode_cb: DecodeCb) {
        // Report a buffer without timestamps (http://crbug.com/49709). Some
        // damaged files also cause this.
        if !buffer.end_of_stream() && buffer.timestamp() == NO_TIMESTAMP {
            decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Failed));
            return;
        }

        self.encapsulate_frame(buffer);
        decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }

    /// `EncapsulateFrame()`. Wraps a DTS audio frame in IEC 61937.
    fn encapsulate_frame(&mut self, buffer: &DecoderBuffer) {
        if self.config.target_output_sample_format() != SampleFormat::Dts {
            return;
        }

        let codec = self.config.codec();
        let samples_per_frame = get_dts_samples_per_frame(codec);
        // A value of zero means the codec has no DTS frame size. A negative
        // value is not possible for the frame count of a valid codec.
        let samples_per_frame_usize = usize::try_from(samples_per_frame).unwrap_or(0);
        let dts_frame_size = 2 * 2 * samples_per_frame_usize;
        let mut output_buffer = vec![0u8; dts_frame_size];

        // Encapsulate a compressed DTS frame per IEC 61937.
        let _wrapped_size =
            wrap_dts_with_iec61937(buffer.first(buffer.size()), &mut output_buffer, codec);

        let spec = AudioBufferSpec {
            sample_format: SampleFormat::IecDts,
            channel_layout: ChannelLayout::Mono,
            channel_count: 1,
            sample_rate: self.config.samples_per_second(),
            frame_count: samples_per_frame,
        };
        // The output type is `Arc` as in `media-base-s6`, which the
        // `OutputCb` signature fixes. The lint is allowed for that reason.
        #[allow(clippy::arc_with_non_send_sync)]
        let output = Arc::new(AudioBuffer::copy_bitstream_from(
            spec,
            &output_buffer,
            buffer.timestamp(),
            None,
        ));
        if let Some(output_cb) = &self.output_cb {
            output_cb(output);
        }
    }
}

impl Decoder for PassthroughDTSAudioDecoder {}

impl AudioDecoder for PassthroughDTSAudioDecoder {
    /// `GetDecoderType()`.
    fn get_decoder_type(&self) -> AudioDecoderType {
        AudioDecoderType::PassthroughDTS
    }

    /// `Initialize()`. The C++ `CdmContext` and `WaitingCB` are not used.
    fn initialize(
        &mut self,
        config: &AudioDecoderConfig,
        _cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        debug_assert!(config.is_valid_config());
        let bound_init_cb = self.bind_post(init_cb);

        if config.is_encrypted() {
            bound_init_cb(DecoderStatus::from_code_with_message(
                DecoderStatusCodes::UnsupportedEncryptionMode,
                "PassthroughDTSAudioDecoder does not support encrypted content",
            ));
            return;
        }

        if config.target_output_sample_format() != SampleFormat::Dts {
            bound_init_cb(DecoderStatus::from_code_with_message(
                DecoderStatusCodes::UnsupportedConfig,
                "PassthroughDTSAudioDecoder does not support codec",
            ));
            return;
        }

        // Success.
        self.config = config.clone();
        let task_runner = Rc::clone(&self.task_runner);
        self.output_cb = Some(Rc::new(move |buffer: Arc<AudioBuffer>| {
            let output_cb = Rc::clone(&output_cb);
            task_runner.post(move || output_cb(buffer));
        }));
        bound_init_cb(DecoderStatus::default());
    }

    /// `Decode()`. An end-of-stream buffer is answered with OK.
    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        let decode_cb_bound = self.bind_post(decode_cb);
        if buffer.end_of_stream() {
            decode_cb_bound(DecoderStatus::from_code(DecoderStatusCodes::Ok));
            return;
        }
        self.process_buffer(&buffer, decode_cb_bound);
    }

    /// `Reset()`. The closure runs as a task on the task runner.
    fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        self.task_runner.post(closure);
    }
}
