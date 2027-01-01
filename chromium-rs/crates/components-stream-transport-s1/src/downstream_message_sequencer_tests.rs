// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/downstream_message_sequencer_unittest.cc`.

use crate::downstream_message_sequencer::{
    DownstreamMessageSequencer, Error, SequencedDownstreamMessage,
};

/// Stands in for `browser_actuator::ActuatorDownstreamMessage`. `tag` stands
/// for the typed payloads of the proto: `0` is an empty message.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TestMessage {
    sequence_number: i64,
    tag: u32,
}

impl SequencedDownstreamMessage for TestMessage {
    fn sequence_number(&self) -> i64 {
        self.sequence_number
    }
}

fn make_message(sequence_number: i64) -> TestMessage {
    TestMessage {
        sequence_number,
        tag: 0,
    }
}

fn tagged_message(sequence_number: i64, tag: u32) -> TestMessage {
    TestMessage {
        sequence_number,
        tag,
    }
}

fn sequence_numbers(messages: &[TestMessage]) -> Vec<i64> {
    messages.iter().map(|m| m.sequence_number).collect()
}

fn add_and_get_delivered(
    sequencer: &mut DownstreamMessageSequencer<TestMessage>,
    sequence_number: i64,
) -> Result<Vec<i64>, Error> {
    sequencer
        .add_message(make_message(sequence_number))
        .map(|messages| sequence_numbers(&messages))
}

#[test]
fn starts_empty() {
    let sequencer = DownstreamMessageSequencer::<TestMessage>::default();
    assert_eq!(sequencer.last_seen_sequence_number(), -1);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn delivers_in_order_messages() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![2]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 3), Ok(vec![3]));
    assert_eq!(sequencer.last_seen_sequence_number(), 3);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn preserves_message_contents() {
    let mut sequencer = DownstreamMessageSequencer::default();
    let message = tagged_message(1, 7);
    assert_eq!(sequencer.add_message(message.clone()), Ok(vec![message]));
}

#[test]
fn buffers_early_message_until_gap_fills() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    // 3 is early: held, and the cursor does not move past the gap.
    assert_eq!(add_and_get_delivered(&mut sequencer, 3), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), 1);
    assert_eq!(sequencer.buffered_message_count(), 1);
    // 2 fills the gap and releases 3.
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![2, 3]));
    assert_eq!(sequencer.last_seen_sequence_number(), 3);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn buffers_when_first_message_is_missing() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), -1);
    assert_eq!(sequencer.buffered_message_count(), 1);
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1, 2]));
}

#[test]
fn fills_multiple_gaps_in_order() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 5), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 3), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.buffered_message_count(), 3);
    // 1 releases 2 and 3, but 5 waits behind the missing 4.
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1, 2, 3]));
    assert_eq!(sequencer.last_seen_sequence_number(), 3);
    assert_eq!(sequencer.buffered_message_count(), 1);
    assert_eq!(add_and_get_delivered(&mut sequencer, 4), Ok(vec![4, 5]));
    assert_eq!(sequencer.last_seen_sequence_number(), 5);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn trailing_gap_holds_messages_without_error() {
    let mut sequencer = DownstreamMessageSequencer::default();
    for i in 1..=3 {
        assert_eq!(
            add_and_get_delivered(&mut sequencer, i),
            Ok(vec![i]),
            "i={i}"
        );
    }
    // 4 is lost; 5 and 6 are the last messages.
    assert_eq!(add_and_get_delivered(&mut sequencer, 5), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 6), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), 3);
    assert_eq!(sequencer.buffered_message_count(), 2);
}

#[test]
fn drops_duplicate_at_or_below_cursor() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![2]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), 2);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn drops_duplicate_buffered_message() {
    let mut sequencer = DownstreamMessageSequencer::default();
    let first = tagged_message(2, 7);
    assert_eq!(sequencer.add_message(first.clone()), Ok(vec![]));
    // A retransmission of 2 does not replace the original.
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.buffered_message_count(), 1);
    assert_eq!(
        sequencer.add_message(make_message(1)),
        Ok(vec![make_message(1), first])
    );
}

