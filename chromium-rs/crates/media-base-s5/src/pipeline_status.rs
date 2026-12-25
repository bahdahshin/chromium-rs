// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/pipeline_status.h` and `pipeline_status.cc`.
//!
//! The pipeline status codes, the status callbacks, the pipeline info of the
//! audio and video decoders, and the statistics of the pipeline.
//!
//! The numeric values of the codes are persisted to logs, so they are not
//! renumbered. Code 7 is not used by C++ and is not defined here.

use crate::decoder::{AudioDecoderType, DecoderTypeName, VideoDecoderType};
use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s4::status::{
    StatusCodeType, StatusCodes, StatusGroupType, TypedStatus, TypedStatusTraits,
};
use std::fmt;
use std::rc::Rc;

/// The codes of `PipelineStatus`. The C++ `PipelineStatusCodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum PipelineStatusCodes {
    PipelineOk = 0,
    // Deprecated: PIPELINE_ERROR_URL_NOT_FOUND = 1,
    PipelineErrorNetwork = 2,
    PipelineErrorDecode = 3,
    // Deprecated: PIPELINE_ERROR_DECRYPT = 4,
    PipelineErrorAbort = 5,
    PipelineErrorInitializationFailed = 6,
    PipelineErrorCouldNotRender = 8,
    PipelineErrorRead = 9,
    // Deprecated: PIPELINE_ERROR_OPERATION_PENDING = 10,
    PipelineErrorInvalidState = 11,

    // Demuxer related errors.
    DemuxerErrorCouldNotOpen = 12,
    DemuxerErrorCouldNotParse = 13,
    DemuxerErrorNoSupportedStreams = 14,

    // Decoder related errors.
    DecoderErrorNotSupported = 15,

    // ChunkDemuxer related errors.
    ChunkDemuxerErrorAppendFailed = 16,
    ChunkDemuxerErrorEosStatusDecodeError = 17,
    ChunkDemuxerErrorEosStatusNetworkError = 18,

    // Audio rendering errors.
    AudioRendererError = 19,

    // Deprecated: AUDIO_RENDERER_ERROR_SPLICE_FAILED = 20,
    PipelineErrorExternalRendererFailed = 21,

    // Android only. Used as a signal to fall back to the HLS demuxer if it is
    // enabled.
    DemuxerErrorDetectedHls = 22,

    // Used when hardware context is reset (e.g. OS sleep/resume), where we
    // should recreate the Renderer instead of failing the playback first. If
    // followed by another error, we should report as an error since it was not
    // recovered.
    PipelineErrorHardwareContextReset = 23,

    // The remote media component was disconnected unexpectedly, e.g. crash.
    PipelineErrorDisconnected = 24,

    // Bitstream format conversion related errors.
    DemuxerErrorBitstreamConversionFailed = 25,

    // Issued when a component in the pipeline runs out of memory.
    PipelineErrorOutOfMemory = 26,

    // Used when a Progressive Demuxer cannot be created because it is disabled,
    // rather than it being unsupported.
    DemuxerErrorProgressiveDisabled = 27,

    // Used as a signal to fall back to FFmpegDemuxer when SymphoniaDemuxer does
    // not recognize the container, is not enabled for it, or cannot play all of
    // its tracks.
    DemuxerErrorSymphoniaUnsupported = 28,
}

/// `PIPELINE_STATUS_MAX`: the largest value ever logged.
pub const PIPELINE_STATUS_MAX: PipelineStatusCodes =
    PipelineStatusCodes::DemuxerErrorSymphoniaUnsupported;

