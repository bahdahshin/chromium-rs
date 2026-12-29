// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `webm_cluster_parser`, ported from
//! `media/formats/webm/webm_cluster_parser_unittest.cc`.
//!
//! The buffers are [`FakeBuffer`], which has the behaviour of
//! `StreamParserBuffer::CopyFrom` and of the setters that the parser calls.
//! The media log records its messages. Each `EXPECT_MEDIA_LOG` of the C++ test
//! is one expected entry in [`Fixture::expect_media_log`], and
//! [`Fixture::verify_media_logs`] checks that the logged messages are these
//! entries, in order, and no others, as the `StrictMock` log of the C++ test
//! does.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use super::*;
use crate::opus_packet_builder::{
    build_all_opus_packets, MAX_OPUS_PACKET_FRAME_COUNT, NUM_POSSIBLE_OPUS_CONFIGS,
};
use chromium_base::time::TimeDelta;
use media_base_s4::media_log_record::MediaLogRecord;
use media_base_s5::decoder_buffer_side_data::DiscardPadding;
use media_base_s5::decrypt_config::{DecryptConfig, DECRYPTION_KEY_SIZE};
use media_base_s6::media_log::MediaLogBackend;
use media_base_s6::stream_parser_buffer::{DecodeTimestamp, NO_DECODE_TIMESTAMP};
use media_filters_s2::cluster_builder::{Cluster, ClusterBuilder};

/// `kTimecodeScale`: the timecode scale of the tests, in nanoseconds.
const TIMECODE_SCALE: i64 = 1_000_000;

const AUDIO_TRACK_NUM: TrackId = 1;
const VIDEO_TRACK_NUM: TrackId = 2;
const TEXT_TRACK_NUM: TrackId = 3;
const TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS: f64 = 13.0;
const TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS: f64 = 17.0;

// The test duration defaults must differ from the parser's estimation
// defaults, to know which durations the parser used when it emitted buffers.
const _: () = assert!(
    (TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS as i64) != DEFAULT_AUDIO_BUFFER_DURATION_IN_MS
);
const _: () = assert!(
    (TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS as i64) != DEFAULT_VIDEO_BUFFER_DURATION_IN_MS
);

/// One block of a test cluster, and the buffer that the parser must emit for
/// it. A negative duration is allowed only for a BlockGroup, and makes the
/// cluster builder leave out the BlockDuration. The absolute value is the
/// duration that the buffer must have.
#[derive(Clone, Copy)]
struct BlockInfo<'a> {
    track_num: TrackId,
    timestamp: i64,
    duration: f64,
    use_simple_block: bool,
    is_key_frame: bool,
    /// The data of the block. Empty means the default data.
    data: &'a [u8],
}

/// A `BlockInfo` with the default data.
const fn block(
    track_num: TrackId,
    timestamp: i64,
    duration: f64,
    use_simple_block: bool,
    is_key_frame: bool,
) -> BlockInfo<'static> {
    BlockInfo {
        track_num,
        timestamp,
        duration,
        use_simple_block,
        is_key_frame,
        data: &[],
    }
}

const DEFAULT_BLOCK_INFO: [BlockInfo<'static>; 7] = [
    block(AUDIO_TRACK_NUM, 0, 23.0, true, true),
    block(AUDIO_TRACK_NUM, 23, 23.0, true, true),
    // Assumes not using DefaultDuration.
    block(VIDEO_TRACK_NUM, 33, 34.0, true, true),
    block(AUDIO_TRACK_NUM, 46, 23.0, true, false),
    block(VIDEO_TRACK_NUM, 67, 33.0, false, true),
    block(AUDIO_TRACK_NUM, 69, 23.0, false, false),
    block(VIDEO_TRACK_NUM, 100, 33.0, false, false),
];

/// `kEncryptedFrame`: the signal byte, then the IV.
const ENCRYPTED_FRAME: [u8; 9] = [0x01, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];

/// The data of a block when the test gives none.
const DEFAULT_BLOCK_DATA: [u8; 1] = [0x00];

