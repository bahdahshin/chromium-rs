// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decoder_stream_traits_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType, ReadCb};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::pipeline_status::{PipelineStatistics, StatisticsCb};
use media_base_s6::media_util::null_media_log;

use crate::decoder_stream_traits::VideoDecoderStreamTraits;

/// A video demuxer stream. The C++ test uses `MockDemuxerStream`; the traits
/// only check that the stream is there, so the reads return nothing.
#[derive(Default)]
struct MockDemuxerStream;

impl DemuxerStream for MockDemuxerStream {
    type DecoderBuffer = ();
    type AudioDecoderConfig = ();
    type VideoDecoderConfig = ();

    fn read(&mut self, _count: u32, _read_cb: ReadCb<()>) {}

    fn audio_decoder_config(&mut self) {}

    fn video_decoder_config(&mut self) {}

    fn stream_type(&self) -> DemuxerStreamType {
        DemuxerStreamType::Video
    }

    fn supports_config_changes(&mut self) -> bool {
        false
    }
}

struct Fixture {
    traits: VideoDecoderStreamTraits,
    stream: MockDemuxerStream,
}

impl Fixture {
    fn new() -> Self {
        let media_log = null_media_log();
        Self {
            traits: VideoDecoderStreamTraits::new(&media_log),
            stream: MockDemuxerStream,
        }
    }

    fn decode_keyframe(&mut self, timestamp: TimeDelta) {
        let mut buffer = DecoderBuffer::new(0);
        buffer.set_timestamp(timestamp);
        buffer.set_is_key_frame(true);
        self.traits.on_decode(&buffer);
    }

    fn keyframe_distance_average(&self) -> TimeDelta {
        let seen: Rc<Cell<Option<PipelineStatistics>>> = Rc::new(Cell::new(None));
        let seen_in_cb = Rc::clone(&seen);
        let statistics_cb: StatisticsCb = Rc::new(move |stats: &PipelineStatistics| {
            seen_in_cb.set(Some(*stats));
        });
        self.traits.report_statistics(&statistics_cb, 0);
        seen.get()
            .expect("the statistics callback ran")
            .video_keyframe_distance_average
    }
}

// Most videos start with a keyframe at zero. The distance from it to the next
// keyframe must be counted.
#[test]
fn keyframe_distance_counts_keyframe_at_zero() {
    let mut f = Fixture::new();
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(5));
    assert_eq!(f.keyframe_distance_average(), TimeDelta::from_secs(5));
}

// A reset (e.g. a seek) starts a new distance. The gap across it is not a
// keyframe distance, and a keyframe at zero after it still starts one.
#[test]
fn keyframe_distance_starts_over_after_reset() {
    let mut f = Fixture::new();
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(2));
    f.traits.on_stream_reset(&mut f.stream);
    f.decode_keyframe(TimeDelta::from_secs(10));
    f.decode_keyframe(TimeDelta::from_secs(14));
    assert_eq!(f.keyframe_distance_average(), TimeDelta::from_secs(3));

    f.traits.on_stream_reset(&mut f.stream);
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(6));
    assert_eq!(f.keyframe_distance_average(), TimeDelta::from_secs(4));
}

// The gap across an end of stream (e.g. a config change) is not a keyframe
// distance.
#[test]
fn keyframe_distance_starts_over_after_end_of_stream() {
    let mut f = Fixture::new();
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(2));
    f.traits.on_decode(&DecoderBuffer::create_eos_buffer(None));
    f.decode_keyframe(TimeDelta::from_secs(10));
    f.decode_keyframe(TimeDelta::from_secs(14));
    assert_eq!(f.keyframe_distance_average(), TimeDelta::from_secs(3));
}

// After a decoder fallback, the buffers sent to the previous decoder are
// decoded again. The repeated keyframe is not a keyframe distance.
#[test]
fn keyframe_distance_ignores_repeated_keyframe() {
    let mut f = Fixture::new();
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(5));
    assert_eq!(f.keyframe_distance_average(), TimeDelta::from_secs(5));
}

// The previous decoder may have been sent more than one keyframe. Going back
// to the first of them is not a keyframe distance either.
#[test]
fn keyframe_distance_ignores_going_back() {
    let mut f = Fixture::new();
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(2));
    f.decode_keyframe(TimeDelta::from_secs(0));
    f.decode_keyframe(TimeDelta::from_secs(2));
    f.decode_keyframe(TimeDelta::from_secs(4));
    assert_eq!(f.keyframe_distance_average(), TimeDelta::from_secs(2));
}
