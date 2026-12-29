// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `scoped_portal_request`. The C++ file has no unit test, so these
//! tests are written from the C++ code. They run against `FakeBus`, which
//! records the calls and the subscriptions of the wrapper, and delivers the
//! signals that the test emits.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use remoting_host_s3::linux::gvariant_type::Type;
use remoting_host_s9::linux::gdbus_connection_ref::{
    GDBusConnectionBackend, GDBusConnectionRef, GDBusFdList, RawCall, RawReplyCallback, RawSignal,
};

use super::*;

/// What the test sees of a subscription.
struct Subscription {
    id: u32,
    object_path: Option<String>,
    interface_name: Option<String>,
    signal_name: Option<String>,
    on_signal: Rc<dyn Fn(RawSignal)>,
}

/// A bus that records the calls and the subscriptions.
struct FakeBus {
    unique_name: Option<String>,
    calls: RefCell<Vec<(String, String)>>,
    subscriptions: RefCell<Vec<Subscription>>,
    unsubscribed: RefCell<Vec<u32>>,
    next_id: Cell<u32>,
}

impl FakeBus {
    fn new(unique_name: Option<&str>) -> Self {
        Self {
            unique_name: unique_name.map(String::from),
            calls: RefCell::new(Vec::new()),
            subscriptions: RefCell::new(Vec::new()),
            unsubscribed: RefCell::new(Vec::new()),
            next_id: Cell::new(1),
        }
    }

    /// The object path of the only subscription.
    fn subscribed_path(&self) -> String {
        let subscriptions = self.subscriptions.borrow();
        assert_eq!(subscriptions.len(), 1);
        subscriptions[0].object_path.clone().unwrap_or_default()
    }

    /// Delivers a signal to the subscription on `object_path`. The signal is
    /// delivered through the callback, which posts a task, so the caller runs
    /// the queue afterwards.
    fn emit(&self, object_path: &str, arguments: GVariantRef) {
        let on_signal = self
            .subscriptions
            .borrow()
            .iter()
            .find(|subscription| subscription.object_path.as_deref() == Some(object_path))
            .map(|subscription| subscription.on_signal.clone());
        if let Some(on_signal) = on_signal {
            on_signal(RawSignal {
                sender: String::from(":1.42"),
                object_path: object_path.to_string(),
                interface_name: String::from("org.freedesktop.portal.Request"),
                signal_name: String::from("Response"),
                arguments,
            });
        }
    }
}

impl GDBusConnectionBackend for FakeBus {
    fn unique_name(&self) -> Option<String> {
        self.unique_name.clone()
    }

    fn call(&self, request: RawCall, on_complete: RawReplyCallback) {
        self.calls
            .borrow_mut()
            .push((request.method_name.clone(), request.object_path.clone()));
        // The `Close` method has no results, so the reply is `()`.
        on_complete(Ok((
            GVariantRef::new_tuple(Vec::new()),
            GDBusFdList::default(),
        )));
    }

    fn signal_subscribe(
        &self,
        _sender: Option<&str>,
        object_path: Option<&str>,
        interface_name: Option<&str>,
        signal_name: Option<&str>,
        on_signal: Rc<dyn Fn(RawSignal)>,
    ) -> u32 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.subscriptions.borrow_mut().push(Subscription {
            id,
            object_path: object_path.map(String::from),
            interface_name: interface_name.map(String::from),
            signal_name: signal_name.map(String::from),
            on_signal,
        });
        id
    }

    fn signal_unsubscribe(&self, subscription_id: u32) {
        // Take the subscription out before dropping it, as its callback may
        // run code when it is dropped.
        let removed = {
            let mut subscriptions = self.subscriptions.borrow_mut();
            let position = subscriptions
                .iter()
                .position(|subscription| subscription.id == subscription_id);
            position.map(|position| subscriptions.remove(position))
        };
        self.unsubscribed.borrow_mut().push(subscription_id);
        drop(removed);
    }
}

/// The result of the callback, as the test records it.
type Outcome = Rc<RefCell<Option<Result<GVariantRef, String>>>>;

fn recording_callback(outcome: &Outcome) -> ResponseCallback {
    let outcome = outcome.clone();
    Box::new(move |result: Result<GVariantRef, Loggable>| {
        let recorded = match result {
            Ok(results) => Ok(results),
            Err(error) => Err(error.to_log_string()),
        };
        *outcome.borrow_mut() = Some(recorded);
    })
}

/// The arguments of a `Response` signal: `(u a{sv})`, with an empty dictionary.
fn response_arguments(code: u32) -> GVariantRef {
    let empty_dict = GVariantRef::new_array(&Type::new("{sv}"), Vec::new())
        .expect("an empty array of dictionary entries is valid");
    GVariantRef::new_tuple(vec![
        GVariantRef::from_value(&code).expect("a u32 is valid"),
        empty_dict,
    ])
}

