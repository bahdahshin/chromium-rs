// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_status.h` and `decoder_status.cc`.
//!
//! `DecoderStatus` is a `TypedStatus` with the codes of [`DecoderStatusCodes`].
//! The codes are persisted to logs, so their numbers must not change.
//!
//! The C++ `ScopedDecodeTrace` is a perfetto trace helper. Tracing is not
//! ported, so it is not here.

use media_base_s4::status::{
    StatusCodeType, StatusCodes, StatusGroupType, TypedStatus, TypedStatusTraits,
};

/// `DecoderStatus::Codes`. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DecoderStatusCodes {
    // Shared & general errors.
    Ok = 0,
    Failed = 1,
    /// The C++ code does not say why an abort is a code. It is kept as is.
    Aborted = 2,
    InvalidArgument = 3,
    Interrupted = 4,
    /// Lost mojo connection, e.g. the remote crashed or was torn down.
    Disconnected = 5,
    OutOfMemory = 6,

    // Reasons for failing to decode.
    NotInitialized = 100,
    MissingCdm = 101,
    FailedToGetVideoFrame = 102,
    PlatformDecodeFailure = 103,
    MalformedBitstream = 104,
    FailedToGetDecoderBuffer = 107,
    DecoderStreamInErrorState = 108,
    DecoderStreamDemuxerError = 110,
    KeyFrameRequired = 111,
    MissingTimestamp = 112,

    // Reasons for failing to initialize.
    UnsupportedProfile = 200,
    UnsupportedCodec = 201,
    UnsupportedConfig = 202,
    UnsupportedEncryptionMode = 203,
    CantChangeCodec = 204,
    FailedToCreateDecoder = 205,
    TooManyDecoders = 206,
    MediaFoundationNotAvailable = 207,

    /// Success, but the downstream recipient must act.
    ElidedEndOfStreamForConfigChange = 300,
}

impl DecoderStatusCodes {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ElidedEndOfStreamForConfigChange;

    /// All codes, in the order of the C++ enum.
    const ALL: [Self; 26] = [
        Self::Ok,
        Self::Failed,
        Self::Aborted,
        Self::InvalidArgument,
        Self::Interrupted,
        Self::Disconnected,
        Self::OutOfMemory,
        Self::NotInitialized,
        Self::MissingCdm,
        Self::FailedToGetVideoFrame,
        Self::PlatformDecodeFailure,
        Self::MalformedBitstream,
        Self::FailedToGetDecoderBuffer,
        Self::DecoderStreamInErrorState,
        Self::DecoderStreamDemuxerError,
        Self::KeyFrameRequired,
        Self::MissingTimestamp,
        Self::UnsupportedProfile,
        Self::UnsupportedCodec,
        Self::UnsupportedConfig,
        Self::UnsupportedEncryptionMode,
        Self::CantChangeCodec,
        Self::FailedToCreateDecoder,
        Self::TooManyDecoders,
        Self::MediaFoundationNotAvailable,
        Self::ElidedEndOfStreamForConfigChange,
    ];

