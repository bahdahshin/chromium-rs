// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `message_pipe_dispatcher.h` and `message_pipe_dispatcher.cc`.
//!
//! A message pipe dispatcher is one end of a message pipe. It sends and reads
//! messages on its port, reports the signals of the handle, keeps the quotas,
//! and handles transit and serialization.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::bytes::{Reader, Writer};

use crate::dispatcher::{Dispatcher, DispatcherType};
use crate::handle_signals_state::HandleSignalsState;
use crate::ports::*;
use crate::types::*;

/// The size of the serialized state: a `u64` pipe id, an `int8` endpoint and
/// seven bytes of padding. The C++ struct is `#pragma pack(1)` and 8-byte
/// aligned, so it is 16 bytes.
pub const SERIALIZED_STATE_SIZE: usize = 16;

/// What `StartSerialize` reports: the byte count, the port count and the
/// handle count. A message pipe always uses one port and no handles.
pub const SERIALIZE_NUM_PORTS: u32 = 1;
pub const SERIALIZE_NUM_HANDLES: u32 = 0;

/// The state that `signal_lock_` guards in C++.
struct PipeState<H: NodeHost> {
    /// The satisfied signals seen at the last check. Kept to notice peer
    /// closure once, when it first happens.
    last_known_satisfied_signals: MojoHandleSignals,
    /// Set once the port has been sent. The dispatcher no longer owns it.
    port_transferred: bool,
    watchers: H::Watchers,
    receive_queue_length_limit: Option<u64>,
    receive_queue_memory_size_limit: Option<u64>,
    unread_message_count_limit: Option<u64>,
}

/// One end of a message pipe.
pub struct MessagePipeDispatcher<H: NodeHost> {
    /// The node is shared, so it is an `Arc`. The C++ raw pointer is not
    /// wrapped in `raw_ptr<>` here, as it was not in C++.
    node: Arc<H>,
    port: PortRef,
    pipe_id: u64,
    endpoint: i32,
    signal_state: Mutex<PipeState<H>>,
    /// Set between `begin_transit` and `complete_transit_and_close` or
    /// `cancel_transit`. It is not the same as `port_transferred`. The C++
    /// code reads it without the lock, so it is atomic here too.
    in_transit: AtomicBool,
    port_closed: AtomicBool,
}

/// Forwards port status changes to the dispatcher. It holds the dispatcher
/// alive while the node holds the observer, as the C++ thunk does.
struct PortObserverThunk<H: NodeHost>(Arc<MessagePipeDispatcher<H>>);

impl<H: NodeHost> PortObserver for PortObserverThunk<H> {
    fn on_port_status_changed(&self) {
        self.0.on_port_status_changed();
    }
}

