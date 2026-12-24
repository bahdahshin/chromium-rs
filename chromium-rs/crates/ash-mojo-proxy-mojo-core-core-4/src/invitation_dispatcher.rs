// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `invitation_dispatcher.h` and `invitation_dispatcher.cc`.
//!
//! An invitation holds the message pipe ports that were attached to it, by
//! name, until the receiver extracts them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::dispatcher::{Dispatcher, DispatcherType};
use crate::ports::{NodeHost, PortRef};
use crate::types::*;

/// The map of attached ports. A `BTreeMap` keeps the names sorted, as the
/// C++ `base::flat_map` does, so `close` closes the ports in the same order.
pub type PortMapping = BTreeMap<String, PortRef>;

struct InvitationState {
    is_closed: bool,
    attached_ports: PortMapping,
}

pub struct InvitationDispatcher<H: NodeHost> {
    host: Arc<H>,
    state: Mutex<InvitationState>,
}

fn lock_state(state: &Mutex<InvitationState>) -> MutexGuard<'_, InvitationState> {
    // A poisoned lock still holds valid data here, so take the guard anyway.
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<H: NodeHost> InvitationDispatcher<H> {
    pub fn new(host: Arc<H>) -> Self {
        Self {
            host,
            state: Mutex::new(InvitationState {
                is_closed: false,
                attached_ports: PortMapping::new(),
            }),
        }
    }

    /// Closes the invitation and closes every port that is still attached.
    /// Returns `MOJO_RESULT_INVALID_ARGUMENT` if it was already closed.
    pub fn close(&self) -> MojoResult {
        let attached_ports = {
            let mut state = lock_state(&self.state);
            if state.is_closed {
                return MOJO_RESULT_INVALID_ARGUMENT;
            }
            state.is_closed = true;
            std::mem::take(&mut state.attached_ports)
        };
        // The ports are closed after the lock is released, as in the C++ code.
        for (_, port) in attached_ports {
            self.host.close_port(port);
        }
        MOJO_RESULT_OK
    }

    /// Attaches a port under `name`. If the name is already taken, the new
    /// port is closed and `MOJO_RESULT_ALREADY_EXISTS` is returned.
    pub fn attach_message_pipe(&self, name: &str, remote_peer_port: PortRef) -> MojoResult {
        let mut state = lock_state(&self.state);
        if state.attached_ports.contains_key(name) {
            // The C++ code closes the port while still holding the lock.
            self.host.close_port(remote_peer_port);
            return MOJO_RESULT_ALREADY_EXISTS;
        }
        state
            .attached_ports
            .insert(name.to_owned(), remote_peer_port);
        MOJO_RESULT_OK
    }

    /// Takes the port attached under `name` and makes a message pipe handle
    /// for it. Returns `MOJO_RESULT_NOT_FOUND` if no port has that name.
    /// Returns `MOJO_RESULT_RESOURCE_EXHAUSTED` if no handle could be made.
    pub fn extract_message_pipe(&self, name: &str) -> Result<MojoHandle, MojoResult> {
        let remote_peer_port = {
            let mut state = lock_state(&self.state);
            match state.attached_ports.remove(name) {
                Some(port) => port,
                None => return Err(MOJO_RESULT_NOT_FOUND),
            }
        };
        let handle = self.host.create_partial_message_pipe(remote_peer_port);
        if handle == MOJO_HANDLE_INVALID {
            return Err(MOJO_RESULT_RESOURCE_EXHAUSTED);
        }
        Ok(handle)
    }

    /// Takes all attached ports out of the invitation, without closing them.
    pub fn take_attached_ports(&self) -> PortMapping {
        std::mem::take(&mut lock_state(&self.state).attached_ports)
    }
}

impl<H: NodeHost> Dispatcher for InvitationDispatcher<H> {
    fn get_type(&self) -> DispatcherType {
        DispatcherType::Invitation
    }
    // Transit uses the base-class defaults: an invitation can be sent.
}

