// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/tag_name.{h,cc}`: the names of the HLS tags, and
//! the kind of playlist each tag belongs to.
//!
//! Each tag has a number. The numbers of the common tags are first, then those
//! of the multivariant playlist tags, then those of the media playlist tags.

/// `TagKind`: the kind of playlist a tag belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TagKind {
    /// `kCommonTag`.
    CommonTag,
    /// `kMultivariantPlaylistTag`.
    MultivariantPlaylistTag,
    /// `kMediaPlaylistTag`.
    MediaPlaylistTag,
}

/// `TagName`: the number of a tag.
pub type TagName = u32;

/// `kMinTagName`: the number of the first tag.
pub const MIN_TAG_NAME: TagName = 0;

/// `kMaxTagName`: the number of the last tag.
pub const MAX_TAG_NAME: TagName = MediaPlaylistTagName::MAX_VALUE as TagName;

/// `CommonTagName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum CommonTagName {
    /// `kM3u`: `EXTM3U`.
    M3u = 0,
    /// `kXDefine`.
    XDefine = 1,
    /// `kXIndependentSegments`.
    XIndependentSegments = 2,
    /// `kXStart`.
    XStart = 3,
    /// `kXVersion`.
    XVersion = 4,
}

impl CommonTagName {
    /// `kMinValue`.
    pub const MIN_VALUE: TagName = CommonTagName::M3u as TagName;
    /// `kMaxValue`.
    pub const MAX_VALUE: TagName = CommonTagName::XVersion as TagName;

    /// `GetTagKind(CommonTagName)`.
    pub const fn tag_kind(self) -> TagKind {
        TagKind::CommonTag
    }

    /// `ToTagName(CommonTagName)`.
    pub const fn to_tag_name(self) -> TagName {
        self as TagName
    }
}

/// `MultivariantPlaylistTagName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum MultivariantPlaylistTagName {
    /// `kXContentSteering`: `EXT-X-CONTENT-STEERING`.
    XContentSteering = 5,
    /// `kXIFrameStreamInf`: `EXT-X-I-FRAME-STREAM-INF`.
    XIFrameStreamInf = 6,
    /// `kXMedia`: `EXT-X-MEDIA`.
    XMedia = 7,
    /// `kXSessionData`: `EXT-X-SESSION-DATA`.
    XSessionData = 8,
    /// `kXSessionKey`: `EXT-X-SESSION-KEY`.
    XSessionKey = 9,
    /// `kXStreamInf`: `EXT-X-STREAM-INF`.
    XStreamInf = 10,
}

impl MultivariantPlaylistTagName {
    /// `kMinValue`.
    pub const MIN_VALUE: TagName = MultivariantPlaylistTagName::XContentSteering as TagName;
    /// `kMaxValue`.
    pub const MAX_VALUE: TagName = MultivariantPlaylistTagName::XStreamInf as TagName;

    /// `GetTagKind(MultivariantPlaylistTagName)`.
    pub const fn tag_kind(self) -> TagKind {
        TagKind::MultivariantPlaylistTag
    }

    /// `ToTagName(MultivariantPlaylistTagName)`.
    pub const fn to_tag_name(self) -> TagName {
        self as TagName
    }
}

/// `MediaPlaylistTagName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum MediaPlaylistTagName {
    /// `kInf`: `EXTINF`.
    Inf = 11,
    /// `kXBitrate`: `EXT-X-BITRATE`.
    XBitrate = 12,
    /// `kXByteRange`: `EXT-X-BYTERANGE`.
    XByteRange = 13,
    /// `kXDateRange`: `EXT-X-DATERANGE`.
    XDateRange = 14,
    /// `kXDiscontinuity`: `EXT-X-DISCONTINUITY`.
    XDiscontinuity = 15,
    /// `kXDiscontinuitySequence`: `EXT-X-DISCONTINUITY-SEQUENCE`.
    XDiscontinuitySequence = 16,
    /// `kXEndList`: `EXT-X-ENDLIST`.
    XEndList = 17,
    /// `kXGap`: `EXT-X-GAP`.
    XGap = 18,
    /// `kXIFramesOnly`: `EXT-X-I-FRAMES-ONLY`.
    XIFramesOnly = 19,
    /// `kXKey`: `EXT-X-KEY`.
    XKey = 20,
    /// `kXMap`: `EXT-X-MAP`.
    XMap = 21,
    /// `kXMediaSequence`: `EXT-X-MEDIA-SEQUENCE`.
    XMediaSequence = 22,
    /// `kXPart`: `EXT-X-PART`.
    XPart = 23,
    /// `kXPartInf`: `EXT-X-PART-INF`.
    XPartInf = 24,
    /// `kXPlaylistType`: `EXT-X-PLAYLIST-TYPE`.
    XPlaylistType = 25,
    /// `kXPreloadHint`: `EXT-X-PRELOAD-HINT`.
    XPreloadHint = 26,
    /// `kXProgramDateTime`: `EXT-X-PROGRAM-DATE-TIME`.
    XProgramDateTime = 27,
    /// `kXRenditionReport`: `EXT-X-RENDITION-REPORT`.
    XRenditionReport = 28,
    /// `kXServerControl`: `EXT-X-SERVER-CONTROL`.
    XServerControl = 29,
    /// `kXSkip`: `EXT-X-SKIP`.
    XSkip = 30,
    /// `kXTargetDuration`: `EXT-X-TARGETDURATION`.
    XTargetDuration = 31,
}