fn new_request(bus: &Rc<FakeBus>, queue: &TaskQueue, outcome: &Outcome) -> ScopedPortalRequest {
    let backend: Rc<dyn GDBusConnectionBackend> = bus.clone();
    let connection = GDBusConnectionRef::from_backend(backend, queue.clone());
    ScopedPortalRequest::new(connection, recording_callback(outcome))
}

#[test]
fn token_has_the_prefix_of_the_request() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let request = new_request(&bus, &queue, &outcome);
    assert!(request.token().starts_with("remoting_request_"));
}

#[test]
fn subscribes_to_the_response_of_the_request_handle() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let request = new_request(&bus, &queue, &outcome);
    let path = bus.subscribed_path();
    let expected_prefix = "/org/freedesktop/portal/desktop/request/1_7/";
    assert!(path.starts_with(expected_prefix));
    assert!(path.ends_with(request.token()));
    let subscriptions = bus.subscriptions.borrow();
    assert_eq!(
        subscriptions[0].interface_name.as_deref(),
        Some("org.freedesktop.portal.Request")
    );
    assert_eq!(subscriptions[0].signal_name.as_deref(), Some("Response"));
    assert!(outcome.borrow().is_none());
}

#[test]
fn response_with_code_zero_gives_the_results() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let _request = new_request(&bus, &queue, &outcome);
    let path = bus.subscribed_path();

    bus.emit(&path, response_arguments(0));
    queue.run_until_idle();

    let recorded = outcome.borrow_mut().take();
    match recorded {
        Some(Ok(results)) => assert_eq!(results.get_type().as_str(), "a{sv}"),
        other => panic!("expected the results, got {other:?}"),
    }
    // The connection is released on response, so no `Close` is sent.
    assert!(bus.calls.borrow().is_empty());
    assert_eq!(bus.unsubscribed.borrow().as_slice(), [1]);
}

#[test]
fn response_with_a_failure_code_gives_an_error_with_the_handle() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let _request = new_request(&bus, &queue, &outcome);
    let path = bus.subscribed_path();

    bus.emit(&path, response_arguments(1));
    queue.run_until_idle();

    let recorded = outcome.borrow_mut().take();
    match recorded {
        Some(Err(message)) => {
            assert!(
                message.contains(&format!(
                    "Portal request {path} failed with code 1, result: "
                )),
                "unexpected message: {message}"
            );
        }
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn signal_with_other_arguments_is_ignored() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let _request = new_request(&bus, &queue, &outcome);
    let path = bus.subscribed_path();

    let wrong = GVariantRef::new_tuple(vec![
        GVariantRef::from_value(&String::from("x")).expect("a string is valid")
    ]);
    bus.emit(&path, wrong);
    queue.run_until_idle();
    assert!(outcome.borrow().is_none());

    // The subscription is still there, so the right signal is delivered.
    bus.emit(&path, response_arguments(0));
    queue.run_until_idle();
    assert!(matches!(outcome.borrow().as_ref(), Some(Ok(_))));
}

#[test]
fn dropping_the_request_closes_it_and_does_not_run_the_callback() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let request = new_request(&bus, &queue, &outcome);
    let path = bus.subscribed_path();

    drop(request);
    queue.run_until_idle();

    let calls = bus.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0], (String::from("Close"), path.clone()));
    assert_eq!(bus.unsubscribed.borrow().as_slice(), [1]);
    assert!(outcome.borrow().is_none());

    // A response that comes after the close does nothing.
    drop(calls);
    bus.emit(&path, response_arguments(0));
    queue.run_until_idle();
    assert!(outcome.borrow().is_none());
}

#[test]
fn close_then_response_does_not_run_the_callback() {
    let bus = Rc::new(FakeBus::new(Some(":1.7")));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let mut request = new_request(&bus, &queue, &outcome);
    let path = bus.subscribed_path();
    request.close();
    // The second close does nothing, since the connection is no longer set.
    request.close();
    queue.run_until_idle();
    assert_eq!(bus.calls.borrow().len(), 1);
    bus.emit(&path, response_arguments(0));
    queue.run_until_idle();
    assert!(outcome.borrow().is_none());
}

#[test]
fn invalid_handle_runs_the_callback_with_the_error_at_once() {
    // An empty unique name gives an empty sender in the handle, which is not a
    // valid object path.
    let bus = Rc::new(FakeBus::new(None));
    let queue = TaskQueue::default();
    let outcome = Rc::new(RefCell::new(None));
    let request = new_request(&bus, &queue, &outcome);
    assert!(bus.subscriptions.borrow().is_empty());
    assert!(matches!(outcome.borrow().as_ref(), Some(Err(_))));
    drop(request);
}
