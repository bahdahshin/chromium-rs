// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mp2t/es_adapter_video.h` and `es_adapter_video.cc`.
//!
//! The C++ `scoped_refptr<StreamParserBuffer>` is a value of the trait
//! [`StreamParserBufferLike`] here. The trait holds the calls that the adapter
//! makes on a buffer. `media_base_s6::stream_parser_buffer::StreamParserBuffer`
//! cannot implement it in this crate yet, because it has no public
//! `set_duration`: the C++ `DecoderBuffer::set_duration` is reached through the
//! base class, and the Rust type keeps its `DecoderBuffer` private. The caller
//! supplies the implementation, as the C++ callers supply the buffers.
//!
//! The C++ `DVLOG` calls are not ported.

use std::collections::VecDeque;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::stream_parser_buffer::{DecodeTimestamp, TrackId, Type};

/// Arbitrary decision about the frame duration when there is no previous hint
/// about what the frame duration could be.
const DEFAULT_FRAME_DURATION_MS: i64 = 40;

/// To calculate the frame duration, we assume that the timestamp of the next
/// frame in presentation order is no further than 5 frames away in decode
/// order.
const HISTORY_SIZE: usize = 5;

/// The calls that the ES adapter makes on a stream parser buffer. See the
/// module documentation.
pub trait StreamParserBufferLike: Sized {
    /// `timestamp()`: the presentation timestamp.
    fn timestamp(&self) -> TimeDelta;
    /// `set_timestamp(timestamp)`.
    fn set_timestamp(&mut self, timestamp: TimeDelta);
    /// `duration()`.
    fn duration(&self) -> TimeDelta;
    /// `set_duration(duration)`.
    fn set_duration(&mut self, duration: TimeDelta);
    /// `is_key_frame()`.
    fn is_key_frame(&self) -> bool;
    /// `GetDecodeTimestamp()`.
    fn get_decode_timestamp(&self) -> DecodeTimestamp;
    /// `SetDecodeTimestamp(timestamp)`.
    fn set_decode_timestamp(&mut self, timestamp: DecodeTimestamp);
    /// `type()`.
    fn type_(&self) -> Type;
    /// `track_id()`.
    fn track_id(&self) -> TrackId;
    /// The bytes of the buffer, as `base::span(buffer)`.
    fn data(&self) -> &[u8];
    /// `StreamParserBuffer::CopyFrom(data, is_key_frame, type, track_id)`.
    fn copy_from(data: &[u8], is_key_frame: bool, type_: Type, track_id: TrackId) -> Self;
}

/// The callback that receives a new video decoder config.
pub type NewVideoConfigCb = Box<dyn FnMut(&VideoDecoderConfig)>;

/// The callback that receives an emitted buffer.
pub type EmitBufferCb<B> = Box<dyn FnMut(B)>;

/// Some constraints of the MSE spec are not necessarily met by video streams
/// inside an MPEG-2 TS stream. The ES adapter modifies the incoming buffers to
/// meet these constraints: it gets the frame duration, and replaces the leading
/// non-key frames by the first key frame to avoid a hole in the video timeline.
pub struct EsAdapterVideo<B: StreamParserBufferLike> {
    new_video_config_cb: NewVideoConfigCb,
    emit_buffer_cb: EmitBufferCb<B>,

    has_valid_config: bool,
    has_valid_frame: bool,
    /// Duration of the last video frame.
    last_frame_duration: TimeDelta,

    /// Association between a video config and a buffer index.
    config_list: VecDeque<(i64, VideoDecoderConfig)>,

    /// Global index of the first buffer in `buffer_list`.
    buffer_index: i64,

    /// List of buffers to be emitted.
    buffer_list: VecDeque<B>,
    /// PTS of the frames already emitted.
    emitted_pts: VecDeque<TimeDelta>,

    /// Minimum PTS/DTS since the last `reset`.
    has_valid_initial_timestamp: bool,
    min_pts: TimeDelta,
    min_dts: DecodeTimestamp,

    /// Number of frames to replace with the first valid key frame.
    discarded_frame_count: i32,
}

