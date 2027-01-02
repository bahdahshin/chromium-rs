// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/check_for_service_and_start_unittest.cc`.
//!
//! The C++ mock proxy is a list of expected calls, each with one response, as
//! `EXPECT_CALL(...).WillOnce`. The fake here works in the same way, and posts
//! each response to a task queue, as the C++ test posts it to its task runner.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;

use crate::check_for_service_and_start::check_for_service_and_start;
use crate::dbus_message::{
    Bus, Message, MessageReader, MessageWriter, ObjectProxy, DBUS_INTERFACE_DBUS, DBUS_PATH_DBUS,
    DBUS_SERVICE_DBUS, DBUS_START_REPLY_SUCCESS,
};

/// One expected call of the proxy, with its response.
#[derive(Clone)]
enum Expectation {
    NameHasOwner {
        service_name: String,
        has_owner: bool,
        error: bool,
    },
    ListActivatableNames {
        activatable_names: Vec<String>,
    },
    StartServiceByName {
        service_name: String,
        reply_code: u32,
    },
}

/// The proxy of `dbus::MockObjectProxy`.
struct FakeProxy {
    queue: TaskQueue,
    expectations: RefCell<VecDeque<Expectation>>,
}

impl FakeProxy {
    fn next_expectation(&self, member: &str) -> Expectation {
        self.expectations
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected call of {member}"))
    }
}

fn assert_method(method_call: &Message, member: &str) {
    assert_eq!(method_call.get_interface(), DBUS_INTERFACE_DBUS);
    assert_eq!(method_call.get_member(), member);
}

impl ObjectProxy for FakeProxy {
    fn call_method(
        &self,
        method_call: &Message,
        _timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<Message>)>,
    ) {
        match self.next_expectation(method_call.get_member()) {
            Expectation::NameHasOwner {
                service_name,
                has_owner,
                error,
            } => {
                assert_method(method_call, "NameHasOwner");
                let mut reader = MessageReader::new(method_call);
                let mut received_service_name = String::new();
                assert!(reader.pop_string(&mut received_service_name));
                assert_eq!(received_service_name, service_name);
                let response = if error {
                    // Simulates an error with a null response.
                    None
                } else {
                    let mut response = Message::empty_response();
                    MessageWriter::new(&mut response).append_bool(has_owner);
                    Some(response)
                };
                self.queue.post(move || callback(response));
            }
            Expectation::ListActivatableNames { activatable_names } => {
                assert_method(method_call, "ListActivatableNames");
                let mut response = Message::empty_response();
                MessageWriter::new(&mut response).append_array_of_strings(&activatable_names);
                self.queue.post(move || callback(Some(response)));
            }
            Expectation::StartServiceByName { .. } => {
                panic!("StartServiceByName is called with CallMethod");
            }
        }
    }

    fn call_method_with_error_response(
        &self,
        method_call: &Message,
        _timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<Message>, Option<Message>)>,
    ) {
        match self.next_expectation(method_call.get_member()) {
            Expectation::StartServiceByName {
                service_name,
                reply_code,
            } => {
                assert_method(method_call, "StartServiceByName");
                let mut reader = MessageReader::new(method_call);
                let mut received_service_name = String::new();
                let mut flags = 0;
                assert!(reader.pop_string(&mut received_service_name));
                assert!(reader.pop_uint32(&mut flags));
                assert_eq!(received_service_name, service_name);
                assert_eq!(flags, 0);
                let mut response = Message::empty_response();
                MessageWriter::new(&mut response).append_uint32(reply_code);
                self.queue.post(move || callback(Some(response), None));
            }
            _ => panic!("CallMethodWithErrorResponse is called for another method"),
        }
    }
}

/// The bus of `dbus::MockBus`, whose object proxy is always `proxy`.
struct FakeBus {
    proxy: Rc<FakeProxy>,
}

impl Bus for FakeBus {
    fn get_object_proxy(&self, service_name: &str, object_path: &str) -> Rc<dyn ObjectProxy> {
        assert_eq!(service_name, DBUS_SERVICE_DBUS);
        assert_eq!(object_path, DBUS_PATH_DBUS);
        self.proxy.clone()
    }
}

struct CheckForServiceAndStartTest {
    queue: TaskQueue,
    proxy: Rc<FakeProxy>,
    bus: Rc<FakeBus>,
}

impl CheckForServiceAndStartTest {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let proxy = Rc::new(FakeProxy {
            queue: queue.clone(),
            expectations: RefCell::new(VecDeque::new()),
        });
        let bus = Rc::new(FakeBus {
            proxy: Rc::clone(&proxy),
        });
        Self { queue, proxy, bus }
    }

    fn expect(&self, expectation: Expectation) {
        self.proxy.expectations.borrow_mut().push_back(expectation);
    }

    fn expect_name_has_owner(&self, service_name: &str, has_owner: bool, error: bool) {
        self.expect(Expectation::NameHasOwner {
            service_name: service_name.to_string(),
            has_owner,
            error,
        });
    }

    fn expect_list_activatable_names(&self, activatable_names: &[&str]) {
        self.expect(Expectation::ListActivatableNames {
            activatable_names: activatable_names.iter().map(|s| s.to_string()).collect(),
        });
    }

    fn expect_start_service_by_name(&self, service_name: &str, reply_code: u32) {
        self.expect(Expectation::StartServiceByName {
            service_name: service_name.to_string(),
            reply_code,
        });
    }

    /// Runs the check, and returns what the callback got. The callback must run.
    fn run_check_for_service_and_start(&self, service_name: &str) -> Option<bool> {
        let result: Rc<Cell<Option<Option<bool>>>> = Rc::new(Cell::new(None));
        let result_for_callback = Rc::clone(&result);
        let bus: Rc<dyn Bus> = self.bus.clone();
        check_for_service_and_start(
            bus,
            service_name,
            Box::new(move |service_started| result_for_callback.set(Some(service_started))),
        );
        self.queue.run_until_idle();
        result.get().expect("the callback ran")
    }
}

#[test]
fn service_already_running() {
    let test = CheckForServiceAndStartTest::new();
    let service_name = "org.example.Service";
    test.expect_name_has_owner(service_name, true, false);
    let service_started = test.run_check_for_service_and_start(service_name);
    assert_eq!(service_started, Some(true));
}

#[test]
fn service_not_running_but_activatable() {
    let test = CheckForServiceAndStartTest::new();
    let service_name = "org.example.Service";
    test.expect_name_has_owner(service_name, false, false);
    test.expect_list_activatable_names(&[service_name, "org.other.Service"]);
    test.expect_start_service_by_name(service_name, DBUS_START_REPLY_SUCCESS);
    let service_started = test.run_check_for_service_and_start(service_name);
    assert_eq!(service_started, Some(true));
}

#[test]
fn service_not_running_and_not_activatable() {
    let test = CheckForServiceAndStartTest::new();
    let service_name = "org.example.Service";
    test.expect_name_has_owner(service_name, false, false);
    test.expect_list_activatable_names(&["org.other.Service"]);
    let service_started = test.run_check_for_service_and_start(service_name);
    assert_eq!(service_started, Some(false));
}

#[test]
fn name_has_owner_error() {
    let test = CheckForServiceAndStartTest::new();
    let service_name = "org.example.Service";
    // Simulates an error.
    test.expect_name_has_owner(service_name, false, true);
    let service_started = test.run_check_for_service_and_start(service_name);
    assert_eq!(service_started, None);
}
