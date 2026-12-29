// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/sdp_message.{h,cc}`.
//!
//! `webrtc::SdpVideoFormat` is not in the source tree, so [`SdpVideoFormat`]
//! is a plain stand-in with the fields that this file reads. The codec names
//! and the fmtp keys are typed from memory of the WebRTC sources: `VP9`, `AV1`,
//! `profile-id` and `profile`. They were not compared with those sources.

use std::collections::BTreeMap;

use chromium_base::strings::trim_ascii_whitespace;

/// `kVp9CodecName`.
const VP9_CODEC_NAME: &str = "VP9";
/// `kAv1CodecName`.
const AV1_CODEC_NAME: &str = "AV1";
/// `kVP9ProfileId`: the fmtp key of the VP9 profile.
const VP9_PROFILE_ID: &str = "profile-id";
/// `kAv1FmtpProfile`: the fmtp key of the AV1 profile.
const AV1_FMTP_PROFILE: &str = "profile";

const AUDIO_LINE_PREFIX: &str = "m=audio";
const VIDEO_LINE_PREFIX: &str = "m=video";
const FMTP_LINE_PREFIX: &str = "a=fmtp:";
const RTP_MAP_PREFIX: &str = "a=rtpmap:";

/// The first index of the payload types on an `m=video` line. The line starts
/// with `m=video`, the port and the protocol.
const PAYLOAD_START_INDEX: usize = 3;

/// `webrtc::SdpVideoFormat`: a codec and its fmtp parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdpVideoFormat {
    pub name: String,
    pub parameters: BTreeMap<String, String>,
}

impl SdpVideoFormat {
    fn with_parameters(name: &str, parameters: &[(&str, &str)]) -> Self {
        Self {
            name: name.to_string(),
            parameters: parameters
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }

    /// `SdpVideoFormat::VP8()`.
    pub fn vp8() -> Self {
        Self::with_parameters("VP8", &[])
    }

    /// `SdpVideoFormat::VP9Profile0()`.
    pub fn vp9_profile0() -> Self {
        Self::with_parameters(VP9_CODEC_NAME, &[(VP9_PROFILE_ID, "0")])
    }

    /// `SdpVideoFormat::VP9Profile1()`.
    pub fn vp9_profile1() -> Self {
        Self::with_parameters(VP9_CODEC_NAME, &[(VP9_PROFILE_ID, "1")])
    }

    /// `SdpVideoFormat::VP9Profile2()`.
    pub fn vp9_profile2() -> Self {
        Self::with_parameters(VP9_CODEC_NAME, &[(VP9_PROFILE_ID, "2")])
    }

    /// `SdpVideoFormat::AV1Profile0()`.
    pub fn av1_profile0() -> Self {
        Self::with_parameters(AV1_CODEC_NAME, &[(AV1_FMTP_PROFILE, "0")])
    }

    /// `SdpVideoFormat::AV1Profile1()`.
    pub fn av1_profile1() -> Self {
        Self::with_parameters(AV1_CODEC_NAME, &[(AV1_FMTP_PROFILE, "1")])
    }

    /// `SdpVideoFormat::H264()`. Only the name matters to this file.
    pub fn h264() -> Self {
        Self::with_parameters(
            "H264",
            &[
                ("level-asymmetry-allowed", "1"),
                ("packetization-mode", "1"),
                ("profile-level-id", "42e01f"),
            ],
        )
    }
}

/// A payload type of a codec, with the index of its `a=rtpmap` line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Payload {
    index: usize,
    payload_type: String,
}

/// Splits `text` at each `separator`, trims the pieces, and keeps the non-empty
/// ones (`base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`).
fn split_trimmed_non_empty(text: &str, separator: char) -> Vec<&str> {
    text.split(separator)
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// An SDP message, kept as its lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdpMessage {
    sdp_lines: Vec<String>,
    has_audio: bool,
    has_video: bool,
}

