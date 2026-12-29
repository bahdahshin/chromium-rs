// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/port.h` and
//! `port.cc`.
//!
//! A [`Port`] is a node in a route. Its owner works on it through a
//! [`SharedPort`], which is an `Arc<Mutex<Port>>`. The mutex is the port's lock:
//! the C++ `lock_` member and `PortLocker` are in `port_locker.cc`, which is not
//! in this crate.

use std::collections::{BTreeMap, BinaryHeap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use chromeos_ash_s1::ports_name::{NodeName, PortName, INVALID_NODE_NAME};
use chromeos_ash_s3::mojo_core::ports::user_data::UserData;

use crate::event::{Event, ScopedEvent, UserMessageEvent};
use crate::message_queue::{MessageQueue, INITIAL_SEQUENCE_NUM};

/// A port that is shared between the threads that use it.
pub type SharedPort = Arc<Mutex<Port>>;

/// `Port::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The port is not yet paired with a peer and is therefore unusable.
    Uninitialized,
    /// The port is publicly visible and can send and receive user messages.
    Receiving,
    /// The port has been taken out of the `Receiving` state, in preparation for
    /// proxying to a new destination.
    Buffering,
    /// The port forwards all user messages and most other events to its peer.
    Proxying,
    /// The port has been closed and is permanently unusable.
    Closed,
}

/// An event that waits for earlier control events of the same route. The heap
/// returns the event with the lowest control sequence number first.
struct SequencedEvent(ScopedEvent);

impl PartialEq for SequencedEvent {
    fn eq(&self, other: &Self) -> bool {
        self.0.control_sequence_num() == other.0.control_sequence_num()
    }
}

impl Eq for SequencedEvent {}

impl PartialOrd for SequencedEvent {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SequencedEvent {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .0
            .control_sequence_num()
            .cmp(&self.0.control_sequence_num())
    }
}

/// `mojo_legacy::core::ports::Port`.
pub struct Port {
    /// The current state of the port.
    pub state: State,
    /// The node and port to which events are routed FROM this port.
    pub peer_node_name: NodeName,
    pub peer_port_name: PortName,
    /// The node and port that currently send events TO this port. Events from
    /// other senders are not accepted.
    pub prev_node_name: NodeName,
    pub prev_port_name: PortName,
    /// Marks this port as pending a merge from `pending_merge_peer_node`. If
    /// that node is invalid, any sender is accepted.
    pub pending_merge_peer: bool,
    pub pending_merge_peer_node: NodeName,
    /// The next sequence number to send for control events.
    pub next_control_sequence_num_to_send: u64,
    pub next_control_sequence_num_to_receive: u64,
    /// The next sequence number for outgoing user message events.
    pub next_sequence_num_to_send: u64,
    /// The largest acknowledged user message event sequence number.
    pub last_sequence_num_acknowledged: u64,
    /// The interval for acknowledge requests. Zero means no requests are sent.
    pub sequence_num_acknowledge_interval: u64,
    /// The sequence number of the last message this port should expect.
    pub last_sequence_num_to_receive: u64,
    /// The sequence number for which this port sends an acknowledgement.
    pub sequence_num_to_acknowledge: u64,
    /// The incoming user messages of this port.
    pub message_queue: MessageQueue,
    /// Control messages that wait while the port is in the `Buffering` state.
    pub control_message_queue: VecDeque<(NodeName, ScopedEvent)>,
    /// An event that is sent when this proxying port is removed.
    pub send_on_proxy_removal: Option<(NodeName, ScopedEvent)>,
    /// Arbitrary data that is attached to the port.
    pub user_data: Option<Arc<dyn UserData>>,
    /// Set when no new user messages are routed to this proxy.
    pub remove_proxy_on_last_message: bool,
    /// Set when the nearest receiving port of the route has been closed.
    pub peer_closed: bool,
    /// Set when the peer was lost unexpectedly, so `last_sequence_num_to_receive`
    /// cannot be known.
    pub peer_lost_unexpectedly: bool,
    /// The events of each (node, port) pair that wait for their turn.
    control_event_queues: BTreeMap<(NodeName, PortName), BinaryHeap<SequencedEvent>>,
}

impl Port {
    /// `Port(next_sequence_num_to_send, next_sequence_num_to_receive)`.
    pub fn new(next_sequence_num_to_send: u64, next_sequence_num_to_receive: u64) -> Self {
        Self {
            state: State::Uninitialized,
            peer_node_name: NodeName::default(),
            peer_port_name: PortName::default(),
            prev_node_name: NodeName::default(),
            prev_port_name: PortName::default(),
            pending_merge_peer: false,
            pending_merge_peer_node: INVALID_NODE_NAME,
            next_control_sequence_num_to_send: INITIAL_SEQUENCE_NUM,
            next_control_sequence_num_to_receive: INITIAL_SEQUENCE_NUM,
            next_sequence_num_to_send,
            // `next_sequence_num_to_send - 1` is unsigned in C++, so zero wraps.
            last_sequence_num_acknowledged: next_sequence_num_to_send.wrapping_sub(1),
            sequence_num_acknowledge_interval: 0,
            last_sequence_num_to_receive: 0,
            sequence_num_to_acknowledge: 0,
            message_queue: MessageQueue::with_next_sequence_num(next_sequence_num_to_receive),
            control_message_queue: VecDeque::new(),
            send_on_proxy_removal: None,
            user_data: None,
            remove_proxy_on_last_message: false,
            peer_closed: false,
            peer_lost_unexpectedly: false,
            control_event_queues: BTreeMap::new(),
        }
    }

