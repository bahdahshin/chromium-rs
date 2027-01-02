// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/demuxer_memory_limit_cast.cc`.
//!
//! The C++ `base::ByteSize` is a `usize` of bytes here, as in
//! `media-base-s6::demuxer_memory_limit`.

use media_base_s1::channel_layout::channel_layout_to_channel_count;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s3::video_codecs::VideoCodec;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::demuxer::DemuxerType;
use media_base_s6::demuxer_memory_limit::internal;

/// `media::GetDemuxerStreamAudioMemoryLimit`. A null config gives the low
/// limit. A valid config gets the medium limit for the multichannel and
/// surround codecs, and for AAC with five or more channels.
pub fn get_demuxer_stream_audio_memory_limit(audio_config: Option<&AudioDecoderConfig>) -> usize {
    let Some(audio_config) = audio_config else {
        return internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW;
    };
    debug_assert!(audio_config.is_valid_config());
    match audio_config.codec() {
        AudioCodec::Eac3
        | AudioCodec::Ac3
        | AudioCodec::Dts
        | AudioCodec::DtsXp2
        | AudioCodec::Dtse
        | AudioCodec::MpegHAudio => internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM,
        AudioCodec::Aac => {
            if channel_layout_to_channel_count(audio_config.channel_layout()) >= 5 {
                internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
            } else {
                internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW
            }
        }
        _ => internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW,
    }
}

/// `media::GetDemuxerStreamVideoMemoryLimit`. The FFmpeg demuxer always gets
/// the default limit. The chunk demuxer gets the low limit for a null config,
/// and otherwise the medium limit for VP9, HEVC and Dolby Vision.
pub fn get_demuxer_stream_video_memory_limit(
    demuxer_type: DemuxerType,
    video_config: Option<&VideoDecoderConfig>,
) -> usize {
    match demuxer_type {
        DemuxerType::FFmpegDemuxer => internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_DEFAULT,
        DemuxerType::ChunkDemuxer => {
            let Some(video_config) = video_config else {
                return internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW;
            };
            debug_assert!(video_config.is_valid_config());
            match video_config.codec() {
                VideoCodec::VP9 | VideoCodec::HEVC | VideoCodec::DolbyVision => {
                    internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_MEDIUM
                }
                _ => internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW,
            }
        }
        _ => internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW,
    }
}

/// `media::GetDemuxerMemoryLimit`: the audio and video limits added together,
/// with no stream config.
pub fn get_demuxer_memory_limit(demuxer_type: DemuxerType) -> usize {
    get_demuxer_stream_audio_memory_limit(None)
        + get_demuxer_stream_video_memory_limit(demuxer_type, None)
}

#[cfg(test)]
#[path = "demuxer_memory_limit_cast_tests.rs"]
mod tests;