impl SdpMessage {
    /// `SdpMessage::SdpMessage()`. The lines are trimmed, and empty lines are
    /// dropped.
    pub fn new(sdp: &str) -> Self {
        let sdp_lines: Vec<String> = split_trimmed_non_empty(sdp, '\n')
            .into_iter()
            .map(str::to_string)
            .collect();
        let has_audio = sdp_lines
            .iter()
            .any(|line| line.starts_with(AUDIO_LINE_PREFIX));
        let has_video = sdp_lines
            .iter()
            .any(|line| line.starts_with(VIDEO_LINE_PREFIX));
        Self {
            sdp_lines,
            has_audio,
            has_video,
        }
    }

    /// True if the message has an audio line.
    pub fn has_audio(&self) -> bool {
        self.has_audio
    }

    /// True if the message has a video line.
    pub fn has_video(&self) -> bool {
        self.has_video
    }

    /// `ToString()`: the message with CR LF line endings and no empty lines.
    pub fn to_sdp_string(&self) -> String {
        self.sdp_lines.join("\r\n") + "\r\n"
    }

    /// `NormalizedForSignature()`: the message with LF line endings. Both ends
    /// of a connection must build the signature from this text the same way.
    pub fn normalized_for_signature(&self) -> String {
        self.sdp_lines.join("\n") + "\n"
    }

    /// `AddCodecParameter()`: adds an `a=fmtp` line with `parameters_to_add` for
    /// each payload of `codec`. Returns false if `codec` is not in the message.
    pub fn add_codec_parameter(&mut self, codec: &str, parameters_to_add: &str) -> bool {
        let payloads = self.find_codec_payloads(codec);
        if payloads.is_empty() {
            return false;
        }

        // Each insert moves the later lines by one, which the `+ i` accounts for.
        for (i, payload) in payloads.iter().enumerate() {
            let position = payload.index + i + 1;
            let line = format!(
                "{}{} {}",
                FMTP_LINE_PREFIX, payload.payload_type, parameters_to_add
            );
            if position <= self.sdp_lines.len() {
                self.sdp_lines.insert(position, line);
            }
        }
        true
    }

    /// `SetPreferredVideoFormat()`: moves the payload of `format` to the front of
    /// the video line, so that the sender tries that codec first. The message is
    /// not changed when `format` is not in it exactly once. The C++ warning is
    /// not ported.
    pub fn set_preferred_video_format(&mut self, format: &SdpVideoFormat) {
        // For VP9 and AV1 the profile must also match, so the fmtp line is used.
        let payloads = self.find_codec_payloads_with_fmtp(
            &format.name,
            &get_fmtp_fragment_for_sdp_video_format(format),
        );
        // One matching payload is expected. If there are none, or several, the
        // default order is kept, which is safe.
        let [payload] = payloads.as_slice() else {
            return;
        };
        let payload_type = payload.payload_type.as_str();

        // Reorder the payloads of the first video line.
        for line in self.sdp_lines.iter_mut() {
            if !line.starts_with(VIDEO_LINE_PREFIX) {
                continue;
            }

            // The video line looks like `m=video 9 UDP/TLS/RTP/SAVPF 96 97 ...`.
            // The first three parts are not payloads.
            let mut parts: Vec<String> = split_trimmed_non_empty(line, ' ')
                .into_iter()
                .map(str::to_string)
                .collect();
            if let Some(position) = parts
                .iter()
                .enumerate()
                .skip(PAYLOAD_START_INDEX)
                .find(|(_, part)| part.as_str() == payload_type)
                .map(|(i, _)| i)
            {
                // Shifts the parts before the payload over by one, and puts the
                // payload first. This is the same as the C++ loop and the copy.
                if let Some(range) = parts.get_mut(PAYLOAD_START_INDEX..=position) {
                    range.rotate_right(1);
                }
            }
            *line = parts.join(" ");
            break;
        }
    }