    /// `IsNextEvent()`: true if `event` is the next control event that this port
    /// must handle, from the sender `from_node`.
    pub fn is_next_event(&self, from_node: NodeName, event: &Event) -> bool {
        if from_node != self.prev_node_name {
            return false;
        }
        if event.from_port() != self.prev_port_name {
            return false;
        }
        debug_assert!(event.control_sequence_num() >= self.next_control_sequence_num_to_receive);
        event.control_sequence_num() == self.next_control_sequence_num_to_receive
    }

    /// `NextEvent()`: takes the next buffered event, if it is the next one in
    /// sequence. Returns the sender and the event, or `None` if none is ready.
    pub fn next_event(&mut self) -> Option<(NodeName, ScopedEvent)> {
        let key = (self.prev_node_name, self.prev_port_name);
        let queue = self.control_event_queues.get_mut(&key)?;
        if queue.peek()?.0.control_sequence_num() != self.next_control_sequence_num_to_receive {
            return None;
        }
        let entry = queue.pop()?;
        let now_empty = queue.is_empty();
        if now_empty {
            // The queue is removed after its last element, as in C++.
            self.control_event_queues.remove(&key);
        }
        Some((self.prev_node_name, entry.0))
    }

    /// `BufferEvent()`: keeps `event` from `from_node` until it can be handled.
    pub fn buffer_event(&mut self, from_node: NodeName, event: ScopedEvent) {
        debug_assert!(!self.is_next_event(from_node, &event));
        let key = (from_node, event.from_port());
        self.control_event_queues
            .entry(key)
            .or_default()
            .push(SequencedEvent(event));
    }

    /// `TakePendingMessages()`: appends all user messages that wait in the
    /// buffered events to `messages`, and drops the other buffered events.
    pub fn take_pending_messages(&mut self, messages: &mut Vec<Box<UserMessageEvent>>) {
        for (_, heap) in std::mem::take(&mut self.control_event_queues) {
            for entry in heap.into_vec() {
                if let Event::UserMessage(message) = *entry.0 {
                    messages.push(Box::new(message));
                }
            }
        }
    }
}

/// `Port::AssertLockAcquired()`. The C++ check is compiled only with `DCHECK`s
/// on, and it asserts that the port's lock is held. Here the lock is the mutex
/// of the [`SharedPort`]. The caller passes the guard of that mutex, and a guard
/// exists only while the mutex is locked, so the check holds by construction.
/// The function cannot test the lock itself, since a guard does not tell which
/// mutex it came from.
pub fn assert_lock_acquired(_guard: &MutexGuard<'_, Port>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{EventType, PortAcceptedEvent};

    fn accepted(control_sequence_num: u64, from_port: PortName) -> ScopedEvent {
        Box::new(Event::PortAccepted(PortAcceptedEvent::new(
            PortName::new(1, 1),
            from_port,
            control_sequence_num,
        )))
    }

    #[test]
    fn new_port_is_uninitialized_with_wrapped_ack_number() {
        let port = Port::new(0, 1);
        assert_eq!(port.state, State::Uninitialized);
        assert_eq!(port.last_sequence_num_acknowledged, u64::MAX);
        assert_eq!(port.next_control_sequence_num_to_send, INITIAL_SEQUENCE_NUM);
        assert_eq!(port.message_queue.next_sequence_num(), 1);
        assert!(port.send_on_proxy_removal.is_none());
    }

    #[test]
    fn buffered_events_come_out_in_order() {
        let mut port = Port::new(1, 1);
        let from_node = NodeName::new(4, 5);
        let from_port = PortName::new(6, 7);
        port.prev_node_name = from_node;
        port.prev_port_name = from_port;
        // Events 3 and 2 arrive before event 1, so they wait.
        port.buffer_event(from_node, accepted(3, from_port));
        port.buffer_event(from_node, accepted(2, from_port));
        assert!(port.next_event().is_none());
        port.next_control_sequence_num_to_receive = 2;
        let (node, second) = port.next_event().expect("event 2");
        assert_eq!(node, from_node);
        assert_eq!(second.control_sequence_num(), 2);
        port.next_control_sequence_num_to_receive = 3;
        let (_, third) = port.next_event().expect("event 3");
        assert_eq!(third.event_type(), EventType::PortAccepted);
        assert!(port.next_event().is_none());
    }

    #[test]
    fn is_next_event_checks_sender_and_sequence() {
        let mut port = Port::new(1, 1);
        let node = NodeName::new(1, 1);
        let from_port = PortName::new(2, 2);
        port.prev_node_name = node;
        port.prev_port_name = from_port;
        let event = Event::PortAccepted(PortAcceptedEvent::new(PortName::new(3, 3), from_port, 1));
        assert!(port.is_next_event(node, &event));
        assert!(!port.is_next_event(NodeName::new(9, 9), &event));
    }

    #[test]
    #[allow(clippy::arc_with_non_send_sync)]
    fn assert_lock_acquired_takes_the_guard_of_the_port() {
        let shared: SharedPort = Arc::new(Mutex::new(Port::new(1, 1)));
        let guard = shared.lock().expect("port lock");
        assert_lock_acquired(&guard);
        assert_eq!(guard.state, State::Uninitialized);
    }

    #[test]
    fn take_pending_messages_keeps_only_user_messages() {
        let mut port = Port::new(1, 1);
        let node = NodeName::new(1, 1);
        let from_port = PortName::new(2, 2);
        port.buffer_event(node, accepted(5, from_port));
        let mut messages = Vec::new();
        port.take_pending_messages(&mut messages);
        assert!(messages.is_empty());
        port.buffer_event(node, Box::new(Event::UserMessage(UserMessageEvent::new(0))));
        port.take_pending_messages(&mut messages);
        assert_eq!(messages.len(), 1);
    }
}