impl MediaPlaylistTagName {
    /// `kMinValue`.
    pub const MIN_VALUE: TagName = MediaPlaylistTagName::Inf as TagName;
    /// `kMaxValue`.
    pub const MAX_VALUE: TagName = MediaPlaylistTagName::XTargetDuration as TagName;

    /// `GetTagKind(MediaPlaylistTagName)`.
    pub const fn tag_kind(self) -> TagKind {
        TagKind::MediaPlaylistTag
    }

    /// `ToTagName(MediaPlaylistTagName)`.
    pub const fn to_tag_name(self) -> TagName {
        self as TagName
    }
}

/// `ToTagName(TagName)`: the identity.
pub const fn to_tag_name(name: TagName) -> TagName {
    name
}

/// `GetTagKind(TagName)`: the kind of the tag with number `name`. Returns `None`
/// for a number that is not a tag, where the C++ `NOTREACHED()` is.
pub const fn get_tag_kind(name: TagName) -> Option<TagKind> {
    if name <= CommonTagName::MAX_VALUE {
        Some(TagKind::CommonTag)
    } else if name <= MultivariantPlaylistTagName::MAX_VALUE {
        Some(TagKind::MultivariantPlaylistTag)
    } else if name <= MediaPlaylistTagName::MAX_VALUE {
        Some(TagKind::MediaPlaylistTag)
    } else {
        None
    }
}

/// `kTagNames`: each tag name with its number, as in the C++ flat map.
const TAG_NAMES: [(&str, TagName); 32] = [
    ("EXT-X-BITRATE", MediaPlaylistTagName::XBitrate as TagName),
    (
        "EXT-X-BYTERANGE",
        MediaPlaylistTagName::XByteRange as TagName,
    ),
    (
        "EXT-X-CONTENT-STEERING",
        MultivariantPlaylistTagName::XContentSteering as TagName,
    ),
    (
        "EXT-X-DATERANGE",
        MediaPlaylistTagName::XDateRange as TagName,
    ),
    ("EXT-X-DEFINE", CommonTagName::XDefine as TagName),
    (
        "EXT-X-DISCONTINUITY",
        MediaPlaylistTagName::XDiscontinuity as TagName,
    ),
    (
        "EXT-X-DISCONTINUITY-SEQUENCE",
        MediaPlaylistTagName::XDiscontinuitySequence as TagName,
    ),
    ("EXT-X-ENDLIST", MediaPlaylistTagName::XEndList as TagName),
    ("EXT-X-GAP", MediaPlaylistTagName::XGap as TagName),
    (
        "EXT-X-I-FRAME-STREAM-INF",
        MultivariantPlaylistTagName::XIFrameStreamInf as TagName,
    ),
    (
        "EXT-X-I-FRAMES-ONLY",
        MediaPlaylistTagName::XIFramesOnly as TagName,
    ),
    (
        "EXT-X-INDEPENDENT-SEGMENTS",
        CommonTagName::XIndependentSegments as TagName,
    ),
    ("EXT-X-KEY", MediaPlaylistTagName::XKey as TagName),
    ("EXT-X-MAP", MediaPlaylistTagName::XMap as TagName),
    (
        "EXT-X-MEDIA",
        MultivariantPlaylistTagName::XMedia as TagName,
    ),
    (
        "EXT-X-MEDIA-SEQUENCE",
        MediaPlaylistTagName::XMediaSequence as TagName,
    ),
    ("EXT-X-PART", MediaPlaylistTagName::XPart as TagName),
    ("EXT-X-PART-INF", MediaPlaylistTagName::XPartInf as TagName),
    (
        "EXT-X-PLAYLIST-TYPE",
        MediaPlaylistTagName::XPlaylistType as TagName,
    ),
    (
        "EXT-X-PRELOAD-HINT",
        MediaPlaylistTagName::XPreloadHint as TagName,
    ),
    (
        "EXT-X-PROGRAM-DATE-TIME",
        MediaPlaylistTagName::XProgramDateTime as TagName,
    ),
    (
        "EXT-X-RENDITION-REPORT",
        MediaPlaylistTagName::XRenditionReport as TagName,
    ),
    (
        "EXT-X-SERVER-CONTROL",
        MediaPlaylistTagName::XServerControl as TagName,
    ),
    (
        "EXT-X-SESSION-DATA",
        MultivariantPlaylistTagName::XSessionData as TagName,
    ),
    (
        "EXT-X-SESSION-KEY",
        MultivariantPlaylistTagName::XSessionKey as TagName,
    ),
    ("EXT-X-SKIP", MediaPlaylistTagName::XSkip as TagName),
    ("EXT-X-START", CommonTagName::XStart as TagName),
    (
        "EXT-X-STREAM-INF",
        MultivariantPlaylistTagName::XStreamInf as TagName,
    ),
    (
        "EXT-X-TARGETDURATION",
        MediaPlaylistTagName::XTargetDuration as TagName,
    ),
    ("EXT-X-VERSION", CommonTagName::XVersion as TagName),
    ("EXTINF", MediaPlaylistTagName::Inf as TagName),
    ("EXTM3U", CommonTagName::M3u as TagName),
];

