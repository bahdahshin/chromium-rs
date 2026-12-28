// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_cluster_parser.{h,cc}`.
//!
//! The C++ `StreamParserBuffer` is a value of the trait [`WebMStreamBuffer`]
//! here. `media_base_s6::stream_parser_buffer::StreamParserBuffer` keeps its
//! `DecoderBuffer` private and offers no setter for the duration, the decrypt
//! config, the discard padding or the side data, so the caller supplies the
//! implementation, as it does for [`crate::es_adapter_video`].
//!
//! The C++ class is a `WebMParserClient` that owns a `WebMListParser` which
//! points back at it. That cannot be stored in Rust, so
//! [`WebMClusterParser::parse`] runs a fresh list parser on the input and
//! records its events. The events of a cluster are handed to the class only
//! once the whole cluster is in the input, so `parse` returns 0 for an
//! incomplete cluster, and the caller passes the same bytes again with more
//! data. See the crate documentation.
//!
//! The `DVLOG` calls are not ported.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s5::decoder_buffer_side_data::DiscardPadding;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s5::stream_parser::{BufferQueue, BufferQueueMap};
use media_base_s6::media_log::MediaLog;
use media_base_s6::stream_parser_buffer::{
    DecodeTimestamp, TrackId, Type, MAX_DECODE_TIMESTAMP, NO_DECODE_TIMESTAMP,
};
use media_parsers_s1::webm_crypto_helpers::webm_create_decrypt_config;
use webm_parser::constants::{
    ID_BLOCK, ID_BLOCK_ADDITIONAL, ID_BLOCK_ADDITIONS, ID_BLOCK_ADD_ID, ID_BLOCK_DURATION,
    ID_BLOCK_GROUP, ID_CLUSTER, ID_DISCARD_PADDING, ID_REFERENCE_BLOCK, ID_SIMPLE_BLOCK,
    ID_TIMECODE,
};
use webm_parser::{ParseError, WebMListParser, WebMParserClient};

/// `kDefaultAudioBufferDurationInMs`.
pub const DEFAULT_AUDIO_BUFFER_DURATION_IN_MS: i64 = 23;
/// `kDefaultVideoBufferDurationInMs`.
pub const DEFAULT_VIDEO_BUFFER_DURATION_IN_MS: i64 = 63;

/// Limits the number of log calls in the path of reading encoded duration.
const MAX_DURATION_ERROR_LOGS: i32 = 10;
/// Limits the number of log calls warning that buffer durations have been
/// estimated.
const MAX_DURATION_ESTIMATE_LOGS: i32 = 10;
/// Limits the number of log calls warning about ignored negative
/// `DiscardPadding` values.
const MAX_DISCARD_PADDING_WARNING_LOGS: i32 = 10;

/// `kOpusFrameDurationsMu`: the frame duration of each Opus configuration, in
/// microseconds.
pub const OPUS_FRAME_DURATIONS_MU: [u16; 32] = [
    10000, 20000, 40000, 60000, 10000, 20000, 40000, 60000, 10000, 20000, 40000, 60000, 10000,
    20000, 10000, 20000, 2500, 5000, 10000, 20000, 2500, 5000, 10000, 20000, 2500, 5000, 10000,
    20000, 2500, 5000, 10000, 20000,
];

/// Logs at `$level` when there is a media log, as `MEDIA_LOG(level, media_log_)`.
macro_rules! cluster_log {
    ($log:expr, $level:ident, $($arg:tt)*) => {
        if let Some(log) = $log.as_ref() {
            media_base_s6::media_log!($level, log, $($arg)*);
        }
    };
}

/// Logs with the limit of `kMaxDurationErrorLogs`, as `LIMITED_MEDIA_LOG` with
/// `num_duration_errors_`. `$self` is the cluster parser.
macro_rules! duration_error_log {
    ($self:ident, $($arg:tt)*) => {{
        let num = &mut $self.num_duration_errors;
        if let Some(log) = $self.media_log.as_ref() {
            media_base_s6::limited_media_log!(
                Debug,
                log,
                *num,
                MAX_DURATION_ERROR_LOGS,
                $($arg)*
            );
        }
    }};
}

