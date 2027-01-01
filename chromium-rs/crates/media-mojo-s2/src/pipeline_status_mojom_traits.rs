// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/pipeline_status_mojom_traits.h`. The header has
//! only the `StructTraits` of `media::PipelineStatistics`,
//! `media::AudioPipelineInfo` and `media::VideoPipelineInfo`, all inline, and
//! no `.cc` file.
//!
//! The data views hold the fields that the generated reader gives to `Read`.
//! The enum fields are already values of their Rust enums. The wire encoding
//! of mojo is not ported.

use media_base_s5::pipeline_status::{
    AudioPipelineInfo, EncryptionType, PipelineStatistics, VideoPipelineInfo,
};

/// The data views of `media.mojom` that this file reads.
pub mod mojom {
    use super::*;
    use media_base_s5::decoder::{AudioDecoderType, VideoDecoderType};

    /// `media.mojom.PipelineStatistics`. The fields that the C++ traits do not
    /// read are left out.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct PipelineStatisticsDataView {
        pub audio_bytes_decoded: u64,
        pub video_bytes_decoded: u64,
        pub video_frames_decoded: u32,
        pub video_frames_dropped: u32,
        pub audio_memory_usage: i64,
        pub video_memory_usage: i64,
    }

    /// `media.mojom.AudioPipelineInfo`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AudioPipelineInfoDataView {
        pub is_platform_decoder: bool,
        pub has_decrypting_demuxer_stream: bool,
        pub encryption_type: EncryptionType,
        pub decoder_type: AudioDecoderType,
    }

    /// `media.mojom.VideoPipelineInfo`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct VideoPipelineInfoDataView {
        pub is_platform_decoder: bool,
        pub has_decrypting_demuxer_stream: bool,
        pub encryption_type: EncryptionType,
        pub decoder_type: VideoDecoderType,
    }
}

use mojom::{AudioPipelineInfoDataView, PipelineStatisticsDataView, VideoPipelineInfoDataView};

/// `StructTraits<PipelineStatisticsDataView, PipelineStatistics>`.
pub struct PipelineStatisticsStructTraits;

impl PipelineStatisticsStructTraits {
    /// Bytes of audio decoded.
    pub fn audio_bytes_decoded(input: &PipelineStatistics) -> u64 {
        input.audio_bytes_decoded
    }

    /// Bytes of video decoded.
    pub fn video_bytes_decoded(input: &PipelineStatistics) -> u64 {
        input.video_bytes_decoded
    }

    /// Video frames decoded.
    pub fn video_frames_decoded(input: &PipelineStatistics) -> u32 {
        input.video_frames_decoded
    }

    /// Video frames dropped.
    pub fn video_frames_dropped(input: &PipelineStatistics) -> u32 {
        input.video_frames_dropped
    }

    /// Memory used by audio.
    pub fn audio_memory_usage(input: &PipelineStatistics) -> i64 {
        input.audio_memory_usage
    }

    /// Memory used by video.
    pub fn video_memory_usage(input: &PipelineStatistics) -> i64 {
        input.video_memory_usage
    }