    /// The C++ name of the code, as `DecoderStatus::Codes::kName`. The C++
    /// `STRINGIFY` macro in `GetDecodeStatusString` produces this text.
    pub fn stringify(self) -> &'static str {
        match self {
            Self::Ok => "DecoderStatus::Codes::kOk",
            Self::Failed => "DecoderStatus::Codes::kFailed",
            Self::Aborted => "DecoderStatus::Codes::kAborted",
            Self::InvalidArgument => "DecoderStatus::Codes::kInvalidArgument",
            Self::Interrupted => "DecoderStatus::Codes::kInterrupted",
            Self::Disconnected => "DecoderStatus::Codes::kDisconnected",
            Self::OutOfMemory => "DecoderStatus::Codes::kOutOfMemory",
            Self::NotInitialized => "DecoderStatus::Codes::kNotInitialized",
            Self::MissingCdm => "DecoderStatus::Codes::kMissingCDM",
            Self::FailedToGetVideoFrame => "DecoderStatus::Codes::kFailedToGetVideoFrame",
            Self::PlatformDecodeFailure => "DecoderStatus::Codes::kPlatformDecodeFailure",
            Self::MalformedBitstream => "DecoderStatus::Codes::kMalformedBitstream",
            Self::FailedToGetDecoderBuffer => "DecoderStatus::Codes::kFailedToGetDecoderBuffer",
            Self::DecoderStreamInErrorState => "DecoderStatus::Codes::kDecoderStreamInErrorState",
            Self::DecoderStreamDemuxerError => "DecoderStatus::Codes::kDecoderStreamDemuxerError",
            Self::KeyFrameRequired => "DecoderStatus::Codes::kKeyFrameRequired",
            Self::MissingTimestamp => "DecoderStatus::Codes::kMissingTimestamp",
            Self::UnsupportedProfile => "DecoderStatus::Codes::kUnsupportedProfile",
            Self::UnsupportedCodec => "DecoderStatus::Codes::kUnsupportedCodec",
            Self::UnsupportedConfig => "DecoderStatus::Codes::kUnsupportedConfig",
            Self::UnsupportedEncryptionMode => "DecoderStatus::Codes::kUnsupportedEncryptionMode",
            Self::CantChangeCodec => "DecoderStatus::Codes::kCantChangeCodec",
            Self::FailedToCreateDecoder => "DecoderStatus::Codes::kFailedToCreateDecoder",
            Self::TooManyDecoders => "DecoderStatus::Codes::kTooManyDecoders",
            Self::MediaFoundationNotAvailable => {
                "DecoderStatus::Codes::kMediaFoundationNotAvailable"
            }
            Self::ElidedEndOfStreamForConfigChange => {
                "DecoderStatus::Codes::kElidedEndOfStreamForConfigChange"
            }
        }
    }
}

impl StatusCodes for DecoderStatusCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|code| code.to_status_code() == value)
    }
}

/// `DecoderStatusTraits`. The group is `DecoderStatus`.
pub struct DecoderStatusTraits;

impl TypedStatusTraits for DecoderStatusTraits {
    type Codes = DecoderStatusCodes;

    fn group() -> StatusGroupType {
        "DecoderStatus"
    }

    fn ok_enum_value() -> Option<Self::Codes> {
        Some(DecoderStatusCodes::Ok)
    }
}

/// `DecoderStatus`: a `TypedStatus` with the codes of [`DecoderStatusTraits`].
pub type DecoderStatus = TypedStatus<DecoderStatusTraits>;

/// `operator<<(std::ostream&, const DecoderStatus&)`: the name of the code, as
/// `DecoderStatus::Codes::kName`. The C++ switch has no return after its
/// cases, so a value that is not a code is undefined there. Here a status whose
/// code is not in the enum gives `DecoderStatus::Codes::<unknown>`.
pub fn decoder_status_to_string(status: &DecoderStatus) -> String {
    match status.code() {
        Some(code) => code.stringify().to_owned(),
        None => "DecoderStatus::Codes::<unknown>".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_has_its_c_name() {
        for code in DecoderStatusCodes::ALL {
            let status = DecoderStatus::from_code(code);
            assert_eq!(
                decoder_status_to_string(&status),
                code.stringify(),
                "code {code:?}"
            );
            assert!(code.stringify().starts_with("DecoderStatus::Codes::k"));
        }
    }

    #[test]
    fn ok_status_is_named_ok() {
        let status = DecoderStatus::from_code(DecoderStatusCodes::Ok);
        assert_eq!(
            decoder_status_to_string(&status),
            "DecoderStatus::Codes::kOk"
        );
    }

    #[test]
    fn max_value_is_the_last_code() {
        assert_eq!(
            DecoderStatusCodes::MAX_VALUE.to_status_code(),
            DecoderStatusCodes::ALL
                .iter()
                .map(|c| c.to_status_code())
                .max()
                .unwrap()
        );
    }
}