impl<B: StreamParserBufferLike> EsAdapterVideo<B> {
    /// Makes an adapter that calls `new_video_config_cb` for each config and
    /// `emit_buffer_cb` for each buffer.
    pub fn new(new_video_config_cb: NewVideoConfigCb, emit_buffer_cb: EmitBufferCb<B>) -> Self {
        EsAdapterVideo {
            new_video_config_cb,
            emit_buffer_cb,
            has_valid_config: false,
            has_valid_frame: false,
            last_frame_duration: TimeDelta::from_millis(DEFAULT_FRAME_DURATION_MS),
            config_list: VecDeque::new(),
            buffer_index: 0,
            buffer_list: VecDeque::new(),
            emitted_pts: VecDeque::new(),
            has_valid_initial_timestamp: false,
            min_pts: TimeDelta::ZERO,
            min_dts: DecodeTimestamp::default(),
            discarded_frame_count: 0,
        }
    }

    /// Forces the emission of the pending video buffers.
    pub fn flush(&mut self) {
        self.process_pending_buffers(true);
    }

    /// Resets the ES adapter to its initial state.
    pub fn reset(&mut self) {
        self.has_valid_config = false;
        self.has_valid_frame = false;
        self.last_frame_duration = TimeDelta::from_millis(DEFAULT_FRAME_DURATION_MS);
        self.config_list.clear();
        self.buffer_index = 0;
        self.buffer_list.clear();
        self.emitted_pts.clear();
        self.has_valid_initial_timestamp = false;
        self.min_pts = TimeDelta::ZERO;
        self.min_dts = DecodeTimestamp::default();
        self.discarded_frame_count = 0;
    }

    /// Provides the configuration that applies to the upcoming video buffers.
    pub fn on_config_changed(&mut self, video_decoder_config: &VideoDecoderConfig) {
        let index = self.buffer_index + self.buffer_list.len() as i64;
        self.config_list
            .push_back((index, video_decoder_config.clone()));
        self.has_valid_config = true;
        self.process_pending_buffers(false);
    }

    /// Provides a new video buffer. Returns true when successful.
    pub fn on_new_buffer(&mut self, stream_parser_buffer: B) -> bool {
        if stream_parser_buffer.timestamp() == NO_TIMESTAMP {
            if self.has_valid_frame {
                // There is currently no error concealment for a missing
                // timestamp in the middle of the stream.
                return false;
            }
            if !self.has_valid_initial_timestamp {
                // MPEG-2 TS requires the first access unit to be given a
                // timestamp. Some streams do not comply with this, so the
                // leading frame with no timestamp is dropped.
                return true;
            }
            // In all the other cases, this frame is replaced by the following
            // valid key frame, using timestamp interpolation.
            debug_assert!(self.discarded_frame_count >= 1);
            self.discarded_frame_count += 1;
            return true;
        }

        // At this point, the timestamps of the incoming frame are valid.
        if !self.has_valid_initial_timestamp {
            self.min_pts = stream_parser_buffer.timestamp();
            self.min_dts = stream_parser_buffer.get_decode_timestamp();
            self.has_valid_initial_timestamp = true;
        }
        if stream_parser_buffer.timestamp() < self.min_pts {
            self.min_pts = stream_parser_buffer.timestamp();
        }

        // Discard the incoming frame if it is not associated with any config,
        // or if no valid key frame has been found so far.
        if !self.has_valid_config || (!self.has_valid_frame && !stream_parser_buffer.is_key_frame())
        {
            self.discarded_frame_count += 1;
            return true;
        }

        self.has_valid_frame = true;
        if self.discarded_frame_count > 0 {
            self.replace_discarded_frames(&stream_parser_buffer);
        }
        self.buffer_list.push_back(stream_parser_buffer);
        self.process_pending_buffers(false);
        true
    }

