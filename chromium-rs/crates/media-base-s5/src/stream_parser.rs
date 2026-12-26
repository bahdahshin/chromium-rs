// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/stream_parser.h` and `stream_parser.cc`.
//!
//! The `StreamParser` interface, the parse status and the init parameters of a
//! stream parser, and `merge_buffer_queues`, which merges the buffers of several
//! tracks into decode timestamp order.
//!
//! The C++ buffers are `StreamParserBuffer`s, `MediaLog` and `MediaTracks`
//! come from other headers that are not ported in any crate. The parser refers to
//! them through the associated types of [`StreamParser`], and the merge refers
//! to the buffer through [`MergeBuffer`].

use chromium_base::time::{Time, TimeDelta};
use media_base_s3::demuxer_stream::{DemuxerStreamType, StreamLiveness};
use media_base_s3::eme_constants::EmeInitDataType;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

/// `StreamParser::TrackId`. The range is dependent on the stream parsers. It is
/// the key of [`BufferQueueMap`].
pub type TrackId = i32;

/// `StreamParser::BufferQueue`: buffers in decode timestamp order. The C++ type
/// is `base::circular_deque` of `scoped_refptr`, which is `VecDeque` of `Arc`.
pub type BufferQueue<B> = VecDeque<Arc<B>>;

/// `StreamParser::BufferQueueMap`: decode timestamp ordered buffers per track.
pub type BufferQueueMap<B> = BTreeMap<TrackId, BufferQueue<B>>;

/// `StreamParser::NewBuffersCB`: receives the new buffers and returns false if
/// they are not accepted.
pub type NewBuffersCb<B> = Box<dyn FnMut(&BufferQueueMap<B>) -> bool>;

/// `StreamParser::EncryptedMediaInitDataCB`: the init data type and the data.
pub type EncryptedMediaInitDataCb = Box<dyn FnMut(EmeInitDataType, &[u8])>;

/// `StreamParser::kMaxPendingBytesPerParse`: 128KiB, the number of pending bytes
/// that one `parse` call considers.
pub const MAX_PENDING_BYTES_PER_PARSE: i32 = 128 * 1024;

/// The results of incremental parsing by a `StreamParser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseStatus {
    Failed,
    Success,
    /// The parse succeeded, yet there is uninspected data left.
    SuccessHasMoreData,
}

/// `StreamParser::InitParameters`: the stream parameters passed to the init
/// callback.
#[derive(Clone, Debug, PartialEq)]
pub struct InitParameters {
    /// Stream duration.
    pub duration: TimeDelta,
    /// The source time associated with presentation timestamp 0. A null time
    /// if no mapping to time exists.
    pub timeline_offset: Time,
    /// Whether the stream is live.
    pub liveness: StreamLiveness,
    /// Counts of the tracks detected by type within this stream. Not all of
    /// these tracks may be selected for use by the parser.
    pub detected_audio_track_count: i32,
    pub detected_video_track_count: i32,
    pub detected_metadata_track_count: i32,
}

impl InitParameters {
    /// The C++ constructor, which sets the duration only.
    pub fn new(duration: TimeDelta) -> Self {
        Self {
            duration,
            timeline_offset: Time::default(),
            liveness: StreamLiveness::Unknown,
            detected_audio_track_count: 0,
            detected_video_track_count: 0,
            detected_metadata_track_count: 0,
        }
    }
}

/// The part of a buffer that [`merge_buffer_queues`] needs.
pub trait MergeBuffer {
    /// The decode timestamp type. The C++ type is `DecodeTimestamp`.
    type Timestamp: Copy + PartialOrd;

    /// The C++ `kNoDecodeTimestamp`: the value that means no timestamp.
    const NO_DECODE_TIMESTAMP: Self::Timestamp;

    /// `StreamParserBuffer::GetDecodeTimestamp`.
    fn decode_timestamp(&self) -> Self::Timestamp;

    /// `StreamParserBuffer::type`.
    fn stream_type(&self) -> DemuxerStreamType;
}

/// The C++ `StreamParser` interface.
///
/// The C++ `Init` takes the callbacks as `OnceCallback` and `RepeatingCallback`,
/// which are `FnOnce` and `FnMut` here. The init callback gets the parameters
/// by reference.
pub trait StreamParser {
    /// The buffers the parser produces. The C++ type is `StreamParserBuffer`.
    type Buffer: MergeBuffer;
    /// The tracks of a stream. The C++ type is `MediaTracks`.
    type MediaTracks;
    /// The media log. The C++ type is `MediaLog`.
    type MediaLog: ?Sized;

    /// Initializes the parser with the callbacks. Must be called before any data
    /// is passed to `append_to_parse_buffer`, `parse` or `process_chunks`.
    #[allow(clippy::too_many_arguments)]
    fn init(
        &mut self,
        init_cb: Box<dyn FnOnce(&InitParameters)>,
        config_cb: Box<dyn FnMut(Box<Self::MediaTracks>) -> bool>,
        new_buffers_cb: NewBuffersCb<Self::Buffer>,
        encrypted_media_init_data_cb: EncryptedMediaInitDataCb,
        new_segment_cb: Box<dyn FnMut()>,
        end_of_segment_cb: Box<dyn FnMut()>,
        media_log: &mut Self::MediaLog,
    );

    /// Flushes the current parser and puts it in a state where it can receive
    /// data. The end of segment callback is not invoked.
    fn flush(&mut self);

