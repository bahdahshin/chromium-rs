// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/security_key/security_key_auth_handler_mojo.{h,cc}`.
//!
//! The handler accepts `SecurityKeyForwarder` receivers from the IPC peer,
//! forwards each security key request to the client through the send message
//! callback, and routes the client's response back to the request.
//!
//! Differences from the C++:
//! - The C++ constructor uses the current thread for its timers. Here the
//!   handler takes the [`TaskQueue`] that runs them, and each
//!   `base::OneShotTimer` is a delayed task on it. Starting a timer that is
//!   running cancels the old task first.
//! - The C++ `ReceiverSet` context is the connection ID. Here each receiver is
//!   bound to its own target object that holds the connection ID.
//! - The handler's state is in a shared core that its methods borrow only for
//!   the time they read or change it. The callbacks (the send message callback,
//!   and the reply to a request) run with no borrow held, so they may call the
//!   handler again.
//! - Weak pointers: [`SecurityKeyAuthHandler::get_weak_ptr`] returns a weak
//!   pointer to a handle that forwards to the handler. Its `&mut` methods
//!   cannot be called through the `Rc<dyn SecurityKeyAuthHandler>` that
//!   `upgrade` gives; call the handler itself for those.
//! - `SetRequestTimeoutForTest` is `NOTREACHED()` in the C++, and panics here.
//! - Logging is left out.
//! - The threading checks (`DCHECK_CALLED_ON_VALID_THREAD`) are not needed: the
//!   handler is not `Send`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::remoting::host::mojom::remote_security_key::SecurityKeyForwarder;
use remoting_host_s11::security_key::security_key_auth_handler::{
    SecurityKeyAuthHandler, SendMessageCallback,
};
use remoting_host_s6::security_key::security_key_ipc_constants::SECURITY_KEY_CONNECTION_ERROR;

/// How long a new connection may wait for its first request.
const INITIAL_REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);
/// How long a connection may wait for a response, or for the client to send
/// another request.
const SECURITY_KEY_REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_secs(60);

/// The state of one security key request connection.
#[derive(Default)]
struct ActiveConnection {
    /// The ID of the receiver of the connection in the receiver set.
    receiver_id: u64,
    /// Closes the connection when it fires.
    disconnect_timer: Option<TaskId>,
    /// The reply to the pending request, if there is one.
    on_security_key_request_callback: Option<Box<dyn FnOnce(Vec<u8>)>>,
}

/// The state of the handler, borrowed only while it is read or changed.
#[derive(Default)]
struct State {
    /// The last ID assigned to a new security key request connection.
    last_connection_id: i32,
    /// The callback that sends messages to the client.
    send_message_callback: Option<SendMessageCallback>,
    /// The client that registered the callback, as an address. Zero means none.
    active_client_id: usize,
    /// The connections, by connection ID.
    active_connections: BTreeMap<i32, ActiveConnection>,
}

/// The shared core of the handler. Its methods take `&self`.
struct Core {
    self_weak: Weak<Core>,
    task_queue: TaskQueue,
    receiver_set: ReceiverSet<dyn SecurityKeyForwarder>,
    state: RefCell<State>,
}