/// `ParseTagName(name)`: the number of the tag with the name `name`, such as
/// `EXT-X-VERSION`, or `None` if there is no such tag.
pub fn parse_tag_name(name: &str) -> Option<TagName> {
    TAG_NAMES
        .iter()
        .find(|(tag, _)| *tag == name)
        .map(|(_, number)| *number)
}

/// `TagNameToString(name)`: the name of the tag with number `name`, or `None`
/// for a number that is not a tag. The C++ `NOTREACHED()` is that `None`.
pub fn tag_name_to_string(name: TagName) -> Option<&'static str> {
    TAG_NAMES
        .iter()
        .find(|(_, number)| *number == name)
        .map(|(tag, _)| *tag)
}

/// `are_disjoint<A, B>()`: true if the numbers of the two enums do not overlap.
const fn are_disjoint(a_min: TagName, a_max: TagName, b_min: TagName, b_max: TagName) -> bool {
    a_max < b_min || b_max < a_min
}

// The C++ `static_assert`s of the ranges of the three enums.
const _: () = {
    assert!(CommonTagName::MAX_VALUE <= MAX_TAG_NAME);
    assert!(MultivariantPlaylistTagName::MAX_VALUE <= MAX_TAG_NAME);
    assert!(MediaPlaylistTagName::MAX_VALUE <= MAX_TAG_NAME);
    assert!(MultivariantPlaylistTagName::MIN_VALUE == CommonTagName::MAX_VALUE + 1);
    assert!(MediaPlaylistTagName::MIN_VALUE == MultivariantPlaylistTagName::MAX_VALUE + 1);
    assert!(are_disjoint(
        CommonTagName::MIN_VALUE,
        CommonTagName::MAX_VALUE,
        MultivariantPlaylistTagName::MIN_VALUE,
        MultivariantPlaylistTagName::MAX_VALUE,
    ));
    assert!(are_disjoint(
        CommonTagName::MIN_VALUE,
        CommonTagName::MAX_VALUE,
        MediaPlaylistTagName::MIN_VALUE,
        MediaPlaylistTagName::MAX_VALUE,
    ));
    assert!(are_disjoint(
        MultivariantPlaylistTagName::MIN_VALUE,
        MultivariantPlaylistTagName::MAX_VALUE,
        MediaPlaylistTagName::MIN_VALUE,
        MediaPlaylistTagName::MAX_VALUE,
    ));
    assert!(TAG_NAMES.len() == (MAX_TAG_NAME - MIN_TAG_NAME + 1) as usize);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_has_one_name_and_kind() {
        for number in MIN_TAG_NAME..=MAX_TAG_NAME {
            let Some(name) = tag_name_to_string(number) else {
                panic!("tag {number} has no name");
            };
            assert_eq!(parse_tag_name(name), Some(number));
            assert!(get_tag_kind(number).is_some());
        }
        assert_eq!(get_tag_kind(MAX_TAG_NAME + 1), None);
    }

    #[test]
    fn kinds_follow_the_ranges() {
        assert_eq!(
            get_tag_kind(CommonTagName::XVersion as TagName),
            Some(TagKind::CommonTag)
        );
        assert_eq!(
            get_tag_kind(MultivariantPlaylistTagName::XMedia as TagName),
            Some(TagKind::MultivariantPlaylistTag)
        );
        assert_eq!(
            get_tag_kind(MediaPlaylistTagName::XKey as TagName),
            Some(TagKind::MediaPlaylistTag)
        );
        assert_eq!(CommonTagName::M3u.tag_kind(), TagKind::CommonTag);
        assert_eq!(MediaPlaylistTagName::Inf.to_tag_name(), 11);
    }

    #[test]
    fn parse_and_print_names() {
        assert_eq!(parse_tag_name("EXTM3U"), Some(0));
        assert_eq!(parse_tag_name("EXT-X-TARGETDURATION"), Some(31));
        assert_eq!(parse_tag_name("EXT-X-NOT-A-TAG"), None);
        assert_eq!(parse_tag_name("extm3u"), None);
        assert_eq!(tag_name_to_string(4), Some("EXT-X-VERSION"));
        assert_eq!(tag_name_to_string(99), None);
    }
}
