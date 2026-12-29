// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `security_key_auth_handler_mojo`, ported from
//! `security_key_auth_handler_mojo_unittest.cc`. The C++ `RunUntil` and
//! `TestFuture` waits are `run_until_idle()` of the task queue here, and the
//! futures are queues that the fixture reads.

use super::*;
use chromium_mojom::bindings::{pipe, Remote};
use chromium_mojom::remoting::host::mojom::remote_security_key::SecurityKeyForwarder;
use remoting_host_s6::security_key::security_key_ipc_constants::SECURITY_KEY_CONNECTION_ERROR;
use std::cell::Cell;
use std::collections::VecDeque;

/// The requests that the handler sent to the client, as (connection ID, data).
type Requests = Rc<RefCell<VecDeque<(i32, Vec<u8>)>>>;

const CONNECTION_ID_1: i32 = 1;
const CONNECTION_ID_2: i32 = 2;

/// The address that identifies the client that registers the send callback.
static CLIENT: u8 = 0;

fn client_id() -> *const () {
    std::ptr::addr_of!(CLIENT).cast()
}

struct Fixture {
    queue: TaskQueue,
    handler: SecurityKeyAuthHandlerMojo,
    // Requests that the handler sent to the client, as (connection ID, data).
    requests: Requests,
    // Responses that reached the remotes, in order.
    responses: Rc<RefCell<VecDeque<Vec<u8>>>>,
    // Number of disconnect signals of the remotes.
    disconnects: Rc<Cell<u32>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let mut handler = SecurityKeyAuthHandlerMojo::new(queue.clone());
        let requests: Requests = Rc::default();
        let sent = requests.clone();
        let callback: SendMessageCallback = Rc::new(move |connection_id: i32, data: &[u8]| {
            sent.borrow_mut().push_back((connection_id, data.to_vec()));
        });
        handler.set_send_message_callback(callback, client_id());
        Self {
            queue,
            handler,
            requests,
            responses: Rc::default(),
            disconnects: Rc::default(),
        }
    }

    /// `EstablishIpcConnection()`: binds a new remote, and checks that the
    /// connection `expected_connection_id` exists.
    fn establish(&mut self, expected_connection_id: i32) -> Remote<dyn SecurityKeyForwarder> {
        let expected_count = self.handler.get_active_connection_count_for_test() + 1;
        assert!(!self.handler.is_valid_connection_id(expected_connection_id));

        let (pending_remote, pending_receiver) = pipe::<dyn SecurityKeyForwarder>(&self.queue);
        self.handler.bind_security_key_forwarder(pending_receiver);
        let remote = pending_remote.bind();
        let disconnects = self.disconnects.clone();
        remote.set_disconnect_handler(move || disconnects.set(disconnects.get() + 1));
        // Ensure the connection is established before continuing.
        self.queue.run_until_idle();

        assert!(remote.is_connected());
        assert!(self.handler.is_valid_connection_id(expected_connection_id));
        assert_eq!(
            self.handler.get_active_connection_count_for_test(),
            expected_count
        );
        remote
    }

    /// `SendRequestToSecurityKeyAuthHandler()`: sends a request through
    /// `remote`, and checks that the client receives it.
    fn send_request(
        &mut self,
        remote: &Remote<dyn SecurityKeyForwarder>,
        connection_id: i32,
        request_payload: &str,
    ) {
        let expected_count = self.handler.get_active_connection_count_for_test();
        let responses = self.responses.clone();
        let payload = request_payload.as_bytes().to_vec();
        remote.call(move |forwarder| {
            forwarder.on_security_key_request(
                payload,
                Box::new(move |response: Vec<u8>| {
                    responses.borrow_mut().push_back(response);
                }),
            );
        });
        self.queue.run_until_idle();

        let received = self.requests.borrow_mut().pop_front();
        assert_eq!(
            received,
            Some((connection_id, request_payload.as_bytes().to_vec()))
        );
        assert!(self.handler.is_valid_connection_id(connection_id));
        assert_eq!(
            self.handler.get_active_connection_count_for_test(),
            expected_count
        );
    }

    /// `SendResponseViaSecurityKeyAuthHandler()`: the handler answers the
    /// request of `connection_id`, and the remote receives the response.
    fn send_response(&mut self, connection_id: i32, response_payload: &str) {
        let expected_count = self.handler.get_active_connection_count_for_test();
        self.handler
            .send_client_response(connection_id, response_payload.as_bytes());
        let received = self.responses.borrow_mut().pop_front();
        assert_eq!(received, Some(response_payload.as_bytes().to_vec()));
        assert!(self.handler.is_valid_connection_id(connection_id));
        assert_eq!(
            self.handler.get_active_connection_count_for_test(),
            expected_count
        );
    }

    /// `CloseSecurityKeySessionIpcConnection()`: drops the remote, and checks
    /// that the connection is gone.
    fn close(&mut self, remote: Remote<dyn SecurityKeyForwarder>, connection_id: i32) {
        let expected_count = self.handler.get_active_connection_count_for_test() - 1;
        drop(remote);
        // Make sure that all pending work has been completed before checking
        // the connection.
        self.queue.run_until_idle();
        assert_eq!(
            self.handler.get_active_connection_count_for_test(),
            expected_count
        );
        assert!(!self.handler.is_valid_connection_id(connection_id));
    }
}