impl Core {
    fn new(task_queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let receiver_set: ReceiverSet<dyn SecurityKeyForwarder> = ReceiverSet::default();
            let disconnect_weak = weak.clone();
            receiver_set.set_disconnect_handler(move |receiver_id: u64| {
                if let Some(core) = disconnect_weak.upgrade() {
                    core.on_ipc_peer_disconnected(receiver_id);
                }
            });
            Self {
                self_weak: weak.clone(),
                task_queue,
                receiver_set,
                state: RefCell::new(State::default()),
            }
        })
    }

    /// `BindSecurityKeyForwarder()`.
    fn bind_security_key_forwarder(&self, receiver: PendingReceiver<dyn SecurityKeyForwarder>) {
        let connection_id = {
            let mut state = self.state.borrow_mut();
            state.last_connection_id += 1;
            let connection_id = state.last_connection_id;
            state
                .active_connections
                .insert(connection_id, ActiveConnection::default());
            connection_id
        };
        let target: Rc<dyn SecurityKeyForwarder> = Rc::new(ForwarderTarget {
            core: self.self_weak.clone(),
            connection_id,
        });
        let receiver_id = self.receiver_set.add(target, receiver);
        if let Some(connection) = self
            .state
            .borrow_mut()
            .active_connections
            .get_mut(&connection_id)
        {
            connection.receiver_id = receiver_id;
        }
        // Close the connection if the client doesn't send any requests within
        // the deadline.
        self.start_disconnect_timer(connection_id, INITIAL_REQUEST_TIMEOUT);
    }

    /// `IsValidConnectionId()`.
    fn is_valid_connection_id(&self, connection_id: i32) -> bool {
        self.state
            .borrow()
            .active_connections
            .contains_key(&connection_id)
    }

    /// `SendClientResponse()`.
    fn send_client_response(&self, connection_id: i32, response_data: &[u8]) {
        let callback = {
            let mut state = self.state.borrow_mut();
            // Both an unknown connection and a connection that has no pending
            // request are ignored.
            state
                .active_connections
                .get_mut(&connection_id)
                .and_then(|connection| connection.on_security_key_request_callback.take())
        };
        let Some(callback) = callback else {
            return;
        };
        callback(response_data.to_vec());
        // Reset the timer to give the client a chance to send another request.
        self.start_disconnect_timer(connection_id, SECURITY_KEY_REQUEST_TIMEOUT);
    }

    /// `SendErrorAndCloseConnection()`.
    fn send_error_and_close_connection(&self, connection_id: i32) {
        self.send_client_response(connection_id, SECURITY_KEY_CONNECTION_ERROR.as_bytes());
        self.close_security_key_request_connection(connection_id);
    }

    /// `SetSendMessageCallback()`.
    fn set_send_message_callback(&self, callback: SendMessageCallback, client_id: *const ()) {
        let client = client_id as usize;
        let replaced = {
            let mut state = self.state.borrow_mut();
            // VLOG(1): the active client is overwritten.
            state.active_client_id = client;
            state.send_message_callback.replace(callback)
        };
        drop(replaced);
    }

    /// `ClearSendMessageCallback()`.
    fn clear_send_message_callback(&self, client_id: *const ()) {
        let client = client_id as usize;
        let removed = {
            let mut state = self.state.borrow_mut();
            if state.active_client_id == client {
                state.active_client_id = 0;
                state.send_message_callback.take()
            } else {
                // VLOG(1): the request is ignored, as another client is active.
                None
            }
        };
        drop(removed);
    }

    /// `GetActiveConnectionCountForTest()`.
    fn active_connection_count(&self) -> usize {
        self.state.borrow().active_connections.len()
    }

    /// `OnSecurityKeyRequest()`: a request from the connection `connection_id`.
    fn on_security_key_request(
        &self,
        connection_id: i32,
        request_data: Vec<u8>,
        callback: Box<dyn FnOnce(Vec<u8>)>,
    ) {
        enum Next {
            Unknown,
            Busy,
            NoSender,
            Send(SendMessageCallback),
        }
        let next = {
            let state = self.state.borrow();
            match state.active_connections.get(&connection_id) {
                None => Next::Unknown,
                Some(connection) if connection.on_security_key_request_callback.is_some() => {
                    Next::Busy
                }
                Some(_) => match &state.send_message_callback {
                    None => Next::NoSender,
                    Some(send) => Next::Send(send.clone()),
                },
            }
        };
        match next {
            Next::Unknown => {
                debug_assert!(false, "a request arrived on an unknown connection");
            }
            Next::Busy => {
                // LOG(ERROR): a request arrived while a response is awaited.
                self.close_security_key_request_connection(connection_id);
            }
            Next::NoSender => {
                // LOG(ERROR): no callback is registered, so the request is dropped.
                self.close_security_key_request_connection(connection_id);
            }
            Next::Send(send) => {
                // Reset the timer to give the client a chance to send the
                // response.
                self.start_disconnect_timer(connection_id, SECURITY_KEY_REQUEST_TIMEOUT);
                let stored = {
                    let mut state = self.state.borrow_mut();
                    if let Some(connection) = state.active_connections.get_mut(&connection_id) {
                        connection.on_security_key_request_callback = Some(callback);
                        true
                    } else {
                        false
                    }
                };
                if stored {
                    send(connection_id, &request_data);
                }
            }
        }
    }

    /// `OnIpcPeerDisconnected()`: the receiver with `receiver_id` has closed.
    fn on_ipc_peer_disconnected(&self, receiver_id: u64) {
        let removed = {
            let mut state = self.state.borrow_mut();
            let connection_id = state
                .active_connections
                .iter()
                .find(|(_, connection)| connection.receiver_id == receiver_id)
                .map(|(connection_id, _)| *connection_id);
            connection_id.and_then(|connection_id| state.active_connections.remove(&connection_id))
        };
        self.discard_connection(removed);
    }

    /// `CloseSecurityKeyRequestConnection()`.
    fn close_security_key_request_connection(&self, connection_id: i32) {
        let receiver_id = self
            .state
            .borrow()
            .active_connections
            .get(&connection_id)
            .map(|connection| connection.receiver_id);
        // LOG(ERROR) if the connection does not exist.
        let Some(receiver_id) = receiver_id else {
            return;
        };
        self.receiver_set.remove(receiver_id);
        let removed = self
            .state
            .borrow_mut()
            .active_connections
            .remove(&connection_id);
        self.discard_connection(removed);
    }

    /// Stops the timer of a connection that was removed, and drops its state.
    /// Runs with no borrow held, since dropping a callback can run code.
    fn discard_connection(&self, connection: Option<ActiveConnection>) {
        let Some(connection) = connection else {
            return;
        };
        if let Some(timer) = connection.disconnect_timer {
            self.task_queue.cancel(timer);
        }
        drop(connection.on_security_key_request_callback);
    }

    /// Starts the timer of `connection_id`, which closes the connection when it
    /// fires. A timer that is running is cancelled.
    fn start_disconnect_timer(&self, connection_id: i32, delay: TimeDelta) {
        let weak = self.self_weak.clone();
        let task = self.task_queue.post_delayed(delay, move || {
            if let Some(core) = weak.upgrade() {
                core.close_security_key_request_connection(connection_id);
            }
        });
        let old = {
            let mut state = self.state.borrow_mut();
            match state.active_connections.get_mut(&connection_id) {
                Some(connection) => Ok(connection.disconnect_timer.replace(task)),
                None => Err(task),
            }
        };
        match old {
            Ok(Some(old)) => {
                self.task_queue.cancel(old);
            }
            Ok(None) => {}
            Err(task) => {
                self.task_queue.cancel(task);
            }
        }
    }
}