fn lock_state<H: NodeHost>(state: &Mutex<PipeState<H>>) -> MutexGuard<'_, PipeState<H>> {
    // A poisoned lock still holds valid data here, so take the guard anyway.
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<H: NodeHost> MessagePipeDispatcher<H> {
    /// Makes a dispatcher for `port` and sets itself as the port observer.
    ///
    /// The C++ constructor also takes `connected`, but does not use it.
    pub fn new(node: Arc<H>, port: PortRef, pipe_id: u64, endpoint: i32) -> Arc<Self> {
        let watchers = node.new_watcher_set();
        let this = Arc::new(Self {
            node,
            port,
            pipe_id,
            endpoint,
            signal_state: Mutex::new(PipeState {
                last_known_satisfied_signals: MOJO_HANDLE_SIGNAL_NONE,
                port_transferred: false,
                watchers,
                receive_queue_length_limit: None,
                receive_queue_memory_size_limit: None,
                unread_message_count_limit: None,
            }),
            in_transit: AtomicBool::new(false),
            port_closed: AtomicBool::new(false),
        });
        this.node
            .set_port_observer(port, Some(Arc::new(PortObserverThunk(this.clone()))));
        this
    }

    /// Joins this pipe with `other`, so that the two ports become one pipe.
    /// Both dispatchers are closed, whatever the result. Returns true on
    /// success.
    pub fn fuse(&self, other: &Self) -> bool {
        self.node.set_port_observer(self.port, None);
        self.node.set_port_observer(other.port, None);

        let port0 = {
            let mut st = lock_state(&self.signal_state);
            self.port_closed.store(true, Ordering::SeqCst);
            st.watchers.notify_closed();
            self.port
        };
        let port1 = {
            let mut st = lock_state(&other.signal_state);
            other.port_closed.store(true, Ordering::SeqCst);
            st.watchers.notify_closed();
            other.port
        };

        // Both ports are closed by this call, even when the merge fails.
        self.node.merge_local_ports(port0, port1) == PORTS_OK
    }

    /// Closes the pipe. Returns `MOJO_RESULT_INVALID_ARGUMENT` if it is
    /// already closed or in transit.
    pub fn close(&self) -> MojoResult {
        let st = lock_state(&self.signal_state);
        self.close_no_lock(st).1
    }

    /// Sends a message. Returns `MOJO_RESULT_INVALID_ARGUMENT` if the pipe is
    /// closed or in transit. Returns `MOJO_RESULT_FAILED_PRECONDITION` if the
    /// peer is closed.
    pub fn write_message(&self, message: H::Message) -> MojoResult {
        if self.port_closed.load(Ordering::SeqCst) || self.in_transit.load(Ordering::SeqCst) {
            return MOJO_RESULT_INVALID_ARGUMENT;
        }

        let rv = self.node.send_user_message(self.port, message);
        if rv != PORTS_OK {
            if rv == ERROR_PORT_UNKNOWN
                || rv == ERROR_PORT_STATE_UNEXPECTED
                || rv == ERROR_PORT_CANNOT_SEND_PEER
            {
                return MOJO_RESULT_INVALID_ARGUMENT;
            } else if rv == ERROR_PORT_PEER_CLOSED {
                return MOJO_RESULT_FAILED_PRECONDITION;
            }
            // The C++ code calls NOTREACHED() here. This returns an internal
            // error instead of stopping the process.
            return MOJO_RESULT_INTERNAL;
        }

        // The unread message count quota may now be exceeded, so the watchers
        // must hear about the new state.
        let mut st = lock_state(&self.signal_state);
        let state = self.signals_no_lock(&mut st);
        st.watchers.notify_state(state);
        MOJO_RESULT_OK
    }

    /// Reads a message. Returns `Err(MOJO_RESULT_SHOULD_WAIT)` if there is
    /// none yet. Returns `Err(MOJO_RESULT_FAILED_PRECONDITION)` if the peer is
    /// closed and nothing is left to read. Returns
    /// `Err(MOJO_RESULT_INVALID_ARGUMENT)` if the pipe is closed or in transit.
    pub fn read_message(&self) -> Result<H::Message, MojoResult> {
        // A closed or transit pipe cannot be read.
        if self.port_closed.load(Ordering::SeqCst) || self.in_transit.load(Ordering::SeqCst) {
            return Err(MOJO_RESULT_INVALID_ARGUMENT);
        }

        let (rv, message) = self.node.get_message(self.port);
        if rv != PORTS_OK && rv != ERROR_PORT_PEER_CLOSED {
            if rv == ERROR_PORT_UNKNOWN || rv == ERROR_PORT_STATE_UNEXPECTED {
                return Err(MOJO_RESULT_INVALID_ARGUMENT);
            }
            // The C++ code calls NOTREACHED() here. See write_message.
            return Err(MOJO_RESULT_INTERNAL);
        }

        let Some(message) = message else {
            // No message was read. The C++ code DCHECKs that rv is then
            // ERROR_PORT_PEER_CLOSED, and this keeps the same result.
            if rv == PORTS_OK {
                return Err(MOJO_RESULT_SHOULD_WAIT);
            }
            return Err(MOJO_RESULT_FAILED_PRECONDITION);
        };

        // Reading the last message may change the state, so tell the watchers.
        let mut st = lock_state(&self.signal_state);
        let state = self.signals_no_lock(&mut st);
        st.watchers.notify_state(state);
        Ok(message)
    }

    /// Sets a quota. `MOJO_QUOTA_LIMIT_NONE` clears it. Returns
    /// `MOJO_RESULT_INVALID_ARGUMENT` for an unknown quota type.
    pub fn set_quota(&self, quota_type: MojoQuotaType, limit: u64) -> MojoResult {
        let mut new_ack_request_interval = None;
        {
            let mut st = lock_state(&self.signal_state);
            match quota_type {
                MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH => {
                    st.receive_queue_length_limit =
                        (limit != MOJO_QUOTA_LIMIT_NONE).then_some(limit);
                }
                MOJO_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE => {
                    st.receive_queue_memory_size_limit =
                        (limit != MOJO_QUOTA_LIMIT_NONE).then_some(limit);
                }
                MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT => {
                    if limit == MOJO_QUOTA_LIMIT_NONE {
                        st.unread_message_count_limit = None;
                        new_ack_request_interval = Some(0);
                    } else {
                        st.unread_message_count_limit = Some(limit);
                        // The acknowledge request interval is half the unread
                        // limit, rounded up. The ack round trip then has half
                        // the window to catch up. So a producer that sends at
                        // half the limit per round trip or slower never
                        // exceeds it, if the consumer keeps pace. `div_ceil`
                        // gives the same value as `(limit + 1) / 2` and cannot
                        // overflow.
                        new_ack_request_interval = Some(limit.div_ceil(2));
                    }
                }
                _ => return MOJO_RESULT_INVALID_ARGUMENT,
            }
        }

        // The C++ code does this outside the lock. Calling it under the lock
        // could re-enter this object when the peer is in the same process.
        if let Some(interval) = new_ack_request_interval {
            self.node
                .set_acknowledge_request_interval(self.port, interval);
        }
        MOJO_RESULT_OK
    }

    /// Returns the limit and the usage of a quota. An unset limit is
    /// `MOJO_QUOTA_LIMIT_NONE`. Returns `MOJO_RESULT_INVALID_ARGUMENT` for an
    /// unknown type, or if the port is unknown.
    pub fn query_quota(&self, quota_type: MojoQuotaType) -> Result<(u64, u64), MojoResult> {
        let st = lock_state(&self.signal_state);
        let Some(status) = self.node.get_status(self.port) else {
            // The C++ code CHECKs here that the pipe is in transit, transferred
            // or closed. That is not enforced here.
            return Err(MOJO_RESULT_INVALID_ARGUMENT);
        };
        match quota_type {
            MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH => Ok((
                st.receive_queue_length_limit
                    .unwrap_or(MOJO_QUOTA_LIMIT_NONE),
                status.queued_message_count as u64,
            )),
            MOJO_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE => Ok((
                st.receive_queue_memory_size_limit
                    .unwrap_or(MOJO_QUOTA_LIMIT_NONE),
                status.queued_num_bytes as u64,
            )),
            MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT => Ok((
                st.unread_message_count_limit
                    .unwrap_or(MOJO_QUOTA_LIMIT_NONE),
                status.unacknowledged_message_count as u64,
            )),
            _ => Err(MOJO_RESULT_INVALID_ARGUMENT),
        }
    }

    /// The signals of the handle now.
    pub fn get_handle_signals_state(&self) -> HandleSignalsState {
        let mut st = lock_state(&self.signal_state);
        self.signals_no_lock(&mut st)
    }

    /// Adds a watch. Returns `MOJO_RESULT_INVALID_ARGUMENT` if the pipe is
    /// closed or in transit.
    pub fn add_watcher_ref(&self, watcher: H::Watcher, context: usize) -> MojoResult {
        let mut st = lock_state(&self.signal_state);
        if self.port_closed.load(Ordering::SeqCst) || self.in_transit.load(Ordering::SeqCst) {
            return MOJO_RESULT_INVALID_ARGUMENT;
        }
        let state = self.signals_no_lock(&mut st);
        st.watchers.add(watcher, context, state)
    }

    /// Removes a watch. Returns `MOJO_RESULT_INVALID_ARGUMENT` if the pipe is
    /// closed or in transit.
    pub fn remove_watcher_ref(&self, watcher: &H::Watcher, context: usize) -> MojoResult {
        let mut st = lock_state(&self.signal_state);
        if self.port_closed.load(Ordering::SeqCst) || self.in_transit.load(Ordering::SeqCst) {
            return MOJO_RESULT_INVALID_ARGUMENT;
        }
        st.watchers.remove(watcher, context)
    }

    /// The sizes for serialization, as `(num_bytes, num_ports, num_handles)`.
    pub fn start_serialize(&self) -> (u32, u32, u32) {
        (
            SERIALIZED_STATE_SIZE as u32,
            SERIALIZE_NUM_PORTS,
            SERIALIZE_NUM_HANDLES,
        )
    }

    /// Writes the serialized state into `destination`, which must hold
    /// `SERIALIZED_STATE_SIZE` bytes. Returns the port name for the single
    /// port slot. Returns `None` if `destination` is too short. The C++ code
    /// does not check this and relies on the caller's sizes.
    pub fn end_serialize(&self, destination: &mut [u8]) -> Option<PortName> {
        let mut writer = Writer::default();
        writer.u64_le(self.pipe_id);
        // `as i8` keeps the low eight bits, as `static_cast<int8_t>` does.
        writer.u8(self.endpoint as i8 as u8);
        writer.write(&[0u8; 7]);
        let bytes = writer.as_slice();
        let out = destination.get_mut(..bytes.len())?;
        out.copy_from_slice(bytes);
        Some(self.port)
    }

    /// Makes a dispatcher from serialized data. `ports` must hold one name,
    /// and `num_handles` must be zero. Returns `None` if the data is the wrong
    /// size, or if the port is unknown to the node.
    pub fn deserialize(
        node: &Arc<H>,
        data: &[u8],
        ports: &[PortName],
        num_handles: usize,
    ) -> Option<Arc<Self>> {
        if ports.len() != 1 || num_handles != 0 || data.len() != SERIALIZED_STATE_SIZE {
            return None;
        }
        let mut reader = Reader::new(data);
        let pipe_id = reader.u64_le()?;
        // The endpoint is an int8 in the data, and it is widened to an int.
        let endpoint = i32::from(reader.u8()? as i8);

        let name = ports.first()?;
        let port = node.get_port(*name)?;
        node.get_status(port)?;

        Some(Self::new(node.clone(), port, pipe_id, endpoint))
    }

    /// The signals of the handle. The caller holds `signal_lock_`. It also
    /// updates `last_known_satisfied_signals`.
    fn signals_no_lock(&self, st: &mut PipeState<H>) -> HandleSignalsState {
        let mut rv = HandleSignalsState::default();

        let Some(status) = self.node.get_status(self.port) else {
            // The C++ code CHECKs that the pipe is in transit, transferred or
            // closed, and then returns an empty state. Only the empty state is
            // kept here.
            return HandleSignalsState::default();
        };

        if status.has_messages {
            rv.satisfied_signals |= MOJO_HANDLE_SIGNAL_READABLE;
            rv.satisfiable_signals |= MOJO_HANDLE_SIGNAL_READABLE;
        }
        if status.receiving_messages {
            rv.satisfiable_signals |= MOJO_HANDLE_SIGNAL_READABLE;
        }
        if !status.peer_closed {
            rv.satisfied_signals |= MOJO_HANDLE_SIGNAL_WRITABLE;
            rv.satisfiable_signals |= MOJO_HANDLE_SIGNAL_WRITABLE;
            rv.satisfiable_signals |= MOJO_HANDLE_SIGNAL_READABLE;
            rv.satisfiable_signals |= MOJO_HANDLE_SIGNAL_PEER_REMOTE;
            if status.peer_remote {
                rv.satisfied_signals |= MOJO_HANDLE_SIGNAL_PEER_REMOTE;
            }
        } else {
            rv.satisfied_signals |= MOJO_HANDLE_SIGNAL_PEER_CLOSED;
        }

        // The C++ code tests the three limits in an else-if chain. Each test
        // sets the same bit, so an OR of the three tests gives the same result.
        let over = |limit: Option<u64>, value: usize| limit.is_some_and(|l| (value as u64) > l);
        if over(st.receive_queue_length_limit, status.queued_message_count)
            || over(st.receive_queue_memory_size_limit, status.queued_num_bytes)
            || over(
                st.unread_message_count_limit,
                status.unacknowledged_message_count,
            )
        {
            rv.satisfied_signals |= MOJO_HANDLE_SIGNAL_QUOTA_EXCEEDED;
        }

        rv.satisfiable_signals |=
            MOJO_HANDLE_SIGNAL_PEER_CLOSED | MOJO_HANDLE_SIGNAL_QUOTA_EXCEEDED;

        // The C++ code also logs a trace event when the peer closes for the
        // first time. Tracing is not ported.
        st.last_known_satisfied_signals = rv.satisfied_signals;
        rv
    }

    /// Closes the pipe. The caller holds `signal_lock_` through `st`. The lock
    /// is released while the port is closed, and taken again before return.
    fn close_no_lock<'a>(
        &'a self,
        mut st: MutexGuard<'a, PipeState<H>>,
    ) -> (MutexGuard<'a, PipeState<H>>, MojoResult) {
        if self.port_closed.load(Ordering::SeqCst) || self.in_transit.load(Ordering::SeqCst) {
            return (st, MOJO_RESULT_INVALID_ARGUMENT);
        }

        self.port_closed.store(true, Ordering::SeqCst);
        st.watchers.notify_closed();

        if !st.port_transferred {
            // Unlock while the port closes. Closing can call back into this
            // object through the observer, and that would deadlock on the lock.
            drop(st);
            self.node.close_port(self.port);
            st = lock_state(&self.signal_state);
        }

        (st, MOJO_RESULT_OK)
    }

    fn on_port_status_changed(&self) {
        let mut st = lock_state(&self.signal_state);

        // The observer is removed as soon as the port is sent. An event that
        // was already on its way can still arrive, and it is ignored here.
        if st.port_transferred {
            return;
        }

        let state = self.signals_no_lock(&mut st);
        st.watchers.notify_state(state);
    }
}

