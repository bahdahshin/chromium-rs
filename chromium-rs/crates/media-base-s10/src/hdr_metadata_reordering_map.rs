// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/hdr_metadata_reordering_map.h` and `.cc`: HDR metadata
//! of decoder buffers, kept by timestamp until the frames are output in
//! presentation order.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use media_base_s5::decoder_buffer::DecoderBuffer;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// `HdrMetadataReorderingMap`.
#[derive(Debug, Default)]
pub struct HdrMetadataReorderingMap {
    hdr_metadata_reordering_map: BTreeMap<TimeDelta, HdrMetadata>,
}

impl HdrMetadataReorderingMap {
    /// `HdrMetadataReorderingMap::HdrMetadataReorderingMap`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `HdrMetadataReorderingMap::Insert`: if `buffer` has HDR metadata, adds
    /// it at the timestamp of `buffer`.
    pub fn insert(&mut self, buffer: &DecoderBuffer) {
        if buffer.end_of_stream() {
            return;
        }
        let Some(side_data) = buffer.side_data() else {
            return;
        };
        if side_data.hdr_metadata.is_empty() {
            return;
        }
        // The C++ DCHECKs that the timestamp was not in the map yet. It does
        // not replace the entry, so the existing one is kept here too.
        let inserted = !self
            .hdr_metadata_reordering_map
            .contains_key(&buffer.timestamp());
        debug_assert!(inserted, "HDR metadata already stored at this timestamp");
        if inserted {
            self.hdr_metadata_reordering_map
                .insert(buffer.timestamp(), side_data.hdr_metadata.clone());
        }
    }

    /// `HdrMetadataReorderingMap::MergeAndEraseMetadataForTimestamp`: if there
    /// is metadata at `timestamp`, it is merged into `metadata`. In all cases
    /// every entry with a timestamp less than or equal to `timestamp` is
    /// erased, because the users of this map output frames in presentation
    /// order.
    pub fn merge_and_erase_metadata_for_timestamp(
        &mut self,
        timestamp: TimeDelta,
        metadata: &mut HdrMetadata,
    ) {
        // `split_off` keeps the entries from `timestamp` on, which are the
        // ones that stay after this call.
        let mut kept = self.hdr_metadata_reordering_map.split_off(&timestamp);
        if let Some(exact) = kept.remove(&timestamp) {
            metadata.merge_metadata_from(&exact);
        }
        self.hdr_metadata_reordering_map = kept;
    }

    /// `HdrMetadataReorderingMap::Clear`: removes all stored metadata.
    pub fn clear(&mut self) {
        self.hdr_metadata_reordering_map.clear();
    }
}

#[cfg(test)]
#[path = "hdr_metadata_reordering_map_tests.rs"]
mod tests;
