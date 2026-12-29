// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/stream_parser_unittest.cc`.
//!
//! The C++ test uses `StreamParserBuffer`, which is not ported. `FakeBuffer`
//! stands in for it, with a decode timestamp in microseconds. The three ways the
//! C++ creates a buffer (copy, array, external memory) all give the same
//! [`FakeBuffer`] here, as they only differ in how the data is stored.
//! The `kEnd` terminator of the C++ arrays is not needed, as slices carry their
//! length.

use super::*;
use std::fmt::Write as _;

const AUDIO_TRACK_ID: TrackId = 0;
const VIDEO_TRACK_ID: TrackId = 1;

/// A buffer for the tests: a type, a track and a decode timestamp in
/// microseconds.
#[derive(Debug)]
struct FakeBuffer {
    stream_type: DemuxerStreamType,
    track_id: TrackId,
    decode_timestamp: i64,
}

impl MergeBuffer for FakeBuffer {
    type Timestamp = i64;
    // The C++ `kNoDecodeTimestamp` is `kNoTimestamp`, which is the minimum of
    // `TimeDelta`.
    const NO_DECODE_TIMESTAMP: i64 = i64::MIN;

    fn decode_timestamp(&self) -> i64 {
        self.decode_timestamp
    }

    fn stream_type(&self) -> DemuxerStreamType {
        self.stream_type
    }
}

fn is_audio(buffer: &FakeBuffer) -> bool {
    buffer.stream_type == DemuxerStreamType::Audio
}

fn is_video(buffer: &FakeBuffer) -> bool {
    buffer.stream_type == DemuxerStreamType::Video
}

/// `GenerateBuffers`: appends a buffer for each decode timestamp to `queue`.
fn generate_buffers(
    decode_timestamps: &[i64],
    stream_type: DemuxerStreamType,
    track_id: TrackId,
    queue: &mut BufferQueue<FakeBuffer>,
) {
    for &decode_timestamp in decode_timestamps {
        queue.push_back(Arc::new(FakeBuffer {
            stream_type,
            track_id,
            decode_timestamp,
        }));
    }
}

#[derive(Default)]
struct Fixture {
    buffer_queue_map: BufferQueueMap<FakeBuffer>,
    merged_buffers: BufferQueue<FakeBuffer>,
}

impl Fixture {
    /// `CountMatchingMergedBuffers`.
    fn count_matching_merged_buffers(&self, predicate: fn(&FakeBuffer) -> bool) -> usize {
        self.merged_buffers
            .iter()
            .filter(|buffer| predicate(buffer))
            .count()
    }

    /// `GenerateAudioBuffers`.
    fn generate_audio_buffers(&mut self, decode_timestamps: &[i64]) {
        generate_buffers(
            decode_timestamps,
            DemuxerStreamType::Audio,
            AUDIO_TRACK_ID,
            self.buffer_queue_map.entry(AUDIO_TRACK_ID).or_default(),
        );
    }

    /// `GenerateVideoBuffers`.
    fn generate_video_buffers(&mut self, decode_timestamps: &[i64]) {
        generate_buffers(
            decode_timestamps,
            DemuxerStreamType::Video,
            VIDEO_TRACK_ID,
            self.buffer_queue_map.entry(VIDEO_TRACK_ID).or_default(),
        );
    }

    /// `MergedBufferQueueString`: one descriptor per merged buffer, separated by
    /// spaces. A descriptor is the type letter, the track id, ":" and the decode
    /// timestamp. The type and track are left out when `include_type` is false.
    fn merged_buffer_queue_string(&self, include_type: bool) -> String {
        let mut results = String::new();
        for (index, buffer) in self.merged_buffers.iter().enumerate() {
            if index > 0 {
                results.push(' ');
            }
            if include_type {
                match buffer.stream_type {
                    DemuxerStreamType::Audio => results.push('A'),
                    DemuxerStreamType::Video => results.push('V'),
                    _ => unreachable!("only audio and video buffers are generated"),
                }
                // Writing to a String does not fail.
                let _ = write!(results, "{}:", buffer.track_id);
            }
            let _ = write!(results, "{}", buffer.decode_timestamp);
        }
        results
    }