/// The target of the receiver of one connection. It holds the connection ID,
/// which the C++ gets from the `ReceiverSet` context.
struct ForwarderTarget {
    core: Weak<Core>,
    connection_id: i32,
}

impl SecurityKeyForwarder for ForwarderTarget {
    fn on_security_key_request(&self, request_data: Vec<u8>, callback: Box<dyn FnOnce(Vec<u8>)>) {
        if let Some(core) = self.core.upgrade() {
            core.on_security_key_request(self.connection_id, request_data, callback);
        }
    }
}

/// The object that `get_weak_ptr` points to. It forwards to the core, and is
/// kept alive by the handler.
struct Handle {
    core: Weak<Core>,
    self_weak: Weak<Handle>,
}

impl SecurityKeyAuthHandler for Handle {
    fn bind_security_key_forwarder(&mut self, receiver: PendingReceiver<dyn SecurityKeyForwarder>) {
        if let Some(core) = self.core.upgrade() {
            core.bind_security_key_forwarder(receiver);
        }
    }

    fn set_send_message_callback(&mut self, callback: SendMessageCallback, client_id: *const ()) {
        if let Some(core) = self.core.upgrade() {
            core.set_send_message_callback(callback, client_id);
        }
    }

    fn clear_send_message_callback(&mut self, client_id: *const ()) {
        if let Some(core) = self.core.upgrade() {
            core.clear_send_message_callback(client_id);
        }
    }

