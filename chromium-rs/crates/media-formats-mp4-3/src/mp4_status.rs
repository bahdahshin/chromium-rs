// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The error codes of the bitstream converters, after
//! `media/formats/mp4/mp4_status.h`.
//!
//! The C++ `MP4Status` is a `TypedStatus` from `media/base/status.h`, which is
//! not part of this crate. Here the success case is `Ok(_)` in a `Result`, and
//! the error case is this enum.

use std::fmt;

/// An error from converting a bitstream. The C++ `MP4Status::Codes`, without
/// `kOk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mp4Status {
    UnsupportedStream,
    FailedToParse,
    /// SPS and PPS are common to H.264 and H.265.
    InvalidSps,
    InvalidPps,
    FailedToLookupSps,
    FailedToLookupPps,
    /// Slice headers are H.264 only in this crate.
    InvalidSliceHeader,
    /// The output buffer is too small. The size needed is in
    /// [`ConvertError::size_out`].
    BufferTooSmall,
    /// H.265 only.
    InvalidVps,
    /// H.265 only.
    FailedToLookupVps,
}

impl fmt::Display for Mp4Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::UnsupportedStream => "unsupported stream",
            Self::FailedToParse => "failed to parse",
            Self::InvalidSps => "invalid SPS",
            Self::InvalidPps => "invalid PPS",
            Self::FailedToLookupSps => "failed to look up SPS",
            Self::FailedToLookupPps => "failed to look up PPS",
            Self::InvalidSliceHeader => "invalid slice header",
            Self::BufferTooSmall => "buffer too small",
            Self::InvalidVps => "invalid VPS",
            Self::FailedToLookupVps => "failed to look up VPS",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Mp4Status {}

/// The result of a successful [`H264AnnexBToAvcBitstreamConverter::convert_chunk`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkOutput {
    /// True if the chunk had decoder configuration, so the configuration
    /// changed or was seen again.
    pub config_changed: bool,
    /// The number of bytes written to the output.
    pub size: usize,
}

/// An error from `convert_chunk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConvertError {
    pub status: Mp4Status,
    /// The number of bytes the output needs. Set once it has been worked out,
    /// so it is set for a [`Mp4Status::BufferTooSmall`] error. The C++ sets
    /// `size_out` at the same point.
    pub size_out: Option<usize>,
}

impl ConvertError {
    pub(crate) fn new(status: Mp4Status) -> Self {
        Self {
            status,
            size_out: None,
        }
    }
}
