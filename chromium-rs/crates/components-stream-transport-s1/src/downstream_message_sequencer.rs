// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/downstream_message_sequencer.h`
//! and `downstream_message_sequencer.cc`.
//!
//! The C++ class holds `browser_actuator::ActuatorDownstreamMessage`, a
//! generated protocol buffer that is not in `chromium-proto`. The sequencer is
//! generic over the message type, which only needs its sequence number.
//!
//! Logging (`DVLOG`) is not ported.

use std::collections::BTreeMap;

/// A downstream message with the `sequence_number` field of the proto.
pub trait SequencedDownstreamMessage {
    /// Returns `sequence_number()` of the message.
    fn sequence_number(&self) -> i64;
}

/// `DownstreamMessageSequencer::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// `sequence_number` is < 0 or `i64::MAX`.
    InvalidSequenceNumber,
    /// The message is early and the buffer is full. The message is discarded;
    /// the caller should request a replay from `last_seen_sequence_number()`.
    BufferFull,
}

/// `DownstreamMessageSequencer::kDefaultMaxBufferedMessages`.
pub const DEFAULT_MAX_BUFFERED_MESSAGES: usize = 16;

/// Orders the downstream messages of a single session by `sequence_number`.
///
/// `last_seen_sequence_number()` starts at -1. Relative to it, a message
/// numbered `last_seen + 1` (or `1` when `last_seen == -1`) is delivered, plus
/// any buffered messages that are now contiguous; a larger number is buffered;
/// a smaller or equal number is dropped as a duplicate.
///
/// Not thread-safe; owned and used on a single sequence by its session.
#[derive(Debug)]
pub struct DownstreamMessageSequencer<T> {
    last_seen_sequence_number: i64,
    max_buffered_messages: usize,
    // Keyed by sequence number; every key is > `next_expected_sequence_number()`.
    buffered_messages: BTreeMap<i64, T>,
}

impl<T: SequencedDownstreamMessage> Default for DownstreamMessageSequencer<T> {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_BUFFERED_MESSAGES)
    }
}

impl<T: SequencedDownstreamMessage> DownstreamMessageSequencer<T> {
    /// Returns true if `sequence_number` is within `[0, i64::MAX)`.
    /// `i64::MAX` is rejected because `last_seen + 1` would overflow.
    pub fn is_valid_sequence_number(sequence_number: i64) -> bool {
        (0..i64::MAX).contains(&sequence_number)
    }

    /// Creates a sequencer that buffers at most `max_buffered_messages`.
    pub fn new(max_buffered_messages: usize) -> Self {
        Self {
            last_seen_sequence_number: -1,
            max_buffered_messages,
            buffered_messages: BTreeMap::new(),
        }
    }

    /// Returns the messages that are now deliverable, in order. Returns an empty
    /// vector if `message` was buffered or dropped as a duplicate. On error,
    /// `message` is discarded.
    pub fn add_message(&mut self, message: T) -> Result<Vec<T>, Error> {
        let sequence_number = message.sequence_number();
        if !Self::is_valid_sequence_number(sequence_number) {
            return Err(Error::InvalidSequenceNumber);
        }
        if sequence_number <= self.last_seen_sequence_number {
            return Ok(Vec::new());
        }

        // Sequence 0 is optional, so sequence 1 may skip 0 when no messages have
        // been seen yet (`last_seen_sequence_number == -1`).
        if sequence_number > self.next_expected_sequence_number() && sequence_number > 1 {
            if self.buffered_messages.contains_key(&sequence_number) {
                return Ok(Vec::new());
            }
            if self.buffered_messages.len() >= self.max_buffered_messages {
                return Err(Error::BufferFull);
            }
            self.buffered_messages.insert(sequence_number, message);
            return Ok(Vec::new());
        }

        let mut deliverable = Vec::with_capacity(1 + self.buffered_messages.len());
        deliverable.push(message);
        self.last_seen_sequence_number = sequence_number;

        // Drain the buffered messages that are now contiguous.
        while let Some(next) = self
            .buffered_messages
            .remove(&self.next_expected_sequence_number())
        {
            self.last_seen_sequence_number = self.next_expected_sequence_number();
            deliverable.push(next);
        }

        assert!(match self.buffered_messages.keys().next() {
            None => true,
            Some(&first) => first > self.next_expected_sequence_number(),
        });
        Ok(deliverable)
    }

    /// Returns all buffered messages in order, skipping any gaps. Empties the
    /// buffer and advances the cursor to the last returned sequence number.
    #[must_use]
    pub fn flush(&mut self) -> Vec<T> {
        let Some(&last_flushed) = self.buffered_messages.keys().next_back() else {
            return Vec::new();
        };
        let flushed: Vec<T> = std::mem::take(&mut self.buffered_messages)
            .into_values()
            .collect();
        self.last_seen_sequence_number = last_flushed;
        flushed
    }

    /// Advances `last_seen_sequence_number` to at least `sequence_number` when an
    /// out-of-band sequence-0 wake or a terminating control command bypasses
    /// `add_message()`.
    ///
    /// # Panics
    ///
    /// Panics if `sequence_number` is not valid, or if a buffered message would
    /// not stay strictly ahead of the new next expected sequence number.
    pub fn advance_last_seen_to(&mut self, sequence_number: i64) {
        assert!(Self::is_valid_sequence_number(sequence_number));
        let new_last_seen = self.last_seen_sequence_number.max(sequence_number);
        assert!(match self.buffered_messages.keys().next() {
            None => true,
            Some(&first) => first > new_last_seen + 1,
        });
        self.last_seen_sequence_number = new_last_seen;
    }

    /// Returns the highest sequence number delivered or advanced to, or -1.
    pub fn last_seen_sequence_number(&self) -> i64 {
        self.last_seen_sequence_number
    }

    /// Returns the number of buffered messages.
    pub fn buffered_message_count(&self) -> usize {
        self.buffered_messages.len()
    }

    fn next_expected_sequence_number(&self) -> i64 {
        self.last_seen_sequence_number + 1
    }
}
