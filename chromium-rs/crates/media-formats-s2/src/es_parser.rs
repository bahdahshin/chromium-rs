// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/mp2t/es_parser.h` and `.cc`: the base class of the elementary
//! stream parsers, which keeps the timing of the bytes in the queue.
//!
//! The C++ class has pure virtual methods. Here they are the methods of the
//! [`EsParser`] trait without a body, and the base class's methods are its
//! default methods. The base class's state is [`EsParserState`], which the
//! implementations keep and return from [`EsParser::state`].

use std::collections::VecDeque;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s6::stream_parser_buffer::{DecodeTimestamp, NO_DECODE_TIMESTAMP};

use crate::offset_byte_queue::OffsetByteQueue;

/// `EsParser::TimingDesc`: the decode and presentation times of a piece of
/// the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingDesc {
    /// `dts`.
    pub dts: DecodeTimestamp,
    /// `pts`.
    pub pts: TimeDelta,
}

impl Default for TimingDesc {
    /// `TimingDesc()`: no timestamps.
    fn default() -> Self {
        Self {
            dts: NO_DECODE_TIMESTAMP,
            pts: NO_TIMESTAMP,
        }
    }
}

impl TimingDesc {
    /// `TimingDesc(dts, pts)`.
    pub fn new(dts: DecodeTimestamp, pts: TimeDelta) -> Self {
        Self { dts, pts }
    }
}

/// The members of `EsParser`: the queue of the stream bytes, and the list of
/// timings keyed by the byte offset where each one starts.
#[derive(Debug)]
pub struct EsParserState {
    /// `es_queue_`.
    pub es_queue: Box<OffsetByteQueue>,
    /// `timing_desc_list_`: each entry is the queue offset and its timing.
    timing_desc_list: VecDeque<(i64, TimingDesc)>,
}

impl Default for EsParserState {
    fn default() -> Self {
        Self::new()
    }
}

impl EsParserState {
    /// `EsParser()`: an empty queue and no timings.
    pub fn new() -> Self {
        Self {
            es_queue: Box::new(OffsetByteQueue::new()),
            timing_desc_list: VecDeque::new(),
        }
    }

    /// `GetTimingDescriptor(es_byte_count)`: removes and returns the timings
    /// that start at or before `es_byte_count`. The last one removed is
    /// returned; with none removed, the default timing.
    pub fn get_timing_descriptor(&mut self, es_byte_count: i64) -> TimingDesc {
        let mut timing_desc = TimingDesc::default();
        while let Some(&(offset, desc)) = self.timing_desc_list.front() {
            if offset > es_byte_count {
                break;
            }
            timing_desc = desc;
            self.timing_desc_list.pop_front();
        }
        timing_desc
    }
}

/// `mp2t::EsParser`: the parts that the base class defines in terms of the
/// pure virtual methods.
pub trait EsParser {
    /// The members of the base class.
    fn state(&mut self) -> &mut EsParserState;

    /// `Flush()`: returns what is left in the queue.
    fn flush(&mut self);

    /// `ParseFromEsQueue()`: parses the bytes in the queue. Returns false on
    /// an error.
    fn parse_from_es_queue(&mut self) -> bool;

    /// `ResetInternal()`: resets the state of the subclass.
    fn reset_internal(&mut self);

    /// `Parse(buf, pts, dts)`: adds `buf` to the queue, with the timing for its
    /// first byte, when `pts` is set, and parses the queue. An empty `buf` is
    /// an error.
    fn parse(&mut self, buf: &[u8], pts: TimeDelta, dts: DecodeTimestamp) -> bool {
        if buf.is_empty() {
            return false;
        }
        let state = self.state();
        if pts != NO_TIMESTAMP {
            let offset = state.es_queue.tail();
            state
                .timing_desc_list
                .push_back((offset, TimingDesc::new(dts, pts)));
        }
        if !state.es_queue.push(buf) {
            return false;
        }
        self.parse_from_es_queue()
    }

    /// `Reset()`: empties the queue and the timings, then resets the subclass.
    fn reset(&mut self) {
        let state = self.state();
        *state.es_queue = OffsetByteQueue::new();
        state.timing_desc_list.clear();
        self.reset_internal();
    }
}
