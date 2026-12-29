// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use chromium_base::time::TimeDelta;
use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrMasteringDisplayColorVolume;
use media_base_s5::decoder_buffer::DecoderBuffer;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

use super::HdrMetadataReorderingMap;
use crate::time_util::microseconds;

fn mdcv(max_luminance: f32) -> SkHdrMasteringDisplayColorVolume {
    SkHdrMasteringDisplayColorVolume {
        max_luminance,
        ..Default::default()
    }
}

fn metadata_with_mdcv(max_luminance: f32) -> HdrMetadata {
    let mut metadata = HdrMetadata::default();
    metadata.set_mdcv(mdcv(max_luminance));
    metadata
}

fn buffer_at(timestamp: TimeDelta, max_luminance: f32) -> DecoderBuffer {
    let mut buffer = DecoderBuffer::copy_from(&[]);
    buffer.set_timestamp(timestamp);
    buffer.writable_side_data().hdr_metadata = metadata_with_mdcv(max_luminance);
    buffer
}

fn max_luminance_of(metadata: &HdrMetadata) -> f32 {
    metadata
        .get_mdcv()
        .map(|mdcv| mdcv.max_luminance)
        .unwrap_or(f32::NAN)
}

#[test]
fn insert_and_merge() {
    let mut map = HdrMetadataReorderingMap::new();
    let timestamp = microseconds(100);
    let buffer = buffer_at(timestamp, 1000.0);

    map.insert(&buffer);

    let mut target_metadata = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(timestamp, &mut target_metadata);
    assert!(target_metadata.has_mdcv());
    assert_eq!(max_luminance_of(&target_metadata), 1000.0);

    // A second merge does nothing, as the entry was erased.
    let mut target_metadata2 = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(timestamp, &mut target_metadata2);
    assert!(!target_metadata2.has_mdcv());
}

#[test]
fn merge_and_erase_multiple() {
    let mut map = HdrMetadataReorderingMap::new();
    let b1 = buffer_at(microseconds(100), 100.0);
    let b2 = buffer_at(microseconds(200), 200.0);
    let b3 = buffer_at(microseconds(300), 300.0);

    map.insert(&b1);
    map.insert(&b2);
    map.insert(&b3);

    // Merging with 200 should return m2 and erase 100 and 200.
    let mut target = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(microseconds(200), &mut target);
    assert!(target.has_mdcv());
    assert_eq!(max_luminance_of(&target), 200.0);

    // 100 should be gone.
    let mut target100 = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(microseconds(100), &mut target100);
    assert!(!target100.has_mdcv());

    // 300 should still be there.
    let mut target300 = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(microseconds(300), &mut target300);
    assert!(target300.has_mdcv());
    assert_eq!(max_luminance_of(&target300), 300.0);
}

#[test]
fn clear() {
    let mut map = HdrMetadataReorderingMap::new();
    let buffer = buffer_at(microseconds(100), 100.0);

    map.insert(&buffer);
    map.clear();
    let mut target = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(microseconds(100), &mut target);
    assert!(target.is_empty());
}

#[test]
fn buffer_without_hdr_metadata_is_not_stored() {
    let mut map = HdrMetadataReorderingMap::new();
    let mut buffer = DecoderBuffer::copy_from(&[]);
    buffer.set_timestamp(microseconds(100));

    map.insert(&buffer);
    let mut target = HdrMetadata::default();
    map.merge_and_erase_metadata_for_timestamp(microseconds(100), &mut target);
    assert!(target.is_empty());
}