/// The calls that the cluster parser and its tracks make on a stream parser
/// buffer. See the module documentation.
pub trait WebMStreamBuffer: Sized {
    /// `StreamParserBuffer::CopyFrom(data, is_key_frame, type, track_id)`.
    fn copy_from(data: &[u8], is_key_frame: bool, type_: Type, track_id: TrackId) -> Self;
    /// `timestamp()`.
    fn timestamp(&self) -> TimeDelta;
    /// `set_timestamp(timestamp)`.
    fn set_timestamp(&mut self, timestamp: TimeDelta);
    /// `duration()`.
    fn duration(&self) -> TimeDelta;
    /// `set_duration(duration)`.
    fn set_duration(&mut self, duration: TimeDelta);
    /// `set_is_duration_estimated(is_estimated)`.
    fn set_is_duration_estimated(&mut self, is_estimated: bool);
    /// `GetDecodeTimestamp()`.
    fn get_decode_timestamp(&self) -> DecodeTimestamp;
    /// `set_decrypt_config(std::move(decrypt_config))`.
    fn set_decrypt_config(&mut self, decrypt_config: DecryptConfig);
    /// `set_discard_padding(discard_padding)`.
    fn set_discard_padding(&mut self, discard_padding: DiscardPadding);
    /// `WritableSideData().alpha_data = base::HeapArray::CopiedFrom(data)`.
    fn set_alpha_data(&mut self, data: &[u8]);
    /// `SetAgtmFromT35(WritableSideData().hdr_metadata, t35_payload)`. The
    /// implementation supplies the AGTM parser of the process, as the C++
    /// code uses its own.
    fn set_agtm_from_t35(&mut self, t35_payload: &[u8]);
}

/// One track of the cluster: the buffers of the track, and the ones that are
/// ready to be handed out. The C++ `WebMClusterParser::Track`.
pub struct Track<B: WebMStreamBuffer> {
    num_duration_estimates: i32,
    track_num: TrackId,
    track_type: Type,
    buffers: BufferQueue<B>,
    /// The last buffer, held back until its duration is known. It is owned
    /// until it is queued, so its duration can still be set.
    last_added_buffer_missing_duration: Option<B>,
    ready_buffers: BufferQueue<B>,
    default_duration: TimeDelta,
    max_frame_duration: TimeDelta,
    media_log: Option<MediaLog>,
}

impl<B: WebMStreamBuffer> Track<B> {
    /// `Track(track_num, track_type, default_duration, media_log)`.
    pub fn new(
        track_num: TrackId,
        track_type: Type,
        default_duration: TimeDelta,
        media_log: Option<&MediaLog>,
    ) -> Self {
        debug_assert!(default_duration == NO_TIMESTAMP || default_duration > TimeDelta::ZERO);
        Self {
            num_duration_estimates: 0,
            track_num,
            track_type,
            buffers: VecDeque::new(),
            last_added_buffer_missing_duration: None,
            ready_buffers: VecDeque::new(),
            default_duration,
            max_frame_duration: NO_TIMESTAMP,
            media_log: MediaLog::clone_safely(media_log),
        }
    }

    /// `track_num()`.
    pub fn track_num(&self) -> TrackId {
        self.track_num
    }

    /// `ready_buffers()`.
    pub fn ready_buffers(&self) -> &BufferQueue<B> {
        &self.ready_buffers
    }

    /// `default_duration()`.
    pub fn default_duration(&self) -> TimeDelta {
        self.default_duration
    }

    /// `GetReadyUpperBound()`.
    pub fn get_ready_upper_bound(&mut self) -> DecodeTimestamp {
        debug_assert!(self.ready_buffers.is_empty());
        match self.last_added_buffer_missing_duration.as_ref() {
            Some(buffer) => buffer.get_decode_timestamp(),
            None => MAX_DECODE_TIMESTAMP,
        }
    }

    /// `ExtractReadyBuffers(before_timestamp)`.
    pub fn extract_ready_buffers(&mut self, before_timestamp: DecodeTimestamp) {
        debug_assert!(self.ready_buffers.is_empty());
        debug_assert!(NO_DECODE_TIMESTAMP < before_timestamp);
        let Some(last) = self.buffers.back() else {
            return;
        };
        if last.get_decode_timestamp() < before_timestamp {
            // All of `buffers` are ready.
            std::mem::swap(&mut self.ready_buffers, &mut self.buffers);
            return;
        }
        // Not all of `buffers` are ready yet. Move the ready ones.
        while let Some(front) = self.buffers.front() {
            if front.get_decode_timestamp() >= before_timestamp {
                break;
            }
            if let Some(buffer) = self.buffers.pop_front() {
                self.ready_buffers.push_back(buffer);
            }
        }
    }

    /// `AddBuffer(buffer)`. Returns false when the buffer cannot be queued.
    pub fn add_buffer(&mut self, buffer: B) -> bool {
        if let Some(held) = self.last_added_buffer_missing_duration.as_mut() {
            let derived_duration = buffer.timestamp() - held.timestamp();
            if derived_duration == INFINITE_DURATION {
                // The held buffer stays held back, as in C++.
                return false;
            }
            held.set_duration(derived_duration);
        }
        if let Some(held) = self.last_added_buffer_missing_duration.take() {
            if !self.queue_buffer(held) {
                return false;
            }
        }
        if buffer.duration() == NO_TIMESTAMP {
            self.last_added_buffer_missing_duration = Some(buffer);
            return true;
        }
        self.queue_buffer(buffer)
    }

