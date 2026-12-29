// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/hls_demuxer_status.h`: the status codes of the HLS
//! demuxer.

use media_base_s4::status::{
    StatusCodeType, StatusCodes, StatusGroupType, TypedStatus, TypedStatusTraits,
};

/// `HlsDemuxerStatusTraits::Codes`. The numeric values are reported to
/// metrics, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HlsDemuxerStatusCodes {
    /// `kOk`.
    Ok = 0,
    /// The segment was fetched, but there are no bytes.
    NoSegmentData = 1,
    /// The manifest metadata is not sufficient to parse the content.
    InsufficientCryptoMetadata = 2,
    /// The decryption step failed.
    FailedToDecryptSegment = 3,
    /// The method type (AES, none, etc...) was not supported.
    UnsupportedCryptoMethod = 4,
    /// The container format (mp4, ts, etc...) was not supported.
    UnsupportedContainer = 5,
    /// Multivariant playlists aren't allowed to load other multivariant
    /// playlists.
    RecursiveMultivariantPlaylists = 6,
    /// There are no supported renditions for this multivariant playlist.
    NoRenditions = 7,
    /// The manifest failed to parse.
    InvalidManifest = 8,
    /// Wrapper for the HLS network stack error: an error such as 404, CORS or
    /// an https downgrade.
    NetworkReadError = 9,
    /// The HLS demuxer aborted its own network call.
    NetworkReadAborted = 10,
    /// The request was made after the network stack was stopped.
    NetworkReadStopped = 11,
    /// When fetching an updated media playlist for live content, a
    /// multivariant playlist was returned instead.
    UpdateRequiresMediaPlaylist = 12,
    /// Adding a new role to chunk demuxer failed because the mime type was bad.
    InvalidMimeType = 13,
    /// One rendition is live and one is VOD, and these cannot mix.
    MixedVodLiveRenditions = 14,
    /// The playback rate for live content is only allowed at 1 or 0.
    InvalidLivePlaybackRate = 15,
    /// The loaded ranges are after the media time, so no content can be served.
    InvalidLoadedRanges = 16,
    /// Data could not be appended to chunk demuxer.
    CouldNotAppendData = 17,
    /// When no data was ever loaded from segments, initialization fails with
    /// this error.
    NoDataEverAppended = 18,
    /// The file:// data scheme is not allowed in HLS.
    InvalidContentScheme = 19,
}

/// `HlsDemuxerStatusTraits::kMaxValue`: the highest value ever used.
pub const HLS_DEMUXER_STATUS_MAX_VALUE: StatusCodeType = 19;

const ALL_CODES: [HlsDemuxerStatusCodes; 20] = [
    HlsDemuxerStatusCodes::Ok,
    HlsDemuxerStatusCodes::NoSegmentData,
    HlsDemuxerStatusCodes::InsufficientCryptoMetadata,
    HlsDemuxerStatusCodes::FailedToDecryptSegment,
    HlsDemuxerStatusCodes::UnsupportedCryptoMethod,
    HlsDemuxerStatusCodes::UnsupportedContainer,
    HlsDemuxerStatusCodes::RecursiveMultivariantPlaylists,
    HlsDemuxerStatusCodes::NoRenditions,
    HlsDemuxerStatusCodes::InvalidManifest,
    HlsDemuxerStatusCodes::NetworkReadError,
    HlsDemuxerStatusCodes::NetworkReadAborted,
    HlsDemuxerStatusCodes::NetworkReadStopped,
    HlsDemuxerStatusCodes::UpdateRequiresMediaPlaylist,
    HlsDemuxerStatusCodes::InvalidMimeType,
    HlsDemuxerStatusCodes::MixedVodLiveRenditions,
    HlsDemuxerStatusCodes::InvalidLivePlaybackRate,
    HlsDemuxerStatusCodes::InvalidLoadedRanges,
    HlsDemuxerStatusCodes::CouldNotAppendData,
    HlsDemuxerStatusCodes::NoDataEverAppended,
    HlsDemuxerStatusCodes::InvalidContentScheme,
];

impl StatusCodes for HlsDemuxerStatusCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        ALL_CODES
            .iter()
            .copied()
            .find(|code| code.to_status_code() == value)
    }
}

/// `HlsDemuxerStatusTraits`: the traits of [`HlsDemuxerStatus`].
pub struct HlsDemuxerStatusTraits;

impl TypedStatusTraits for HlsDemuxerStatusTraits {
    type Codes = HlsDemuxerStatusCodes;

    fn group() -> StatusGroupType {
        "HlsDemuxerStatus"
    }

    fn ok_enum_value() -> Option<Self::Codes> {
        Some(HlsDemuxerStatusCodes::Ok)
    }

    /// `ReadableCodeName`. Every code has a name, and `kOk` is "OK".
    fn readable_code_name(code: Self::Codes) -> Option<&'static str> {
        Some(match code {
            HlsDemuxerStatusCodes::Ok => "OK",
            HlsDemuxerStatusCodes::NoSegmentData => "No segment data",
            HlsDemuxerStatusCodes::InsufficientCryptoMetadata => "Insufficient crypto metadata",
            HlsDemuxerStatusCodes::FailedToDecryptSegment => "Failed to decrypt segment",
            HlsDemuxerStatusCodes::UnsupportedCryptoMethod => "Unsupported crypto method",
            HlsDemuxerStatusCodes::UnsupportedContainer => "Unsupported container",
            HlsDemuxerStatusCodes::RecursiveMultivariantPlaylists => {
                "Recursive multivariant playlists"
            }
            HlsDemuxerStatusCodes::NoRenditions => "No renditions",
            HlsDemuxerStatusCodes::InvalidManifest => "Invalid manifest",
            HlsDemuxerStatusCodes::NetworkReadError => "Network read error",
            HlsDemuxerStatusCodes::NetworkReadAborted => "Network read aborted",
            HlsDemuxerStatusCodes::NetworkReadStopped => "Network read stopped",
            HlsDemuxerStatusCodes::UpdateRequiresMediaPlaylist => "Update requires media playlist",
            HlsDemuxerStatusCodes::InvalidMimeType => "Invalid mime type",
            HlsDemuxerStatusCodes::MixedVodLiveRenditions => "Mixed VOD and live renditions",
            HlsDemuxerStatusCodes::InvalidLivePlaybackRate => "Invalid live playback rate",
            HlsDemuxerStatusCodes::InvalidLoadedRanges => "Loaded ranges conflict with media time",
            HlsDemuxerStatusCodes::CouldNotAppendData => "Could not append data to ChunkDemuxer",
            HlsDemuxerStatusCodes::NoDataEverAppended => "Segment queue never had any data",
            HlsDemuxerStatusCodes::InvalidContentScheme => {
                "The content scheme is disallowed in HLS."
            }
        })
    }
}

/// `HlsDemuxerStatus`: `TypedStatus<HlsDemuxerStatusTraits>`.
pub type HlsDemuxerStatus = TypedStatus<HlsDemuxerStatusTraits>;

/// `HlsDemuxerStatusCb<T>`: a callback that gets a value or an HLS status.
pub type HlsDemuxerStatusCb<T> = Box<dyn FnOnce(Result<T, HlsDemuxerStatus>)>;

/// `HlsDemuxerStatusCallback`: a callback that gets an HLS status.
pub type HlsDemuxerStatusCallback = Box<dyn FnOnce(HlsDemuxerStatus)>;