    fn get_weak_ptr(&self) -> Weak<dyn SecurityKeyAuthHandler> {
        let weak: Weak<dyn SecurityKeyAuthHandler> = self.self_weak.clone();
        weak
    }

    fn create_security_key_connection(&mut self) {
        // No-op, as in the C++: the caller passes receivers through
        // bind_security_key_forwarder().
    }

    fn is_valid_connection_id(&self, security_key_connection_id: i32) -> bool {
        self.core
            .upgrade()
            .is_some_and(|core| core.is_valid_connection_id(security_key_connection_id))
    }

    fn send_client_response(&mut self, security_key_connection_id: i32, response: &[u8]) {
        if let Some(core) = self.core.upgrade() {
            core.send_client_response(security_key_connection_id, response);
        }
    }

    fn send_error_and_close_connection(&mut self, security_key_connection_id: i32) {
        if let Some(core) = self.core.upgrade() {
            core.send_error_and_close_connection(security_key_connection_id);
        }
    }

    fn get_active_connection_count_for_test(&self) -> usize {
        self.core
            .upgrade()
            .map_or(0, |core| core.active_connection_count())
    }

    fn set_request_timeout_for_test(&mut self, _timeout: Duration) {
        unreachable!("SetRequestTimeoutForTest() is not used with SecurityKeyAuthHandlerMojo");
    }
}

/// The handler that takes `SecurityKeyForwarder` receivers from the IPC peer.
///
/// Create it with [`SecurityKeyAuthHandlerMojo::new`]. The handler is not
/// `Send`, and its methods run on the thread of its task queue.
pub struct SecurityKeyAuthHandlerMojo {
    core: Rc<Core>,
    handle: Rc<Handle>,
}

impl SecurityKeyAuthHandlerMojo {
    /// Creates the handler. `task_queue` runs the connection timeouts.
    pub fn new(task_queue: TaskQueue) -> Self {
        let core = Core::new(task_queue);
        let handle = Rc::new_cyclic(|self_weak: &Weak<Handle>| Handle {
            core: Rc::downgrade(&core),
            self_weak: self_weak.clone(),
        });
        Self { core, handle }
    }
}

impl SecurityKeyAuthHandler for SecurityKeyAuthHandlerMojo {
    fn bind_security_key_forwarder(&mut self, receiver: PendingReceiver<dyn SecurityKeyForwarder>) {
        self.core.bind_security_key_forwarder(receiver);
    }

    fn set_send_message_callback(&mut self, callback: SendMessageCallback, client_id: *const ()) {
        self.core.set_send_message_callback(callback, client_id);
    }

    fn clear_send_message_callback(&mut self, client_id: *const ()) {
        self.core.clear_send_message_callback(client_id);
    }

    fn get_weak_ptr(&self) -> Weak<dyn SecurityKeyAuthHandler> {
        let handle: Weak<Handle> = Rc::downgrade(&self.handle);
        let weak: Weak<dyn SecurityKeyAuthHandler> = handle;
        weak
    }

    fn create_security_key_connection(&mut self) {
        // No-op, as in the C++: the caller maintains the IPC connection and
        // passes the pending receivers through bind_security_key_forwarder().
    }

    fn is_valid_connection_id(&self, security_key_connection_id: i32) -> bool {
        self.core.is_valid_connection_id(security_key_connection_id)
    }

    fn send_client_response(&mut self, security_key_connection_id: i32, response: &[u8]) {
        self.core
            .send_client_response(security_key_connection_id, response);
    }

    fn send_error_and_close_connection(&mut self, security_key_connection_id: i32) {
        self.core
            .send_error_and_close_connection(security_key_connection_id);
    }

    fn get_active_connection_count_for_test(&self) -> usize {
        self.core.active_connection_count()
    }

    fn set_request_timeout_for_test(&mut self, _timeout: Duration) {
        unreachable!("SetRequestTimeoutForTest() is not used with SecurityKeyAuthHandlerMojo");
    }
}

#[cfg(test)]
mod tests;
