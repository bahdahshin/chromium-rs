// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fragment boxes of `media/formats/mp4/writable_box_definitions.h`.
//!
//! Only the boxes that `mp4_fragment_box_writer` writes are here. The movie
//! boxes (`moov` and its children) need codec configuration records that are
//! not ported, so they are not modelled.

use chromium_base::time::{TimeDelta, TimeTicks};

/// `TrackFragmentHeaderFlags` (`tfhd`).
pub mod track_fragment_header_flags {
    pub const BASE_DATA_OFFSET_PRESENT: u32 = 0x0001;
    pub const SAMPLE_DESCRIPTION_INDEX_PRESENT: u32 = 0x0002;
    pub const DEFAULT_SAMPLE_DURATION_PRESENT: u32 = 0x0008;
    pub const DEFAULT_SAMPLE_SIZE_PRESENT: u32 = 0x0010;
    pub const DEFAULT_SAMPLE_FLAGS_PRESENT: u32 = 0x0020;
    /// The `default-base-is-moof` flag. The writer requires it.
    pub const DEFAULT_BASE_IS_MOOF: u32 = 0x020000;
}

/// `TrackFragmentRunFlags` (`trun`).
pub mod track_fragment_run_flags {
    pub const DATA_OFFSET_PRESENT: u32 = 0x0001;
    pub const FIRST_SAMPLE_FLAGS_PRESENT: u32 = 0x0004;
    pub const SAMPLE_DURATION_PRESENT: u32 = 0x0100;
    pub const SAMPLE_SIZE_PRESENT: u32 = 0x0200;
    pub const SAMPLE_FLAGS_PRESENT: u32 = 0x0400;
}

/// `FragmentSampleFlags`. Sample flags may only use these bits.
pub mod fragment_sample_flags {
    pub const SAMPLE_FLAG_IS_NON_SYNC: u32 = 0x0001_0000;
    pub const SAMPLE_FLAG_DEPENDS_YES: u32 = 0x0100_0000;
    pub const SAMPLE_FLAG_DEPENDS_NO: u32 = 0x0200_0000;
}

/// Movie Fragment Header (`mfhd`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovieFragmentHeader {
    pub sequence_number: u32,
}

/// Movie Fragment (`moof`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovieFragment {
    pub header: MovieFragmentHeader,
    pub track_fragments: Vec<TrackFragment>,
}

/// Track Fragment (`traf`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackFragment {
    pub header: TrackFragmentHeader,
    pub decode_time: TrackFragmentDecodeTime,
    pub run: TrackFragmentRun,
}

/// Track Fragment Header (`tfhd`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackFragmentHeader {
    /// Presence flags of the optional fields below.
    pub flags: u32,
    pub track_id: u32,
    pub default_sample_duration: TimeDelta,
    pub default_sample_size: u32,
    pub default_sample_flags: u32,
}

/// Track Fragment Decode Time (`tfdt`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackFragmentDecodeTime {
    pub track_id: u32,
    pub base_media_decode_time: TimeDelta,
}

/// Track Fragment Run (`trun`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackFragmentRun {
    /// Presence flags of the optional per-sample fields.
    pub flags: u32,
    pub sample_count: u32,
    pub first_sample_flags: u32,
    /// One timestamp per sample, plus one for the end of the last sample when
    /// durations are written.
    pub sample_timestamps: Vec<TimeTicks>,
    pub sample_sizes: Vec<u32>,
    pub sample_flags: Vec<u32>,
}

/// Media Data (`mdat`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaData {
    /// One entry per track fragment, in the order the `trun` boxes use them.
    pub track_data: Vec<Vec<u8>>,
}

/// One entry of a `tfra` box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackFragmentRandomAccessEntry {
    pub time: TimeDelta,
    pub moof_offset: u64,
    pub traf_number: u32,
    pub trun_number: u32,
    pub sample_number: u32,
}

/// Track Fragment Random Access (`tfra`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackFragmentRandomAccess {
    pub track_id: u32,
    pub entries: Vec<TrackFragmentRandomAccessEntry>,
}

/// Movie Fragment Random Access (`mfra`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FragmentRandomAccess {
    pub tracks: Vec<TrackFragmentRandomAccess>,
}