impl<H: NodeHost> Dispatcher for MessagePipeDispatcher<H> {
    fn get_type(&self) -> DispatcherType {
        DispatcherType::MessagePipe
    }

    fn begin_transit(&self) -> bool {
        let _guard = lock_state(&self.signal_state);
        if self.in_transit.load(Ordering::SeqCst) || self.port_closed.load(Ordering::SeqCst) {
            return false;
        }
        self.in_transit.store(true, Ordering::SeqCst);
        true
    }

    fn complete_transit_and_close(&self) {
        self.node.set_port_observer(self.port, None);

        let mut st = lock_state(&self.signal_state);
        st.port_transferred = true;
        self.in_transit.store(false, Ordering::SeqCst);
        // The port now belongs to the receiver, so it is not closed here.
        let (_st, _result) = self.close_no_lock(st);
    }

    fn cancel_transit(&self) {
        let mut st = lock_state(&self.signal_state);
        self.in_transit.store(false, Ordering::SeqCst);

        // Something may have happened while the pipe was waiting to be sent.
        let state = self.signals_no_lock(&mut st);
        st.watchers.notify_state(state);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, VecDeque};
    use std::sync::Weak;

    use super::*;

    /// What the fake node records, and what it answers.
    #[derive(Default)]
    struct Calls {
        statuses: HashMap<PortName, PortStatus>,
        queue: VecDeque<u32>,
        send_rv: PortsResult,
        get_rv: PortsResult,
        merge_rv: PortsResult,
        sent: Vec<u32>,
        closed: Vec<PortName>,
        merges: Vec<(PortName, PortName)>,
        acks: Vec<(PortName, u64)>,
        observers: Vec<(PortName, bool)>,
        /// If set, `close_port` calls back into this dispatcher, as a same-process
        /// peer can. The call must not deadlock.
        reenter: Option<Weak<MessagePipeDispatcher<FakeNode>>>,
        /// The signals that the re-entrant call read.
        reentered: Vec<u32>,
    }

