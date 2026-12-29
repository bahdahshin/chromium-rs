// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The codes and traits of `media/formats/hls/parse_status.h`. `ParseStatus` is
//! the `TypedStatus` of `media-base-s4`, and the codes are the enum of the
//! header, with the same numbers.

use media_base_s4::status::{
    StatusCodeType, StatusCodes, StatusGroupType, TypedStatus, TypedStatusTraits,
};

/// `hls::ParseStatusCode`. The values are those of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseStatusCode {
    ReachedEOF = 0,
    InvalidEOL = 1,
    MalformedTag = 2,
    FailedToParseDecimalInteger = 3,
    FailedToParseDecimalFloatingPoint = 4,
    FailedToParseSignedDecimalFloatingPoint = 5,
    FailedToParseDecimalResolution = 6,
    FailedToParseQuotedString = 7,
    FailedToParseByteRange = 8,
    FailedToParseStableId = 9,
    FailedToParseInstreamId = 10,
    FailedToParseAudioChannels = 11,
    FailedToParseHexadecimalString = 12,
    InvalidPlaylistVersion = 13,
    UnknownPlaylistType = 14,
    MalformedAttributeList = 15,
    AttributeListHasDuplicateNames = 16,
    MalformedVariableName = 17,
    InvalidUri = 18,
    PlaylistMissingM3uTag = 19,
    MediaPlaylistMissingTargetDuration = 20,
    TargetDurationExceedsMax = 21,
    MediaSegmentMissingInfTag = 22,
    MediaSegmentExceedsTargetDuration = 23,
    PlaylistHasDuplicateTags = 24,
    PlaylistHasUnsupportedVersion = 25,
    PlaylistHasVersionMismatch = 26,
    MediaPlaylistHasMultivariantPlaylistTag = 27,
    MultivariantPlaylistHasMediaPlaylistTag = 28,
    VariableUndefined = 29,
    VariableDefinedMultipleTimes = 30,
    ImportedVariableInParentlessPlaylist = 31,
    ImportedVariableUndefined = 32,
    XStreamInfTagNotFollowedByUri = 33,
    VariantMissingStreamInfTag = 34,
    MediaSegmentBeforeMediaSequenceTag = 35,
    MediaSegmentBeforeDiscontinuitySequenceTag = 36,
    DiscontinuityTagBeforeDiscontinuitySequenceTag = 37,
    ByteRangeRequiresOffset = 38,
    ByteRangeInvalid = 39,
    ValueOverflowsTimeDelta = 40,
    PlaylistOverflowsTimeDelta = 41,
    SkipBoundaryTooLow = 42,
    HoldBackDistanceTooLow = 43,
    PartTargetDurationExceedsTargetDuration = 44,
    PartHoldBackDistanceTooLow = 45,
    PartInfTagWithoutPartHoldBack = 46,
    PlaylistHasUnexpectedDeltaUpdate = 47,
    RenditionGroupHasMultipleDefaultRenditions = 48,
    RenditionGroupHasDuplicateRenditionNames = 49,
    RenditionGroupDoesNotExist = 50,
    UnsupportedEncryptionMethod = 51,
    MalformedDate = 52,
    NoTagBody = 53,
    ConflictingDefineTags = 54,
    MissingRequiredSegmentInfoTrailingComma = 55,
    MalformedDateRange = 56,
    InvalidPreloadHintType = 57,
    InvalidDateRangeAttribute = 58,
    InvalidSessionDateAttribute = 59,
    InvalidStartAttribute = 60,
    InvalidMediaAttribute = 61,
    InvalidPartAttribute = 62,
    InvalidPreloadHintAttribute = 63,
    InvalidKeyAttribute = 64,
    InvalidSessionDataAttribute = 65,
    InvalidIFrameStreamInfAttribute = 66,
    InvalidContentSteeringAttribute = 67,
    MissingDefineAttribute = 68,
    MissingStreamInfAttribute = 69,
    MissingMapAttribute = 70,
    MissingPartInfAttribute = 71,
    MissingSkipAttribute = 72,
    MissingMediaAttribute = 73,
    MissingPartAttribute = 74,
    MissingPreloadHintAttribute = 75,
    MissingKeyAttribute = 76,
    MissingDateRangeAttribute = 77,
    MissingContentSteeringAttribute = 78,
    MissingSessionDataAttribute = 79,
    MissingIFrameStreamInfAttribute = 80,
    MissingStartAttribute = 81,
    ConflictingServerControlAttributes = 82,
    ConflictingKeyTagAttributes = 83,
    ConflictingMediaAttributes = 84,
}