    /// `ApplyDurationEstimateIfNeeded()`.
    pub fn apply_duration_estimate_if_needed(&mut self) {
        let Some(mut held) = self.last_added_buffer_missing_duration.take() else {
            return;
        };
        let estimate = self.get_duration_estimate();
        held.set_duration(estimate);
        held.set_is_duration_estimated(true);
        let count = &mut self.num_duration_estimates;
        if let Some(log) = self.media_log.as_ref() {
            media_base_s6::limited_media_log!(
                Info,
                log,
                *count,
                MAX_DURATION_ESTIMATE_LOGS,
                "Estimating WebM block duration={}ms for the last (Simple)Block in the Cluster for this Track (PTS={}ms). Use BlockGroups with BlockDurations at the end of each Cluster to avoid estimation.",
                held.duration().in_millis(),
                held.timestamp().in_millis()
            );
        }
        // The applied duration is not used as a future estimate, so this does
        // not go through `queue_buffer`.
        self.buffers.push_back(Arc::new(held));
    }

    /// `ClearReadyBuffers()`. The buffers and the maximum frame duration are
    /// kept.
    pub fn clear_ready_buffers(&mut self) {
        self.ready_buffers.clear();
    }

    /// `Reset()`.
    pub fn reset(&mut self) {
        self.clear_ready_buffers();
        self.buffers.clear();
        self.last_added_buffer_missing_duration = None;
    }

    /// `QueueBuffer(buffer)`.
    fn queue_buffer(&mut self, buffer: B) -> bool {
        debug_assert!(self.last_added_buffer_missing_duration.is_none());
        // The block timecode order is checked in `OnBlock`, so the C++ CHECK
        // holds here.
        assert!(
            self.buffers
                .back()
                .is_none_or(|last| last.get_decode_timestamp() <= buffer.get_decode_timestamp()),
            "buffers are queued in decode order"
        );
        let duration = buffer.duration();
        if duration < TimeDelta::ZERO || duration == NO_TIMESTAMP {
            cluster_log!(
                self.media_log,
                Error,
                "Invalid buffer duration: {}",
                duration.in_secs_f64()
            );
            return false;
        }
        if duration > TimeDelta::ZERO {
            if self.max_frame_duration == NO_TIMESTAMP {
                self.max_frame_duration = duration;
            } else {
                self.max_frame_duration = self.max_frame_duration.max(duration);
            }
        }
        self.buffers.push_back(Arc::new(buffer));
        true
    }

    /// `GetDurationEstimate()`.
    fn get_duration_estimate(&self) -> TimeDelta {
        let duration = if self.max_frame_duration == NO_TIMESTAMP {
            // The hardcoded default duration. Video tracks use the larger one.
            if self.track_type == Type::Audio {
                TimeDelta::from_millis(DEFAULT_AUDIO_BUFFER_DURATION_IN_MS)
            } else {
                TimeDelta::from_millis(DEFAULT_VIDEO_BUFFER_DURATION_IN_MS)
            }
        } else {
            // The maximum minimizes the risk of gaps in the buffered range.
            self.max_frame_duration
        };
        debug_assert!(duration > TimeDelta::ZERO);
        debug_assert!(duration != NO_TIMESTAMP);
        duration
    }
}

impl<B: WebMStreamBuffer + Clone> Clone for Track<B> {
    /// The C++ copy constructor, which is defaulted.
    fn clone(&self) -> Self {
        Self {
            num_duration_estimates: self.num_duration_estimates,
            track_num: self.track_num,
            track_type: self.track_type,
            buffers: self.buffers.clone(),
            last_added_buffer_missing_duration: self.last_added_buffer_missing_duration.clone(),
            ready_buffers: self.ready_buffers.clone(),
            default_duration: self.default_duration,
            max_frame_duration: self.max_frame_duration,
            media_log: self.media_log.as_ref().map(MediaLog::clone_log),
        }
    }
}

/// One event of a list element, as the list parser reports it.
enum RecordedEvent {
    ListStart(u32),
    ListEnd(u32),
    UInt(u32, i64),
    Binary(u32, Vec<u8>),
}

/// The client that the list parser of one `parse` call reports to. It records
/// the events, and accepts every element that the cluster accepts, so that
/// the events can be replayed into the cluster parser.
#[derive(Default)]
struct EventRecorder {
    events: Vec<RecordedEvent>,
}

