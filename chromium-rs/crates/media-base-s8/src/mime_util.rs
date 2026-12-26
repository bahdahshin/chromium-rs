// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/mime_util.h` and `mime_util.cc`.
//!
//! The C++ functions forward to a process-wide `internal::MimeUtil`
//! (`media/base/mime_util_internal.h`). That class is in no slice and no crate,
//! so this port does not implement it. The forwarding functions here take the
//! implementation as their first argument, through [`MimeUtilInternal`]. The
//! caller supplies it, and the C++ `GetMimeUtil()` singleton is not needed.

use crate::media_types::{AudioType, VideoType};

/// Whether a MIME type and codec combination is supported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportsType {
    /// The given MIME type and codec combination is not supported.
    NotSupported,
    /// The given MIME type and codec combination is supported.
    Supported,
    /// There is not enough information to decide before playback. The
    /// combination may render or not.
    MaybeSupported,
}

/// The methods of the C++ `internal::MimeUtil` that `mime_util.cc` calls.
pub trait MimeUtilInternal {
    /// The C++ `MimeUtil::IsSupportedMediaMimeType`.
    fn is_supported_media_mime_type(&self, mime_type: &str) -> bool;

    /// The C++ `MimeUtil::SplitCodecs`. Fills `codecs_out`.
    fn split_codecs(&self, codecs: &str, codecs_out: &mut Vec<String>);

    /// The C++ `MimeUtil::StripCodecs`.
    fn strip_codecs(&self, codecs: &mut Vec<String>);

    /// The C++ `MimeUtil::ParseVideoCodecString`.
    fn parse_video_codec_string(
        &self,
        mime_type: &str,
        codec_id: &str,
        allow_ambiguous_matches: bool,
    ) -> Option<VideoType>;

    /// The C++ `MimeUtil::ParseAudioCodecString`.
    fn parse_audio_codec_string(
        &self,
        mime_type: &str,
        codec_id: &str,
        allow_ambiguous_matches: bool,
    ) -> Option<AudioType>;

    /// The C++ `MimeUtil::IsSupportedMediaFormat`, with `is_encrypted` as its
    /// last argument.
    fn is_supported_media_format(
        &self,
        mime_type: &str,
        codecs: &[String],
        is_encrypted: bool,
    ) -> SupportsType;
}

/// Returns true if `mime_type` is a media MIME type that is known.
pub fn is_supported_media_mime_type(util: &impl MimeUtilInternal, mime_type: &str) -> bool {
    util.is_supported_media_mime_type(mime_type)
}

/// Returns whether the MIME type and codecs can be played.
pub fn is_supported_media_format(
    util: &impl MimeUtilInternal,
    mime_type: &str,
    codecs: &[String],
) -> SupportsType {
    util.is_supported_media_format(mime_type, codecs, false)
}

/// Returns whether the encrypted MIME type and codecs can be played.
pub fn is_supported_encrypted_media_format(
    util: &impl MimeUtilInternal,
    mime_type: &str,
    codecs: &[String],
) -> SupportsType {
    util.is_supported_media_format(mime_type, codecs, true)
}

/// Splits a `codecs` parameter into the codec ids in `codecs_out`.
pub fn split_codecs(util: &impl MimeUtilInternal, codecs: &str, codecs_out: &mut Vec<String>) {
    util.split_codecs(codecs, codecs_out);
}

/// Removes the parameters from the codec ids in `codecs`.
pub fn strip_codecs(util: &impl MimeUtilInternal, codecs: &mut Vec<String>) {
    util.strip_codecs(codecs);
}

/// Parses a video codec id, with `allow_ambiguous_matches` false by default in
/// C++.
pub fn parse_video_codec_string(
    util: &impl MimeUtilInternal,
    mime_type: &str,
    codec_id: &str,
    allow_ambiguous_matches: bool,
) -> Option<VideoType> {
    util.parse_video_codec_string(mime_type, codec_id, allow_ambiguous_matches)
}