const ALL_CODES: [ParseStatusCode; 85] = [
    ParseStatusCode::ReachedEOF,
    ParseStatusCode::InvalidEOL,
    ParseStatusCode::MalformedTag,
    ParseStatusCode::FailedToParseDecimalInteger,
    ParseStatusCode::FailedToParseDecimalFloatingPoint,
    ParseStatusCode::FailedToParseSignedDecimalFloatingPoint,
    ParseStatusCode::FailedToParseDecimalResolution,
    ParseStatusCode::FailedToParseQuotedString,
    ParseStatusCode::FailedToParseByteRange,
    ParseStatusCode::FailedToParseStableId,
    ParseStatusCode::FailedToParseInstreamId,
    ParseStatusCode::FailedToParseAudioChannels,
    ParseStatusCode::FailedToParseHexadecimalString,
    ParseStatusCode::InvalidPlaylistVersion,
    ParseStatusCode::UnknownPlaylistType,
    ParseStatusCode::MalformedAttributeList,
    ParseStatusCode::AttributeListHasDuplicateNames,
    ParseStatusCode::MalformedVariableName,
    ParseStatusCode::InvalidUri,
    ParseStatusCode::PlaylistMissingM3uTag,
    ParseStatusCode::MediaPlaylistMissingTargetDuration,
    ParseStatusCode::TargetDurationExceedsMax,
    ParseStatusCode::MediaSegmentMissingInfTag,
    ParseStatusCode::MediaSegmentExceedsTargetDuration,
    ParseStatusCode::PlaylistHasDuplicateTags,
    ParseStatusCode::PlaylistHasUnsupportedVersion,
    ParseStatusCode::PlaylistHasVersionMismatch,
    ParseStatusCode::MediaPlaylistHasMultivariantPlaylistTag,
    ParseStatusCode::MultivariantPlaylistHasMediaPlaylistTag,
    ParseStatusCode::VariableUndefined,
    ParseStatusCode::VariableDefinedMultipleTimes,
    ParseStatusCode::ImportedVariableInParentlessPlaylist,
    ParseStatusCode::ImportedVariableUndefined,
    ParseStatusCode::XStreamInfTagNotFollowedByUri,
    ParseStatusCode::VariantMissingStreamInfTag,
    ParseStatusCode::MediaSegmentBeforeMediaSequenceTag,
    ParseStatusCode::MediaSegmentBeforeDiscontinuitySequenceTag,
    ParseStatusCode::DiscontinuityTagBeforeDiscontinuitySequenceTag,
    ParseStatusCode::ByteRangeRequiresOffset,
    ParseStatusCode::ByteRangeInvalid,
    ParseStatusCode::ValueOverflowsTimeDelta,
    ParseStatusCode::PlaylistOverflowsTimeDelta,
    ParseStatusCode::SkipBoundaryTooLow,
    ParseStatusCode::HoldBackDistanceTooLow,
    ParseStatusCode::PartTargetDurationExceedsTargetDuration,
    ParseStatusCode::PartHoldBackDistanceTooLow,
    ParseStatusCode::PartInfTagWithoutPartHoldBack,
    ParseStatusCode::PlaylistHasUnexpectedDeltaUpdate,
    ParseStatusCode::RenditionGroupHasMultipleDefaultRenditions,
    ParseStatusCode::RenditionGroupHasDuplicateRenditionNames,
    ParseStatusCode::RenditionGroupDoesNotExist,
    ParseStatusCode::UnsupportedEncryptionMethod,
    ParseStatusCode::MalformedDate,
    ParseStatusCode::NoTagBody,
    ParseStatusCode::ConflictingDefineTags,
    ParseStatusCode::MissingRequiredSegmentInfoTrailingComma,
    ParseStatusCode::MalformedDateRange,
    ParseStatusCode::InvalidPreloadHintType,
    ParseStatusCode::InvalidDateRangeAttribute,
    ParseStatusCode::InvalidSessionDateAttribute,
    ParseStatusCode::InvalidStartAttribute,
    ParseStatusCode::InvalidMediaAttribute,
    ParseStatusCode::InvalidPartAttribute,
    ParseStatusCode::InvalidPreloadHintAttribute,
    ParseStatusCode::InvalidKeyAttribute,
    ParseStatusCode::InvalidSessionDataAttribute,
    ParseStatusCode::InvalidIFrameStreamInfAttribute,
    ParseStatusCode::InvalidContentSteeringAttribute,
    ParseStatusCode::MissingDefineAttribute,
    ParseStatusCode::MissingStreamInfAttribute,
    ParseStatusCode::MissingMapAttribute,
    ParseStatusCode::MissingPartInfAttribute,
    ParseStatusCode::MissingSkipAttribute,
    ParseStatusCode::MissingMediaAttribute,
    ParseStatusCode::MissingPartAttribute,
    ParseStatusCode::MissingPreloadHintAttribute,
    ParseStatusCode::MissingKeyAttribute,
    ParseStatusCode::MissingDateRangeAttribute,
    ParseStatusCode::MissingContentSteeringAttribute,
    ParseStatusCode::MissingSessionDataAttribute,
    ParseStatusCode::MissingIFrameStreamInfAttribute,
    ParseStatusCode::MissingStartAttribute,
    ParseStatusCode::ConflictingServerControlAttributes,
    ParseStatusCode::ConflictingKeyTagAttributes,
    ParseStatusCode::ConflictingMediaAttributes,
];