/// Builds a cluster with `block_info`. The cluster timecode is 0, as in C++.
fn create_cluster(block_info: &[BlockInfo<'_>]) -> Box<Cluster> {
    let mut cb = ClusterBuilder::new();
    cb.set_cluster_timecode(0);
    for block in block_info {
        let data: &[u8] = if block.data.is_empty() {
            &DEFAULT_BLOCK_DATA
        } else {
            block.data
        };
        let flags = if block.is_key_frame { 0x80 } else { 0x00 };
        if block.use_simple_block {
            assert!(block.duration >= 0.0);
            cb.add_simple_block(block.track_num, block.timestamp, flags, data);
            continue;
        }
        if block.duration < 0.0 {
            cb.add_block_group_without_block_duration(
                block.track_num,
                block.timestamp,
                0,
                block.is_key_frame,
                data,
            );
            continue;
        }
        cb.add_block_group(
            block.track_num,
            block.timestamp,
            block.duration as i32,
            0,
            block.is_key_frame,
            data,
            None,
        );
    }
    cb.finish()
}

/// A cluster with one encrypted block. `bytes_to_write` is the number of bytes
/// of the encrypted frame to write.
fn create_encrypted_cluster(bytes_to_write: usize) -> Box<Cluster> {
    assert!(bytes_to_write > 0);
    assert!(bytes_to_write <= ENCRYPTED_FRAME.len());
    let mut cb = ClusterBuilder::new();
    cb.set_cluster_timecode(0);
    cb.add_simple_block(VIDEO_TRACK_NUM, 0, 0, &ENCRYPTED_FRAME[..bytes_to_write]);
    cb.finish()
}

/// A cluster with one audio BlockGroup, whose DiscardPadding is
/// `discard_padding`.
fn create_cluster_with_discard_padding(discard_padding: &[u8]) -> Box<Cluster> {
    let mut cb = ClusterBuilder::new();
    cb.set_cluster_timecode(0);
    cb.add_block_group(
        AUDIO_TRACK_NUM,
        0,
        DEFAULT_AUDIO_BUFFER_DURATION_IN_MS as i32,
        0,
        true,
        &DEFAULT_BLOCK_DATA,
        Some(discard_padding),
    );
    cb.finish()
}

/// A cluster with one audio BlockGroup, whose DiscardPadding is `value_ns`
/// written as a big-endian signed integer of `byte_width` bytes.
fn create_cluster_with_discard_padding_ns(value_ns: i64, byte_width: usize) -> Box<Cluster> {
    let big_endian = value_ns.to_be_bytes();
    create_cluster_with_discard_padding(&big_endian[8 - byte_width..])
}

/// The bytes `[..n]` of a cluster, which is how the C++ tests pass partial
/// clusters.
fn prefix(cluster: &Cluster, n: i32) -> &[u8] {
    &cluster.as_span()[..usize::try_from(n).unwrap_or(0)]
}

/// The buffer of the tests. It has the behaviour of `StreamParserBuffer`
/// that the parser uses, and the accessors that the tests read.
struct FakeBuffer {
    is_key_frame: bool,
    type_: Type,
    track_id: TrackId,
    timestamp: TimeDelta,
    duration: TimeDelta,
    decode_timestamp: DecodeTimestamp,
    decrypt_config: Option<DecryptConfig>,
    discard_padding: Option<DiscardPadding>,
}

impl FakeBuffer {
    /// `timestamp().InMilliseconds()`.
    fn timestamp_ms(&self) -> i64 {
        self.timestamp.in_millis()
    }

    /// `duration().InMillisecondsF()`.
    fn duration_ms(&self) -> f64 {
        self.duration.in_micros() as f64 / 1000.0
    }

    fn type_(&self) -> Type {
        self.type_
    }

    fn track_id(&self) -> TrackId {
        self.track_id
    }

    fn is_key_frame(&self) -> bool {
        self.is_key_frame
    }

    fn decrypt_config(&self) -> Option<&DecryptConfig> {
        self.decrypt_config.as_ref()
    }

    fn discard_padding(&self) -> Option<DiscardPadding> {
        self.discard_padding
    }
}

impl WebMStreamBuffer for FakeBuffer {
    /// `StreamParserBuffer::CopyFrom`: the duration is not set for empty data,
    /// as in the C++ constructor.
    fn copy_from(_data: &[u8], is_key_frame: bool, type_: Type, track_id: TrackId) -> Self {
        FakeBuffer {
            is_key_frame,
            type_,
            track_id,
            timestamp: NO_TIMESTAMP,
            duration: NO_TIMESTAMP,
            decode_timestamp: NO_DECODE_TIMESTAMP,
            decrypt_config: None,
            discard_padding: None,
        }
    }

    fn timestamp(&self) -> TimeDelta {
        self.timestamp
    }

    fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.timestamp = timestamp;
    }

    fn duration(&self) -> TimeDelta {
        self.duration
    }

    fn set_duration(&mut self, duration: TimeDelta) {
        self.duration = duration;
    }

    /// The estimate flag is not read by the tests.
    fn set_is_duration_estimated(&mut self, _is_estimated: bool) {}

    /// `GetDecodeTimestamp()`: the presentation time when none is set.
    fn get_decode_timestamp(&self) -> DecodeTimestamp {
        if self.decode_timestamp == NO_DECODE_TIMESTAMP {
            return DecodeTimestamp::from_presentation_time(self.timestamp);
        }
        self.decode_timestamp
    }

    fn set_decrypt_config(&mut self, decrypt_config: DecryptConfig) {
        self.decrypt_config = Some(decrypt_config);
    }

    /// `DecoderBuffer::set_discard_padding`: a zero padding is not stored when
    /// the buffer has no side data. The fake has none, since its side data
    /// setters do nothing.
    fn set_discard_padding(&mut self, discard_padding: DiscardPadding) {
        if discard_padding == DiscardPadding::default() {
            return;
        }
        self.discard_padding = Some(discard_padding);
    }

    /// The side data is not read by the tests.
    fn set_alpha_data(&mut self, _data: &[u8]) {}

    /// The side data is not read by the tests.
    fn set_agtm_from_t35(&mut self, _t35_payload: &[u8]) {}
}

type Records = Arc<Mutex<Vec<MediaLogRecord>>>;

/// Keeps every record of a log.
struct RecordingBackend {
    records: Records,
}

impl MediaLogBackend for RecordingBackend {
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(record);
    }
}