// The C++ destructor has DCHECK(is_closed_). It is not repeated here, because
// a panic while a value is dropped is worse than the check it replaces.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle_signals_state::HandleSignalsState;
    use crate::ports::{NodeHost, PortName, PortObserver, PortStatus, PortsResult, WatcherSet};
    use crate::ports::{ERROR_PORT_UNKNOWN, PORTS_OK};

    /// A host that records closed ports and hands out handles in order.
    struct FakeHost {
        closed: Mutex<Vec<PortName>>,
        next_handle: Mutex<MojoHandle>,
        fail_handles: bool,
    }

    impl FakeHost {
        fn new(fail_handles: bool) -> Arc<Self> {
            Arc::new(Self {
                closed: Mutex::new(Vec::new()),
                next_handle: Mutex::new(10),
                fail_handles,
            })
        }

        fn closed(&self) -> Vec<PortName> {
            lock_closed(&self.closed).clone()
        }
    }

    fn lock_closed(m: &Mutex<Vec<PortName>>) -> MutexGuard<'_, Vec<PortName>> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Only the calls used by the invitation are implemented.
    struct NoWatchers;

    impl WatcherSet<()> for NoWatchers {
        fn add(&mut self, _: (), _: usize, _: HandleSignalsState) -> MojoResult {
            MOJO_RESULT_UNIMPLEMENTED
        }
        fn remove(&mut self, _: &(), _: usize) -> MojoResult {
            MOJO_RESULT_UNIMPLEMENTED
        }
        fn notify_state(&mut self, _: HandleSignalsState) {}
        fn notify_closed(&mut self) {}
    }

    impl NodeHost for FakeHost {
        type Message = ();
        type Watcher = ();
        type Watchers = NoWatchers;

        fn new_watcher_set(&self) -> NoWatchers {
            NoWatchers
        }
        fn send_user_message(&self, _: PortRef, _: ()) -> PortsResult {
            ERROR_PORT_UNKNOWN
        }
        fn get_message(&self, _: PortRef) -> (PortsResult, Option<()>) {
            (ERROR_PORT_UNKNOWN, None)
        }
        fn get_status(&self, _: PortRef) -> Option<PortStatus> {
            None
        }
        fn set_acknowledge_request_interval(&self, _: PortRef, _: u64) {}
        fn set_port_observer(&self, _: PortRef, _: Option<Arc<dyn PortObserver>>) {}
        fn merge_local_ports(&self, _: PortRef, _: PortRef) -> PortsResult {
            ERROR_PORT_UNKNOWN
        }
        fn close_port(&self, port: PortRef) {
            lock_closed(&self.closed).push(port);
        }
        fn get_port(&self, _: PortName) -> Option<PortRef> {
            None
        }
        fn create_partial_message_pipe(&self, _: PortRef) -> MojoHandle {
            if self.fail_handles {
                return MOJO_HANDLE_INVALID;
            }
            let mut next = self
                .next_handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *next += 1;
            *next - 1
        }
    }

    #[test]
    fn type_is_invitation_and_can_be_sent() {
        let inv = InvitationDispatcher::new(FakeHost::new(false));
        assert_eq!(inv.get_type(), DispatcherType::Invitation);
        assert!(inv.begin_transit());
        inv.complete_transit_and_close();
        inv.cancel_transit();
        assert_eq!(PORTS_OK, 0);
    }

    #[test]
    fn attach_then_extract_gives_a_handle() {
        let host = FakeHost::new(false);
        let inv = InvitationDispatcher::new(host.clone());
        let port = PortName::new(1, 2);
        assert_eq!(inv.attach_message_pipe("pipe", port), MOJO_RESULT_OK);
        assert_eq!(inv.extract_message_pipe("pipe"), Ok(10));
        // The port is now owned by the new handle, so nothing was closed.
        assert!(host.closed().is_empty());
        assert_eq!(inv.extract_message_pipe("pipe"), Err(MOJO_RESULT_NOT_FOUND));
    }

    #[test]
    fn duplicate_name_closes_the_new_port() {
        let host = FakeHost::new(false);
        let inv = InvitationDispatcher::new(host.clone());
        let first = PortName::new(1, 0);
        let second = PortName::new(2, 0);
        assert_eq!(inv.attach_message_pipe("x", first), MOJO_RESULT_OK);
        assert_eq!(
            inv.attach_message_pipe("x", second),
            MOJO_RESULT_ALREADY_EXISTS
        );
        assert_eq!(host.closed(), vec![second]);
    }

    #[test]
    fn extract_reports_exhausted_when_no_handle_is_made() {
        let host = FakeHost::new(true);
        let inv = InvitationDispatcher::new(host);
        assert_eq!(
            inv.attach_message_pipe("x", PortName::new(3, 3)),
            MOJO_RESULT_OK
        );
        assert_eq!(
            inv.extract_message_pipe("x"),
            Err(MOJO_RESULT_RESOURCE_EXHAUSTED)
        );
    }

    #[test]
    fn close_closes_remaining_ports_in_name_order_once() {
        let host = FakeHost::new(false);
        let inv = InvitationDispatcher::new(host.clone());
        let b = PortName::new(20, 0);
        let a = PortName::new(10, 0);
        assert_eq!(inv.attach_message_pipe("b", b), MOJO_RESULT_OK);
        assert_eq!(inv.attach_message_pipe("a", a), MOJO_RESULT_OK);
        assert_eq!(inv.close(), MOJO_RESULT_OK);
        assert_eq!(host.closed(), vec![a, b]);
        assert_eq!(inv.close(), MOJO_RESULT_INVALID_ARGUMENT);
        assert_eq!(host.closed(), vec![a, b]);
    }

    #[test]
    fn take_attached_ports_empties_the_invitation_without_closing() {
        let host = FakeHost::new(false);
        let inv = InvitationDispatcher::new(host.clone());
        let p = PortName::new(7, 7);
        assert_eq!(inv.attach_message_pipe("p", p), MOJO_RESULT_OK);
        let taken = inv.take_attached_ports();
        assert_eq!(taken.get("p"), Some(&p));
        assert!(host.closed().is_empty());
        assert_eq!(inv.close(), MOJO_RESULT_OK);
        assert!(host.closed().is_empty());
    }
}