#[test]
fn delivers_zero_sequence_number_once_before_stream_messages() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![0]));
    assert_eq!(sequencer.last_seen_sequence_number(), 0);
    assert_eq!(sequencer.buffered_message_count(), 0);
    // Duplicate 0 is dropped without error while cursor is still 0.
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), 0);
    // Subsequent stream messages start at 1 and advance the cursor normally.
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(sequencer.last_seen_sequence_number(), 1);
}

#[test]
fn delivers_zero_sequence_number_without_draining_buffered_messages() {
    let mut sequencer = DownstreamMessageSequencer::default();
    // Message 2 arrives before 0 and 1.
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.buffered_message_count(), 1);
    // Message 0 is delivered immediately without advancing the cursor or
    // draining message 2 (which is still waiting for message 1).
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![0]));
    assert_eq!(sequencer.last_seen_sequence_number(), 0);
    assert_eq!(sequencer.buffered_message_count(), 1);
    // Message 1 fills the gap and drains message 2.
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1, 2]));
    assert_eq!(sequencer.last_seen_sequence_number(), 2);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn drops_late_zero_sequence_number_after_cursor_advances() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(sequencer.last_seen_sequence_number(), 1);
    // A late FCM wake retry with sequence_number == 0 is dropped as a duplicate
    // rather than rejected as an invalid sequence number.
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), 1);
}

#[test]
fn drops_late_zero_sequence_number_after_flush_from_initial_cursor() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.flush(), vec![make_message(2)]);
    assert_eq!(sequencer.last_seen_sequence_number(), 2);
    // Even though sequence 0 was never seen prior to `flush()`, advancing the
    // cursor past 0 causes a late sequence 0 to be dropped as a duplicate.
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![]));
    assert_eq!(sequencer.last_seen_sequence_number(), 2);
}

#[test]
fn rejects_invalid_sequence_number() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(
        sequencer.add_message(make_message(-1)),
        Err(Error::InvalidSequenceNumber)
    );
    assert_eq!(
        sequencer.add_message(make_message(i64::MIN)),
        Err(Error::InvalidSequenceNumber)
    );
    assert_eq!(
        sequencer.add_message(make_message(i64::MAX)),
        Err(Error::InvalidSequenceNumber)
    );
    assert_eq!(sequencer.last_seen_sequence_number(), -1);
    assert_eq!(sequencer.buffered_message_count(), 0);
    // Negative sequence numbers are still rejected as invalid rather than
    // dropped as duplicates after the cursor advances.
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(
        sequencer.add_message(make_message(-1)),
        Err(Error::InvalidSequenceNumber)
    );
    assert_eq!(sequencer.last_seen_sequence_number(), 1);
}

#[test]
fn rejects_early_message_when_buffer_full() {
    let mut sequencer = DownstreamMessageSequencer::new(2);
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 3), Ok(vec![]));
    // The incoming message is discarded; the buffer keeps what it had.
    assert_eq!(
        sequencer.add_message(make_message(4)),
        Err(Error::BufferFull)
    );
    assert_eq!(sequencer.buffered_message_count(), 2);
    assert_eq!(sequencer.last_seen_sequence_number(), -1);
    // An out-of-band wake message (sequence 0) is still delivered immediately
    // while the reorder buffer is full, advancing the cursor to 0, and a
    // duplicate 0 is dropped without reporting `Error::BufferFull`.
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![0]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![]));
    assert_eq!(sequencer.buffered_message_count(), 2);
    assert_eq!(sequencer.last_seen_sequence_number(), 0);
    // The next expected message is still accepted while the buffer is full,
    // and drains it. The rejected 4 must be replayed.
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1, 2, 3]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 4), Ok(vec![4]));
}