/// Every code, in the order of the numeric values.
const ALL_PIPELINE_STATUS_CODES: [PipelineStatusCodes; 24] = [
    PipelineStatusCodes::PipelineOk,
    PipelineStatusCodes::PipelineErrorNetwork,
    PipelineStatusCodes::PipelineErrorDecode,
    PipelineStatusCodes::PipelineErrorAbort,
    PipelineStatusCodes::PipelineErrorInitializationFailed,
    PipelineStatusCodes::PipelineErrorCouldNotRender,
    PipelineStatusCodes::PipelineErrorRead,
    PipelineStatusCodes::PipelineErrorInvalidState,
    PipelineStatusCodes::DemuxerErrorCouldNotOpen,
    PipelineStatusCodes::DemuxerErrorCouldNotParse,
    PipelineStatusCodes::DemuxerErrorNoSupportedStreams,
    PipelineStatusCodes::DecoderErrorNotSupported,
    PipelineStatusCodes::ChunkDemuxerErrorAppendFailed,
    PipelineStatusCodes::ChunkDemuxerErrorEosStatusDecodeError,
    PipelineStatusCodes::ChunkDemuxerErrorEosStatusNetworkError,
    PipelineStatusCodes::AudioRendererError,
    PipelineStatusCodes::PipelineErrorExternalRendererFailed,
    PipelineStatusCodes::DemuxerErrorDetectedHls,
    PipelineStatusCodes::PipelineErrorHardwareContextReset,
    PipelineStatusCodes::PipelineErrorDisconnected,
    PipelineStatusCodes::DemuxerErrorBitstreamConversionFailed,
    PipelineStatusCodes::PipelineErrorOutOfMemory,
    PipelineStatusCodes::DemuxerErrorProgressiveDisabled,
    PipelineStatusCodes::DemuxerErrorSymphoniaUnsupported,
];

impl StatusCodes for PipelineStatusCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as u16
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        ALL_PIPELINE_STATUS_CODES
            .iter()
            .copied()
            .find(|code| code.to_status_code() == value)
    }
}

/// The traits of `PipelineStatus`. The C++ `PipelineStatusTraits`.
pub struct PipelineStatusTraits;

impl TypedStatusTraits for PipelineStatusTraits {
    type Codes = PipelineStatusCodes;

    fn group() -> StatusGroupType {
        "PipelineStatus"
    }

    fn ok_enum_value() -> Option<Self::Codes> {
        Some(PipelineStatusCodes::PipelineOk)
    }

    /// `PipelineStatusTraits::ReadableCodeName`: the name of the C++ constant.
    fn readable_code_name(code: Self::Codes) -> Option<&'static str> {
        let name = match code {
            PipelineStatusCodes::PipelineOk => "PIPELINE_OK",
            PipelineStatusCodes::PipelineErrorNetwork => "PIPELINE_ERROR_NETWORK",
            PipelineStatusCodes::PipelineErrorDecode => "PIPELINE_ERROR_DECODE",
            PipelineStatusCodes::PipelineErrorAbort => "PIPELINE_ERROR_ABORT",
            PipelineStatusCodes::PipelineErrorInitializationFailed => {
                "PIPELINE_ERROR_INITIALIZATION_FAILED"
            }
            PipelineStatusCodes::PipelineErrorCouldNotRender => "PIPELINE_ERROR_COULD_NOT_RENDER",
            PipelineStatusCodes::PipelineErrorExternalRendererFailed => {
                "PIPELINE_ERROR_EXTERNAL_RENDERER_FAILED"
            }
            PipelineStatusCodes::PipelineErrorRead => "PIPELINE_ERROR_READ",
            PipelineStatusCodes::PipelineErrorInvalidState => "PIPELINE_ERROR_INVALID_STATE",
            PipelineStatusCodes::PipelineErrorHardwareContextReset => {
                "PIPELINE_ERROR_HARDWARE_CONTEXT_RESET"
            }
            PipelineStatusCodes::PipelineErrorDisconnected => "PIPELINE_ERROR_DISCONNECTED",
            PipelineStatusCodes::PipelineErrorOutOfMemory => "PIPELINE_ERROR_OUT_OF_MEMORY",
            PipelineStatusCodes::DemuxerErrorCouldNotOpen => "DEMUXER_ERROR_COULD_NOT_OPEN",
            PipelineStatusCodes::DemuxerErrorCouldNotParse => "DEMUXER_ERROR_COULD_NOT_PARSE",
            PipelineStatusCodes::DemuxerErrorNoSupportedStreams => {
                "DEMUXER_ERROR_NO_SUPPORTED_STREAMS"
            }
            PipelineStatusCodes::DemuxerErrorDetectedHls => "DEMUXER_ERROR_DETECTED_HLS",
            PipelineStatusCodes::DemuxerErrorProgressiveDisabled => {
                "DEMUXER_ERROR_PROGRESSIVE_DISABLED"
            }
            PipelineStatusCodes::DemuxerErrorSymphoniaUnsupported => {
                "DEMUXER_ERROR_SYMPHONIA_UNSUPPORTED"
            }
            PipelineStatusCodes::DecoderErrorNotSupported => "DECODER_ERROR_NOT_SUPPORTED",
            PipelineStatusCodes::DemuxerErrorBitstreamConversionFailed => {
                "DEMUXER_ERROR_BITSTREAM_CONVERSION_FAILED"
            }
            PipelineStatusCodes::ChunkDemuxerErrorAppendFailed => {
                "CHUNK_DEMUXER_ERROR_APPEND_FAILED"
            }
            PipelineStatusCodes::ChunkDemuxerErrorEosStatusDecodeError => {
                "CHUNK_DEMUXER_ERROR_EOS_STATUS_DECODE_ERROR"
            }
            PipelineStatusCodes::ChunkDemuxerErrorEosStatusNetworkError => {
                "CHUNK_DEMUXER_ERROR_EOS_STATUS_NETWORK_ERROR"
            }
            PipelineStatusCodes::AudioRendererError => "AUDIO_RENDERER_ERROR",
        };
        Some(name)
    }
}