    /// Called when the source buffer is marked as end of stream. Lets the parser
    /// emit any remaining delayed frames. Returns false if that failed.
    #[must_use]
    fn mark_end_of_stream(&mut self) -> bool {
        true
    }

    /// The "Generate Timestamps Flag" of the MSE byte stream format registry for
    /// the byte stream of this parser.
    fn get_generate_timestamps_flag(&self) -> bool;

    /// Called when there is new data to parse. Returns true if the parser copied
    /// the data for use in later `parse` calls. Returns false if it could not
    /// allocate resources, and then the data is not copied.
    #[must_use]
    fn append_to_parse_buffer(&mut self, buf: &[u8]) -> bool;

    /// Attempts to parse more of the data given to `append_to_parse_buffer`. It
    /// may not inspect all of it in one pass. `max_pending_bytes_to_inspect` is
    /// normally [`MAX_PENDING_BYTES_PER_PARSE`].
    #[must_use]
    fn parse(&mut self, max_pending_bytes_to_inspect: i32) -> ParseStatus;

    /// Processes a queue of already encoded chunks. The C++ default is
    /// `NOTIMPLEMENTED` and returns false, which is kept here. Only the
    /// WebCodecs encoded chunk parsers implement it.
    #[must_use]
    fn process_chunks(&mut self, _buffer_queue: BufferQueue<Self::Buffer>) -> bool {
        false
    }

    /// Returns true if the parser still holds unparsed or incomplete container
    /// units after `parse` has inspected all the appended bytes.
    fn has_unparsed_data(&self) -> bool {
        false
    }
}

/// `MergeBufferQueuesInternal`: merges the non-empty queues in `buffer_queues`
/// into `merged_buffers`, in decode timestamp order.
///
/// Returns false if a queue is not sorted, or if a buffer has a decode timestamp
/// before the last buffer of `merged_buffers`. The buffers that were already
/// merged stay in `merged_buffers` in that case.
fn merge_buffer_queues_internal<B: MergeBuffer>(
    buffer_queues: &[&BufferQueue<B>],
    merged_buffers: &mut BufferQueue<B>,
) -> bool {
    // Done if there are no inputs to merge.
    if buffer_queues.is_empty() {
        return true;
    }

    // One iterator per input, as an index. The union of the iterators points to
    // the candidate buffers for being appended to `merged_buffers`.
    let mut itrs = vec![0usize; buffer_queues.len()];

    // The lower bound that all candidate buffers must not be less than. If
    // `merged_buffers` already has buffers, it is the decode timestamp of the
    // last one.
    let no_timestamp = B::NO_DECODE_TIMESTAMP;
    let mut last_decode_timestamp = match merged_buffers.back() {
        Some(last) => last.decode_timestamp(),
        None => no_timestamp,
    };

    loop {
        // The queue with the candidate buffer that has the lowest decode
        // timestamp, if any.
        let mut index_of_queue_with_next_decode_timestamp = None;
        let mut next_decode_timestamp = no_timestamp;

        for (i, queue) in buffer_queues.iter().enumerate() {
            let Some(buffer) = queue.get(itrs[i]) else {
                continue;
            };

            let ts = buffer.decode_timestamp();
            if last_decode_timestamp != no_timestamp && ts < last_decode_timestamp {
                return false;
            }
            if next_decode_timestamp == no_timestamp || ts < next_decode_timestamp {
                next_decode_timestamp = ts;
                index_of_queue_with_next_decode_timestamp = Some(i);
            }
        }

        // All done if no further candidate buffers exist.
        let Some(winner) = index_of_queue_with_next_decode_timestamp else {
            return true;
        };

        // Append the winning candidate. It becomes the last buffer of
        // `merged_buffers`, so its timestamp becomes the lower bound.
        let buffer = Arc::clone(&buffer_queues[winner][itrs[winner]]);
        last_decode_timestamp = buffer.decode_timestamp();
        merged_buffers.push_back(buffer);
        itrs[winner] += 1;
    }
}

/// `MergeBufferQueues`: merges all the queues of `buffer_queue_map` into
/// `merged_buffers`, in decode timestamp order.
///
/// The audio queues are placed first, before the other queues, which is what the
/// C++ does (the `FrameProcessor` audio/video discontinuity depends on it). Empty
/// queues are allowed. The C++ `DCHECK`s that they are not empty, and then reads
/// `buffer_queue[0]`, which is undefined for an empty queue. Here an empty queue
/// is treated as a non-audio queue, which has no buffers to merge.
pub fn merge_buffer_queues<B: MergeBuffer>(
    buffer_queue_map: &BufferQueueMap<B>,
    merged_buffers: &mut BufferQueue<B>,
) -> bool {
    let mut buffer_queues: Vec<&BufferQueue<B>> = Vec::new();

    for queue in buffer_queue_map.values() {
        if let Some(first) = queue.front() {
            if first.stream_type() == DemuxerStreamType::Audio {
                buffer_queues.push(queue);
            }
        }
    }
    for queue in buffer_queue_map.values() {
        let is_audio = queue
            .front()
            .is_some_and(|first| first.stream_type() == DemuxerStreamType::Audio);
        if !is_audio {
            buffer_queues.push(queue);
        }
    }

    merge_buffer_queues_internal(&buffer_queues, merged_buffers)
}

#[cfg(test)]
#[path = "stream_parser_tests.rs"]
mod tests;