#[test]
fn drops_duplicate_of_buffered_message_when_full() {
    let mut sequencer = DownstreamMessageSequencer::new(1);
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    // A duplicate of a buffered message is dropped, not reported as overflow.
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.buffered_message_count(), 1);
}

#[test]
fn zero_capacity_rejects_every_early_message() {
    let mut sequencer = DownstreamMessageSequencer::new(0);
    assert_eq!(
        sequencer.add_message(make_message(2)),
        Err(Error::BufferFull)
    );
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![2]));
}

#[test]
fn flush_with_empty_buffer() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(sequencer.flush(), Vec::new());
    assert_eq!(sequencer.last_seen_sequence_number(), -1);
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    assert_eq!(sequencer.flush(), Vec::new());
    assert_eq!(sequencer.last_seen_sequence_number(), 1);
}

#[test]
fn flush_skips_gaps_and_advances_cursor() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1]));
    let message_6 = tagged_message(6, 7);
    assert_eq!(sequencer.add_message(message_6.clone()), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 3), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 4), Ok(vec![]));
    assert_eq!(
        sequencer.flush(),
        vec![make_message(3), make_message(4), message_6]
    );
    assert_eq!(sequencer.last_seen_sequence_number(), 6);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn is_valid_sequence_number() {
    type S = DownstreamMessageSequencer<TestMessage>;
    assert!(!S::is_valid_sequence_number(i64::MIN));
    assert!(!S::is_valid_sequence_number(-1));
    assert!(S::is_valid_sequence_number(0));
    assert!(S::is_valid_sequence_number(1));
    assert!(S::is_valid_sequence_number(i64::MAX - 1));
    assert!(!S::is_valid_sequence_number(i64::MAX));
}

#[test]
fn advance_last_seen_to() {
    let mut sequencer = DownstreamMessageSequencer::default();
    assert_eq!(sequencer.last_seen_sequence_number(), -1);
    sequencer.advance_last_seen_to(0);
    assert_eq!(sequencer.last_seen_sequence_number(), 0);
    sequencer.advance_last_seen_to(5);
    assert_eq!(sequencer.last_seen_sequence_number(), 5);
    // Passing a smaller sequence number preserves monotonicity.
    sequencer.advance_last_seen_to(3);
    assert_eq!(sequencer.last_seen_sequence_number(), 5);
    // Sequence numbers at or below the advanced cursor are dropped as duplicates,
    // while `sequence_number + 1` is delivered immediately without buffering.
    assert_eq!(add_and_get_delivered(&mut sequencer, 5), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 6), Ok(vec![6]));
    assert_eq!(sequencer.last_seen_sequence_number(), 6);
    assert_eq!(sequencer.buffered_message_count(), 0);
}

#[test]
fn advance_last_seen_to_zero_permits_buffered_messages_above_next_expected() {
    let mut sequencer = DownstreamMessageSequencer::default();
    // Buffer an out-of-order message at sequence 2 while `last_seen == -1`.
    assert_eq!(add_and_get_delivered(&mut sequencer, 2), Ok(vec![]));
    assert_eq!(sequencer.buffered_message_count(), 1);
    // Advancing `last_seen` to 0 leaves `next_expected == 1 < 2`, preserving the
    // reorder buffer invariant.
    sequencer.advance_last_seen_to(0);
    assert_eq!(sequencer.last_seen_sequence_number(), 0);
    assert_eq!(sequencer.buffered_message_count(), 1);
    // Sequence 0 is now dropped as a duplicate, and sequence 1 drains {1, 2}.
    assert_eq!(add_and_get_delivered(&mut sequencer, 0), Ok(vec![]));
    assert_eq!(add_and_get_delivered(&mut sequencer, 1), Ok(vec![1, 2]));
    assert_eq!(sequencer.last_seen_sequence_number(), 2);
    assert_eq!(sequencer.buffered_message_count(), 0);
}
