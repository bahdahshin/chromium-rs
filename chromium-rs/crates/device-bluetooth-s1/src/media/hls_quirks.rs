// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/hls/quirks.h`: the HLS behaviour that real content needs.

/// `media::hls::HLSQuirks`.
pub struct HlsQuirks;

impl HlsQuirks {
    /// `AllowMediaTagsInMultivariantPlaylists()`.
    pub const fn allow_media_tags_in_multivariant_playlists() -> bool {
        true
    }

    /// `DeduplicateRenditionNamesInGroup()`.
    pub const fn deduplicate_rendition_names_in_group() -> bool {
        true
    }

    /// `AllowMultipleDefaultRenditionsInGroup()`.
    pub const fn allow_multiple_default_renditions_in_group() -> bool {
        true
    }

    /// `AllowMissingSegmentInfCommas()`.
    pub const fn allow_missing_segment_inf_commas() -> bool {
        true
    }

    /// `AllowSpaceBetweenEXTINFAndTimestamp()`.
    pub const fn allow_space_between_extinf_and_timestamp() -> bool {
        true
    }

    /// `AllowExceedingTargetDurationBySeconds()`.
    pub const fn allow_exceeding_target_duration_by_seconds() -> i32 {
        2
    }
}