/// `PipelineStatus`: a `TypedStatus` with the codes of [`PipelineStatusTraits`].
pub type PipelineStatus = TypedStatus<PipelineStatusTraits>;

/// `PipelineStatusToString`: the readable name of the code of `status`.
pub fn pipeline_status_to_string(status: &PipelineStatus) -> String {
    match status.code() {
        Some(code) => PipelineStatusTraits::readable_code_name(code)
            .unwrap_or_default()
            .to_owned(),
        None => String::new(),
    }
}

/// The C++ `operator<<(std::ostream&, const PipelineStatus&)`: writes the
/// readable name of the code.
pub fn write_pipeline_status<W: fmt::Write>(out: &mut W, status: &PipelineStatus) -> fmt::Result {
    out.write_str(&pipeline_status_to_string(status))
}

/// `PipelineStatusCallback`: a callback that runs once with the status.
pub type PipelineStatusCallback = Box<dyn FnOnce(PipelineStatus)>;

/// `RepeatingPipelineStatusCallback`: a callback that can run many times.
pub type RepeatingPipelineStatusCallback = Rc<dyn Fn(PipelineStatus)>;

/// The C++ `EncryptionType`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum EncryptionType {
    /// No corresponding audio/video stream.
    #[default]
    None = 0,
    /// Stream is clear (not encrypted).
    Clear = 1,
    /// Stream is encrypted without clear lead.
    Encrypted = 2,
    /// Stream is encrypted but has clear lead.
    EncryptedWithClearLead = 3,
}

/// `EncryptionType::kMaxValue`.
pub const ENCRYPTION_TYPE_MAX_VALUE: EncryptionType = EncryptionType::EncryptedWithClearLead;

/// The C++ `PipelineInfo<DecoderType>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineInfo<DecoderType> {
    pub is_platform_decoder: bool,
    pub has_decrypting_demuxer_stream: bool,
    pub decoder_type: DecoderType,
    pub encryption_type: EncryptionType,
}

/// `AudioPipelineInfo`.
pub type AudioPipelineInfo = PipelineInfo<AudioDecoderType>;

/// `VideoPipelineInfo`.
pub type VideoPipelineInfo = PipelineInfo<VideoDecoderType>;

impl<DecoderType: DecoderTypeName> fmt::Display for PipelineInfo<DecoderType> {
    /// The C++ `operator<<` of `PipelineInfo`. The booleans are written as 0 and
    /// 1, as `std::ostream` writes them without `boolalpha`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{decoder_type:{},is_platform_decoder:{},has_decrypting_demuxer_stream:{},encryption_type:{}}}",
            self.decoder_type.decoder_name(),
            u8::from(self.is_platform_decoder),
            u8::from(self.has_decrypting_demuxer_stream),
            self.encryption_type as i32
        )
    }
}

