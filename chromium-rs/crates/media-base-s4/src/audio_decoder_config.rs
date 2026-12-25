// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_decoder_config.h` and `.cc`.

use chromium_base::time::TimeDelta;
use media_base_s1::channel_layout::{channel_layout_to_string, ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits;
use media_base_s1::sample_format::{
    sample_format_to_bytes_per_channel, sample_format_to_string, SampleFormat,
};
use media_base_s2::audio_codecs::{
    get_codec_name, get_profile_name, AudioCodec, AudioCodecProfile,
};
use media_base_s2::encryption_scheme::EncryptionScheme;

/// `AudioDecoderConfig`: the configuration of an audio decoder.
///
/// The C++ class has a default constructor that leaves it uninitialized, a
/// constructor that calls `Initialize`, and `Initialize`. The default value is
/// the uninitialized state, as in C++ (see [`Default`]).
#[derive(Clone, Debug, PartialEq)]
pub struct AudioDecoderConfig {
    // Mandatory parameters passed in the constructor.
    codec: AudioCodec,
    sample_format: SampleFormat,
    channel_layout_config: ChannelLayoutConfig,
    samples_per_second: i32,
    extra_data: Vec<u8>,
    encryption_scheme: EncryptionScheme,
    // The duration of data that the decoder must decode before the decoded
    // data is valid.
    seek_preroll: TimeDelta,
    // The number of frames the decoder should discard before returning decoded
    // data. Can include both decoder delay and padding added during encoding.
    codec_delay: i32,
    // Optional parameters that can be set later.
    profile: AudioCodecProfile,
    // Layout of the output hardware. Optionally set. See setter comments.
    target_output_channel_layout: ChannelLayoutConfig,
    // Desired output format of bitstream. Optionally set. See setter comments.
    target_output_sample_format: SampleFormat,
    // Indicates if a decoder should implicitly discard decoder delay without it
    // being explicitly marked in discard padding.
    should_discard_decoder_delay: bool,
    // Derived values from mandatory and optional parameters above. A frame
    // contains samples across all channels.
    bytes_per_channel: i32,
    bytes_per_frame: i32,
}

impl Default for AudioDecoderConfig {
    /// The C++ default constructor: an uninitialized object. Clients should call
    /// [`AudioDecoderConfig::initialize`] before using it.
    fn default() -> Self {
        Self {
            codec: AudioCodec::Unknown,
            sample_format: SampleFormat::Unknown,
            channel_layout_config: ChannelLayoutConfig::default(),
            samples_per_second: 0,
            extra_data: Vec::new(),
            encryption_scheme: EncryptionScheme::Unencrypted,
            seek_preroll: TimeDelta::default(),
            codec_delay: 0,
            profile: AudioCodecProfile::Unknown,
            target_output_channel_layout: ChannelLayoutConfig::default(),
            target_output_sample_format: SampleFormat::Unknown,
            should_discard_decoder_delay: true,
            bytes_per_channel: 0,
            bytes_per_frame: 0,
        }
    }
}

impl AudioDecoderConfig {
    /// The C++ constructor that takes the mandatory parameters. The seek
    /// preroll is 0 and the codec delay is 0 frames.
    pub fn new(
        codec: AudioCodec,
        sample_format: SampleFormat,
        channel_layout_config: ChannelLayoutConfig,
        samples_per_second: i32,
        extra_data: &[u8],
        encryption_scheme: EncryptionScheme,
    ) -> Self {
        let mut config = Self::default();
        config.initialize(
            codec,
            sample_format,
            channel_layout_config,
            samples_per_second,
            extra_data,
            encryption_scheme,
            TimeDelta::default(),
            0,
        );
        config
    }

    /// Resets the internal state of this object. `codec_delay` is in frames.
    ///
    /// The optional parameters (profile, target layout, target format and the
    /// discard flag) are not changed, except that the discard flag is set to
    /// true, as in C++.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize(
        &mut self,
        codec: AudioCodec,
        sample_format: SampleFormat,
        channel_layout_config: ChannelLayoutConfig,
        samples_per_second: i32,
        extra_data: &[u8],
        encryption_scheme: EncryptionScheme,
        seek_preroll: TimeDelta,
        codec_delay: i32,
    ) {
        self.codec = codec;
        self.channel_layout_config = channel_layout_config;
        self.samples_per_second = samples_per_second;
        self.sample_format = sample_format;
        self.bytes_per_channel = sample_format_to_bytes_per_channel(sample_format);
        self.extra_data = extra_data.to_vec();
        self.encryption_scheme = encryption_scheme;
        self.seek_preroll = seek_preroll;
        self.codec_delay = codec_delay;
        // The C++ product can overflow for a bad channel count. Two's complement
        // wrapping is used here, which is what the C++ code does in practice.
        self.bytes_per_frame = channel_layout_config
            .channels()
            .wrapping_mul(self.bytes_per_channel);
        self.should_discard_decoder_delay = true;
    }

    /// Returns true if this object has appropriate configuration values.
    pub fn is_valid_config(&self) -> bool {
        self.codec != AudioCodec::Unknown
            && self.channel_layout_config.channel_layout() != ChannelLayout::Unsupported
            && self.bytes_per_channel > 0
            && self.bytes_per_channel <= limits::MAX_BYTES_PER_SAMPLE
            && self.samples_per_second >= limits::MIN_SAMPLE_RATE
            && self.samples_per_second <= limits::MAX_SAMPLE_RATE
            && self.sample_format != SampleFormat::Unknown
            && self.seek_preroll >= TimeDelta::default()
            && self.codec_delay >= 0
    }

    /// Returns true if all fields in `config` match this config. The contents
    /// of `extra_data` are compared, not the pointers.
    pub fn matches(&self, config: &AudioDecoderConfig) -> bool {
        self.codec() == config.codec()
            && self.bytes_per_channel() == config.bytes_per_channel()
            && self.channel_layout() == config.channel_layout()
            && self.samples_per_second() == config.samples_per_second()
            && self.extra_data() == config.extra_data()
            && self.encryption_scheme() == config.encryption_scheme()
            && self.sample_format() == config.sample_format()
            && self.seek_preroll() == config.seek_preroll()
            && self.codec_delay() == config.codec_delay()
            && self.profile() == config.profile()
            && self.should_discard_decoder_delay() == config.should_discard_decoder_delay()
            && self.target_output_channel_layout() == config.target_output_channel_layout()
            && self.target_output_sample_format() == config.target_output_sample_format()
    }

    /// Returns a human-readable string describing this object.
    pub fn as_human_readable_string(&self) -> String {
        format!(
            "codec: {}, profile: {}, bytes_per_channel: {}, channel_layout: {}, \
             channels: {}, samples_per_second: {}, sample_format: {}, \
             bytes_per_frame: {}, seek_preroll: {}us, codec_delay: {}, \
             has extra data: {}, encryption scheme: {}, \
             discard decoder delay: {}, target_output_channel_layout: {}, \
             target_output_sample_format: {}",
            get_codec_name(self.codec()),
            get_profile_name(self.profile()),
            self.bytes_per_channel(),
            channel_layout_to_string(self.channel_layout()),
            self.channels(),
            self.samples_per_second(),
            sample_format_to_string(self.sample_format()),
            self.bytes_per_frame(),
            self.seek_preroll().in_micros(),
            self.codec_delay(),
            !self.extra_data().is_empty(),
            self.encryption_scheme(),
            self.should_discard_decoder_delay(),
            channel_layout_to_string(self.target_output_channel_layout().channel_layout()),
            sample_format_to_string(self.target_output_sample_format()),
        )
    }

    pub fn codec(&self) -> AudioCodec {
        self.codec
    }

    pub fn bytes_per_channel(&self) -> i32 {
        self.bytes_per_channel
    }

    pub fn channel_layout_config(&self) -> ChannelLayoutConfig {
        self.channel_layout_config
    }

    pub fn channel_layout(&self) -> ChannelLayout {
        self.channel_layout_config.channel_layout()
    }

    pub fn channels(&self) -> i32 {
        self.channel_layout_config.channels()
    }

    pub fn samples_per_second(&self) -> i32 {
        self.samples_per_second
    }

    pub fn sample_format(&self) -> SampleFormat {
        self.sample_format
    }

    pub fn bytes_per_frame(&self) -> i32 {
        self.bytes_per_frame
    }

    pub fn seek_preroll(&self) -> TimeDelta {
        self.seek_preroll
    }

    /// The number of frames the decoder discards before returning decoded data.
    /// The C++ type is `int`; the C++ source notes `uint32_t`, since the
    /// delay is never negative.
    pub fn codec_delay(&self) -> i32 {
        self.codec_delay
    }

    /// Optional byte data required to initialize audio decoders, such as Vorbis
    /// codebooks or the AAC AudioSpecificConfig.
    pub fn extra_data(&self) -> &[u8] {
        &self.extra_data
    }

    /// Whether the audio stream is potentially encrypted. In a potentially
    /// encrypted stream, individual buffers can be encrypted or not.
    pub fn is_encrypted(&self) -> bool {
        self.encryption_scheme != EncryptionScheme::Unencrypted
    }

    /// The encryption scheme used for encrypted buffers.
    pub fn encryption_scheme(&self) -> EncryptionScheme {
        self.encryption_scheme
    }

    /// Sets the config to be encrypted or not encrypted manually. This is
    /// useful for decryptors that decrypt an encrypted stream to a clear one.
    /// The checks that the config is not already in that state are debug-only.
    pub fn set_is_encrypted(&mut self, is_encrypted: bool) {
        if !is_encrypted {
            debug_assert_ne!(
                self.encryption_scheme,
                EncryptionScheme::Unencrypted,
                "Config is already clear."
            );
            self.encryption_scheme = EncryptionScheme::Unencrypted;
        } else {
            debug_assert_eq!(
                self.encryption_scheme,
                EncryptionScheme::Unencrypted,
                "Config is already encrypted."
            );
            // This is only used to guide decoder selection, so set a common
            // encryption scheme that all decrypting decoders should support.
            // See http://crbug.com/695595.
            self.encryption_scheme = EncryptionScheme::Cenc;
        }
    }

    /// Optionally sets the profile, which may preclude certain decoders.
    pub fn set_profile(&mut self, profile: AudioCodecProfile) {
        self.profile = profile;
    }

    pub fn profile(&self) -> AudioCodecProfile {
        self.profile
    }

    pub fn should_discard_decoder_delay(&self) -> bool {
        self.should_discard_decoder_delay
    }

    pub fn disable_discard_decoder_delay(&mut self) {
        self.should_discard_decoder_delay = false;
    }

    /// Optionally set by the renderer to provide the hardware layout when
    /// playback starts. It is not part of `is_valid_config`. The layout is not
    /// updated for device changes, so use it with care.
    pub fn set_target_output_channel_layout(&mut self, channel_layout: ChannelLayoutConfig) {
        self.target_output_channel_layout = channel_layout;
    }

    pub fn target_output_channel_layout(&self) -> &ChannelLayoutConfig {
        &self.target_output_channel_layout
    }

    /// Optionally set by the renderer to signal the desired bitstream
    /// passthrough format.
    pub fn set_target_output_sample_format(&mut self, sample_format: SampleFormat) {
        self.target_output_sample_format = sample_format;
    }

    pub fn target_output_sample_format(&self) -> SampleFormat {
        self.target_output_sample_format
    }
}

// The tests are in `audio_decoder_config_tests.rs`.
#[cfg(test)]
#[path = "audio_decoder_config_tests.rs"]
mod tests;