    /// `VerifyMergeSuccess`.
    fn verify_merge_success(&mut self, expected: &str, verify_type_and_sequence: bool) {
        // The merged buffers may already have some buffers, counted by type.
        let original_audio_in_merged = self.count_matching_merged_buffers(is_audio);
        let original_video_in_merged = self.count_matching_merged_buffers(is_video);

        assert!(merge_buffer_queues(
            &self.buffer_queue_map,
            &mut self.merged_buffers
        ));

        assert_eq!(
            expected,
            self.merged_buffer_queue_string(verify_type_and_sequence)
        );

        // The number of buffers of each type from the merge must match the input.
        let audio_in_merged = self.count_matching_merged_buffers(is_audio);
        let video_in_merged = self.count_matching_merged_buffers(is_video);
        assert!(audio_in_merged >= original_audio_in_merged);
        assert!(video_in_merged >= original_video_in_merged);

        let audio_input_len = self
            .buffer_queue_map
            .get(&AUDIO_TRACK_ID)
            .map_or(0, |queue| queue.len());
        assert_eq!(audio_input_len, audio_in_merged - original_audio_in_merged);
        if audio_input_len == 0 {
            self.buffer_queue_map.remove(&AUDIO_TRACK_ID);
        }

        let video_input_len = self
            .buffer_queue_map
            .get(&VIDEO_TRACK_ID)
            .map_or(0, |queue| queue.len());
        assert_eq!(video_input_len, video_in_merged - original_video_in_merged);
        if video_input_len == 0 {
            self.buffer_queue_map.remove(&VIDEO_TRACK_ID);
        }
    }

    /// `VerifyMergeFailure`.
    fn verify_merge_failure(&mut self) {
        assert!(!merge_buffer_queues(
            &self.buffer_queue_map,
            &mut self.merged_buffers
        ));
    }

    /// `ClearBufferQueuesButKeepAnyMergedBuffers`.
    fn clear_buffer_queues_but_keep_any_merged_buffers(&mut self) {
        self.buffer_queue_map.clear();
    }
}

#[test]
fn merge_buffer_queues_all_empty() {
    let mut fixture = Fixture::default();
    fixture.verify_merge_success("", true);
}

#[test]
fn merge_buffer_queues_single_audio_buffer() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[100]);
    fixture.verify_merge_success("A0:100", true);
}

#[test]
fn merge_buffer_queues_single_video_buffer() {
    let mut fixture = Fixture::default();
    fixture.generate_video_buffers(&[100]);
    fixture.verify_merge_success("V1:100", true);
}

#[test]
fn merge_buffer_queues_overlapping_audio_video() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[100, 103, 104]);
    fixture.generate_video_buffers(&[101, 102, 105]);
    fixture.verify_merge_success("A0:100 V1:101 V1:102 A0:103 A0:104 V1:105", true);
}

#[test]
fn merge_buffer_queues_non_decreasing_no_cross_media_duplicate() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[100, 100, 100, 102]);
    fixture.generate_video_buffers(&[101, 101, 101, 103, 103]);
    fixture.verify_merge_success(
        "A0:100 A0:100 A0:100 V1:101 V1:101 V1:101 A0:102 V1:103 V1:103",
        true,
    );
}

#[test]
fn merge_buffer_queues_cross_stream_duplicates() {
    // The choice of which stream's buffer wins a tie is undefined. Verify the
    // number of each kind of buffer, and that the buffers are nondecreasing.
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[100, 100, 100, 102]);
    fixture.generate_video_buffers(&[100, 100, 102, 102, 102]);
    fixture.verify_merge_success("100 100 100 100 100 102 102 102 102", false);
}

#[test]
fn merge_buffer_queues_invalid_decreasing_single_stream() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[101, 102, 100, 103]);
    fixture.verify_merge_failure();
}

#[test]
fn merge_buffer_queues_invalid_decreasing_multiple_streams() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[101, 102, 100, 103]);
    fixture.generate_video_buffers(&[104, 100]);
    fixture.verify_merge_failure();
}

#[test]
fn merge_buffer_queues_valid_append_to_existing_merge() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[100, 105]);
    fixture.generate_video_buffers(&[101, 103, 106]);
    fixture.verify_merge_success("A0:100 V1:101 V1:103 A0:105 V1:106", true);

    fixture.clear_buffer_queues_but_keep_any_merged_buffers();
    fixture.generate_audio_buffers(&[107, 115]);
    fixture.generate_video_buffers(&[111, 113, 116]);
    fixture.verify_merge_success(
        "A0:100 V1:101 V1:103 A0:105 V1:106 A0:107 V1:111 V1:113 A0:115 V1:116",
        true,
    );
}

#[test]
fn merge_buffer_queues_invalid_append_to_existing_merge() {
    let mut fixture = Fixture::default();
    fixture.generate_audio_buffers(&[100, 105]);
    fixture.generate_video_buffers(&[101, 103, 106, 107]);
    fixture.verify_merge_success("A0:100 V1:101 V1:103 A0:105 V1:106 V1:107", true);

    // Appending empty buffers to an existing merge succeeds and changes nothing.
    fixture.clear_buffer_queues_but_keep_any_merged_buffers();
    fixture.verify_merge_success("A0:100 V1:101 V1:103 A0:105 V1:106 V1:107", true);

    // Appending a buffer before the last merged timestamp fails.
    fixture.generate_audio_buffers(&[106]);
    fixture.verify_merge_failure();
}
