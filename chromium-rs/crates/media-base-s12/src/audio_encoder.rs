// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_encoder.h` and `audio_encoder.cc`: the interface
//! of the audio encoders, and the state that they share.
//!
//! The C++ base class binds its callbacks to the current task runner with
//! `base::BindPostTaskToCurrentDefault`. Here the base keeps a clone of the
//! [`TaskQueue`] it is given, and posts the callbacks to it. The sequence checks
//! of the C++ code are left out.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s5::encoder_status::EncoderStatus;

/// `media::EncodedAudioBuffer`: encoded audio, with its timestamp and duration.
#[derive(Debug, Clone)]
pub struct EncodedAudioBuffer {
    /// The audio parameters the encoder used. They may differ from the ones
    /// the encoder was given, because it may convert the audio.
    pub params: AudioParameters,
    /// The encoded bytes.
    pub encoded_data: Vec<u8>,
    /// The capture time of the first sample of the audio bus, or of a previous
    /// bus if this output was made by a flush.
    pub timestamp: TimeTicks,
    /// The duration of the encoded samples. `kNoTimestamp` if it is not known
    /// or not needed.
    pub duration: TimeDelta,
}

impl EncodedAudioBuffer {
    /// `EncodedAudioBuffer(params, data, timestamp, duration)`.
    pub fn new(
        params: AudioParameters,
        encoded_data: Vec<u8>,
        timestamp: TimeTicks,
        duration: TimeDelta,
    ) -> Self {
        Self {
            params,
            encoded_data,
            timestamp,
            duration,
        }
    }
}

impl Default for EncodedAudioBuffer {
    /// `EncodedAudioBuffer()`: default parameters, no data, and a zero
    /// timestamp and duration, as the default constructors of `TimeTicks` and
    /// `TimeDelta` give.
    fn default() -> Self {
        Self::new(
            AudioParameters::default(),
            Vec::new(),
            TimeTicks::default(),
            TimeDelta::default(),
        )
    }
}

/// `AudioEncoder::OpusSignal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusSignal {
    /// Chosen by the encoder.
    Auto,
    /// Music.
    Music,
    /// Voice.
    Voice,
}

/// `AudioEncoder::OpusApplication`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusApplication {
    /// Voice over IP.
    Voip,
    /// General audio.
    Audio,
    /// Low delay.
    LowDelay,
}

/// `AudioEncoder::OpusOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpusOptions {
    /// The duration of a frame.
    pub frame_duration: TimeDelta,
    /// The signal type.
    pub signal: OpusSignal,
    /// The application.
    pub application: OpusApplication,
    /// The complexity.
    pub complexity: u32,
    /// The expected packet loss, in percent.
    pub packet_loss_perc: u32,
    /// Whether in-band forward error correction is used.
    pub use_in_band_fec: bool,
    /// Whether discontinuous transmission is used.
    pub use_dtx: bool,
}

/// `AudioEncoder::AacOutputFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AacOutputFormat {
    /// Raw AAC.
    Aac,
    /// ADTS frames.
    Adts,
}

/// `AudioEncoder::AacOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AacOptions {
    /// The output format.
    pub format: AacOutputFormat,
}

/// `AudioEncoder::BitrateMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitrateMode {
    /// Variable bitrate.
    Variable,
    /// Constant bitrate.
    Constant,
}

/// `AudioEncoder::Options`.
///
/// A default value has the codec [`AudioCodec::Unknown`], and 0 channels and
/// 0 sample rate, which no encoder accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The codec.
    pub codec: AudioCodec,
    /// The bitrate, if it is set.
    pub bitrate: Option<i32>,
    /// The number of channels.
    pub channels: i32,
    /// The sample rate.
    pub sample_rate: i32,
    /// The bitrate mode, if it is set.
    pub bitrate_mode: Option<BitrateMode>,
    /// The Opus options, if they are set.
    pub opus: Option<OpusOptions>,
    /// The AAC options, if they are set.
    pub aac: Option<AacOptions>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            codec: AudioCodec::Unknown,
            bitrate: None,
            channels: 0,
            sample_rate: 0,
            bitrate_mode: None,
            opus: None,
            aac: None,
        }
    }
}