#[test]
fn handle_single_security_key_request() {
    let mut f = Fixture::new();
    assert!(!f.handler.is_valid_connection_id(CONNECTION_ID_1));

    let remote = f.establish(CONNECTION_ID_1);
    f.send_request(&remote, CONNECTION_ID_1, "0123456789");
    f.send_response(CONNECTION_ID_1, "9876543210");
    f.close(remote, CONNECTION_ID_1);
}

#[test]
fn handle_concurrent_security_key_requests() {
    let mut f = Fixture::new();
    let remote1 = f.establish(CONNECTION_ID_1);
    let remote2 = f.establish(CONNECTION_ID_2);

    f.send_request(&remote1, CONNECTION_ID_1, "aaaaaaaaaa");
    f.send_request(&remote2, CONNECTION_ID_2, "bbbbbbbbbb");
    f.send_response(CONNECTION_ID_1, "cccccccccc");
    f.send_response(CONNECTION_ID_2, "dddddddddd");

    f.close(remote1, CONNECTION_ID_1);
    f.close(remote2, CONNECTION_ID_2);
}

#[test]
fn handle_sequential_security_key_requests() {
    let mut f = Fixture::new();
    let remote1 = f.establish(CONNECTION_ID_1);
    f.send_request(&remote1, CONNECTION_ID_1, "aaaaaaaaaa");
    f.send_response(CONNECTION_ID_1, "cccccccccc");
    f.close(remote1, CONNECTION_ID_1);

    // Now connect with a second client.
    let remote2 = f.establish(CONNECTION_ID_2);
    f.send_request(&remote2, CONNECTION_ID_2, "bbbbbbbbbb");
    f.send_response(CONNECTION_ID_2, "dddddddddd");
    f.close(remote2, CONNECTION_ID_2);
}

#[test]
fn handle_security_key_error_response() {
    let mut f = Fixture::new();
    assert_eq!(f.handler.get_active_connection_count_for_test(), 0);

    let remote = f.establish(CONNECTION_ID_1);
    f.send_request(&remote, CONNECTION_ID_1, "0123456789");

    // Simulate a security key error from the client.
    f.handler.send_error_and_close_connection(CONNECTION_ID_1);

    // Verify the error response was received.
    let received = f.responses.borrow_mut().pop_front();
    assert_eq!(
        received,
        Some(SECURITY_KEY_CONNECTION_ERROR.as_bytes().to_vec())
    );

    // The IPC connection is closed, and the disconnection is seen.
    f.queue.run_until_idle();
    assert_eq!(f.disconnects.get(), 1);
    assert!(!remote.is_connected());
    assert!(!f.handler.is_valid_connection_id(CONNECTION_ID_1));
    assert_eq!(f.handler.get_active_connection_count_for_test(), 0);

    // Attempt to connect again after the error.
    let remote2 = f.establish(CONNECTION_ID_2);
    f.close(remote2, CONNECTION_ID_2);
}

#[test]
fn on_security_key_request_safe_when_callback_null() {
    let mut f = Fixture::new();
    assert_eq!(f.handler.get_active_connection_count_for_test(), 0);

    let remote = f.establish(CONNECTION_ID_1);

    // Clear the callback, so that the request has nowhere to go.
    f.handler.clear_send_message_callback(client_id());

    let responses = f.responses.clone();
    remote.call(move |forwarder| {
        forwarder.on_security_key_request(
            b"0123456789".to_vec(),
            Box::new(move |response: Vec<u8>| responses.borrow_mut().push_back(response)),
        );
    });
    f.queue.run_until_idle();

    // The request is dropped, and the handler closes the connection.
    assert!(f.requests.borrow().is_empty());
    assert_eq!(f.disconnects.get(), 1);
    assert!(!remote.is_connected());
    assert!(!f.handler.is_valid_connection_id(CONNECTION_ID_1));
    assert_eq!(f.handler.get_active_connection_count_for_test(), 0);
}

#[test]
fn ignore_unsolicited_and_duplicate_client_responses() {
    let mut f = Fixture::new();
    let remote = f.establish(CONNECTION_ID_1);

    // An unsolicited response before any request is ignored.
    f.handler
        .send_client_response(CONNECTION_ID_1, b"unsolicited");
    assert!(f.handler.is_valid_connection_id(CONNECTION_ID_1));
    assert!(f.responses.borrow().is_empty());

    // A normal request and response still succeed.
    f.send_request(&remote, CONNECTION_ID_1, "0123456789");
    f.send_response(CONNECTION_ID_1, "9876543210");

    // A duplicate response, after the callback was consumed, is ignored.
    f.handler
        .send_client_response(CONNECTION_ID_1, b"duplicate");
    assert!(f.handler.is_valid_connection_id(CONNECTION_ID_1));
    assert!(f.responses.borrow().is_empty());

    f.close(remote, CONNECTION_ID_1);
}