/// The message texts of the records, in order.
fn logged_messages(records: &Records) -> Vec<String> {
    let records = records
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    records
        .iter()
        .flat_map(|record| record.params.values())
        .filter_map(|value| match value {
            chromium_base::value::Value::String(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// `WebMSimpleBlockDurationEstimated(estimated_duration_ms)`.
fn estimated(estimated_duration_ms: i64) -> String {
    format!("Estimating WebM block duration={estimated_duration_ms}")
}

/// `OpusPacketDurationTooHigh(actual_duration_ms)`.
fn opus_packet_duration_too_high(actual_duration_ms: i64) -> String {
    format!(
        "Warning, demuxed Opus packet with encoded duration: {actual_duration_ms}ms. Should be no greater than 120ms."
    )
}

/// `WebMBlockDurationMismatchesOpusDuration(block_duration_ms, opus_duration_ms)`.
fn block_duration_mismatches_opus_duration(
    block_duration_ms: i64,
    opus_duration_ms: i64,
) -> String {
    format!(
        "BlockDuration ({block_duration_ms}ms) differs significantly from encoded duration ({opus_duration_ms}ms)."
    )
}

/// `VerifyBuffers(buffer_queue_map, block_info)`: the buffers are those of
/// `block_info`, in order for each track.
fn verify_buffer_map(map: &BufferQueueMap<FakeBuffer>, block_info: &[BlockInfo<'_>]) -> bool {
    let buffer_count: usize = map.values().map(|queue| queue.len()).sum();
    if block_info.len() != buffer_count {
        return false;
    }

    let mut audio_offset = 0usize;
    let mut video_offset = 0usize;
    for block in block_info {
        let Some(buffers) = map.get(&block.track_num) else {
            return false;
        };
        let (offset, expected_type) = if block.track_num == AUDIO_TRACK_NUM {
            (&mut audio_offset, Type::Audio)
        } else if block.track_num == VIDEO_TRACK_NUM {
            (&mut video_offset, Type::Video)
        } else {
            return false;
        };
        let Some(buffer) = buffers.get(*offset) else {
            return false;
        };
        *offset += 1;

        assert_eq!(block.timestamp, buffer.timestamp_ms());
        assert_eq!(block.duration.abs(), buffer.duration_ms());
        assert_eq!(expected_type, buffer.type_());
        assert_eq!(block.track_num, buffer.track_id());
        assert_eq!(block.is_key_frame, buffer.is_key_frame());
    }
    true
}

/// `VerifyEncryptedBuffer(buffer)`.
fn verify_encrypted_buffer(buffer: &FakeBuffer) {
    let config = buffer
        .decrypt_config()
        .expect("the buffer has a decrypt config");
    assert_eq!(DECRYPTION_KEY_SIZE, config.iv().len());
}

/// A parser with the default durations of the C++ `CreateDefaultParser`.
fn create_default_parser(log: &MediaLog) -> WebMClusterParser<FakeBuffer> {
    create_parser_helper(
        NO_TIMESTAMP,
        NO_TIMESTAMP,
        &BTreeSet::new(),
        &[],
        &[],
        AudioCodec::Unknown,
        log,
    )
}

/// `CreateParserWithDefaultDurations`.
fn create_parser_with_default_durations(
    log: &MediaLog,
    audio_default_duration: TimeDelta,
    video_default_duration: TimeDelta,
) -> WebMClusterParser<FakeBuffer> {
    create_parser_helper(
        audio_default_duration,
        video_default_duration,
        &BTreeSet::new(),
        &[],
        &[],
        AudioCodec::Unknown,
        log,
    )
}

/// `CreateParserWithIgnoredTracks`.
fn create_parser_with_ignored_tracks(
    log: &MediaLog,
    ignored_tracks: &BTreeSet<i64>,
) -> WebMClusterParser<FakeBuffer> {
    create_parser_helper(
        NO_TIMESTAMP,
        NO_TIMESTAMP,
        ignored_tracks,
        &[],
        &[],
        AudioCodec::Unknown,
        log,
    )
}

/// `CreateParserWithKeyIdsAndAudioCodec`.
fn create_parser_with_key_ids_and_audio_codec(
    log: &MediaLog,
    audio_encryption_key_id: &[u8],
    video_encryption_key_id: &[u8],
    audio_codec: AudioCodec,
) -> WebMClusterParser<FakeBuffer> {
    create_parser_helper(
        NO_TIMESTAMP,
        NO_TIMESTAMP,
        &BTreeSet::new(),
        audio_encryption_key_id,
        video_encryption_key_id,
        audio_codec,
        log,
    )
}

/// `CreateParserHelper`: the parameters that the tests do not change are
/// fixed here.
fn create_parser_helper(
    audio_default_duration: TimeDelta,
    video_default_duration: TimeDelta,
    ignored_tracks: &BTreeSet<i64>,
    audio_encryption_key_id: &[u8],
    video_encryption_key_id: &[u8],
    audio_codec: AudioCodec,
    log: &MediaLog,
) -> WebMClusterParser<FakeBuffer> {
    WebMClusterParser::new(
        TIMECODE_SCALE,
        AUDIO_TRACK_NUM,
        audio_default_duration,
        VIDEO_TRACK_NUM,
        video_default_duration,
        ignored_tracks,
        audio_encryption_key_id,
        video_encryption_key_id,
        audio_codec,
        Some(log),
    )
}

/// `VerifyBuffers(parser, block_info)`: the parser's buffers are those of
/// `block_info`.
fn verify_buffers(
    parser: &mut WebMClusterParser<FakeBuffer>,
    block_info: &[BlockInfo<'_>],
) -> bool {
    let mut buffers = BufferQueueMap::new();
    parser.get_buffers(&mut buffers);
    verify_buffer_map(&buffers, block_info)
}

/// The test fixture: a parser, its media log, and the expected log messages.
struct Fixture {
    records: Records,
    log: MediaLog,
    parser: WebMClusterParser<FakeBuffer>,
    expected_logs: Vec<String>,
}

impl Fixture {
    fn new() -> Self {
        let records = Records::default();
        let log = MediaLog::with_backend(Box::new(RecordingBackend {
            records: Arc::clone(&records),
        }));
        let parser = create_default_parser(&log);
        Fixture {
            records,
            log,
            parser,
            expected_logs: Vec::new(),
        }
    }

    /// `EXPECT_MEDIA_LOG(...)`: the next logged message must contain `text`.
    fn expect_media_log(&mut self, text: impl Into<String>) {
        self.expected_logs.push(text.into());
    }

    /// `Mock::VerifyAndClearExpectations(&media_log_)`, with the `StrictMock`
    /// rule that no other message is logged.
    fn verify_media_logs(&mut self) {
        let actual = logged_messages(&self.records);
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let expected = std::mem::take(&mut self.expected_logs);
        assert_eq!(expected.len(), actual.len(), "logged: {actual:?}");
        for (message, text) in actual.iter().zip(&expected) {
            assert!(message.contains(text), "{message:?} lacks {text:?}");
        }
    }

    /// `parser_.reset(CreateParserWithDefaultDurations(...))` with 13 ms and
    /// 17 ms.
    fn reset_parser_to_have_default_durations(&mut self) {
        self.parser = create_parser_with_default_durations(
            &self.log,
            TimeDelta::from_micros((TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS * 1000.0) as i64),
            TimeDelta::from_micros((TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS * 1000.0) as i64),
        );
    }
}

#[test]
fn held_back_buffer_holds_back_all_tracks() {
    // If a buffer is missing duration and is being held back, then all other
    // tracks' buffers that have same or higher (decode) timestamp should be
    // held back too to keep the timestamps emitted for a cluster
    // monotonically non-decreasing and in same order as parsed.
    let mut f = Fixture::new();
    f.parser =
        create_parser_with_default_durations(&f.log, TimeDelta::from_millis(13), NO_TIMESTAMP);

    const EXPECTED_VIDEO_ESTIMATION_IN_MS: f64 = 33.0;

    let block_info = [
        block(VIDEO_TRACK_NUM, 0, 33.0, true, false),
        block(AUDIO_TRACK_NUM, 0, 23.0, false, false),
        block(
            AUDIO_TRACK_NUM,
            23,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(VIDEO_TRACK_NUM, 33, 33.0, true, false),
        block(
            AUDIO_TRACK_NUM,
            36,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            66,
            EXPECTED_VIDEO_ESTIMATION_IN_MS,
            true,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            70,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            83,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
    ];

    // Buffers that the parser emits for each partial cluster:
    //   0: the video simple block without DefaultDuration is held back.
    //   0: the audio buffer is ready, but not emitted because its timestamp
    //      is not before the held back video.
    //   0: the 2nd audio buffer is ready, also not emitted for the same reason.
    //   3: all previous buffers are emitted, the 2nd video is held back with
    //      no duration.
    //   3: the 2nd video still has no duration, the 3rd audio is not emitted.
    //   5: all previous buffers are emitted, the 3rd video is held back with
    //      no duration.
    //   5: the 3rd video still has no duration, the 4th audio is not emitted.
    //   8: the cluster end emits all buffers, and the 3rd video's duration is
    //      estimated.
    const EXPECTED_BUFFERS_ON_PARTIAL_CLUSTER: [usize; 8] = [0, 0, 0, 3, 3, 5, 5, 8];

    let block_count = block_info.len();
    // Build a cluster with the first N+1 blocks, and parse all but its last
    // byte. The last full block is then not parsed. Except for the full
    // cluster, which is parsed whole.
    for (i, &expected_buffers) in EXPECTED_BUFFERS_ON_PARTIAL_CLUSTER.iter().enumerate() {
        if i > 0 {
            f.parser.reset();
        }
        let blocks_in_cluster = std::cmp::min(i + 2, block_count);
        let cluster = create_cluster(&block_info[..blocks_in_cluster]);
        let parse_full_cluster = i == block_count - 1;

        if parse_full_cluster {
            f.expect_media_log(estimated(33));
        }

        let end = if parse_full_cluster {
            cluster.bytes_used()
        } else {
            cluster.bytes_used() - 1
        };
        let result = f.parser.parse(prefix(&cluster, end));
        if parse_full_cluster {
            assert_eq!(cluster.bytes_used(), result);
        } else {
            assert!(cluster.bytes_used() > result);
            assert!(0 < result);
        }

        assert!(
            verify_buffers(&mut f.parser, &block_info[..expected_buffers]),
            "{i}"
        );
    }
    f.verify_media_logs();
}

#[test]
fn reset() {
    let mut f = Fixture::new();
    let block_count = DEFAULT_BLOCK_INFO.len();
    let cluster = create_cluster(&DEFAULT_BLOCK_INFO);

    // Send slightly less than the full cluster, so that all but the last
    // block is parsed.
    let result = f.parser.parse(prefix(&cluster, cluster.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster.bytes_used());

    assert!(verify_buffers(
        &mut f.parser,
        &DEFAULT_BLOCK_INFO[..block_count - 1]
    ));
    f.parser.reset();

    // Now parse a whole cluster to verify that all the blocks are parsed.
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &DEFAULT_BLOCK_INFO));
    f.verify_media_logs();
}

#[test]
fn parse_cluster_with_single_call() {
    let mut f = Fixture::new();
    let cluster = create_cluster(&DEFAULT_BLOCK_INFO);

    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &DEFAULT_BLOCK_INFO));
    f.verify_media_logs();
}

#[test]
fn parse_cluster_with_multiple_calls() {
    let mut f = Fixture::new();
    let cluster = create_cluster(&DEFAULT_BLOCK_INFO);

    let mut data = cluster.as_span();
    let default_parse_size = 3usize;
    let mut parse_size = default_parse_size;

    let mut buffers: BufferQueueMap<FakeBuffer> = BTreeMap::new();
    while !data.is_empty() {
        let chunk = std::cmp::min(parse_size, data.len());
        let result = f.parser.parse(&data[..chunk]);
        assert!(result >= 0);
        assert!(usize::try_from(result).is_ok_and(|result| result <= chunk));

        if result == 0 {
            // The parser needs more data, so increase the parse size a little.
            parse_size += default_parse_size;
            continue;
        }

        let mut bqm: BufferQueueMap<FakeBuffer> = BTreeMap::new();
        f.parser.get_buffers(&mut bqm);
        for (track, queue) in bqm {
            buffers.entry(track).or_default().extend(queue);
        }

        parse_size = default_parse_size;
        data = &data[result as usize..];
    }
    assert!(verify_buffer_map(&buffers, &DEFAULT_BLOCK_INFO));
    f.verify_media_logs();
}

/// Both BlockGroups with the BlockDuration before the Block and BlockGroups
/// with the BlockDuration after the Block are supported correctly. The raw
/// bytes are used, because the cluster builder makes only one of the two.
#[test]
fn parse_block_group() {
    let mut f = Fixture::new();
    let block_info = [
        block(AUDIO_TRACK_NUM, 0, 23.0, false, true),
        block(VIDEO_TRACK_NUM, 33, 34.0, false, true),
    ];

    const CLUSTER_DATA: [u8; 32] = [
        0x1F, 0x43, 0xB6, 0x75, 0x9B, // Cluster(size=27)
        0xE7, 0x81, 0x00, // Timecode(size=1, value=0)
        // BlockGroup with BlockDuration before Block.
        0xA0, 0x8A, // BlockGroup(size=10)
        0x9B, 0x81, 0x17, // BlockDuration(size=1, value=23)
        0xA1, 0x85, 0x81, 0x00, 0x00, 0x00, 0xaa, // Block(size=5, track=1, ts=0)
        // BlockGroup with BlockDuration after Block.
        0xA0, 0x8A, // BlockGroup(size=10)
        0xA1, 0x85, 0x82, 0x00, 0x21, 0x00, 0x55, // Block(size=5, track=2, ts=33)
        0x9B, 0x81, 0x22, // BlockDuration(size=1, value=34)
    ];

    let result = f.parser.parse(&CLUSTER_DATA);
    assert_eq!(CLUSTER_DATA.len() as i32, result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

#[test]
fn parse_simple_block_and_block_group_mixture() {
    let mut f = Fixture::new();
    let block_info = [
        block(AUDIO_TRACK_NUM, 0, 23.0, true, false),
        block(AUDIO_TRACK_NUM, 23, 23.0, false, false),
        block(VIDEO_TRACK_NUM, 33, 34.0, true, false),
        block(AUDIO_TRACK_NUM, 46, 23.0, false, false),
        block(VIDEO_TRACK_NUM, 67, 33.0, false, false),
    ];

    let cluster = create_cluster(&block_info);

    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

#[test]
fn ignored_tracks() {
    let mut f = Fixture::new();
    let mut ignored_tracks = BTreeSet::new();
    ignored_tracks.insert(i64::from(TEXT_TRACK_NUM));
    f.parser = create_parser_with_ignored_tracks(&f.log, &ignored_tracks);

    let input_block_info = [
        block(AUDIO_TRACK_NUM, 0, 23.0, true, false),
        block(AUDIO_TRACK_NUM, 23, 23.0, true, false),
        block(VIDEO_TRACK_NUM, 33, 34.0, true, false),
        block(TEXT_TRACK_NUM, 33, 99.0, true, false),
        block(AUDIO_TRACK_NUM, 46, 23.0, true, false),
        block(VIDEO_TRACK_NUM, 67, 34.0, true, false),
    ];

    let output_block_info = [
        block(AUDIO_TRACK_NUM, 0, 23.0, true, false),
        block(AUDIO_TRACK_NUM, 23, 23.0, true, false),
        block(VIDEO_TRACK_NUM, 33, 34.0, true, false),
        block(AUDIO_TRACK_NUM, 46, 23.0, true, false),
        block(VIDEO_TRACK_NUM, 67, 34.0, true, false),
    ];

    let cluster = create_cluster(&input_block_info);

    f.expect_media_log(estimated(23));
    f.expect_media_log(estimated(34));
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &output_block_info));
    f.verify_media_logs();
}

#[test]
fn parse_encrypted_block() {
    let mut f = Fixture::new();
    let cluster = create_encrypted_cluster(ENCRYPTED_FRAME.len());

    f.parser = create_parser_with_key_ids_and_audio_codec(
        &f.log,
        &[],
        b"video_key_id",
        AudioCodec::Unknown,
    );

    // The encrypted cluster contains just one block, a video block.
    f.expect_media_log(estimated(DEFAULT_VIDEO_BUFFER_DURATION_IN_MS));

    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    let mut buffers = BufferQueueMap::new();
    f.parser.get_buffers(&mut buffers);
    assert_eq!(1, buffers[&VIDEO_TRACK_NUM].len());
    let buffer = Arc::clone(&buffers[&VIDEO_TRACK_NUM][0]);
    verify_encrypted_buffer(&buffer);
    f.verify_media_logs();
}

#[test]
fn parse_bad_encrypted_block() {
    let mut f = Fixture::new();
    let cluster = create_encrypted_cluster(ENCRYPTED_FRAME.len() - 1);

    f.parser = create_parser_with_key_ids_and_audio_codec(
        &f.log,
        &[],
        b"video_key_id",
        AudioCodec::Unknown,
    );

    f.expect_media_log("Failed to extract decrypt config");
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(-1, result);
    f.verify_media_logs();
}

#[test]
fn parse_invalid_zero_sized_cluster() {
    let mut f = Fixture::new();
    const BUFFER: [u8; 5] = [
        0x1F, 0x43, 0xB6, 0x75, 0x80, // CLUSTER (size = 0)
    ];

    assert_eq!(-1, f.parser.parse(&BUFFER));
    f.verify_media_logs();
}

#[test]
fn parse_invalid_unknown_but_actually_zero_sized_cluster() {
    let mut f = Fixture::new();
    const BUFFER: [u8; 10] = [
        0x1F, 0x43, 0xB6, 0x75, 0xFF, // CLUSTER (size = "unknown")
        0x1F, 0x43, 0xB6, 0x75, 0x85, // CLUSTER (size = 5)
    ];

    assert_eq!(-1, f.parser.parse(&BUFFER));
    f.verify_media_logs();
}

#[test]
fn parse_cluster_timecode_overflow() {
    let mut f = Fixture::new();
    const CLUSTER_DATA: [u8; 22] = [
        0x1F, 0x43, 0xB6, 0x75, 0xFF, // Cluster (unknown size)
        0xE7, 0x88, // Timecode (size=8)
        0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, // Value = kint64max
        0xA3, 0x85, // SimpleBlock (size=5)
        0x81, // Track 1 (kAudioTrackNum is 1)
        0x01, 0x8B, // Timecode = 395
        0x00, // Flags
        0x00, // Data (1 byte)
    ];

    f.expect_media_log("Invalid cluster timecode.");
    assert_eq!(-1, f.parser.parse(&CLUSTER_DATA));
    f.verify_media_logs();
}

#[test]
fn parse_with_default_durations_simple_blocks() {
    let mut f = Fixture::new();
    f.reset_parser_to_have_default_durations();

    const _: () = assert!(TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS < 23.0);
    const _: () = assert!(TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS < 33.0);

    let block_info = [
        block(
            AUDIO_TRACK_NUM,
            0,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            23,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            33,
            TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            46,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            67,
            TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            69,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            100,
            TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
    ];

    let block_count = block_info.len();
    let cluster = create_cluster(&block_info);

    // Send slightly less than the full cluster, so that all but the last block
    // is parsed. Though all the blocks are simple blocks, none is held aside for
    // duration estimation before the end of the cluster, because all the tracks
    // have DefaultDurations.
    let result = f.parser.parse(prefix(&cluster, cluster.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster.bytes_used());
    assert!(verify_buffers(
        &mut f.parser,
        &block_info[..block_count - 1]
    ));

    f.parser.reset();

    // Now parse a whole cluster to verify that all the blocks will get parsed.
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

#[test]
fn parse_without_any_durations_simple_blocks() {
    let mut f = Fixture::new();

    // Without DefaultDuration information, SimpleBlock durations are derived
    // from the inter-buffer track timestamp delta if within the cluster. The
    // duration of the last block in a cluster is estimated independently for
    // each track in the cluster, using the maximum seen so far.

    const EXPECTED_AUDIO_ESTIMATION_IN_MS: f64 = 23.0;
    const EXPECTED_VIDEO_ESTIMATION_IN_MS: f64 = 34.0;
    let block_info1 = [
        block(AUDIO_TRACK_NUM, 0, 23.0, true, false),
        block(AUDIO_TRACK_NUM, 23, 22.0, true, false),
        block(VIDEO_TRACK_NUM, 33, 33.0, true, false),
        block(AUDIO_TRACK_NUM, 45, 23.0, true, false),
        block(VIDEO_TRACK_NUM, 66, 34.0, true, false),
        block(
            AUDIO_TRACK_NUM,
            68,
            EXPECTED_AUDIO_ESTIMATION_IN_MS,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            100,
            EXPECTED_VIDEO_ESTIMATION_IN_MS,
            true,
            false,
        ),
    ];

    let block_count1 = block_info1.len();
    let cluster1 = create_cluster(&block_info1);

    // Send slightly less than the first full cluster, so that all but the last
    // video block is parsed. The last fully parsed audio and video buffers are
    // both missing from the result: the parser holds them aside for duration
    // estimation until the end of the cluster, without DefaultDurations.
    let result = f.parser.parse(prefix(&cluster1, cluster1.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster1.bytes_used());
    assert!(verify_buffers(
        &mut f.parser,
        &block_info1[..block_count1 - 3]
    ));
    let mut buffers = BufferQueueMap::new();
    f.parser.get_buffers(&mut buffers);
    assert_eq!(3, buffers[&AUDIO_TRACK_NUM].len());
    assert_eq!(1, buffers[&VIDEO_TRACK_NUM].len());

    f.parser.reset();

    // Now parse the full first cluster, and verify that all the blocks are
    // parsed.
    f.expect_media_log(estimated(23));
    f.expect_media_log(estimated(34));
    let result = f.parser.parse(cluster1.as_span());
    assert_eq!(cluster1.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info1));

    // The estimated frame duration is tracked across clusters for each track.
    let block_info2 = [
        // The estimate carries over across clusters.
        block(
            AUDIO_TRACK_NUM,
            200,
            EXPECTED_AUDIO_ESTIMATION_IN_MS,
            true,
            false,
        ),
        // The estimate carries over across clusters.
        block(
            VIDEO_TRACK_NUM,
            201,
            EXPECTED_VIDEO_ESTIMATION_IN_MS,
            true,
            false,
        ),
    ];

    let cluster2 = create_cluster(&block_info2);
    f.expect_media_log(estimated(23));
    f.expect_media_log(estimated(34));
    let result = f.parser.parse(cluster2.as_span());
    assert_eq!(cluster2.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info2));
    f.verify_media_logs();
}

#[test]
fn parse_without_any_durations_block_groups() {
    let mut f = Fixture::new();

    // Without DefaultDuration and BlockDuration information, BlockGroup block
    // durations are derived from the inter-buffer track timestamp delta if
    // within the cluster. The duration of the last block in a cluster is
    // estimated independently for each track, using the maximum seen so far.

    const EXPECTED_AUDIO_ESTIMATION_IN_MS: f64 = 23.0;
    const EXPECTED_VIDEO_ESTIMATION_IN_MS: f64 = 34.0;
    let block_info1 = [
        block(AUDIO_TRACK_NUM, 0, -23.0, false, false),
        block(AUDIO_TRACK_NUM, 23, -22.0, false, false),
        block(VIDEO_TRACK_NUM, 33, -33.0, false, false),
        block(AUDIO_TRACK_NUM, 45, -23.0, false, false),
        block(VIDEO_TRACK_NUM, 66, -34.0, false, false),
        block(
            AUDIO_TRACK_NUM,
            68,
            -EXPECTED_AUDIO_ESTIMATION_IN_MS,
            false,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            100,
            -EXPECTED_VIDEO_ESTIMATION_IN_MS,
            false,
            false,
        ),
    ];

    let block_count1 = block_info1.len();
    let cluster1 = create_cluster(&block_info1);

    // Send slightly less than the first full cluster, so that all but the last
    // video block is parsed. The last fully parsed audio and video buffers are
    // both missing from the result, as in the simple block test above.
    let result = f.parser.parse(prefix(&cluster1, cluster1.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster1.bytes_used());
    assert!(verify_buffers(
        &mut f.parser,
        &block_info1[..block_count1 - 3]
    ));
    let mut buffers = BufferQueueMap::new();
    f.parser.get_buffers(&mut buffers);
    assert_eq!(3, buffers[&AUDIO_TRACK_NUM].len());
    assert_eq!(1, buffers[&VIDEO_TRACK_NUM].len());

    f.parser.reset();

    // Now parse the full first cluster, and verify that all the blocks are
    // parsed.
    f.expect_media_log(estimated(23));
    f.expect_media_log(estimated(34));
    let result = f.parser.parse(cluster1.as_span());
    assert_eq!(cluster1.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info1));

    // The estimated frame duration is tracked across clusters for each track.
    let block_info2 = [
        block(
            AUDIO_TRACK_NUM,
            200,
            -EXPECTED_AUDIO_ESTIMATION_IN_MS,
            false,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            201,
            -EXPECTED_VIDEO_ESTIMATION_IN_MS,
            false,
            false,
        ),
    ];

    let cluster2 = create_cluster(&block_info2);
    f.expect_media_log(estimated(23));
    f.expect_media_log(estimated(34));
    let result = f.parser.parse(cluster2.as_span());
    assert_eq!(cluster2.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info2));
    f.verify_media_logs();
}

// The C++ test notes that this parser behaviour is open for review (crbug.com/363433).
#[test]
fn parse_with_default_durations_block_groups_without_durations() {
    let mut f = Fixture::new();
    f.reset_parser_to_have_default_durations();

    const _: () = assert!(TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS < 23.0);
    const _: () = assert!(TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS < 33.0);

    let block_info = [
        block(
            AUDIO_TRACK_NUM,
            0,
            -TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            23,
            -TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            33,
            -TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            46,
            -TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            67,
            -TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
        block(
            AUDIO_TRACK_NUM,
            69,
            -TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            100,
            -TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            false,
            false,
        ),
    ];

    let block_count = block_info.len();
    let cluster = create_cluster(&block_info);

    // Send slightly less than the full cluster, so that all but the last block
    // is parsed. None is held aside for duration estimation before the end of
    // the cluster, because all the tracks have DefaultDurations.
    let result = f.parser.parse(prefix(&cluster, cluster.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster.bytes_used());
    assert!(verify_buffers(
        &mut f.parser,
        &block_info[..block_count - 1]
    ));

    f.parser.reset();

    // Now parse a whole cluster to verify that all the blocks will get parsed.
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

/// The parser handles block timestamps that are negative, relative to the
/// cluster and to absolute time. With BlockDurations provided, there is no
/// buffer duration estimation, and the ready-buffer extraction bounds are
/// always maximal, for a partial cluster and for a full cluster parse.
#[test]
fn parse_cluster_with_negative_block_timestamps_and_with_block_durations() {
    let mut f = Fixture::new();

    const _: () = assert!(TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS < 23.0);
    const _: () = assert!(TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS < 33.0);

    let block_info = [
        block(VIDEO_TRACK_NUM, -33, 10.0, false, false),
        block(AUDIO_TRACK_NUM, -23, 5.0, false, false),
    ];

    let block_count = block_info.len();
    // A cluster timecode of 0 makes each block above use a negative relative
    // timecode, which gives the desired negative block timestamps.
    let cluster = create_cluster(&block_info);

    // Send slightly less than the full cluster, so that all but the last block
    // is parsed. None is held aside for duration estimation before the end of
    // the cluster, because all the blocks have BlockDurations.
    let result = f.parser.parse(prefix(&cluster, cluster.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster.bytes_used());
    assert!(verify_buffers(
        &mut f.parser,
        &block_info[..block_count - 1]
    ));

    f.parser.reset();

    // Now parse a whole cluster to verify that all the blocks will get parsed.
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

/// The parser handles block timestamps that are negative, relative to the
/// cluster and to absolute time. Without BlockDurations or DefaultDuration,
/// every block's duration is derived from the inter-block timestamps in the
/// track, or estimated for the last block of each track in the cluster. So the
/// last block of each track is held back, unless the cluster is parsed to its
/// end, to get its estimated duration from the next block of that track.
#[test]
fn parse_cluster_with_negative_block_timestamps_and_without_durations() {
    let mut f = Fixture::new();

    // Simple blocks, used here, include no block duration information.
    let block_info = [
        block(VIDEO_TRACK_NUM, -68, 33.0, true, false),
        block(AUDIO_TRACK_NUM, -48, 23.0, true, false),
        block(VIDEO_TRACK_NUM, -35, 33.0, true, false),
        block(AUDIO_TRACK_NUM, -25, 23.0, true, false),
    ];

    let block_count = block_info.len();
    // A cluster timecode of 0 makes each block above use a negative relative
    // timecode, which gives the desired negative block timestamps.
    let cluster = create_cluster(&block_info);

    // Send slightly less than the full cluster, so that all but the last block
    // is parsed. Only the first video block is readable from the parser: the
    // second video block is still held back, not yet at the end of the cluster,
    // and the first audio block is held back, since no second block of its track
    // is parsed yet.
    let result = f.parser.parse(prefix(&cluster, cluster.bytes_used() - 1));
    assert!(result > 0);
    assert!(result < cluster.bytes_used());
    assert!(verify_buffers(
        &mut f.parser,
        &block_info[..block_count - 3]
    ));

    f.parser.reset();

    // Now parse a whole cluster to verify that all the blocks will get parsed,
    // with estimated durations applied correctly. The audio estimations are
    // applied before the video estimations at the end of the cluster, hence the
    // order of the logged messages.
    f.expect_media_log(estimated(23));
    f.expect_media_log(estimated(33));
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

#[test]
fn parse_degenerate_cluster_yields_hardcoded_estimated_durations() {
    let mut f = Fixture::new();
    let block_info = [
        block(
            AUDIO_TRACK_NUM,
            0,
            DEFAULT_AUDIO_BUFFER_DURATION_IN_MS as f64,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            0,
            DEFAULT_VIDEO_BUFFER_DURATION_IN_MS as f64,
            true,
            false,
        ),
    ];

    let cluster = create_cluster(&block_info);
    f.expect_media_log(estimated(DEFAULT_AUDIO_BUFFER_DURATION_IN_MS));
    f.expect_media_log(estimated(DEFAULT_VIDEO_BUFFER_DURATION_IN_MS));
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

#[test]
fn parse_degenerate_cluster_with_default_durations_yields_default_durations() {
    let mut f = Fixture::new();
    f.reset_parser_to_have_default_durations();

    let block_info = [
        block(
            AUDIO_TRACK_NUM,
            0,
            TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
        block(
            VIDEO_TRACK_NUM,
            0,
            TEST_VIDEO_FRAME_DEFAULT_DURATION_IN_MS,
            true,
            false,
        ),
    ];

    let cluster = create_cluster(&block_info);
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

#[test]
fn read_opus_durations_simple_block_at_end_of_cluster() {
    let mut f = Fixture::new();
    let mut loop_count = 0usize;
    for packet in build_all_opus_packets() {
        // A new parser for each iteration, to stay within the media log cap.
        f.parser = create_parser_with_key_ids_and_audio_codec(&f.log, &[], &[], AudioCodec::Opus);

        let block_info = [BlockInfo {
            track_num: AUDIO_TRACK_NUM,
            timestamp: 0,
            duration: packet.duration_ms(),
            // A SimpleBlock.
            use_simple_block: true,
            is_key_frame: false,
            data: packet.data(),
        }];

        let cluster = create_cluster(&block_info);
        let duration_ms = packet.duration_ms() as i64;
        if duration_ms > 120 {
            f.expect_media_log(opus_packet_duration_too_high(duration_ms));
        }

        let result = f.parser.parse(cluster.as_span());
        assert_eq!(cluster.bytes_used(), result);
        assert!(verify_buffers(&mut f.parser, &block_info));

        // Fail early if an iteration does not meet the logging expectations.
        f.verify_media_logs();

        loop_count += 1;
    }

    // The test covers at least all the combinations of config and frame count.
    assert!(
        loop_count
            >= usize::from(NUM_POSSIBLE_OPUS_CONFIGS) * usize::from(MAX_OPUS_PACKET_FRAME_COUNT)
    );
}

#[test]
fn prefer_opus_durations_over_block_durations() {
    let mut f = Fixture::new();
    let mut loop_count = 0usize;
    for packet in build_all_opus_packets() {
        // A new parser for each iteration, to stay within the media log cap.
        f.parser = create_parser_with_key_ids_and_audio_codec(&f.log, &[], &[], AudioCodec::Opus);

        // The BlockDuration differs from the Opus duration, to see which one
        // the parser uses.
        let block_duration_ms = packet.duration_ms() + 10.0;
        if packet.duration_ms() > 120.0 {
            f.expect_media_log(opus_packet_duration_too_high(packet.duration_ms() as i64));
        }

        f.expect_media_log(block_duration_mismatches_opus_duration(
            block_duration_ms as i64,
            packet.duration_ms() as i64,
        ));

        let mut block_infos = [BlockInfo {
            track_num: AUDIO_TRACK_NUM,
            timestamp: 0,
            duration: block_duration_ms,
            // Not a SimpleBlock.
            use_simple_block: false,
            is_key_frame: false,
            data: packet.data(),
        }];

        let cluster = create_cluster(&block_infos);
        let result = f.parser.parse(cluster.as_span());
        assert_eq!(cluster.bytes_used(), result);

        // The BlockInfo duration verifies the buffer duration. It is changed to
        // the duration of the Opus packet, to verify that the Opus duration was
        // preferred.
        block_infos[0].duration = packet.duration_ms();

        assert!(verify_buffers(&mut f.parser, &block_infos));

        // Fail early if an iteration does not meet the logging expectations.
        f.verify_media_logs();

        loop_count += 1;
    }

    // The test covers at least all the combinations of config and frame count.
    assert!(
        loop_count
            >= usize::from(NUM_POSSIBLE_OPUS_CONFIGS) * usize::from(MAX_OPUS_PACKET_FRAME_COUNT)
    );
}

/// The BlockDuration is used to set the duration of the buffer, rather than the
/// encoded duration in the Opus packet, or the hard-coded duration estimates.
/// The encoded Opus duration is usually preferred, but it cannot be known when
/// the data is encrypted.
#[test]
fn dont_read_encoded_duration_when_encrypted() {
    let mut f = Fixture::new();

    // A non-empty dummy value signals that encryption is active for audio.
    let audio_encryption_id = b"audio_key_id";

    // Reset the parser to expect Opus audio, using the audio encryption key id.
    f.parser = create_parser_with_key_ids_and_audio_codec(
        &f.log,
        audio_encryption_id,
        &[],
        AudioCodec::Opus,
    );

    // A single BlockGroup with a BlockDuration and encrypted data.
    let block_info = [BlockInfo {
        track_num: AUDIO_TRACK_NUM,
        timestamp: 0,
        duration: TEST_AUDIO_FRAME_DEFAULT_DURATION_IN_MS,
        use_simple_block: false,
        is_key_frame: false,
        data: &ENCRYPTED_FRAME,
    }];

    let cluster = create_cluster(&block_info);
    let result = f.parser.parse(cluster.as_span());
    assert_eq!(cluster.bytes_used(), result);

    // The duration of the buffer matches the BlockDuration.
    assert!(verify_buffers(&mut f.parser, &block_info));
    f.verify_media_logs();
}

/// Positive DiscardPadding values across 1 to 8 byte encodings are forwarded
/// as end discards, and sub-microsecond values truncate to none.
#[test]
fn parse_positive_discard_padding() {
    struct TestCase {
        value_ns: i64,
        byte_width: usize,
        expected_end_discard: Option<TimeDelta>,
    }
    let cases = [
        TestCase {
            value_ns: 0,
            byte_width: 1,
            expected_end_discard: None,
        },
        TestCase {
            // A sub-microsecond value truncates to 0 us.
            value_ns: 127,
            byte_width: 1,
            expected_end_discard: None,
        },
        TestCase {
            value_ns: 32_767,
            byte_width: 2,
            expected_end_discard: Some(TimeDelta::from_micros(32)),
        },
        TestCase {
            value_ns: 10_666_667,
            byte_width: 4,
            expected_end_discard: Some(TimeDelta::from_micros(10_666)),
        },
        TestCase {
            value_ns: 20_000_000,
            byte_width: 8,
            expected_end_discard: Some(TimeDelta::from_millis(20)),
        },
    ];

    for case in cases {
        let mut f = Fixture::new();
        let cluster = create_cluster_with_discard_padding_ns(case.value_ns, case.byte_width);
        assert_eq!(cluster.bytes_used(), f.parser.parse(cluster.as_span()));

        let mut buffers = BufferQueueMap::new();
        f.parser.get_buffers(&mut buffers);
        assert_eq!(1, buffers[&AUDIO_TRACK_NUM].len());

        let expected_padding = case
            .expected_end_discard
            .map(|end_discard| (TimeDelta::default(), end_discard));
        assert_eq!(
            expected_padding,
            buffers[&AUDIO_TRACK_NUM][0].discard_padding(),
            "value_ns={} width={}",
            case.value_ns,
            case.byte_width
        );
        f.verify_media_logs();
    }
}

/// Negative DiscardPadding values across 1 to 8 byte encodings are
/// sign-extended, ignored, and logged.
#[test]
fn ignore_negative_discard_padding() {
    struct TestCase {
        value_ns: i64,
        byte_width: usize,
    }
    let cases = [
        TestCase {
            value_ns: -1,
            byte_width: 1,
        },
        TestCase {
            value_ns: -128,
            byte_width: 1,
        },
        TestCase {
            value_ns: -20_833,
            byte_width: 2,
        },
        TestCase {
            value_ns: -21_354_167,
            byte_width: 4,
        },
        TestCase {
            value_ns: -21_354_167,
            byte_width: 8,
        },
        TestCase {
            value_ns: i64::MIN,
            byte_width: 8,
        },
    ];

    for case in cases {
        let mut f = Fixture::new();
        f.expect_media_log(format!(
            "Ignoring negative DiscardPadding ({}ns) on track {}",
            case.value_ns, AUDIO_TRACK_NUM
        ));

        let cluster = create_cluster_with_discard_padding_ns(case.value_ns, case.byte_width);
        assert_eq!(cluster.bytes_used(), f.parser.parse(cluster.as_span()));

        let mut buffers = BufferQueueMap::new();
        f.parser.get_buffers(&mut buffers);
        assert_eq!(1, buffers[&AUDIO_TRACK_NUM].len());
        assert_eq!(None, buffers[&AUDIO_TRACK_NUM][0].discard_padding());
        f.verify_media_logs();
    }
}

/// Empty and more than 8-byte DiscardPadding payloads fail to parse.
#[test]
fn reject_invalid_discard_padding_size() {
    for invalid_size in [0usize, 9] {
        let mut f = Fixture::new();
        let cluster = create_cluster_with_discard_padding(&vec![0u8; invalid_size]);
        assert!(
            f.parser.parse(cluster.as_span()) < 0,
            "invalid_size={invalid_size}"
        );
    }
}