/// `AudioEncoder::CodecDescription`: the codec-specific bytes, also called
/// extradata.
pub type CodecDescription = Vec<u8>;

/// `AudioEncoder::OutputCB`: called with each encoded buffer, on the sequence
/// that calls `encode`.
pub type OutputCb = Rc<dyn Fn(EncodedAudioBuffer, Option<CodecDescription>)>;

/// `AudioEncoder::EncoderStatusCB`: called with the status of a request.
pub type EncoderStatusCb = Box<dyn FnOnce(EncoderStatus)>;

/// `AudioEncoderConfig`.
pub type AudioEncoderConfig = Options;

/// The state of an audio encoder that the C++ base class keeps.
pub struct AudioEncoderBase {
    /// True if the callbacks are posted to the task queue. Set to false by
    /// [`AudioEncoder::disable_posted_callbacks`].
    post_callbacks: bool,
    options: Options,
    output_cb: Option<OutputCb>,
    task_queue: TaskQueue,
}

impl AudioEncoderBase {
    /// The state of an encoder that posts its callbacks to `task_queue`.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            post_callbacks: true,
            options: Options::default(),
            output_cb: None,
            task_queue,
        }
    }

    /// `AudioEncoder::BindCallbackToCurrentLoopIfNeeded` for the output
    /// callback: the returned callback posts its call to the task queue, unless
    /// the callbacks are not posted.
    pub fn bind_output_cb(&self, callback: OutputCb) -> OutputCb {
        if !self.post_callbacks {
            return callback;
        }
        let queue = self.task_queue.clone();
        Rc::new(move |output, description| {
            let callback = Rc::clone(&callback);
            let _ = queue.post(move || callback(output, description));
        })
    }

    /// `AudioEncoder::BindCallbackToCurrentLoopIfNeeded` for the status
    /// callback.
    pub fn bind_status_cb(&self, callback: EncoderStatusCb) -> EncoderStatusCb {
        if !self.post_callbacks {
            return callback;
        }
        let queue = self.task_queue.clone();
        Box::new(move |status| {
            let _ = queue.post(move || callback(status));
        })
    }

    /// The options that were given to the encoder.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Sets the options, as an encoder does when it is initialized.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// The output callback, if the encoder has one.
    pub fn output_cb(&self) -> Option<&OutputCb> {
        self.output_cb.as_ref()
    }

    /// Sets the output callback.
    pub fn set_output_cb(&mut self, output_cb: OutputCb) {
        self.output_cb = Some(output_cb);
    }
}

/// `media::AudioEncoder`: an encoder for audio.
pub trait AudioEncoder {
    /// The state of the base class.
    fn base(&self) -> &AudioEncoderBase;

    /// The state of the base class, for changes.
    fn base_mut(&mut self) -> &mut AudioEncoderBase;

    /// Initializes the encoder with `options`, and calls `done_cb` when it is
    /// done. `output_cb` is called for each encoded chunk. No other call is
    /// made before `done_cb` has run.
    fn initialize(&mut self, options: &Options, output_cb: OutputCb, done_cb: EncoderStatusCb);

    /// Encodes `audio_bus`, which ends at `capture_time`. `done_cb` reports the
    /// result, and never runs from within this call. `output_cb` may run before
    /// or after `done_cb`, including before this call returns.
    fn encode(
        &mut self,
        audio_bus: Box<AudioBus<'static>>,
        capture_time: TimeTicks,
        done_cb: EncoderStatusCb,
    );

    /// Produces the output for the audio that is already encoded, then calls
    /// `done_cb`.
    fn flush(&mut self, done_cb: EncoderStatusCb);

    /// Tells the encoder that the callbacks may run directly, without being
    /// posted. This saves thread hops, when the callbacks already run on a task
    /// runner that is not the current one.
    fn disable_posted_callbacks(&mut self) {
        self.base_mut().post_callbacks = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_buffer_has_zero_timestamp_and_duration() {
        let buffer = EncodedAudioBuffer::default();
        assert!(buffer.encoded_data.is_empty());
        assert_eq!(buffer.timestamp, TimeTicks::default());
        assert_eq!(buffer.duration, TimeDelta::default());
    }
}