    fn process_pending_buffers(&mut self, flush: bool) {
        if !self.has_valid_config {
            // If a flush is triggered before a valid video decoder config has
            // been parsed, no buffer can be processed. `buffer_list` is empty
            // then, because all incoming buffers are discarded until a valid
            // config is established.
            debug_assert!(self.buffer_list.is_empty());
            return;
        }

        while !self.buffer_list.is_empty() && (flush || self.buffer_list.len() > HISTORY_SIZE) {
            // Signal a config change, just before emitting the corresponding
            // frame.
            if self
                .config_list
                .front()
                .is_some_and(|(index, _)| *index == self.buffer_index)
            {
                if let Some((_, config)) = self.config_list.pop_front() {
                    (self.new_video_config_cb)(&config);
                }
            }

            let Some(mut buffer) = self.buffer_list.pop_front() else {
                break;
            };
            self.buffer_index += 1;

            if buffer.duration() == NO_TIMESTAMP {
                let next_frame_pts = self.get_next_frame_pts(buffer.timestamp());
                if next_frame_pts == NO_TIMESTAMP {
                    // This can happen when emitting the very last buffer, or if
                    // the stream does not meet the assumption behind
                    // `HISTORY_SIZE`.
                    buffer.set_duration(self.last_frame_duration);
                } else {
                    buffer.set_duration(next_frame_pts - buffer.timestamp());
                }
            }

            self.emitted_pts.push_back(buffer.timestamp());
            if self.emitted_pts.len() > HISTORY_SIZE {
                self.emitted_pts.pop_front();
            }

            self.last_frame_duration = buffer.duration();
            (self.emit_buffer_cb)(buffer);
        }
    }

    /// Returns the PTS of the frame that comes just after `current_pts` in
    /// presentation order, or `NO_TIMESTAMP` if it is not found.
    fn get_next_frame_pts(&self, current_pts: TimeDelta) -> TimeDelta {
        let mut next_pts = NO_TIMESTAMP;

        // Consider the timestamps of future frames (in decode order). The next
        // frame is not enough when the GOP includes some B frames.
        for buffer in &self.buffer_list {
            if buffer.timestamp() < current_pts {
                continue;
            }
            if next_pts == NO_TIMESTAMP || next_pts > buffer.timestamp() {
                next_pts = buffer.timestamp();
            }
        }

        // Consider the timestamps of previous frames (in decode order). In a
        // simple GOP structure with B frames, the frame next to the last B
        // frame (in presentation order) is located before in decode order.
        for &pts in &self.emitted_pts {
            if pts < current_pts {
                continue;
            }
            if next_pts == NO_TIMESTAMP || next_pts > pts {
                next_pts = pts;
            }
        }

        next_pts
    }

    /// Replaces the leading non-key frames by `stream_parser_buffer`, which
    /// must be a key frame.
    fn replace_discarded_frames(&mut self, stream_parser_buffer: &B) {
        debug_assert!(self.discarded_frame_count > 0);
        debug_assert!(stream_parser_buffer.is_key_frame());

        // PTS/DTS are interpolated between the minimum PTS/DTS of the discarded
        // frames and the PTS/DTS of the first valid buffer. The deltas use
        // integer division, so the interpolation accumulates small errors.
        let count = i64::from(self.discarded_frame_count);

        let mut pts = self.min_pts;
        let pts_delta =
            TimeDelta::from_micros((stream_parser_buffer.timestamp() - pts).in_micros() / count);

        let mut dts = self.min_dts;
        let dts_delta = TimeDelta::from_micros(
            (stream_parser_buffer.get_decode_timestamp() - dts).in_micros() / count,
        );

        for _ in 0..self.discarded_frame_count {
            let mut frame = B::copy_from(
                stream_parser_buffer.data(),
                stream_parser_buffer.is_key_frame(),
                stream_parser_buffer.type_(),
                stream_parser_buffer.track_id(),
            );
            frame.set_decode_timestamp(dts);
            frame.set_timestamp(pts);
            frame.set_duration(pts_delta);
            self.buffer_list.push_back(frame);

            pts += pts_delta;
            dts += dts_delta;
        }
        self.discarded_frame_count = 0;
    }
}

#[cfg(test)]
#[path = "es_adapter_video_tests.rs"]
mod tests;