impl WebMParserClient for EventRecorder {
    fn on_list_start(&mut self, id: u32) -> bool {
        self.events.push(RecordedEvent::ListStart(id));
        true
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        self.events.push(RecordedEvent::ListEnd(id));
        true
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        self.events.push(RecordedEvent::UInt(id, value));
        true
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        self.events.push(RecordedEvent::Binary(id, data.to_vec()));
        true
    }
}

/// `WebMClusterParser`: parses one WebM cluster and produces the buffers of
/// the audio and video tracks.
pub struct WebMClusterParser<B: WebMStreamBuffer> {
    num_duration_errors: i32,
    num_discard_padding_warnings: i32,
    /// Multiplier used to convert timecodes into microseconds.
    timecode_multiplier: f64,
    ignored_tracks: BTreeSet<i64>,
    audio_encryption_key_id: Vec<u8>,
    video_encryption_key_id: Vec<u8>,
    audio_codec: AudioCodec,
    /// The state of the C++ `WebMListParser` after a failure. It is cleared by
    /// `reset`.
    list_failed: bool,
    last_block_timecode: Option<i64>,
    block_data: Option<Vec<u8>>,
    block_duration: i64,
    block_add_id: i64,
    block_additional_data: Option<Vec<u8>>,
    discard_padding: i64,
    discard_padding_set: bool,
    reference_block_set: bool,
    cluster_timecode: i64,
    cluster_start_time: TimeDelta,
    cluster_ended: bool,
    audio: Track<B>,
    video: Track<B>,
    ready_buffer_upper_bound: DecodeTimestamp,
    media_log: Option<MediaLog>,
}