/// `PipelineStatistics`: the statistics of the pipeline. The C++ default
/// constructor is the `Default` implementation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipelineStatistics {
    pub audio_bytes_decoded: u64,
    pub video_bytes_decoded: u64,
    pub video_frames_decoded: u32,
    pub video_frames_dropped: u32,
    pub video_frames_decoded_power_efficient: u32,

    pub audio_memory_usage: i64,
    pub video_memory_usage: i64,

    pub video_keyframe_distance_average: TimeDelta,

    /// NOTE: frame duration should reflect changes to playback rate.
    pub video_frame_duration_average: TimeDelta,

    // Note: Keep these fields at the end of the structure, if you move them you
    // need to also update the test ProtoUtilsTest::PipelineStatisticsConversion.
    pub audio_pipeline_info: AudioPipelineInfo,
    pub video_pipeline_info: VideoPipelineInfo,
}

impl Default for PipelineStatistics {
    fn default() -> Self {
        Self {
            audio_bytes_decoded: 0,
            video_bytes_decoded: 0,
            video_frames_decoded: 0,
            video_frames_dropped: 0,
            video_frames_decoded_power_efficient: 0,
            audio_memory_usage: 0,
            video_memory_usage: 0,
            video_keyframe_distance_average: NO_TIMESTAMP,
            video_frame_duration_average: NO_TIMESTAMP,
            audio_pipeline_info: AudioPipelineInfo::default(),
            video_pipeline_info: VideoPipelineInfo::default(),
        }
    }
}

/// `StatisticsCB`: a callback that is given the statistics.
pub type StatisticsCb = Rc<dyn Fn(&PipelineStatistics)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_names_and_group() {
        assert_eq!(PipelineStatusTraits::group(), "PipelineStatus");
        assert_eq!(
            PipelineStatusTraits::ok_enum_value(),
            Some(PipelineStatusCodes::PipelineOk)
        );
        assert_eq!(
            pipeline_status_to_string(&PipelineStatus::from_code(
                PipelineStatusCodes::PipelineErrorNetwork
            )),
            "PIPELINE_ERROR_NETWORK"
        );
        assert_eq!(
            pipeline_status_to_string(&PipelineStatus::from_code(
                PipelineStatusCodes::DemuxerErrorSymphoniaUnsupported
            )),
            "DEMUXER_ERROR_SYMPHONIA_UNSUPPORTED"
        );
    }

    #[test]
    fn numeric_values_round_trip() {
        for code in ALL_PIPELINE_STATUS_CODES {
            let value = code.to_status_code();
            assert_eq!(PipelineStatusCodes::from_status_code(value), Some(code));
            assert!(PipelineStatusTraits::readable_code_name(code).is_some());
        }
        assert_eq!(PIPELINE_STATUS_MAX.to_status_code(), 28);
        // Code 7 is not used.
        assert_eq!(PipelineStatusCodes::from_status_code(7), None);
    }

    #[test]
    fn statistics_defaults() {
        let stats = PipelineStatistics::default();
        assert_eq!(stats.audio_bytes_decoded, 0);
        assert_eq!(stats.video_keyframe_distance_average, NO_TIMESTAMP);
        assert_eq!(stats.video_frame_duration_average, NO_TIMESTAMP);
        assert_eq!(
            stats.audio_pipeline_info.decoder_type,
            AudioDecoderType::Unknown
        );
        assert_eq!(
            stats.video_pipeline_info.encryption_type,
            EncryptionType::None
        );
        assert_eq!(stats, PipelineStatistics::default());
    }

    #[test]
    fn pipeline_info_output() {
        let info = VideoPipelineInfo {
            is_platform_decoder: true,
            has_decrypting_demuxer_stream: false,
            decoder_type: VideoDecoderType::Vaapi,
            encryption_type: EncryptionType::Encrypted,
        };
        assert_eq!(
            info.to_string(),
            "{decoder_type:VaapiVideoDecoder,is_platform_decoder:1,has_decrypting_demuxer_stream:0,encryption_type:2}"
        );
    }
}