    /// `Read`: copies the fields that the mojom struct has. The other fields
    /// keep their default values, as in the C++ `PipelineStatistics`.
    pub fn read(data: &PipelineStatisticsDataView) -> Option<PipelineStatistics> {
        Some(PipelineStatistics {
            audio_bytes_decoded: data.audio_bytes_decoded,
            video_bytes_decoded: data.video_bytes_decoded,
            video_frames_decoded: data.video_frames_decoded,
            video_frames_dropped: data.video_frames_dropped,
            audio_memory_usage: data.audio_memory_usage,
            video_memory_usage: data.video_memory_usage,
            ..PipelineStatistics::default()
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &PipelineStatistics) -> PipelineStatisticsDataView {
        PipelineStatisticsDataView {
            audio_bytes_decoded: Self::audio_bytes_decoded(input),
            video_bytes_decoded: Self::video_bytes_decoded(input),
            video_frames_decoded: Self::video_frames_decoded(input),
            video_frames_dropped: Self::video_frames_dropped(input),
            audio_memory_usage: Self::audio_memory_usage(input),
            video_memory_usage: Self::video_memory_usage(input),
        }
    }
}

/// `StructTraits<AudioPipelineInfoDataView, AudioPipelineInfo>`.
pub struct AudioPipelineInfoStructTraits;

impl AudioPipelineInfoStructTraits {
    /// The decoder type.
    pub fn decoder_type(input: &AudioPipelineInfo) -> media_base_s5::decoder::AudioDecoderType {
        input.decoder_type
    }

    /// Whether the decoder is a platform decoder.
    pub fn is_platform_decoder(input: &AudioPipelineInfo) -> bool {
        input.is_platform_decoder
    }

    /// Whether a decrypting demuxer stream is used.
    pub fn has_decrypting_demuxer_stream(input: &AudioPipelineInfo) -> bool {
        input.has_decrypting_demuxer_stream
    }

    /// The encryption type.
    pub fn encryption_type(input: &AudioPipelineInfo) -> EncryptionType {
        input.encryption_type
    }

    /// `Read`.
    pub fn read(data: &AudioPipelineInfoDataView) -> Option<AudioPipelineInfo> {
        Some(AudioPipelineInfo {
            is_platform_decoder: data.is_platform_decoder,
            has_decrypting_demuxer_stream: data.has_decrypting_demuxer_stream,
            encryption_type: data.encryption_type,
            decoder_type: data.decoder_type,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &AudioPipelineInfo) -> AudioPipelineInfoDataView {
        AudioPipelineInfoDataView {
            is_platform_decoder: Self::is_platform_decoder(input),
            has_decrypting_demuxer_stream: Self::has_decrypting_demuxer_stream(input),
            encryption_type: Self::encryption_type(input),
            decoder_type: Self::decoder_type(input),
        }
    }
}

/// `StructTraits<VideoPipelineInfoDataView, VideoPipelineInfo>`.
pub struct VideoPipelineInfoStructTraits;

impl VideoPipelineInfoStructTraits {
    /// The decoder type.
    pub fn decoder_type(input: &VideoPipelineInfo) -> media_base_s5::decoder::VideoDecoderType {
        input.decoder_type
    }

    /// Whether the decoder is a platform decoder.
    pub fn is_platform_decoder(input: &VideoPipelineInfo) -> bool {
        input.is_platform_decoder
    }

    /// Whether a decrypting demuxer stream is used.
    pub fn has_decrypting_demuxer_stream(input: &VideoPipelineInfo) -> bool {
        input.has_decrypting_demuxer_stream
    }

    /// The encryption type.
    pub fn encryption_type(input: &VideoPipelineInfo) -> EncryptionType {
        input.encryption_type
    }

    /// `Read`.
    pub fn read(data: &VideoPipelineInfoDataView) -> Option<VideoPipelineInfo> {
        Some(VideoPipelineInfo {
            is_platform_decoder: data.is_platform_decoder,
            has_decrypting_demuxer_stream: data.has_decrypting_demuxer_stream,
            encryption_type: data.encryption_type,
            decoder_type: data.decoder_type,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &VideoPipelineInfo) -> VideoPipelineInfoDataView {
        VideoPipelineInfoDataView {
            is_platform_decoder: Self::is_platform_decoder(input),
            has_decrypting_demuxer_stream: Self::has_decrypting_demuxer_stream(input),
            encryption_type: Self::encryption_type(input),
            decoder_type: Self::decoder_type(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_round_trip_the_fields_of_the_mojom_struct() {
        let input = PipelineStatistics {
            audio_bytes_decoded: 1,
            video_bytes_decoded: 2,
            video_frames_decoded: 3,
            video_frames_dropped: 4,
            audio_memory_usage: 5,
            video_memory_usage: 6,
            ..PipelineStatistics::default()
        };
        let output = PipelineStatisticsStructTraits::read(
            &PipelineStatisticsStructTraits::to_data_view(&input),
        )
        .expect("valid");
        assert_eq!(output.audio_bytes_decoded, 1);
        assert_eq!(output.video_bytes_decoded, 2);
        assert_eq!(output.video_frames_decoded, 3);
        assert_eq!(output.video_frames_dropped, 4);
        assert_eq!(output.audio_memory_usage, 5);
        assert_eq!(output.video_memory_usage, 6);
    }
}