impl StatusCodes for ParseStatusCode {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }
    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        ALL_CODES.get(usize::from(value)).copied()
    }
}

/// `ParseStatusTraits`.
pub struct ParseStatusTraits;

impl TypedStatusTraits for ParseStatusTraits {
    type Codes = ParseStatusCode;
    fn group() -> StatusGroupType {
        "hls::ParseStatus"
    }
    fn readable_code_name(code: Self::Codes) -> Option<&'static str> {
        Some(match code {
            ParseStatusCode::ReachedEOF => "kReachedEOF",
            ParseStatusCode::InvalidEOL => "kInvalidEOL",
            ParseStatusCode::MalformedTag => "kMalformedTag",
            ParseStatusCode::FailedToParseDecimalInteger => "kFailedToParseDecimalInteger",
            ParseStatusCode::FailedToParseDecimalFloatingPoint => {
                "kFailedToParseDecimalFloatingPoint"
            }
            ParseStatusCode::FailedToParseSignedDecimalFloatingPoint => {
                "kFailedToParseSignedDecimalFloatingPoint"
            }
            ParseStatusCode::FailedToParseDecimalResolution => "kFailedToParseDecimalResolution",
            ParseStatusCode::FailedToParseQuotedString => "kFailedToParseQuotedString",
            ParseStatusCode::FailedToParseByteRange => "kFailedToParseByteRange",
            ParseStatusCode::FailedToParseStableId => "kFailedToParseStableId",
            ParseStatusCode::FailedToParseInstreamId => "kFailedToParseInstreamId",
            ParseStatusCode::FailedToParseAudioChannels => "kFailedToParseAudioChannels",
            ParseStatusCode::FailedToParseHexadecimalString => "kFailedToParseHexadecimalString",
            ParseStatusCode::InvalidPlaylistVersion => "kInvalidPlaylistVersion",
            ParseStatusCode::UnknownPlaylistType => "kUnknownPlaylistType",
            ParseStatusCode::MalformedAttributeList => "kMalformedAttributeList",
            ParseStatusCode::AttributeListHasDuplicateNames => "kAttributeListHasDuplicateNames",
            ParseStatusCode::MalformedVariableName => "kMalformedVariableName",
            ParseStatusCode::InvalidUri => "kInvalidUri",
            ParseStatusCode::PlaylistMissingM3uTag => "kPlaylistMissingM3uTag",
            ParseStatusCode::MediaPlaylistMissingTargetDuration => {
                "kMediaPlaylistMissingTargetDuration"
            }
            ParseStatusCode::TargetDurationExceedsMax => "kTargetDurationExceedsMax",
            ParseStatusCode::MediaSegmentMissingInfTag => "kMediaSegmentMissingInfTag",
            ParseStatusCode::MediaSegmentExceedsTargetDuration => {
                "kMediaSegmentExceedsTargetDuration"
            }
            ParseStatusCode::PlaylistHasDuplicateTags => "kPlaylistHasDuplicateTags",
            ParseStatusCode::PlaylistHasUnsupportedVersion => "kPlaylistHasUnsupportedVersion",
            ParseStatusCode::PlaylistHasVersionMismatch => "kPlaylistHasVersionMismatch",
            ParseStatusCode::MediaPlaylistHasMultivariantPlaylistTag => {
                "kMediaPlaylistHasMultivariantPlaylistTag"
            }
            ParseStatusCode::MultivariantPlaylistHasMediaPlaylistTag => {
                "kMultivariantPlaylistHasMediaPlaylistTag"
            }
            ParseStatusCode::VariableUndefined => "kVariableUndefined",
            ParseStatusCode::VariableDefinedMultipleTimes => "kVariableDefinedMultipleTimes",
            ParseStatusCode::ImportedVariableInParentlessPlaylist => {
                "kImportedVariableInParentlessPlaylist"
            }
            ParseStatusCode::ImportedVariableUndefined => "kImportedVariableUndefined",
            ParseStatusCode::XStreamInfTagNotFollowedByUri => "kXStreamInfTagNotFollowedByUri",
            ParseStatusCode::VariantMissingStreamInfTag => "kVariantMissingStreamInfTag",
            ParseStatusCode::MediaSegmentBeforeMediaSequenceTag => {
                "kMediaSegmentBeforeMediaSequenceTag"
            }
            ParseStatusCode::MediaSegmentBeforeDiscontinuitySequenceTag => {
                "kMediaSegmentBeforeDiscontinuitySequenceTag"
            }
            ParseStatusCode::DiscontinuityTagBeforeDiscontinuitySequenceTag => {
                "kDiscontinuityTagBeforeDiscontinuitySequenceTag"
            }
            ParseStatusCode::ByteRangeRequiresOffset => "kByteRangeRequiresOffset",
            ParseStatusCode::ByteRangeInvalid => "kByteRangeInvalid",
            ParseStatusCode::ValueOverflowsTimeDelta => "kValueOverflowsTimeDelta",
            ParseStatusCode::PlaylistOverflowsTimeDelta => "kPlaylistOverflowsTimeDelta",
            ParseStatusCode::SkipBoundaryTooLow => "kSkipBoundaryTooLow",
            ParseStatusCode::HoldBackDistanceTooLow => "kHoldBackDistanceTooLow",
            ParseStatusCode::PartTargetDurationExceedsTargetDuration => {
                "kPartTargetDurationExceedsTargetDuration"
            }
            ParseStatusCode::PartHoldBackDistanceTooLow => "kPartHoldBackDistanceTooLow",
            ParseStatusCode::PartInfTagWithoutPartHoldBack => "kPartInfTagWithoutPartHoldBack",
            ParseStatusCode::PlaylistHasUnexpectedDeltaUpdate => {
                "kPlaylistHasUnexpectedDeltaUpdate"
            }
            ParseStatusCode::RenditionGroupHasMultipleDefaultRenditions => {
                "kRenditionGroupHasMultipleDefaultRenditions"
            }
            ParseStatusCode::RenditionGroupHasDuplicateRenditionNames => {
                "kRenditionGroupHasDuplicateRenditionNames"
            }
            ParseStatusCode::RenditionGroupDoesNotExist => "kRenditionGroupDoesNotExist",
            ParseStatusCode::UnsupportedEncryptionMethod => "kUnsupportedEncryptionMethod",
            ParseStatusCode::MalformedDate => "kMalformedDate",
            ParseStatusCode::NoTagBody => "kNoTagBody",
            ParseStatusCode::ConflictingDefineTags => "kConflictingDefineTags",
            ParseStatusCode::MissingRequiredSegmentInfoTrailingComma => {
                "kMissingRequiredSegmentInfoTrailingComma"
            }
            ParseStatusCode::MalformedDateRange => "kMalformedDateRange",
            ParseStatusCode::InvalidPreloadHintType => "kInvalidPreloadHintType",
            ParseStatusCode::InvalidDateRangeAttribute => "kInvalidDateRangeAttribute",
            ParseStatusCode::InvalidSessionDateAttribute => "kInvalidSessionDateAttribute",
            ParseStatusCode::InvalidStartAttribute => "kInvalidStartAttribute",
            ParseStatusCode::InvalidMediaAttribute => "kInvalidMediaAttribute",
            ParseStatusCode::InvalidPartAttribute => "kInvalidPartAttribute",
            ParseStatusCode::InvalidPreloadHintAttribute => "kInvalidPreloadHintAttribute",
            ParseStatusCode::InvalidKeyAttribute => "kInvalidKeyAttribute",
            ParseStatusCode::InvalidSessionDataAttribute => "kInvalidSessionDataAttribute",
            ParseStatusCode::InvalidIFrameStreamInfAttribute => "kInvalidIFrameStreamInfAttribute",
            ParseStatusCode::InvalidContentSteeringAttribute => "kInvalidContentSteeringAttribute",
            ParseStatusCode::MissingDefineAttribute => "kMissingDefineAttribute",
            ParseStatusCode::MissingStreamInfAttribute => "kMissingStreamInfAttribute",
            ParseStatusCode::MissingMapAttribute => "kMissingMapAttribute",
            ParseStatusCode::MissingPartInfAttribute => "kMissingPartInfAttribute",
            ParseStatusCode::MissingSkipAttribute => "kMissingSkipAttribute",
            ParseStatusCode::MissingMediaAttribute => "kMissingMediaAttribute",
            ParseStatusCode::MissingPartAttribute => "kMissingPartAttribute",
            ParseStatusCode::MissingPreloadHintAttribute => "kMissingPreloadHintAttribute",
            ParseStatusCode::MissingKeyAttribute => "kMissingKeyAttribute",
            ParseStatusCode::MissingDateRangeAttribute => "kMissingDateRangeAttribute",
            ParseStatusCode::MissingContentSteeringAttribute => "kMissingContentSteeringAttribute",
            ParseStatusCode::MissingSessionDataAttribute => "kMissingSessionDataAttribute",
            ParseStatusCode::MissingIFrameStreamInfAttribute => "kMissingIFrameStreamInfAttribute",
            ParseStatusCode::MissingStartAttribute => "kMissingStartAttribute",
            ParseStatusCode::ConflictingServerControlAttributes => {
                "kConflictingServerControlAttributes"
            }
            ParseStatusCode::ConflictingKeyTagAttributes => "kConflictingKeyTagAttributes",
            ParseStatusCode::ConflictingMediaAttributes => "kConflictingMediaAttributes",
        })
    }
}

/// `hls::ParseStatus`.
pub type ParseStatus = TypedStatus<ParseStatusTraits>;
