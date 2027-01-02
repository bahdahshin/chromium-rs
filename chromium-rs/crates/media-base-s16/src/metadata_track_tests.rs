// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `metadata_track.rs`, ported from
//! `media/base/metadata_track_unittest.cc`.

use chromium_base::time::TimeDelta;
use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrAdaptiveGlobalToneMap;
use media_base_s5::decoder_buffer::DecoderBuffer;
use ui_gfx_s5::hdr_metadata::SkHdrAgtmParser;

use super::{It35PrefixType, MetadataTrack};

/// AGTM payloads with an fHdrReferenceWhite of 400 and 200 nits.
const METADATA_400_NITS: [u8; 4] = [0x00, 0x80, 0x07, 0xd0];
const METADATA_200_NITS: [u8; 4] = [0x00, 0x80, 0x03, 0xe8];
const RENDER_DATA: [u8; 2] = [0x04, 0x05];

/// The parser of the two payloads of this test. Skia's AGTM parser is not in the
/// source tree. Any other payload does not parse.
struct TableAgtmParser;

impl SkHdrAgtmParser for TableAgtmParser {
    fn parse(&self, data: &[u8]) -> Option<SkHdrAdaptiveGlobalToneMap> {
        let hdr_reference_white = match data {
            d if d == METADATA_400_NITS => 400.0,
            d if d == METADATA_200_NITS => 200.0,
            _ => return None,
        };
        Some(SkHdrAdaptiveGlobalToneMap {
            hdr_reference_white,
            headroom_adaptive_tone_map: None,
        })
    }

    fn default_hdr_reference_white(&self) -> f32 {
        // Not used: these tests run with `parse_old_syntax` off, so every payload
        // above parses or is left out.
        0.0
    }
}

fn make_buffer(data: &[u8], timestamp: TimeDelta, duration: TimeDelta) -> DecoderBuffer {
    let mut buffer = DecoderBuffer::copy_from(data);
    buffer.set_timestamp(timestamp);
    buffer.set_duration(duration);
    buffer
}

fn attached_reference_white(buffer: &DecoderBuffer) -> f32 {
    let side_data = buffer.side_data().expect("side data is attached");
    assert!(side_data.hdr_metadata.has_agtm());
    side_data
        .hdr_metadata
        .get_agtm()
        .expect("AGTM is attached")
        .hdr_reference_white
}

fn new_track() -> MetadataTrack {
    MetadataTrack::new(
        It35PrefixType::SmpteSt2094App5,
        Box::new(TableAgtmParser),
        false,
    )
}

#[test]
fn attach_metadata() {
    let mut track = new_track();
    track.insert_metadata_buffer(&make_buffer(
        &METADATA_400_NITS,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    ));

    let mut render_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    );

    assert!(track.try_attach_metadata(&mut render_buffer));
    assert_eq!(attached_reference_white(&render_buffer), 400.0);
}

#[test]
fn no_metadata_for_timestamp() {
    let mut track = new_track();
    track.insert_metadata_buffer(&make_buffer(
        &METADATA_400_NITS,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    ));

    // The metadata above covers [1s, 2s). This buffer is outside of it, so the
    // caller is told to keep waiting, and the buffer is left untouched.
    let mut render_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_secs(3),
        TimeDelta::from_secs(1),
    );

    assert!(!track.try_attach_metadata(&mut render_buffer));
    assert!(render_buffer.side_data().is_none());
}

#[test]
fn metadata_arrives_after_buffer() {
    let mut track = new_track();
    let mut render_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    );

    assert!(!track.try_attach_metadata(&mut render_buffer));

    track.insert_metadata_buffer(&make_buffer(
        &METADATA_200_NITS,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    ));

    assert!(track.try_attach_metadata(&mut render_buffer));
    assert_eq!(attached_reference_white(&render_buffer), 200.0);
}

#[test]
fn retains_recent_metadata_for_reordered_buffers() {
    let mut track = new_track();
    track.insert_metadata_buffer(&make_buffer(
        &METADATA_200_NITS,
        TimeDelta::from_secs(10),
        TimeDelta::from_secs(1),
    ));
    track.insert_metadata_buffer(&make_buffer(
        &METADATA_400_NITS,
        TimeDelta::from_secs(11),
        TimeDelta::from_secs(1),
    ));

    // Buffers are consumed in decode order, so a buffer may be presented before
    // one that was already consumed. Metadata just behind the last consumed
    // timestamp is retained for them.
    let mut later_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_secs(11),
        TimeDelta::from_secs(1),
    );
    assert!(track.try_attach_metadata(&mut later_buffer));
    assert_eq!(attached_reference_white(&later_buffer), 400.0);

    let mut earlier_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_secs(10),
        TimeDelta::from_secs(1),
    );
    assert!(track.try_attach_metadata(&mut earlier_buffer));
    assert_eq!(attached_reference_white(&earlier_buffer), 200.0);
}

#[test]
fn negative_timestamp_does_not_crash() {
    let mut track = new_track();
    track.insert_metadata_buffer(&make_buffer(
        &METADATA_400_NITS,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    ));

    // A render buffer can have a negative timestamp, e.g. when an MP4 edit list
    // offset is larger than the sample's composition offset. No metadata covers
    // it, so none is attached, and the lookup must not crash
    // (crbug.com/565256355).
    let mut render_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_micros(-1),
        TimeDelta::from_secs(1),
    );
    assert!(!track.try_attach_metadata(&mut render_buffer));
    assert!(render_buffer.side_data().is_none());

    // The most negative representable timestamp must behave the same way.
    let mut min_buffer = make_buffer(&RENDER_DATA, TimeDelta::MIN, TimeDelta::from_secs(1));
    assert!(!track.try_attach_metadata(&mut min_buffer));
    assert!(min_buffer.side_data().is_none());
}

#[test]
fn reset() {
    let mut track = new_track();
    track.insert_metadata_buffer(&make_buffer(
        &METADATA_400_NITS,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    ));

    track.reset();

    let mut render_buffer = make_buffer(
        &RENDER_DATA,
        TimeDelta::from_secs(1),
        TimeDelta::from_secs(1),
    );
    assert!(!track.try_attach_metadata(&mut render_buffer));
    assert!(render_buffer.side_data().is_none());
}