    /// `FindCodecPayloads()`: the payloads of `codec`, found on the `a=rtpmap`
    /// lines.
    fn find_codec_payloads(&self, codec: &str) -> Vec<Payload> {
        let mut results = Vec::new();
        for (index, line) in self.sdp_lines.iter().enumerate() {
            if !line.starts_with(RTP_MAP_PREFIX) {
                continue;
            }
            let Some(space_pos) = line.find(' ') else {
                continue;
            };
            let slash_pos = space_pos + 1 + codec.len();
            let codec_matches = line.get(space_pos + 1..slash_pos) == Some(codec);
            if codec_matches && line.as_bytes().get(slash_pos) == Some(&b'/') {
                let payload_type = line
                    .get(RTP_MAP_PREFIX.len()..space_pos)
                    .unwrap_or_default();
                results.push(Payload {
                    index,
                    payload_type: payload_type.to_string(),
                });
            }
        }
        results
    }

    /// `FindCodecPayloads()` with an fmtp parameter: when an `a=fmtp` line has
    /// `fmtp_param` and belongs to one of the payloads, only that payload is
    /// returned. Otherwise all the payloads are returned.
    fn find_codec_payloads_with_fmtp(&self, codec: &str, fmtp_param: &str) -> Vec<Payload> {
        let payloads = self.find_codec_payloads(codec);
        // Nothing to filter when there is no payload or no parameter.
        if payloads.is_empty() || fmtp_param.is_empty() {
            return payloads;
        }

        for line in &self.sdp_lines {
            if !line.starts_with(FMTP_LINE_PREFIX) {
                continue;
            }

            // An fmtp line with the parameter, whose payload is one of ours.
            if line.contains(fmtp_param) {
                for payload in &payloads {
                    let fmtp_with_payload =
                        format!("{}{} ", FMTP_LINE_PREFIX, payload.payload_type);
                    if line.starts_with(&fmtp_with_payload) {
                        return vec![payload.clone()];
                    }
                }
            }
        }

        // No fmtp line matched, so return the payloads as they are.
        payloads
    }
}