impl<B: WebMStreamBuffer> WebMClusterParser<B> {
    /// `WebMClusterParser(timecode_scale_ns, audio_track_num,
    /// audio_default_duration, video_track_num, video_default_duration,
    /// ignored_tracks, audio_encryption_key_id, video_encryption_key_id,
    /// audio_codec, media_log)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        timecode_scale_ns: i64,
        audio_track_num: TrackId,
        audio_default_duration: TimeDelta,
        video_track_num: TrackId,
        video_default_duration: TimeDelta,
        ignored_tracks: &BTreeSet<i64>,
        audio_encryption_key_id: &[u8],
        video_encryption_key_id: &[u8],
        audio_codec: AudioCodec,
        media_log: Option<&MediaLog>,
    ) -> Self {
        Self {
            num_duration_errors: 0,
            num_discard_padding_warnings: 0,
            timecode_multiplier: timecode_scale_ns as f64 / 1000.0,
            ignored_tracks: ignored_tracks.clone(),
            audio_encryption_key_id: audio_encryption_key_id.to_vec(),
            video_encryption_key_id: video_encryption_key_id.to_vec(),
            audio_codec,
            list_failed: false,
            last_block_timecode: None,
            block_data: None,
            block_duration: -1,
            block_add_id: -1,
            block_additional_data: None,
            discard_padding: -1,
            discard_padding_set: false,
            reference_block_set: false,
            cluster_timecode: -1,
            cluster_start_time: NO_TIMESTAMP,
            cluster_ended: false,
            audio: Track::new(
                audio_track_num,
                Type::Audio,
                audio_default_duration,
                media_log,
            ),
            video: Track::new(
                video_track_num,
                Type::Video,
                video_default_duration,
                media_log,
            ),
            ready_buffer_upper_bound: NO_DECODE_TIMESTAMP,
            media_log: MediaLog::clone_safely(media_log),
        }
    }

    /// `Reset()`.
    pub fn reset(&mut self) {
        self.last_block_timecode = None;
        self.cluster_timecode = -1;
        self.cluster_start_time = NO_TIMESTAMP;
        self.cluster_ended = false;
        self.list_failed = false;
        self.audio.reset();
        self.video.reset();
        self.ready_buffer_upper_bound = NO_DECODE_TIMESTAMP;
    }

    /// `Parse(buf)`.
    ///
    /// Returns the number of bytes of the cluster, which is at most `buf.len()`
    /// and ends with the cluster. Returns 0 when `buf` holds only part of a
    /// cluster. Then nothing is consumed, and the caller passes the same bytes
    /// again with more data. Returns -1 on a parse error.
    pub fn parse(&mut self, buf: &[u8]) -> i32 {
        self.audio.clear_ready_buffers();
        self.video.clear_ready_buffers();
        self.ready_buffer_upper_bound = NO_DECODE_TIMESTAMP;
        if self.list_failed {
            self.cluster_ended = false;
            return -1;
        }

        let mut recorder = EventRecorder::default();
        let outcome = match WebMListParser::new(ID_CLUSTER, &mut recorder) {
            Some(mut list_parser) => {
                let consumed = list_parser.parse(buf);
                let complete = list_parser.is_parsing_complete();
                (consumed, complete)
            }
            None => (Err(ParseError), false),
        };
        let (consumed, complete) = outcome;
        let consumed = match consumed {
            Ok(consumed) => consumed,
            Err(_) => {
                // The events before the error were dispatched in C++.
                let _ = self.replay(recorder.events);
                self.list_failed = true;
                self.cluster_ended = false;
                return -1;
            }
        };
        if !complete {
            self.cluster_ended = false;
            return 0;
        }
        if !self.replay(recorder.events) {
            self.list_failed = true;
            self.cluster_ended = false;
            return -1;
        }

        self.cluster_ended = true;
        // If there were no buffers in this cluster, the cluster start time is
        // the cluster timecode.
        if self.cluster_start_time == NO_TIMESTAMP {
            // A cluster without a timecode is a parse error.
            if self.cluster_timecode < 0 {
                self.list_failed = true;
                return -1;
            }
            self.cluster_start_time = TimeDelta::from_micros(
                (self.cluster_timecode as f64 * self.timecode_multiplier) as i64,
            );
        }
        // The next cluster starts fresh.
        self.last_block_timecode = None;
        self.cluster_timecode = -1;
        i32::try_from(consumed).unwrap_or(-1)
    }

    /// Hands the recorded events to the cluster parser, as C++ dispatches them
    /// during `Parse`. Returns false at the first event that fails.
    fn replay(&mut self, events: Vec<RecordedEvent>) -> bool {
        for event in events {
            let ok = match event {
                RecordedEvent::ListStart(id) => WebMParserClient::on_list_start(self, id),
                RecordedEvent::ListEnd(id) => WebMParserClient::on_list_end(self, id),
                RecordedEvent::UInt(id, value) => WebMParserClient::on_uint(self, id, value),
                RecordedEvent::Binary(id, data) => WebMParserClient::on_binary(self, id, &data),
            };
            if !ok {
                return false;
            }
        }
        true
    }

    /// `cluster_start_time()`.
    pub fn cluster_start_time(&self) -> TimeDelta {
        self.cluster_start_time
    }

    /// `cluster_ended()`.
    pub fn cluster_ended(&self) -> bool {
        self.cluster_ended
    }

    /// `GetBuffers(buffers)`. `buffers` must be empty.
    pub fn get_buffers(&mut self, buffers: &mut BufferQueueMap<B>) {
        debug_assert!(buffers.is_empty());
        if self.ready_buffer_upper_bound == NO_DECODE_TIMESTAMP {
            self.update_ready_buffers();
        }
        let audio_buffers = self.audio.ready_buffers();
        if !audio_buffers.is_empty() {
            buffers.insert(self.audio.track_num(), audio_buffers.clone());
        }
        let video_buffers = self.video.ready_buffers();
        if !video_buffers.is_empty() {
            buffers.insert(self.video.track_num(), video_buffers.clone());
        }
    }

    /// `TryGetEncodedAudioDuration(data)`.
    fn try_get_encoded_audio_duration(&mut self, data: &[u8]) -> TimeDelta {
        // The duration is read as if the whole stream were unencrypted: the
        // signal byte of encrypted blocks is assumed to be absent.
        if self.audio_codec == AudioCodec::Opus {
            return self.read_opus_duration(data);
        }
        // Vorbis duration reading is not implemented in C++ either.
        NO_TIMESTAMP
    }

    /// `ReadOpusDuration(data)`.
    fn read_opus_duration(&mut self, data: &[u8]) -> TimeDelta {
        // Masks and constants for Opus packets. See RFC 6716, page 14.
        const TOC_CONFIG_MASK: u8 = 0xf8;
        const TOC_FRAME_COUNT_CODE_MASK: u8 = 0x03;
        const FRAME_COUNT_MASK: u8 = 0x3f;
        const PACKET_DURATION_MAX: TimeDelta = TimeDelta::from_millis(120);

        let Some(&toc) = data.first() else {
            duration_error_log!(
                self,
                "Invalid zero-byte Opus packet; demuxed block duration may be imprecise."
            );
            return NO_TIMESTAMP;
        };
        // The frame count type is in the last two bits of the TOC byte.
        let frame_count_type = toc & TOC_FRAME_COUNT_CODE_MASK;
        let frame_count: u32 = match frame_count_type {
            0 => 1,
            1 | 2 => 2,
            3 => {
                // Type 3 has an arbitrary frame count in the next byte.
                let Some(&count_byte) = data.get(1) else {
                    duration_error_log!(self,
                        "Second byte missing from 'Code 3' Opus packet; demuxed block duration may be imprecise."
                    );
                    return NO_TIMESTAMP;
                };
                let frame_count = u32::from(count_byte & FRAME_COUNT_MASK);
                if frame_count == 0 {
                    duration_error_log!(self,
                        "Illegal 'Code 3' Opus packet with frame count zero; demuxed block duration may be imprecise."
                    );
                    return NO_TIMESTAMP;
                }
                frame_count
            }
            _ => {
                duration_error_log!(self,
                    "Unexpected Opus frame count type: {}; demuxed block duration may be imprecise.",
                    frame_count_type
                );
                return NO_TIMESTAMP;
            }
        };

        let opus_config = usize::from((toc & TOC_CONFIG_MASK) >> 3);
        // `opus_config` is below 32, since the mask keeps five bits.
        let frame_duration_us = OPUS_FRAME_DURATIONS_MU
            .get(opus_config)
            .copied()
            .unwrap_or(0);
        let duration =
            TimeDelta::from_micros(i64::from(frame_duration_us) * i64::from(frame_count));
        if duration > PACKET_DURATION_MAX {
            // The packet passes through: the decoder handles or fails on it.
            duration_error_log!(self,
                "Warning, demuxed Opus packet with encoded duration: {}ms. Should be no greater than {}ms.",
                duration.in_millis(),
                PACKET_DURATION_MAX.in_millis()
            );
        }
        duration
    }

    /// `ParseBlock(is_simple_block, buf, additional, duration,
    /// discard_padding, reference_block_set)`.
    fn parse_block(
        &mut self,
        is_simple_block: bool,
        buf: &[u8],
        additional: &[u8],
        duration: i32,
        discard_padding: i64,
        reference_block_set: bool,
    ) -> bool {
        let [b0, b1, b2, flags, frame_data @ ..] = buf else {
            return false;
        };
        let (b0, b1, b2) = (*b0, *b1, *b2);

        // Track numbers above 127 are not supported.
        if b0 & 0x80 == 0 {
            cluster_log!(self.media_log, Error, "TrackNumber over 127 not supported");
            return false;
        }
        let track_num = i32::from(b0 & 0x7f);
        let mut timecode = (i32::from(b1) << 8) | i32::from(b2);
        let flags = i32::from(*flags);
        let lacing = (flags >> 1) & 0x3;
        if lacing != 0 {
            cluster_log!(
                self.media_log,
                Error,
                "Lacing {} is not supported yet.",
                lacing
            );
            return false;
        }
        // Sign extend negative timecode offsets.
        if timecode & 0x8000 != 0 {
            timecode |= !0xffff;
        }
        // In a SimpleBlock the first flag bit marks a key frame. In a Block the
        // key frame is the one without a ReferenceBlock element.
        let is_keyframe = if is_simple_block {
            flags & 0x80 != 0
        } else {
            !reference_block_set
        };
        self.on_block(
            is_simple_block,
            track_num,
            timecode,
            duration,
            frame_data,
            additional,
            discard_padding,
            is_keyframe,
        )
    }

    /// `OnBlock(...)`.
    #[allow(clippy::too_many_arguments)]
    fn on_block(
        &mut self,
        _is_simple_block: bool,
        track_num: TrackId,
        timecode: i32,
        block_duration: i32,
        data: &[u8],
        additional: &[u8],
        discard_padding: i64,
        is_keyframe: bool,
    ) -> bool {
        if self.cluster_timecode == -1 {
            cluster_log!(
                self.media_log,
                Error,
                "Got a block before cluster timecode."
            );
            return false;
        }
        if let Some(last) = self.last_block_timecode {
            if i64::from(timecode) < last {
                cluster_log!(
                    self.media_log,
                    Error,
                    "Got a block with a timecode before the previous block."
                );
                return false;
            }
        }

        let is_audio = track_num == self.audio.track_num();
        let is_video = track_num == self.video.track_num();
        let mut buffer_type = Type::Audio;
        let mut encoded_duration = NO_TIMESTAMP;
        let encryption_key_id: Vec<u8>;
        if is_audio {
            encryption_key_id = self.audio_encryption_key_id.clone();
            if encryption_key_id.is_empty() {
                encoded_duration = self.try_get_encoded_audio_duration(data);
            }
        } else if is_video {
            encryption_key_id = self.video_encryption_key_id.clone();
            buffer_type = Type::Video;
        } else if self.ignored_tracks.contains(&i64::from(track_num)) {
            return true;
        } else {
            cluster_log!(
                self.media_log,
                Error,
                "Unexpected track number {}",
                track_num
            );
            return false;
        }

        self.last_block_timecode = Some(i64::from(timecode));
        let Some(total_timecode) = self.cluster_timecode.checked_add(i64::from(timecode)) else {
            cluster_log!(self.media_log, Error, "Invalid cluster timecode.");
            return false;
        };
        // The C++ `CheckMul` with a double yields a double, which must fit in
        // int64 and is truncated.
        let micros_f = total_timecode as f64 * self.timecode_multiplier;
        if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&micros_f) {
            cluster_log!(self.media_log, Error, "Invalid cluster timecode.");
            return false;
        }
        let microseconds = micros_f as i64;
        let timestamp = TimeDelta::from_micros(microseconds);
        if timestamp == NO_TIMESTAMP || timestamp == INFINITE_DURATION {
            cluster_log!(self.media_log, Error, "Invalid block timestamp.");
            return false;
        }

        // Every encrypted block has a signal byte and an IV prepended to it.
        let mut decrypt_config: Option<DecryptConfig> = None;
        let mut data_offset = 0usize;
        if !encryption_key_id.is_empty() {
            match webm_create_decrypt_config(data, &encryption_key_id) {
                Some((config, offset)) => {
                    decrypt_config = config;
                    data_offset = offset;
                }
                None => {
                    cluster_log!(self.media_log, Error, "Failed to extract decrypt config.");
                    return false;
                }
            }
        }
        // The helper returns an offset inside `data`.
        let Some(frame_data) = data.get(data_offset..) else {
            cluster_log!(self.media_log, Error, "Failed to extract decrypt config.");
            return false;
        };
        let mut buffer = B::copy_from(frame_data, is_keyframe, buffer_type, track_num);

        if additional.len() > 8 {
            let (id_bytes, payload) = additional.split_at(8);
            let mut id_array = [0u8; 8];
            id_array.copy_from_slice(id_bytes);
            // The first 8 bytes of the side data are the BlockAddID, big endian,
            // as in the Matroska block addition mappings.
            let side_data_id = u64::from_be_bytes(id_array);
            if side_data_id == 1 {
                buffer.set_alpha_data(payload);
            } else if side_data_id == 4 {
                buffer.set_agtm_from_t35(payload);
            }
        }

        if let Some(config) = decrypt_config {
            buffer.set_decrypt_config(config);
        }
        buffer.set_timestamp(timestamp);
        if self.cluster_start_time == NO_TIMESTAMP {
            self.cluster_start_time = timestamp;
        }

        let mut block_duration_time_delta = NO_TIMESTAMP;
        if block_duration >= 0 {
            block_duration_time_delta = TimeDelta::from_micros(
                (f64::from(block_duration) * self.timecode_multiplier) as i64,
            );
        }

        // An encoded duration is preferred over the BlockDuration and the
        // DefaultDuration. Estimates apply within a cluster (see
        // `Track::add_buffer`) or once the whole cluster is parsed.
        if encoded_duration != NO_TIMESTAMP {
            debug_assert!(encoded_duration != INFINITE_DURATION);
            debug_assert!(encoded_duration > TimeDelta::ZERO);
            buffer.set_duration(encoded_duration);
            if block_duration_time_delta != NO_TIMESTAMP {
                let duration_difference = block_duration_time_delta - encoded_duration;
                let warn_difference =
                    TimeDelta::from_micros((self.timecode_multiplier * 2.0) as i64);
                if magnitude(duration_difference) > warn_difference {
                    let num = &mut self.num_duration_errors;
                    if let Some(log) = self.media_log.as_ref() {
                        media_base_s6::limited_media_log!(
                            Debug,
                            log,
                            *num,
                            MAX_DURATION_ERROR_LOGS,
                            "BlockDuration ({}ms) differs significantly from encoded duration ({}ms).",
                            block_duration_time_delta.in_millis(),
                            encoded_duration.in_millis()
                        );
                    }
                }
            }
        } else if block_duration_time_delta != NO_TIMESTAMP
            && block_duration_time_delta != INFINITE_DURATION
        {
            buffer.set_duration(block_duration_time_delta);
        } else {
            let default_duration = if is_audio {
                self.audio.default_duration()
            } else {
                self.video.default_duration()
            };
            buffer.set_duration(default_duration);
        }

        // A positive DiscardPadding trims the end of the block. Negative values
        // are ignored: Firefox and Safari do not honour them either.
        if discard_padding > 0 {
            buffer.set_discard_padding((
                TimeDelta::ZERO,
                TimeDelta::from_micros(discard_padding / 1000),
            ));
        } else if discard_padding < 0 {
            let num = &mut self.num_discard_padding_warnings;
            if let Some(log) = self.media_log.as_ref() {
                media_base_s6::limited_media_log!(
                    Debug,
                    log,
                    *num,
                    MAX_DISCARD_PADDING_WARNING_LOGS,
                    "Ignoring negative DiscardPadding ({}ns) on track {}",
                    discard_padding,
                    track_num
                );
            }
        }

        let track = if is_audio {
            &mut self.audio
        } else {
            &mut self.video
        };
        track.add_buffer(buffer)
    }

    /// `UpdateReadyBuffers()`.
    fn update_ready_buffers(&mut self) {
        debug_assert!(self.ready_buffer_upper_bound == NO_DECODE_TIMESTAMP);
        if self.cluster_ended {
            self.audio.apply_duration_estimate_if_needed();
            self.video.apply_duration_estimate_if_needed();
            self.ready_buffer_upper_bound = MAX_DECODE_TIMESTAMP;
        } else {
            let audio_bound = self.audio.get_ready_upper_bound();
            let video_bound = self.video.get_ready_upper_bound();
            self.ready_buffer_upper_bound = audio_bound.min(video_bound);
            debug_assert!(NO_DECODE_TIMESTAMP < self.ready_buffer_upper_bound);
        }
        // Prepare the ready buffers of each track for retrieval.
        self.audio
            .extract_ready_buffers(self.ready_buffer_upper_bound);
        self.video
            .extract_ready_buffers(self.ready_buffer_upper_bound);
    }
}

