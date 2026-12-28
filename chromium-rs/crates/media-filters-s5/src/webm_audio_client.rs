// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_audio_client.h` and `.cc`.

use std::cell::Cell;

use chromium_base::time::TimeDelta;
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::sample_format::SampleFormat;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s6::media_log::MediaLog;
use webm_parser::constants::{ID_CHANNELS, ID_OUTPUT_SAMPLING_FREQUENCY, ID_SAMPLING_FREQUENCY};
use webm_parser::parser::WebMParserClient;

/// Nanoseconds in one second, `base::Time::kNanosecondsPerSecond`.
const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

/// Writes `message` at the error level if there is a log.
fn log_error(media_log: Option<&MediaLog>, message: String) {
    if let Some(media_log) = media_log {
        media_log.add_message(MediaLogMessageLevel::Error, message);
    }
}

/// Helper class used to parse an Audio element inside a TrackEntry element.
#[derive(Debug)]
pub struct WebMAudioClient {
    media_log: Option<MediaLog>,
    /// `int channels_` of the C++ class. A `Cell` because `initialize_config`
    /// sets the default of 1 on the object, as the C++ method does.
    channels: Cell<i32>,
    samples_per_second: f64,
    output_samples_per_second: f64,
}

impl WebMAudioClient {
    /// Creates a client with no values set. The C++ constructor clones
    /// `media_log` with `MediaLog::CloneSafely`, so the clone is None when
    /// `media_log` is None.
    pub fn new(media_log: Option<&MediaLog>) -> Self {
        let mut client = Self {
            media_log: MediaLog::clone_safely(media_log),
            channels: Cell::new(-1),
            samples_per_second: -1.0,
            output_samples_per_second: -1.0,
        };
        client.reset();
        client
    }

    /// Resets this object's state so it can process a new audio track element.
    pub fn reset(&mut self) {
        self.channels.set(-1);
        self.samples_per_second = -1.0;
        self.output_samples_per_second = -1.0;
    }

    /// Initializes `config` with the data in `codec_id`, `codec_private`,
    /// `encryption_scheme` and the fields parsed from the last audio track
    /// element this object was used to parse.
    ///
    /// Returns true if `config` was successfully initialized. Returns false if
    /// there were unexpected values in the provided parameters or audio track
    /// element fields.
    ///
    /// # Panics
    ///
    /// Panics if the channel layout that was guessed does not have the number
    /// of channels that was parsed (the C++ `CHECK_EQ`).
    pub fn initialize_config(
        &self,
        codec_id: &str,
        codec_private: &[u8],
        seek_preroll: i64,
        codec_delay: i64,
        encryption_scheme: EncryptionScheme,
        config: &mut AudioDecoderConfig,
    ) -> bool {
        let mut sample_format = SampleFormat::PlanarF32;
        let audio_codec = match codec_id {
            "A_VORBIS" => AudioCodec::Vorbis,
            "A_OPUS" => AudioCodec::Opus,
            _ => {
                log_error(
                    self.media_log.as_ref(),
                    format!("Unsupported audio codec_id {codec_id}"),
                );
                return false;
            }
        };

        if self.samples_per_second <= 0.0 {
            return false;
        }

        // Set channel layout default if a Channels element was not present.
        // The C++ method stores the default in `channels_`, so a later call
        // sees the same value.
        if self.channels.get() == -1 {
            self.channels.set(1);
        }
        let channels = self.channels.get();
        let channel_layout = ChannelLayoutConfig::guess(channels);
        if channel_layout.channel_layout() == ChannelLayout::Unsupported {
            log_error(
                self.media_log.as_ref(),
                format!("Unsupported channel count {channels}"),
            );
            return false;
        }
        assert_eq!(channel_layout.channels(), channels);

        // C++ converts the double to an int, which truncates.
        let mut samples_per_second = self.samples_per_second as i32;
        if self.output_samples_per_second > 0.0 {
            samples_per_second = self.output_samples_per_second as i32;
        }

        // Always use 48kHz for OPUS. See the "Input Sample Rate" section of the
        // spec: http://tools.ietf.org/html/draft-terriberry-oggopus-01#page-11
        if audio_codec == AudioCodec::Opus {
            samples_per_second = 48000;
            sample_format = SampleFormat::F32;
        }

        // Convert `codec_delay` from nanoseconds into frames.
        let mut codec_delay_in_frames = 0;
        if codec_delay != -1 {
            let frames = 0.5
                + f64::from(samples_per_second)
                    * (codec_delay as f64 / NANOSECONDS_PER_SECOND as f64);
            codec_delay_in_frames = frames as i32;
        }

        let preroll_nanos = if seek_preroll != -1 { seek_preroll } else { 0 };
        config.initialize(
            audio_codec,
            sample_format,
            channel_layout,
            samples_per_second,
            codec_private,
            encryption_scheme,
            TimeDelta::from_micros(preroll_nanos / 1000),
            codec_delay_in_frames,
        );
        config.is_valid_config()
    }
}

impl WebMParserClient for WebMAudioClient {
    fn on_uint(&mut self, id: u32, val: i64) -> bool {
        if id == ID_CHANNELS {
            if self.channels.get() != -1 {
                // The C++ stream is in hex mode after `std::hex`, so the
                // channel counts are printed in hex too.
                log_error(
                    self.media_log.as_ref(),
                    format!(
                        "Multiple values for id {id:x} specified. ({:x} and {val:x})",
                        self.channels.get()
                    ),
                );
                return false;
            }
            self.channels.set(val as i32);
        }
        true
    }

    fn on_float(&mut self, id: u32, val: f64) -> bool {
        let dst = match id {
            ID_SAMPLING_FREQUENCY => &mut self.samples_per_second,
            ID_OUTPUT_SAMPLING_FREQUENCY => &mut self.output_samples_per_second,
            _ => return true,
        };
        if val <= 0.0 {
            return false;
        }
        if *dst != -1.0 {
            let previous = *dst;
            log_error(
                self.media_log.as_ref(),
                format!("Multiple values for id {id:x} specified ({previous} and {val})"),
            );
            return false;
        }
        *dst = val;
        true
    }
}