/// Parses an audio codec id, with `allow_ambiguous_matches` false by default in
/// C++.
pub fn parse_audio_codec_string(
    util: &impl MimeUtilInternal,
    mime_type: &str,
    codec_id: &str,
    allow_ambiguous_matches: bool,
) -> Option<AudioType> {
    util.parse_audio_codec_string(mime_type, codec_id, allow_ambiguous_matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s3::video_codecs::VideoCodec;

    /// A stand-in for the internal implementation. It knows one MIME type and
    /// one codec, and it checks that the arguments are forwarded.
    struct Fake;

    impl MimeUtilInternal for Fake {
        fn is_supported_media_mime_type(&self, mime_type: &str) -> bool {
            mime_type == "video/webm"
        }

        fn split_codecs(&self, codecs: &str, codecs_out: &mut Vec<String>) {
            codecs_out.clear();
            codecs_out.extend(codecs.split(',').map(str::to_owned));
        }

        fn strip_codecs(&self, codecs: &mut Vec<String>) {
            for codec in codecs.iter_mut() {
                if let Some(index) = codec.find('.') {
                    codec.truncate(index);
                }
            }
        }

        fn parse_video_codec_string(
            &self,
            _mime_type: &str,
            codec_id: &str,
            allow_ambiguous_matches: bool,
        ) -> Option<VideoType> {
            (codec_id == "vp9" || allow_ambiguous_matches).then(|| VideoType {
                codec: VideoCodec::VP9,
                ..VideoType::default()
            })
        }

        fn parse_audio_codec_string(
            &self,
            _mime_type: &str,
            codec_id: &str,
            _allow_ambiguous_matches: bool,
        ) -> Option<AudioType> {
            (codec_id == "opus").then(|| AudioType {
                codec: AudioCodec::Opus,
                ..AudioType::default()
            })
        }

        fn is_supported_media_format(
            &self,
            mime_type: &str,
            codecs: &[String],
            is_encrypted: bool,
        ) -> SupportsType {
            if mime_type != "video/webm" {
                SupportsType::NotSupported
            } else if codecs.is_empty() && is_encrypted {
                SupportsType::MaybeSupported
            } else {
                SupportsType::Supported
            }
        }
    }

    #[test]
    fn forwards_mime_type_and_codec_checks() {
        assert!(is_supported_media_mime_type(&Fake, "video/webm"));
        assert!(!is_supported_media_mime_type(&Fake, "audio/mp3"));
    }

    #[test]
    fn encrypted_flag_is_passed_through() {
        let codecs: Vec<String> = Vec::new();
        assert_eq!(
            is_supported_media_format(&Fake, "video/webm", &codecs),
            SupportsType::Supported
        );
        assert_eq!(
            is_supported_encrypted_media_format(&Fake, "video/webm", &codecs),
            SupportsType::MaybeSupported
        );
        assert_eq!(
            is_supported_media_format(&Fake, "audio/mp3", &codecs),
            SupportsType::NotSupported
        );
    }

    #[test]
    fn split_and_strip_codecs() {
        let mut codecs = Vec::new();
        split_codecs(&Fake, "avc1.42E01E,opus", &mut codecs);
        assert_eq!(codecs, vec!["avc1.42E01E".to_owned(), "opus".to_owned()]);
        strip_codecs(&Fake, &mut codecs);
        assert_eq!(codecs, vec!["avc1".to_owned(), "opus".to_owned()]);
    }

    #[test]
    fn parse_codec_strings_forward_the_ambiguity_flag() {
        assert_eq!(
            parse_video_codec_string(&Fake, "video/webm", "vp9", false).map(|v| v.codec),
            Some(VideoCodec::VP9)
        );
        assert_eq!(
            parse_video_codec_string(&Fake, "video/webm", "vp8", false),
            None
        );
        assert!(parse_video_codec_string(&Fake, "video/webm", "vp8", true).is_some());
        assert_eq!(
            parse_audio_codec_string(&Fake, "audio/webm", "opus", false).map(|a| a.codec),
            Some(AudioCodec::Opus)
        );
    }
}