/// `base::TimeDelta::magnitude()`: the absolute value.
fn magnitude(delta: TimeDelta) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros().saturating_abs())
}

impl<B: WebMStreamBuffer> WebMParserClient for WebMClusterParser<B> {
    fn on_list_start(&mut self, id: u32) -> bool {
        if id == ID_CLUSTER {
            self.cluster_timecode = -1;
            self.cluster_start_time = NO_TIMESTAMP;
        } else if id == ID_BLOCK_GROUP {
            self.block_data = None;
            self.block_duration = -1;
            self.discard_padding = -1;
            self.discard_padding_set = false;
            self.reference_block_set = false;
        } else if id == ID_BLOCK_ADDITIONS {
            self.block_add_id = -1;
            self.block_additional_data = None;
        }
        true
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        if id != ID_BLOCK_GROUP {
            return true;
        }
        // The BlockGroup must have a Block.
        let Some(data) = self.block_data.take() else {
            cluster_log!(self.media_log, Error, "Block missing from BlockGroup.");
            return false;
        };
        let additional = self.block_additional_data.take().unwrap_or_default();
        let discard_padding = if self.discard_padding_set {
            self.discard_padding
        } else {
            0
        };
        // `block_duration` is an int64 in C++, passed as an int.
        let duration = self.block_duration as i32;
        let result = self.parse_block(
            false,
            &data,
            &additional,
            duration,
            discard_padding,
            self.reference_block_set,
        );
        self.block_duration = -1;
        self.block_add_id = -1;
        self.discard_padding = -1;
        self.discard_padding_set = false;
        self.reference_block_set = false;
        result
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        let dst = match id {
            ID_TIMECODE => &mut self.cluster_timecode,
            ID_BLOCK_DURATION => &mut self.block_duration,
            ID_BLOCK_ADD_ID => &mut self.block_add_id,
            _ => return true,
        };
        if *dst != -1 {
            return false;
        }
        *dst = value;
        true
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        match id {
            ID_SIMPLE_BLOCK => self.parse_block(true, data, &[], -1, 0, false),
            ID_BLOCK => {
                if self.block_data.is_some() {
                    cluster_log!(
                        self.media_log,
                        Error,
                        "More than 1 Block in a BlockGroup is not supported."
                    );
                    return false;
                }
                self.block_data = Some(data.to_vec());
                true
            }
            ID_BLOCK_ADDITIONAL => {
                // The BlockAddID is stored in front of the data, big endian.
                let block_add_id = (self.block_add_id as u64).to_be_bytes();
                if self.block_additional_data.is_some() {
                    // The Matroska spec allows more than one BlockAdditional,
                    // which is not supported.
                    cluster_log!(
                        self.media_log,
                        Error,
                        "More than 1 BlockAdditional in a BlockGroup is not supported."
                    );
                    return false;
                }
                let mut side = Vec::with_capacity(block_add_id.len() + data.len());
                side.extend_from_slice(&block_add_id);
                side.extend_from_slice(data);
                self.block_additional_data = Some(side);
                true
            }
            ID_DISCARD_PADDING => {
                if self.discard_padding_set || data.is_empty() || data.len() > 8 {
                    return false;
                }
                self.discard_padding_set = true;
                // A big-endian signed integer of up to 8 bytes, sign extended.
                let is_negative = data.first().is_some_and(|b| b & 0x80 != 0);
                let mut bytes = [if is_negative { 0xFF } else { 0x00 }; 8];
                let start = 8 - data.len();
                if let Some(tail) = bytes.get_mut(start..) {
                    tail.copy_from_slice(data);
                }
                self.discard_padding = i64::from_be_bytes(bytes);
                true
            }
            ID_REFERENCE_BLOCK => {
                // Only the presence of a ReferenceBlock is used.
                self.reference_block_set = true;
                true
            }
            _ => true,
        }
    }
}