    struct FakeNode {
        calls: Mutex<Calls>,
        watch_log: Arc<Mutex<Vec<String>>>,
    }

    impl FakeNode {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Calls::default()),
                watch_log: Arc::new(Mutex::new(Vec::new())),
            })
        }

        fn with<R>(&self, f: impl FnOnce(&mut Calls) -> R) -> R {
            let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
            f(&mut calls)
        }

        fn add_port(&self, port: PortName, status: PortStatus) {
            self.with(|c| {
                c.statuses.insert(port, status);
            });
        }

        fn log(&self) -> Vec<String> {
            self.watch_log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    struct FakeWatchers {
        log: Arc<Mutex<Vec<String>>>,
    }

    impl FakeWatchers {
        fn push(&self, line: String) {
            self.log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line);
        }
    }

    impl WatcherSet<u32> for FakeWatchers {
        fn add(&mut self, watcher: u32, context: usize, state: HandleSignalsState) -> MojoResult {
            self.push(format!(
                "add {watcher} {context} {}",
                state.satisfied_signals
            ));
            MOJO_RESULT_OK
        }

        fn remove(&mut self, watcher: &u32, context: usize) -> MojoResult {
            self.push(format!("remove {watcher} {context}"));
            MOJO_RESULT_OK
        }

        fn notify_state(&mut self, state: HandleSignalsState) {
            self.push(format!("state {}", state.satisfied_signals));
        }

        fn notify_closed(&mut self) {
            self.push("closed".to_owned());
        }
    }

    impl NodeHost for FakeNode {
        type Message = u32;
        type Watcher = u32;
        type Watchers = FakeWatchers;

        fn new_watcher_set(&self) -> FakeWatchers {
            FakeWatchers {
                log: self.watch_log.clone(),
            }
        }

        fn send_user_message(&self, _port: PortRef, message: u32) -> PortsResult {
            self.with(|c| {
                if c.send_rv == PORTS_OK {
                    c.sent.push(message);
                }
                c.send_rv
            })
        }

        fn get_message(&self, _port: PortRef) -> (PortsResult, Option<u32>) {
            self.with(|c| (c.get_rv, c.queue.pop_front()))
        }

        fn get_status(&self, port: PortRef) -> Option<PortStatus> {
            self.with(|c| c.statuses.get(&port).copied())
        }

        fn set_acknowledge_request_interval(&self, port: PortRef, interval: u64) {
            self.with(|c| c.acks.push((port, interval)));
        }

        fn set_port_observer(&self, port: PortRef, observer: Option<Arc<dyn PortObserver>>) {
            self.with(|c| c.observers.push((port, observer.is_some())));
        }

        fn merge_local_ports(&self, port0: PortRef, port1: PortRef) -> PortsResult {
            self.with(|c| {
                c.merges.push((port0, port1));
                c.merge_rv
            })
        }

        fn close_port(&self, port: PortRef) {
            // The reentrant call happens after the lock is released here.
            let reenter = self.with(|c| {
                c.closed.push(port);
                c.reenter.clone()
            });
            if let Some(dispatcher) = reenter.and_then(|w| w.upgrade()) {
                let signals = dispatcher.get_handle_signals_state();
                self.with(|c| c.reentered.push(signals.satisfied_signals));
            }
        }

        fn get_port(&self, name: PortName) -> Option<PortRef> {
            self.with(|c| c.statuses.contains_key(&name).then_some(name))
        }

        fn create_partial_message_pipe(&self, _port: PortRef) -> MojoHandle {
            MOJO_HANDLE_INVALID
        }
    }

    fn port(n: u64) -> PortName {
        PortName::new(n, 0)
    }

    /// A node with one port, and a dispatcher on it.
    fn fixture() -> (Arc<FakeNode>, Arc<MessagePipeDispatcher<FakeNode>>) {
        let node = FakeNode::new();
        node.add_port(port(1), PortStatus::default());
        let dispatcher = MessagePipeDispatcher::new(node.clone(), port(1), 42, 1);
        (node, dispatcher)
    }

    #[test]
    fn new_sets_observer_and_type() {
        let (node, dispatcher) = fixture();
        assert_eq!(dispatcher.get_type(), DispatcherType::MessagePipe);
        assert_eq!(node.with(|c| c.observers.clone()), vec![(port(1), true)]);
    }

    #[test]
    fn write_sends_and_tells_watchers() {
        let (node, dispatcher) = fixture();
        assert_eq!(dispatcher.write_message(7), MOJO_RESULT_OK);
        assert_eq!(node.with(|c| c.sent.clone()), vec![7]);
        assert_eq!(node.log(), vec!["state 2".to_owned()]);
    }

    #[test]
    fn write_maps_node_errors_to_results() {
        let (node, dispatcher) = fixture();
        let cases = [
            (ERROR_PORT_UNKNOWN, MOJO_RESULT_INVALID_ARGUMENT),
            (ERROR_PORT_STATE_UNEXPECTED, MOJO_RESULT_INVALID_ARGUMENT),
            (ERROR_PORT_CANNOT_SEND_PEER, MOJO_RESULT_INVALID_ARGUMENT),
            (ERROR_PORT_PEER_CLOSED, MOJO_RESULT_FAILED_PRECONDITION),
            // Any other code is unexpected. The C++ code would NOTREACHED here.
            (-99, MOJO_RESULT_INTERNAL),
        ];
        for (rv, expected) in cases {
            node.with(|c| c.send_rv = rv);
            assert_eq!(dispatcher.write_message(1), expected, "node result {rv}");
        }
        assert!(node.with(|c| c.sent.is_empty()));
    }

    #[test]
    fn write_refused_after_close() {
        let (node, dispatcher) = fixture();
        assert_eq!(dispatcher.close(), MOJO_RESULT_OK);
        assert_eq!(dispatcher.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
        assert!(node.with(|c| c.sent.is_empty()));
    }

    #[test]
    fn read_says_wait_when_queue_is_empty() {
        let (_node, dispatcher) = fixture();
        assert_eq!(dispatcher.read_message(), Err(MOJO_RESULT_SHOULD_WAIT));
    }

    #[test]
    fn read_says_failed_precondition_when_peer_closed_and_empty() {
        let (node, dispatcher) = fixture();
        node.with(|c| c.get_rv = ERROR_PORT_PEER_CLOSED);
        assert_eq!(
            dispatcher.read_message(),
            Err(MOJO_RESULT_FAILED_PRECONDITION)
        );
    }

    #[test]
    fn read_returns_message_and_notifies() {
        let (node, dispatcher) = fixture();
        node.with(|c| c.queue.push_back(5));
        assert_eq!(dispatcher.read_message(), Ok(5));
        assert_eq!(node.log(), vec!["state 2".to_owned()]);
    }

    #[test]
    fn read_returns_last_message_even_when_peer_closed() {
        let (node, dispatcher) = fixture();
        node.with(|c| {
            c.get_rv = ERROR_PORT_PEER_CLOSED;
            c.queue.push_back(9);
        });
        assert_eq!(dispatcher.read_message(), Ok(9));
    }

    #[test]
    fn read_maps_node_errors_and_refuses_when_closed() {
        let (node, dispatcher) = fixture();
        node.with(|c| c.get_rv = ERROR_PORT_UNKNOWN);
        assert_eq!(dispatcher.read_message(), Err(MOJO_RESULT_INVALID_ARGUMENT));
        node.with(|c| c.get_rv = -99);
        assert_eq!(dispatcher.read_message(), Err(MOJO_RESULT_INTERNAL));
        node.with(|c| c.get_rv = PORTS_OK);
        assert_eq!(dispatcher.close(), MOJO_RESULT_OK);
        assert_eq!(dispatcher.read_message(), Err(MOJO_RESULT_INVALID_ARGUMENT));
    }

    #[test]
    fn signals_when_messages_are_waiting_and_peer_remote() {
        let (node, dispatcher) = fixture();
        node.add_port(
            port(1),
            PortStatus {
                has_messages: true,
                peer_remote: true,
                ..PortStatus::default()
            },
        );
        // Satisfied: readable (1), writable (2), peer remote (16).
        // Satisfiable: those, plus peer closed (4) and quota exceeded (32).
        assert_eq!(
            dispatcher.get_handle_signals_state(),
            HandleSignalsState::new(19, 55)
        );
    }

    #[test]
    fn signals_when_peer_is_closed() {
        let (node, dispatcher) = fixture();
        node.add_port(
            port(1),
            PortStatus {
                peer_closed: true,
                ..PortStatus::default()
            },
        );
        // Only peer closed (4) is satisfied. Satisfiable: peer closed and quota.
        assert_eq!(
            dispatcher.get_handle_signals_state(),
            HandleSignalsState::new(4, 36)
        );
    }

    #[test]
    fn signals_when_receiving_on_open_peer() {
        let (node, dispatcher) = fixture();
        node.add_port(
            port(1),
            PortStatus {
                receiving_messages: true,
                ..PortStatus::default()
            },
        );
        assert_eq!(
            dispatcher.get_handle_signals_state(),
            HandleSignalsState::new(2, 55)
        );
    }

    #[test]
    fn signals_are_empty_for_unknown_port() {
        let (node, dispatcher) = fixture();
        node.with(|c| c.statuses.clear());
        assert_eq!(
            dispatcher.get_handle_signals_state(),
            HandleSignalsState::default()
        );
    }

    #[test]
    fn length_quota_exceeded_sets_quota_signal() {
        let (node, dispatcher) = fixture();
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH, 2),
            MOJO_RESULT_OK
        );
        node.add_port(
            port(1),
            PortStatus {
                queued_message_count: 2,
                ..PortStatus::default()
            },
        );
        assert_eq!(dispatcher.get_handle_signals_state().satisfied_signals, 2);
        node.add_port(
            port(1),
            PortStatus {
                queued_message_count: 3,
                ..PortStatus::default()
            },
        );
        // Writable (2) and quota exceeded (32).
        assert_eq!(dispatcher.get_handle_signals_state().satisfied_signals, 34);
    }

    #[test]
    fn memory_and_unread_quotas_set_quota_signal() {
        let (node, dispatcher) = fixture();
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE, 100),
            MOJO_RESULT_OK
        );
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT, 4),
            MOJO_RESULT_OK
        );
        node.add_port(
            port(1),
            PortStatus {
                queued_num_bytes: 101,
                ..PortStatus::default()
            },
        );
        assert_eq!(dispatcher.get_handle_signals_state().satisfied_signals, 34);
        node.add_port(
            port(1),
            PortStatus {
                unacknowledged_message_count: 5,
                ..PortStatus::default()
            },
        );
        assert_eq!(dispatcher.get_handle_signals_state().satisfied_signals, 34);
    }

    #[test]
    fn unread_quota_sets_acknowledge_interval_to_half_rounded_up() {
        let (node, dispatcher) = fixture();
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT, 1),
            MOJO_RESULT_OK
        );
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT, 3),
            MOJO_RESULT_OK
        );
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT, 4),
            MOJO_RESULT_OK
        );
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT, MOJO_QUOTA_LIMIT_NONE),
            MOJO_RESULT_OK
        );
        assert_eq!(
            node.with(|c| c.acks.clone()),
            vec![(port(1), 1), (port(1), 2), (port(1), 2), (port(1), 0)]
        );
    }

    #[test]
    fn set_quota_clears_limits_and_rejects_unknown_type() {
        let (node, dispatcher) = fixture();
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH, 1),
            MOJO_RESULT_OK
        );
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH, MOJO_QUOTA_LIMIT_NONE),
            MOJO_RESULT_OK
        );
        node.add_port(
            port(1),
            PortStatus {
                queued_message_count: 50,
                ..PortStatus::default()
            },
        );
        // The cleared limit no longer sets the quota signal.
        assert_eq!(dispatcher.get_handle_signals_state().satisfied_signals, 2);
        assert_eq!(dispatcher.set_quota(99, 1), MOJO_RESULT_INVALID_ARGUMENT);
        assert!(node.with(|c| c.acks.is_empty()));
    }

    #[test]
    fn query_quota_reports_limit_and_usage() {
        let (node, dispatcher) = fixture();
        node.add_port(
            port(1),
            PortStatus {
                queued_message_count: 5,
                queued_num_bytes: 100,
                unacknowledged_message_count: 7,
                ..PortStatus::default()
            },
        );
        assert_eq!(
            dispatcher.query_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH),
            Ok((MOJO_QUOTA_LIMIT_NONE, 5))
        );
        assert_eq!(
            dispatcher.query_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE),
            Ok((MOJO_QUOTA_LIMIT_NONE, 100))
        );
        assert_eq!(
            dispatcher.query_quota(MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT),
            Ok((MOJO_QUOTA_LIMIT_NONE, 7))
        );
        assert_eq!(
            dispatcher.set_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH, 9),
            MOJO_RESULT_OK
        );
        assert_eq!(
            dispatcher.query_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH),
            Ok((9, 5))
        );
        assert_eq!(
            dispatcher.query_quota(99),
            Err(MOJO_RESULT_INVALID_ARGUMENT)
        );
        node.with(|c| c.statuses.clear());
        assert_eq!(
            dispatcher.query_quota(MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH),
            Err(MOJO_RESULT_INVALID_ARGUMENT)
        );
    }

    #[test]
    fn begin_transit_blocks_io_until_complete_or_cancel() {
        let (node, dispatcher) = fixture();
        assert_eq!(node.with(|c| c.sent.len()), 0);
        assert!(dispatcher.begin_transit());
        assert!(!dispatcher.begin_transit());
        assert_eq!(dispatcher.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
        assert_eq!(dispatcher.read_message(), Err(MOJO_RESULT_INVALID_ARGUMENT));
        assert_eq!(
            dispatcher.add_watcher_ref(3, 1),
            MOJO_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(
            dispatcher.remove_watcher_ref(&3, 1),
            MOJO_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(dispatcher.close(), MOJO_RESULT_INVALID_ARGUMENT);
        dispatcher.cancel_transit();
        assert_eq!(dispatcher.write_message(1), MOJO_RESULT_OK);
    }

    #[test]
    fn complete_transit_detaches_port_without_closing_it() {
        let (node, dispatcher) = fixture();
        assert!(dispatcher.begin_transit());
        dispatcher.complete_transit_and_close();
        // The port now belongs to the receiver, so it was not closed here.
        assert!(node.with(|c| c.closed.is_empty()));
        assert!(node
            .with(|c| c.observers.clone())
            .contains(&(port(1), false)));
        assert_eq!(dispatcher.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
        // Closing again does nothing, because the pipe is already closed.
        assert_eq!(dispatcher.close(), MOJO_RESULT_INVALID_ARGUMENT);
    }

    #[test]
    fn cancel_transit_tells_watchers_of_the_state() {
        let (node, dispatcher) = fixture();
        assert!(dispatcher.begin_transit());
        dispatcher.cancel_transit();
        assert_eq!(node.log(), vec!["state 2".to_owned()]);
    }

    #[test]
    fn close_closes_the_port_once_and_tells_watchers() {
        let (node, dispatcher) = fixture();
        assert_eq!(dispatcher.close(), MOJO_RESULT_OK);
        assert_eq!(node.with(|c| c.closed.clone()), vec![port(1)]);
        assert_eq!(node.log(), vec!["closed".to_owned()]);
        assert_eq!(dispatcher.close(), MOJO_RESULT_INVALID_ARGUMENT);
        assert_eq!(node.with(|c| c.closed.len()), 1);
    }

    #[test]
    fn close_port_may_call_back_without_deadlock() {
        let (node, dispatcher) = fixture();
        node.with(|c| c.reenter = Some(Arc::downgrade(&dispatcher)));
        assert_eq!(dispatcher.close(), MOJO_RESULT_OK);
        // The callback read the signals while the close was running. The port
        // is still writable, so only the writable bit (2) is set.
        assert_eq!(node.with(|c| c.reentered.clone()), vec![2]);
    }

    #[test]
    fn fuse_merges_both_ports_and_closes_both() {
        let node = FakeNode::new();
        node.add_port(port(1), PortStatus::default());
        node.add_port(port(2), PortStatus::default());
        let a = MessagePipeDispatcher::new(node.clone(), port(1), 1, 0);
        let b = MessagePipeDispatcher::new(node.clone(), port(2), 1, 1);
        assert!(a.fuse(&b));
        assert_eq!(node.with(|c| c.merges.clone()), vec![(port(1), port(2))]);
        assert_eq!(node.with(|c| c.observers.clone()).len(), 4);
        assert_eq!(a.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
        assert_eq!(b.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
    }

    #[test]
    fn fuse_reports_failure_but_still_closes_both() {
        let node = FakeNode::new();
        node.add_port(port(1), PortStatus::default());
        node.add_port(port(2), PortStatus::default());
        node.with(|c| c.merge_rv = ERROR_PORT_UNKNOWN);
        let a = MessagePipeDispatcher::new(node.clone(), port(1), 1, 0);
        let b = MessagePipeDispatcher::new(node.clone(), port(2), 1, 1);
        assert!(!a.fuse(&b));
        assert_eq!(a.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
        assert_eq!(b.write_message(1), MOJO_RESULT_INVALID_ARGUMENT);
    }

    #[test]
    fn start_serialize_reports_sixteen_bytes_one_port_no_handles() {
        let (_node, dispatcher) = fixture();
        assert_eq!(dispatcher.start_serialize(), (16, 1, 0));
    }

    #[test]
    fn end_serialize_writes_pipe_id_endpoint_and_zero_padding() {
        let node = FakeNode::new();
        node.add_port(port(5), PortStatus::default());
        let dispatcher = MessagePipeDispatcher::new(node, port(5), 0x0102, -1);
        let mut out = [0xAAu8; 16];
        assert_eq!(dispatcher.end_serialize(&mut out), Some(port(5)));
        let mut expected = [0u8; 16];
        expected[..8].copy_from_slice(&0x0102u64.to_le_bytes());
        expected[8] = 0xFF;
        assert_eq!(out, expected);
    }

    #[test]
    fn end_serialize_refuses_a_short_buffer() {
        let (_node, dispatcher) = fixture();
        let mut out = [0u8; 15];
        assert_eq!(dispatcher.end_serialize(&mut out), None);
    }

    #[test]
    fn deserialize_round_trips_and_checks_its_inputs() {
        let (node, dispatcher) = fixture();
        let mut data = [0u8; 16];
        assert_eq!(dispatcher.end_serialize(&mut data), Some(port(1)));

        let back = MessagePipeDispatcher::deserialize(&node, &data, &[port(1)], 0);
        let back = back.expect("deserialize of valid data");
        assert_eq!(back.pipe_id, 42);
        assert_eq!(back.endpoint, 1);
        assert_eq!(back.port, port(1));

        assert!(MessagePipeDispatcher::deserialize(&node, &data[..15], &[port(1)], 0).is_none());
        assert!(MessagePipeDispatcher::deserialize(&node, &data, &[port(1), port(1)], 0).is_none());
        assert!(MessagePipeDispatcher::deserialize(&node, &data, &[], 0).is_none());
        assert!(MessagePipeDispatcher::deserialize(&node, &data, &[port(1)], 1).is_none());
        assert!(MessagePipeDispatcher::deserialize(&node, &data, &[port(9)], 0).is_none());
    }

    #[test]
    fn deserialize_widens_a_negative_endpoint() {
        let (node, _dispatcher) = fixture();
        let mut data = [0u8; 16];
        data[8] = 0xFF;
        let back = MessagePipeDispatcher::deserialize(&node, &data, &[port(1)], 0);
        assert_eq!(back.map(|d| d.endpoint), Some(-1));
    }

    #[test]
    fn port_status_change_notifies_until_transferred() {
        let (node, dispatcher) = fixture();
        dispatcher.on_port_status_changed();
        assert_eq!(node.log(), vec!["state 2".to_owned()]);

        assert!(dispatcher.begin_transit());
        dispatcher.complete_transit_and_close();
        let before = node.log().len();
        dispatcher.on_port_status_changed();
        assert_eq!(node.log().len(), before);
    }

    #[test]
    fn watcher_add_and_remove_are_refused_once_closed() {
        let (node, dispatcher) = fixture();
        assert_eq!(dispatcher.add_watcher_ref(7, 3), MOJO_RESULT_OK);
        assert_eq!(dispatcher.remove_watcher_ref(&7, 3), MOJO_RESULT_OK);
        assert_eq!(
            node.log(),
            vec!["add 7 3 2".to_owned(), "remove 7 3".to_owned()]
        );
        assert_eq!(dispatcher.close(), MOJO_RESULT_OK);
        assert_eq!(
            dispatcher.add_watcher_ref(7, 3),
            MOJO_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(
            dispatcher.remove_watcher_ref(&7, 3),
            MOJO_RESULT_INVALID_ARGUMENT
        );
    }
}
