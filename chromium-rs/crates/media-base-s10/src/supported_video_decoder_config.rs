// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/supported_video_decoder_config.h` and `.cc`: the
//! ranges of profiles and coded sizes that a video decoder supports.

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s1::geometry::size::Size;

/// `VIDEO_CODEC_PROFILE_MAX`: the last profile, `AV2PROFILE_CONFIGURABLE`.
const VIDEO_CODEC_PROFILE_MAX: VideoCodecProfile = VideoCodecProfile::Av2Configurable;

/// `SupportedVideoDecoderConfig`. A decoder config matches when its profile,
/// coded size and encryption are inside these ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupportedVideoDecoderConfig {
    /// Range of `VideoCodecProfile`s to match, inclusive.
    pub profile_min: VideoCodecProfile,
    pub profile_max: VideoCodecProfile,

    /// Coded size range, inclusive.
    pub coded_size_min: Size,
    pub coded_size_max: Size,

    /// If true, then this will match encrypted configs.
    pub allow_encrypted: bool,

    /// If true, then unencrypted configs will not match.
    pub require_encrypted: bool,
}

impl Default for SupportedVideoDecoderConfig {
    /// The C++ default constructor: unknown profiles, empty sizes, encrypted
    /// configs allowed and not required.
    fn default() -> Self {
        Self {
            profile_min: VideoCodecProfile::Unknown,
            profile_max: VideoCodecProfile::Unknown,
            coded_size_min: Size::default(),
            coded_size_max: Size::default(),
            allow_encrypted: true,
            require_encrypted: false,
        }
    }
}

impl SupportedVideoDecoderConfig {
    /// `SupportedVideoDecoderConfig(profile_min, profile_max, coded_size_min,
    /// coded_size_max, allow_encrypted, require_encrypted)`.
    pub fn new(
        profile_min: VideoCodecProfile,
        profile_max: VideoCodecProfile,
        coded_size_min: Size,
        coded_size_max: Size,
        allow_encrypted: bool,
        require_encrypted: bool,
    ) -> Self {
        Self {
            profile_min,
            profile_max,
            coded_size_min,
            coded_size_max,
            allow_encrypted,
            require_encrypted,
        }
    }

    /// `SupportedVideoDecoderConfig::Matches`: true if and only if `config` is
    /// supported.
    pub fn matches(&self, config: &VideoDecoderConfig) -> bool {
        if config.profile() < self.profile_min || config.profile() > self.profile_max {
            return false;
        }

        if config.is_encrypted() {
            if !self.allow_encrypted {
                return false;
            }
        } else if self.require_encrypted {
            return false;
        }

        let coded_size = config.coded_size();
        if coded_size.width() < self.coded_size_min.width() {
            return false;
        }
        if coded_size.height() < self.coded_size_min.height() {
            return false;
        }

        if coded_size.width() > self.coded_size_max.width() {
            return false;
        }
        if coded_size.height() > self.coded_size_max.height() {
            return false;
        }

        true
    }

    /// `SupportedVideoDecoderConfig::IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.coded_size_min.is_empty()
            && !self.coded_size_max.is_empty()
            && self.coded_size_min.width() <= self.coded_size_max.width()
            && self.coded_size_min.height() <= self.coded_size_max.height()
            && self.profile_min <= self.profile_max
            && self.profile_min > VideoCodecProfile::Unknown
            && self.profile_max <= VIDEO_CODEC_PROFILE_MAX
            && !(self.require_encrypted && !self.allow_encrypted)
    }
}

/// `SupportedVideoDecoderConfigs`.
pub type SupportedVideoDecoderConfigs = Vec<SupportedVideoDecoderConfig>;

/// `IsVideoDecoderConfigSupported`: true if any of `supported_configs` matches
/// `config`.
pub fn is_video_decoder_config_supported(
    supported_configs: &SupportedVideoDecoderConfigs,
    config: &VideoDecoderConfig,
) -> bool {
    supported_configs.iter().any(|c| c.matches(config))
}

#[cfg(test)]
#[path = "supported_video_decoder_config_tests.rs"]
mod tests;
