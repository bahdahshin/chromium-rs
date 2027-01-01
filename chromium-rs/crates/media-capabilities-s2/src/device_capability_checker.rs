// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/remoting/device_capability_checker.{h,cc}`.

use media_base_s13::video_codec_string_parsers::string_to_video_codec;
use media_base_s2::audio_codecs::{string_to_audio_codec, AudioCodec};
use media_base_s3::eme_constants::BUILD_USE_PROPRIETARY_CODECS;
use media_base_s3::video_codecs::VideoCodec;

/// `media::remoting::IsKnownToSupportRemoting`: devices that are allowlisted
/// as known to work for remote playback.
pub fn is_known_to_support_remoting(model_name: &str) -> bool {
    // This is a workaround to allowlist certain devices known to support
    // remoting, so that we can only show media sinks that are known to work for
    // remote playback.
    model_name.starts_with("Chromecast")
        || model_name.starts_with("Eureka Dongle")
        || model_name == "Google TV Streamer"
}

/// `media::remoting::IsVideoCodecCompatible`.
pub fn is_video_codec_compatible(model_name: &str, video_codec: VideoCodec) -> bool {
    if !is_known_to_support_remoting(model_name) {
        return false;
    }
    if video_codec == VideoCodec::H264 || video_codec == VideoCodec::VP8 {
        return true;
    }
    if (model_name == "Chromecast Ultra" || model_name == "Google TV Streamer")
        && video_codec == VideoCodec::VP9
    {
        return true;
    }
    if model_name == "Chromecast Ultra" && video_codec == VideoCodec::HEVC {
        return true;
    }
    false
}

/// `media::remoting::IsAudioCodecCompatible`.
pub fn is_audio_codec_compatible(model_name: &str, audio_codec: AudioCodec) -> bool {
    if !is_known_to_support_remoting(model_name) {
        return false;
    }
    audio_codec == AudioCodec::Aac || audio_codec == AudioCodec::Opus
}

/// `media::remoting::ParseVideoCodec`.
pub fn parse_video_codec(codec_str: &str) -> VideoCodec {
    if BUILD_USE_PROPRIETARY_CODECS {
        // `StringToVideoCodec()` does not parse custom strings like "hevc" and
        // "h264".
        if codec_str == "hevc" {
            return VideoCodec::HEVC;
        }
        if codec_str == "h264" {
            return VideoCodec::H264;
        }
    }
    string_to_video_codec(codec_str)
}

/// `media::remoting::ParseAudioCodec`.
pub fn parse_audio_codec(codec_str: &str) -> AudioCodec {
    if codec_str == "aac" {
        return if BUILD_USE_PROPRIETARY_CODECS {
            AudioCodec::Aac
        } else {
            AudioCodec::Unknown
        };
    }
    string_to_audio_codec(codec_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CC_MODEL_NAME: &str = "Chromecast";
    const CC_ULTRA_MODEL_NAME: &str = "Chromecast Ultra";
    const CC_DONGLE_MODEL_NAME: &str = "Eureka Dongle";
    const GTV_STREAMER_MODEL_NAME: &str = "Google TV Streamer";

    #[test]
    fn check_device_capability() {
        assert!(is_known_to_support_remoting(CC_MODEL_NAME));
        assert!(is_known_to_support_remoting(CC_ULTRA_MODEL_NAME));
        assert!(is_known_to_support_remoting(CC_DONGLE_MODEL_NAME));
        assert!(is_known_to_support_remoting(GTV_STREAMER_MODEL_NAME));
        assert!(!is_known_to_support_remoting("Google TV Streamer v2"));
        assert!(!is_known_to_support_remoting("Nest"));
    }

    #[test]
    fn check_video_capability() {
        assert!(!is_video_codec_compatible(CC_MODEL_NAME, VideoCodec::HEVC));
        assert!(is_video_codec_compatible(
            CC_ULTRA_MODEL_NAME,
            VideoCodec::HEVC
        ));
        assert!(is_video_codec_compatible(
            CC_ULTRA_MODEL_NAME,
            VideoCodec::VP9
        ));
        assert!(is_video_codec_compatible(
            CC_DONGLE_MODEL_NAME,
            VideoCodec::VP8
        ));
        assert!(is_video_codec_compatible(
            GTV_STREAMER_MODEL_NAME,
            VideoCodec::VP9
        ));
        assert!(!is_video_codec_compatible(
            GTV_STREAMER_MODEL_NAME,
            VideoCodec::HEVC
        ));
    }

    #[test]
    fn check_audio_capability() {
        assert!(!is_audio_codec_compatible(
            CC_ULTRA_MODEL_NAME,
            AudioCodec::Mp3
        ));
        assert!(is_audio_codec_compatible(CC_MODEL_NAME, AudioCodec::Aac));
        assert!(is_audio_codec_compatible(
            CC_DONGLE_MODEL_NAME,
            AudioCodec::Opus
        ));
    }

    #[test]
    fn parse_custom_codec_strings() {
        assert_eq!(parse_video_codec("hevc"), VideoCodec::HEVC);
        assert_eq!(parse_video_codec("h264"), VideoCodec::H264);
        assert_eq!(parse_audio_codec("aac"), AudioCodec::Aac);
        assert_eq!(parse_audio_codec("opus"), AudioCodec::Opus);
        assert_eq!(parse_video_codec("unknown-codec"), VideoCodec::Unknown);
    }
}
