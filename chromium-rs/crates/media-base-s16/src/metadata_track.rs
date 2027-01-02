// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/metadata_track.h` and `.cc`.
//!
//! `MetadataTrack` caches the metadata of a timed metadata track, and merges it
//! into the side data of the buffers of a render track that are in the same
//! time range.
//!
//! The C++ keeps the metadata in an `IntervalMap` of `std::optional<HDRMetadata>`.
//! `media-base-s14`'s `IntervalMap` needs a `Copy` value, which `HdrMetadata`
//! is not, so the intervals are kept in a `BTreeMap` with the same rules for
//! `SetInterval` and `Find`.

use std::collections::BTreeMap;
use std::ops::Bound;

use chromium_base::time::TimeDelta;
use media_base_s5::decoder_buffer::DecoderBuffer;
use ui_gfx_s5::hdr_metadata::{HdrMetadata, SkHdrAgtmParser};

/// The kind of the metadata in the IT-35 payload of a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum It35PrefixType {
    Unknown,
    SmpteSt2094App5,
}

/// The intervals of the C++ `IntervalMap<base::TimeDelta, std::optional<HDRMetadata>>`.
///
/// There is always an entry at `TimeDelta::MIN`, so every timestamp is inside
/// an interval. Its default value is "no metadata".
struct MetadataIntervals {
    map: BTreeMap<TimeDelta, Option<HdrMetadata>>,
}

impl MetadataIntervals {
    fn new() -> Self {
        let mut map = BTreeMap::new();
        map.insert(TimeDelta::MIN, None);
        Self { map }
    }

    /// `IntervalMap::MakeEntry`: makes an entry at `key`, which copies the value
    /// of the entry before it, or is the default value.
    fn make_entry(&mut self, key: TimeDelta) {
        if self.map.contains_key(&key) {
            return;
        }
        let preceding = self
            .map
            .range(..key)
            .next_back()
            .and_then(|(_, value)| value.clone());
        self.map.insert(key, preceding);
    }

    /// `IntervalMap::SetInterval`: sets `[from, to)` to `how_much`. Does nothing
    /// when `to <= from`.
    fn set_interval(&mut self, from: TimeDelta, to: TimeDelta, how_much: Option<HdrMetadata>) {
        if to <= from {
            return;
        }
        self.make_entry(from);
        self.make_entry(to);
        let inside: Vec<TimeDelta> = self
            .map
            .range((Bound::Excluded(from), Bound::Excluded(to)))
            .map(|(key, _)| *key)
            .collect();
        for key in inside {
            self.map.remove(&key);
        }
        self.map.insert(from, how_much);
    }

    /// `IntervalMap::find(key).value()`: the value of the interval that holds
    /// `key`.
    ///
    /// # Panics
    ///
    /// Panics when `key` is below `TimeDelta::MIN`, as the C++ CHECK does.
    fn find(&self, key: TimeDelta) -> Option<&HdrMetadata> {
        match self.map.range(..=key).next_back() {
            Some((_, value)) => value.as_ref(),
            None => panic!("MetadataTrack: timestamp below the smallest interval"),
        }
    }

    /// `IntervalMap::clear`: removes every interval.
    fn clear(&mut self) {
        self.map.clear();
        self.map.insert(TimeDelta::MIN, None);
    }
}

/// Caches metadata from a timed metadata track and attaches it to the buffers
/// of a render track that references it.
pub struct MetadataTrack {
    it35_prefix_type: It35PrefixType,
    // The AGTM parser and the state of `kHdrAgtmParseOldSyntax`, passed in as
    // in `media-base-s1`'s `agtm`.
    parser: Box<dyn SkHdrAgtmParser>,
    parse_old_syntax: bool,
    metadata: MetadataIntervals,
}

impl MetadataTrack {
    /// Creates a track for the metadata of `prefix_type`. `parser` parses the
    /// AGTM payloads, and `parse_old_syntax` is the state of the
    /// `kHdrAgtmParseOldSyntax` feature.
    pub fn new(
        prefix_type: It35PrefixType,
        parser: Box<dyn SkHdrAgtmParser>,
        parse_old_syntax: bool,
    ) -> Self {
        Self {
            it35_prefix_type: prefix_type,
            parser,
            parse_old_syntax,
            metadata: MetadataIntervals::new(),
        }
    }

    /// Parses the metadata in `buffer`, which must be a sample from the timed
    /// metadata track, and caches it for the interval
    /// `[timestamp, timestamp + duration)`.
    pub fn insert_metadata_buffer(&mut self, buffer: &DecoderBuffer) {
        let mut buffer_metadata = HdrMetadata::default();
        match self.it35_prefix_type {
            It35PrefixType::SmpteSt2094App5 => buffer_metadata.set_serialized_agtm(
                buffer.subspan(0, buffer.size()),
                self.parser.as_ref(),
                self.parse_old_syntax,
            ),
            It35PrefixType::Unknown => {}
        }
        self.metadata.set_interval(
            buffer.timestamp(),
            buffer.timestamp() + buffer.duration(),
            Some(buffer_metadata),
        );
    }

    /// Merges the metadata for the timestamp of `buffer` into its side data and
    /// returns true. Returns false when no metadata has been parsed for that
    /// timestamp yet. Then `buffer` is left untouched, and the caller must not
    /// emit it until a later call returns true.
    #[must_use]
    pub fn try_attach_metadata(&self, buffer: &mut DecoderBuffer) -> bool {
        let Some(metadata) = self.metadata.find(buffer.timestamp()) else {
            return false;
        };
        buffer
            .writable_side_data()
            .hdr_metadata
            .merge_metadata_from(metadata);
        true
    }

    /// Erases all cached metadata.
    pub fn reset(&mut self) {
        self.metadata.clear();
    }
}

#[cfg(test)]
#[path = "metadata_track_tests.rs"]
mod tests;