/// `GetFmtpFragmentForSdpVideoFormat()`: the `key=value` fragment that selects
/// the profile of a VP9 or AV1 format, or an empty string.
fn get_fmtp_fragment_for_sdp_video_format(format: &SdpVideoFormat) -> String {
    let fmtp_profile_key = if format.name == VP9_CODEC_NAME {
        VP9_PROFILE_ID
    } else if format.name == AV1_CODEC_NAME {
        AV1_FMTP_PROFILE
    } else {
        return String::new();
    };

    match format.parameters.get(fmtp_profile_key) {
        Some(value) => format!("{fmtp_profile_key}={value}"),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL_VIDEO_LINE: &str =
        "m=video 9 UDP/TLS/RTP/SAVPF 96 97 98 99 35 36 45 46 47 48 119 120";

    /// The SDP of the preferred-codec tests, with `video_line` as its video line.
    fn preferred_codec_format_string(video_line: &str) -> String {
        format!(
            "a=group:BUNDLE video\r\n\
             {video_line}\r\n\
             a=rtpmap:96 VP8/90000\r\n\
             a=rtcp-fb:96 goog-remb\r\n\
             a=rtpmap:97 rtx/90000\r\n\
             a=fmtp:97 apt=96\r\n\
             a=rtpmap:98 VP9/90000\r\n\
             a=rtcp-fb:98 goog-remb\r\n\
             a=fmtp:98 profile-id=0\r\n\
             a=rtpmap:99 rtx/90000\r\n\
             a=fmtp:99 apt=98\r\n\
             a=rtpmap:35 VP9/90000\r\n\
             a=rtcp-fb:35 transport-cc\r\n\
             a=fmtp:35 profile-id=1\r\n\
             a=rtpmap:36 rtx/90000\r\n\
             a=fmtp:36 apt=35\r\n\
             a=rtpmap:45 AV1/90000\r\n\
             a=rtcp-fb:45 transport-cc\r\n\
             a=fmtp:45 level-idx=5;profile=0;tier=0\r\n\
             a=rtpmap:46 rtx/90000\r\n\
             a=fmtp:46 apt=45\r\n\
             a=rtpmap:47 AV1/90000\r\n\
             a=rtcp-fb:47 transport-cc\r\n\
             a=fmtp:47 level-idx=5;profile=1;tier=0\r\n\
             a=rtpmap:48 rtx/90000\r\n\
             a=fmtp:48 apt=47\r\n\
             a=rtpmap:119 red/90000\r\n\
             a=rtpmap:120 rtx/90000\r\n\
             a=fmtp:120 apt=119\r\n"
        )
    }

    #[test]
    fn normalize() {
        let sdp_message = SdpMessage::new("a=foo\n\r\nb=bar");
        assert_eq!(sdp_message.to_sdp_string(), "a=foo\r\nb=bar\r\n");
    }

    #[test]
    fn normalized_for_signature() {
        let sdp_message = SdpMessage::new("a=foo\nb=bar\r\n");
        assert_eq!(sdp_message.normalized_for_signature(), "a=foo\nb=bar\n");
    }

    #[test]
    fn add_codec_parameter() {
        let source_sdp = "a=group:BUNDLE video\n\
                          m=video 9 UDP/TLS/RTP/SAVPF 96\n\
                          a=rtpmap:96 VP8/90000\n\
                          a=rtcp-fb:96 transport-cc\n";
        let mut sdp_message = SdpMessage::new(source_sdp);
        assert!(sdp_message.add_codec_parameter("VP8", "test_param=1"));
        assert_eq!(
            sdp_message.to_sdp_string(),
            "a=group:BUNDLE video\r\n\
             m=video 9 UDP/TLS/RTP/SAVPF 96\r\n\
             a=rtpmap:96 VP8/90000\r\n\
             a=fmtp:96 test_param=1\r\n\
             a=rtcp-fb:96 transport-cc\r\n"
        );
    }

    #[test]
    fn add_codec_parameter_missing_codec() {
        let source_sdp = "a=group:BUNDLE audio video\r\n\
                          m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n\
                          a=extmap:1 urn:ietf:params:rtp-hdrext:ssrc-audio-level\r\n\
                          a=rtpmap:111 opus/48000/2\r\n\
                          a=rtcp-fb:111 transport-cc\r\n\
                          m=video 9 UDP/TLS/RTP/SAVPF 96\r\n\
                          a=rtpmap:96 VP9/90000\r\n\
                          a=rtcp-fb:96 transport-cc\r\n\
                          m=application 9 DTLS/SCTP 5000\r\n";
        let mut sdp_message = SdpMessage::new(source_sdp);
        assert!(!sdp_message.add_codec_parameter("VP8", "test_param=1"));
        assert_eq!(sdp_message.to_sdp_string(), source_sdp);
    }

    #[test]
    fn add_codec_parameter_multiple_types() {
        let source_sdp = "a=group:BUNDLE video\n\
                          m=video 9 UDP/TLS/RTP/SAVPF 96 97 98 99\n\
                          a=rtpmap:96 VP8/90000\n\
                          a=rtcp-fb:96 transport-cc\n\
                          a=rtpmap:97 VP9/90000\n\
                          a=rtcp-fb:97 transport-cc\n\
                          a=rtpmap:98 VP8/90000\n\
                          a=rtcp-fb:98 transport-cc\n\
                          a=rtpmap:99 VP8/90000\n\
                          a=rtcp-fb:99 transport-cc\n";
        let mut sdp_message = SdpMessage::new(source_sdp);
        assert!(sdp_message.add_codec_parameter("VP8", "test_param=1"));
        assert_eq!(
            sdp_message.to_sdp_string(),
            "a=group:BUNDLE video\r\n\
             m=video 9 UDP/TLS/RTP/SAVPF 96 97 98 99\r\n\
             a=rtpmap:96 VP8/90000\r\n\
             a=fmtp:96 test_param=1\r\n\
             a=rtcp-fb:96 transport-cc\r\n\
             a=rtpmap:97 VP9/90000\r\n\
             a=rtcp-fb:97 transport-cc\r\n\
             a=rtpmap:98 VP8/90000\r\n\
             a=fmtp:98 test_param=1\r\n\
             a=rtcp-fb:98 transport-cc\r\n\
             a=rtpmap:99 VP8/90000\r\n\
             a=fmtp:99 test_param=1\r\n\
             a=rtcp-fb:99 transport-cc\r\n"
        );
    }

    #[test]
    fn set_preferred_video_format_payload_exists_vp8() {
        let original = preferred_codec_format_string(ORIGINAL_VIDEO_LINE);
        let mut sdp_message = SdpMessage::new(&original);
        sdp_message.set_preferred_video_format(&SdpVideoFormat::vp8());
        assert_eq!(sdp_message.to_sdp_string(), original);
    }

    #[test]
    fn set_preferred_video_format_payload_exists_vp9_profile0() {
        let mut sdp_message = SdpMessage::new(&preferred_codec_format_string(ORIGINAL_VIDEO_LINE));
        sdp_message.set_preferred_video_format(&SdpVideoFormat::vp9_profile0());
        assert_eq!(
            sdp_message.to_sdp_string(),
            preferred_codec_format_string(
                "m=video 9 UDP/TLS/RTP/SAVPF 98 96 97 99 35 36 45 46 47 48 119 120"
            )
        );
    }

    #[test]
    fn set_preferred_video_format_payload_exists_vp9_profile1() {
        let mut sdp_message = SdpMessage::new(&preferred_codec_format_string(ORIGINAL_VIDEO_LINE));
        sdp_message.set_preferred_video_format(&SdpVideoFormat::vp9_profile1());
        assert_eq!(
            sdp_message.to_sdp_string(),
            preferred_codec_format_string(
                "m=video 9 UDP/TLS/RTP/SAVPF 35 96 97 98 99 36 45 46 47 48 119 120"
            )
        );
    }

    #[test]
    fn set_preferred_video_format_payload_does_not_exist_vp9_profile2() {
        let original = preferred_codec_format_string(ORIGINAL_VIDEO_LINE);
        let mut sdp_message = SdpMessage::new(&original);
        sdp_message.set_preferred_video_format(&SdpVideoFormat::vp9_profile2());
        assert_eq!(sdp_message.to_sdp_string(), original);
    }

    #[test]
    fn set_preferred_video_format_payload_exists_av1_profile0() {
        let mut sdp_message = SdpMessage::new(&preferred_codec_format_string(ORIGINAL_VIDEO_LINE));
        sdp_message.set_preferred_video_format(&SdpVideoFormat::av1_profile0());
        assert_eq!(
            sdp_message.to_sdp_string(),
            preferred_codec_format_string(
                "m=video 9 UDP/TLS/RTP/SAVPF 45 96 97 98 99 35 36 46 47 48 119 120"
            )
        );
    }

    #[test]
    fn set_preferred_video_format_payload_exists_av1_profile1() {
        let mut sdp_message = SdpMessage::new(&preferred_codec_format_string(ORIGINAL_VIDEO_LINE));
        sdp_message.set_preferred_video_format(&SdpVideoFormat::av1_profile1());
        assert_eq!(
            sdp_message.to_sdp_string(),
            preferred_codec_format_string(
                "m=video 9 UDP/TLS/RTP/SAVPF 47 96 97 98 99 35 36 45 46 48 119 120"
            )
        );
    }

    #[test]
    fn set_preferred_video_format_payload_does_not_exist_h264() {
        let original = preferred_codec_format_string(ORIGINAL_VIDEO_LINE);
        let mut sdp_message = SdpMessage::new(&original);
        sdp_message.set_preferred_video_format(&SdpVideoFormat::h264());
        assert_eq!(sdp_message.to_sdp_string(), original);
    }

    #[test]
    fn truncated_rtpmap_does_not_crash() {
        let truncated_sdp = "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n\
                             a=rtpmap:111 opus\r\n";
        let mut sdp_message = SdpMessage::new(truncated_sdp);
        assert!(!sdp_message.add_codec_parameter("opus", "stereo=1"));
        assert_eq!(sdp_message.to_sdp_string(), truncated_sdp);
    }
}
