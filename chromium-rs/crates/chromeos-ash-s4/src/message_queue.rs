// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/message_queue.h`
//! and `message_queue.cc`.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use chromeos_ash_s3::mojo_core::ports::message_filter::MessageFilter;

use crate::event::UserMessageEvent;

/// `kInitialSequenceNum`.
pub const INITIAL_SEQUENCE_NUM: u64 = 1;
/// `kInvalidSequenceNum`.
pub const INVALID_SEQUENCE_NUM: u64 = u64::MAX;

/// A user message in the heap of a [`MessageQueue`] or a port. The heap
/// returns the message with the lowest sequence number first, which is the
/// C++ `operator<` (`a->sequence_num() > b->sequence_num()`) on the max-heap.
pub struct SequencedMessage(pub Box<UserMessageEvent>);

impl PartialEq for SequencedMessage {
    fn eq(&self, other: &Self) -> bool {
        self.0.sequence_num() == other.0.sequence_num()
    }
}

impl Eq for SequencedMessage {}

impl PartialOrd for SequencedMessage {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SequencedMessage {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.sequence_num().cmp(&self.0.sequence_num())
    }
}

/// An incoming message queue for a port. `MessageQueue` keeps track of the
/// highest known sequence number and can indicate whether the next sequential
/// message is available. Thus the queue enforces message ordering for the
/// consumer without enforcing it for the producer (see [`Self::accept_message`]).
pub struct MessageQueue {
    heap: BinaryHeap<SequencedMessage>,
    next_sequence_num: u64,
    signalable: bool,
    total_queued_bytes: usize,
}

impl Default for MessageQueue {
    fn default() -> Self {
        Self::with_next_sequence_num(INITIAL_SEQUENCE_NUM)
    }
}

impl MessageQueue {
    /// `MessageQueue(uint64_t next_sequence_num)`. The queue waits for a message
    /// with sequence number `next_sequence_num`.
    pub fn with_next_sequence_num(next_sequence_num: u64) -> Self {
        Self {
            heap: BinaryHeap::new(),
            next_sequence_num,
            signalable: true,
            total_queued_bytes: 0,
        }
    }

    /// `set_signalable()`.
    pub fn set_signalable(&mut self, value: bool) {
        self.signalable = value;
    }

    /// `next_sequence_num()`.
    pub fn next_sequence_num(&self) -> u64 {
        self.next_sequence_num
    }

    /// `HasNextMessage()`.
    pub fn has_next_message(&self) -> bool {
        self.heap
            .peek()
            .is_some_and(|top| top.0.sequence_num() == self.next_sequence_num)
    }

    /// `GetNextMessage()`: takes the next message. If `filter` is given, the
    /// message is only taken if the filter matches it. Returns `None` if there
    /// is no such message. The caller calls [`Self::message_processed`] when it
    /// has processed the message.
    pub fn get_next_message(
        &mut self,
        filter: Option<&dyn MessageFilter<Message = UserMessageEvent>>,
    ) -> Option<Box<UserMessageEvent>> {
        if !self.has_next_message() {
            return None;
        }
        let top = self.heap.peek()?;
        if let Some(filter) = filter {
            if !filter.matches(&top.0) {
                return None;
            }
        }
        let message = self.heap.pop()?.0;
        self.total_queued_bytes = self
            .total_queued_bytes
            .wrapping_sub(message.get_size_if_serialized());

        // The capacity of the heap is kept in check, so that a large batch of
        // incoming messages does not keep memory in use. The interval is
        // arbitrary, as in the C++ code.
        const HEAP_MINIMUM_SHRINK_SIZE: usize = 16;
        const HEAP_SHRINK_INTERVAL: usize = 512;
        let len = self.heap.len();
        if len > HEAP_MINIMUM_SHRINK_SIZE && len.is_multiple_of(HEAP_SHRINK_INTERVAL) {
            self.heap.shrink_to_fit();
        }
        Some(message)
    }

    /// `MessageProcessed()`: marks the message from [`Self::get_next_message`] as
    /// processed.
    pub fn message_processed(&mut self) {
        self.next_sequence_num = self.next_sequence_num.wrapping_add(1);
    }

    /// `AcceptMessage()`: takes ownership of `message`. Messages are ordered, so
    /// while the message is queued, the queue may still wait for an earlier
    /// message before any message can be returned by [`Self::get_next_message`].
    ///
    /// Returns `has_next_message`. It is true only when the next expected
    /// message has just arrived, and it is false when the queue is not
    /// signalable. Sequence number roll-over is not handled, as in the C++ code.
    pub fn accept_message(&mut self, message: Box<UserMessageEvent>) -> bool {
        self.total_queued_bytes = self
            .total_queued_bytes
            .wrapping_add(message.get_size_if_serialized());
        self.heap.push(SequencedMessage(message));
        if !self.signalable {
            false
        } else {
            self.has_next_message()
        }
    }

    /// `TakeAllMessages()`: takes all messages from this queue. The messages are
    /// returned in heap order, which the C++ code does not specify either.
    pub fn take_all_messages(&mut self) -> Vec<Box<UserMessageEvent>> {
        self.total_queued_bytes = 0;
        std::mem::take(&mut self.heap)
            .into_vec()
            .into_iter()
            .map(|message| message.0)
            .collect()
    }

    /// `queued_message_count()`: the number of messages queued here, whether or
    /// not the next expected one has arrived.
    pub fn queued_message_count(&self) -> usize {
        self.heap.len()
    }

    /// `queued_num_bytes()`: the total size of the queued messages.
    pub fn queued_num_bytes(&self) -> usize {
        self.total_queued_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::UserMessageEvent;

    fn message(sequence_num: u64) -> Box<UserMessageEvent> {
        let mut message = UserMessageEvent::new(0);
        message.set_sequence_num(sequence_num);
        Box::new(message)
    }

    #[test]
    fn messages_come_out_in_sequence_order() {
        let mut queue = MessageQueue::default();
        assert_eq!(queue.next_sequence_num(), INITIAL_SEQUENCE_NUM);
        assert!(!queue.accept_message(message(3)));
        assert!(!queue.has_next_message());
        assert!(queue.accept_message(message(1)));
        assert!(queue.has_next_message());
        let first = queue.get_next_message(None).expect("message 1");
        assert_eq!(first.sequence_num(), 1);
        queue.message_processed();
        assert!(!queue.has_next_message());
        assert!(queue.accept_message(message(2)));
        let second = queue.get_next_message(None).expect("message 2");
        assert_eq!(second.sequence_num(), 2);
        queue.message_processed();
        let third = queue.get_next_message(None).expect("message 3");
        assert_eq!(third.sequence_num(), 3);
        queue.message_processed();
        assert!(queue.get_next_message(None).is_none());
        assert_eq!(queue.next_sequence_num(), 4);
    }

    #[test]
    fn not_signalable_queue_never_reports_next_message() {
        let mut queue = MessageQueue::default();
        queue.set_signalable(false);
        assert!(!queue.accept_message(message(1)));
        assert!(queue.has_next_message());
        assert_eq!(queue.queued_message_count(), 1);
    }

    #[test]
    fn take_all_messages_empties_the_queue() {
        let mut queue = MessageQueue::with_next_sequence_num(5);
        queue.accept_message(message(7));
        queue.accept_message(message(6));
        assert_eq!(queue.queued_message_count(), 2);
        let taken = queue.take_all_messages();
        assert_eq!(taken.len(), 2);
        assert_eq!(queue.queued_message_count(), 0);
        assert_eq!(queue.queued_num_bytes(), 0);
    }
}
