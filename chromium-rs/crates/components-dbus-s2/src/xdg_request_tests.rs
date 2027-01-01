// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/xdg/request_unittest.cc`.
//!
//! The bus and the object proxies are fakes. They record the paths that the
//! request uses, and keep the reply callbacks, so that a test decides when a
//! reply or a signal arrives.

use std::cell::RefCell;
use std::rc::Rc;

use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;

use crate::fake_libdbus::FakeLib;
use crate::read_value::read_value;
use crate::write_value::write_value;
use crate::xdg_request::{
    xdg_desktop_portal_request_path, Dictionary, PortalBus, PortalProxy, Request, ResponseCallback,
    ResponseError, Results,
};

const CONNECTION_NAME: &str = ":1.2";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const TEST_INTERFACE: &str = "org.freedesktop.portal.Inhibit";
const TEST_METHOD: &str = "Inhibit";
const PORTAL_SERVICE_NAME: &str = "org.freedesktop.portal.Desktop";
const OLD_PORTAL_REQUEST_PATH: &str = "/org/freedesktop/portal/desktop/request/1_2/old";

type MethodCallback = Box<dyn FnOnce(Option<&Response<FakeLib>>, Option<&ErrorResponse<FakeLib>>)>;
type SignalCallback = Rc<dyn Fn(&Signal<FakeLib>)>;

/// What the test fixture records.
#[derive(Default)]
struct State {
    request_path: ObjectPath,
    method_callback: Option<MethodCallback>,
    signal_callback: Option<SignalCallback>,
    requested_paths: Vec<ObjectPath>,
    removed_paths: Vec<ObjectPath>,
    closed_paths: Vec<ObjectPath>,
    results: Vec<Results>,
}

/// An object proxy. The portal proxy takes the method call, and the request
/// proxy gets the signal connection and the close calls.
struct FakeProxy {
    is_portal: bool,
    state: Rc<RefCell<State>>,
}

/// The bus. Every request object proxy is the same fake.
struct FakeBus {
    state: Rc<RefCell<State>>,
    request_proxy: Rc<FakeProxy>,
}

impl PortalBus for FakeBus {
    type Lib = FakeLib;
    type Proxy = FakeProxy;

    fn connection_name(&self) -> String {
        CONNECTION_NAME.to_string()
    }

    fn get_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
    ) -> Rc<FakeProxy> {
        assert_eq!(service_name, PORTAL_SERVICE_NAME);
        self.state
            .borrow_mut()
            .requested_paths
            .push(object_path.clone());
        Rc::clone(&self.request_proxy)
    }

    fn remove_object_proxy(
        self: &Rc<Self>,
        service_name: &str,
        object_path: &ObjectPath,
        _callback: Box<dyn FnOnce()>,
    ) -> bool {
        assert_eq!(service_name, PORTAL_SERVICE_NAME);
        self.state
            .borrow_mut()
            .removed_paths
            .push(object_path.clone());
        true
    }
}

impl PortalProxy for FakeProxy {
    type Lib = FakeLib;

    fn connect_to_signal(
        self: &Rc<Self>,
        interface_name: &str,
        signal_name: &str,
        signal_callback: SignalCallback,
        on_connected: Box<dyn FnOnce(&str, &str, bool)>,
    ) {
        assert!(!self.is_portal);
        assert_eq!(interface_name, REQUEST_INTERFACE);
        assert_eq!(signal_name, "Response");
        self.state.borrow_mut().signal_callback = Some(signal_callback);
        on_connected(interface_name, signal_name, true);
    }

    fn call_method(
        self: &Rc<Self>,
        method_call: &mut MethodCall<FakeLib>,
        _timeout_ms: i32,
        _callback: Box<dyn FnOnce(Option<&Response<FakeLib>>)>,
    ) {
        assert!(!self.is_portal);
        assert_eq!(method_call.get_interface(), REQUEST_INTERFACE);
        assert_eq!(method_call.get_member(), "Close");
        let mut state = self.state.borrow_mut();
        let last = state.requested_paths.last().cloned();
        if let Some(last) = last {
            state.closed_paths.push(last);
        }
    }

    fn call_method_with_error_response(
        self: &Rc<Self>,
        method_call: &mut MethodCall<FakeLib>,
        _timeout_ms: i32,
        callback: MethodCallback,
    ) {
        assert!(self.is_portal);
        assert_eq!(method_call.get_interface(), TEST_INTERFACE);
        assert_eq!(method_call.get_member(), TEST_METHOD);
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut flags = 0u32;
        assert!(reader.pop_uint32(&mut flags));
        let Some(mut options) = read_value::<FakeLib, Dictionary>(&mut reader) else {
            panic!("the options do not read");
        };
        let Some(token) = options.remove("handle_token") else {
            panic!("the options have no handle_token");
        };
        let mut token = token;
        let token: String = token.take::<String>().unwrap_or_default();
        let mut state = self.state.borrow_mut();
        state.request_path =
            ObjectPath::new(&xdg_desktop_portal_request_path(CONNECTION_NAME, &token));
        state.method_callback = Some(callback);
    }
}

/// The fixture of the tests: one bus, one portal proxy, and the request proxy.
struct Fixture {
    state: Rc<RefCell<State>>,
    bus: Rc<FakeBus>,
    portal_proxy: Rc<FakeProxy>,
}

impl Fixture {
    fn new() -> Self {
        let state = Rc::new(RefCell::new(State::default()));
        let request_proxy = Rc::new(FakeProxy {
            is_portal: false,
            state: Rc::clone(&state),
        });
        Self {
            bus: Rc::new(FakeBus {
                state: Rc::clone(&state),
                request_proxy,
            }),
            portal_proxy: Rc::new(FakeProxy {
                is_portal: true,
                state: Rc::clone(&state),
            }),
            state,
        }
    }

    fn result_callback(&self) -> ResponseCallback {
        let state = Rc::clone(&self.state);
        Box::new(move |results: Results| state.borrow_mut().results.push(results))
    }

    fn create_request(&self) -> Request<FakeBus> {
        Request::new(
            Rc::clone(&self.bus),
            &self.portal_proxy,
            TEST_INTERFACE,
            TEST_METHOD,
            Dictionary::new(),
            Some(self.result_callback()),
            |writer| write_value(writer, &8u32),
        )
    }

    fn create_long_lived_request(&self) -> Request<FakeBus> {
        Request::create_long_lived(
            Rc::clone(&self.bus),
            &self.portal_proxy,
            TEST_INTERFACE,
            TEST_METHOD,
            Dictionary::new(),
            self.result_callback(),
            |writer| write_value(writer, &8u32),
        )
    }

    fn request_path(&self) -> ObjectPath {
        self.state.borrow().request_path.clone()
    }

    /// Answers the method call with `path`, or with a failed reply if `None`.
    fn reply_to_method_call(&self, path: Option<ObjectPath>) {
        let callback = self.state.borrow_mut().method_callback.take();
        let Some(callback) = callback else {
            panic!("no method call is pending");
        };
        match path {
            None => callback(None, None),
            Some(path) => {
                let mut response = Response::<FakeLib>::create_empty();
                {
                    let mut writer = MessageWriter::new(Some(&mut **response));
                    writer.append_object_path(&path);
                }
                callback(Some(&response), None);
            }
        }
    }

    /// Emits the `Response` signal with `response_code` and no results.
    fn emit_response(&self, response_code: u32) {
        let callback = self.state.borrow().signal_callback.clone();
        let Some(callback) = callback else {
            panic!("no signal callback is connected");
        };
        let mut signal = Signal::<FakeLib>::new(REQUEST_INTERFACE, "Response");
        {
            let mut writer = MessageWriter::new(Some(&mut *signal));
            writer.append_uint32(response_code);
            let mut array_writer = MessageWriter::new(None);
            writer.open_array("{sv}", &mut array_writer);
            writer.close_container(&mut array_writer);
        }
        callback(&signal);
    }

    fn results_len(&self) -> usize {
        self.state.borrow().results.len()
    }

    fn results(&self) -> std::cell::Ref<'_, State> {
        self.state.borrow()
    }
}

fn path(value: &str) -> ObjectPath {
    ObjectPath::new(value)
}

#[test]
fn success_ends_request() {
    let fixture = Fixture::new();
    let request = fixture.create_request();
    fixture.reply_to_method_call(Some(fixture.request_path()));
    fixture.emit_response(0);
    assert_eq!(fixture.results_len(), 1);
    assert!(fixture.results().results[0].is_ok());
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
    drop(request);
    assert!(fixture.results().closed_paths.is_empty());
}

#[test]
fn destroyed_before_reply_is_closed() {
    let fixture = Fixture::new();
    let request = fixture.create_request();
    drop(request);
    assert!(fixture.results().closed_paths.is_empty());
    fixture.reply_to_method_call(Some(fixture.request_path()));
    assert!(fixture.results().results.is_empty());
    assert_eq!(fixture.results().closed_paths, vec![fixture.request_path()]);
    assert!(fixture.results().removed_paths.is_empty());
}

#[test]
fn destroyed_before_failed_reply() {
    let fixture = Fixture::new();
    let request = fixture.create_request();
    drop(request);
    fixture.reply_to_method_call(None);
    assert!(fixture.results().results.is_empty());
    assert!(fixture.results().closed_paths.is_empty());
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
}

#[test]
fn destroyed_before_old_portal_reply_is_closed() {
    let fixture = Fixture::new();
    let old_path = path(OLD_PORTAL_REQUEST_PATH);
    let request = fixture.create_request();
    drop(request);
    fixture.reply_to_method_call(Some(old_path.clone()));
    assert_eq!(fixture.results().closed_paths, vec![old_path]);
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
}

#[test]
fn old_portal_path_is_closed() {
    let fixture = Fixture::new();
    let old_path = path(OLD_PORTAL_REQUEST_PATH);
    let request = fixture.create_request();
    fixture.reply_to_method_call(Some(old_path.clone()));
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
    drop(request);
    assert_eq!(fixture.results().closed_paths, vec![old_path]);
}

#[test]
fn released_before_reply_is_not_closed() {
    let fixture = Fixture::new();
    let request = fixture.create_request();
    request.release();
    drop(request);
    fixture.reply_to_method_call(Some(fixture.request_path()));
    assert!(fixture.results().results.is_empty());
    assert!(fixture.results().closed_paths.is_empty());
}

#[test]
fn long_lived_success_keeps_request_open() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    fixture.reply_to_method_call(Some(fixture.request_path()));
    fixture.emit_response(0);
    assert_eq!(fixture.results_len(), 1);
    assert!(fixture.results().results[0].is_ok());
    assert!(fixture.results().removed_paths.is_empty());
    assert!(fixture.results().closed_paths.is_empty());
    drop(request);
    assert_eq!(fixture.results().closed_paths, vec![fixture.request_path()]);
}

#[test]
fn long_lived_without_response_is_closed() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    fixture.reply_to_method_call(Some(fixture.request_path()));
    assert!(fixture.results().results.is_empty());
    drop(request);
    assert!(fixture.results().results.is_empty());
    assert_eq!(fixture.results().closed_paths, vec![fixture.request_path()]);
}

#[test]
fn long_lived_failure_response_ends_request() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    fixture.reply_to_method_call(Some(fixture.request_path()));
    fixture.emit_response(2);
    assert_eq!(fixture.results_len(), 1);
    assert_eq!(
        fixture.results().results[0],
        Err(ResponseError::RequestCancelledOther)
    );
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
    drop(request);
    assert!(fixture.results().closed_paths.is_empty());
}

#[test]
fn long_lived_method_error_ends_request() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    fixture.reply_to_method_call(None);
    assert_eq!(fixture.results_len(), 1);
    assert_eq!(
        fixture.results().results[0],
        Err(ResponseError::MethodCallFailed)
    );
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
    drop(request);
    assert!(fixture.results().closed_paths.is_empty());
}

#[test]
fn long_lived_success_before_reply_keeps_request_open() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    fixture.emit_response(0);
    assert_eq!(fixture.results_len(), 1);
    assert!(fixture.results().results[0].is_ok());
    fixture.reply_to_method_call(Some(fixture.request_path()));
    assert!(fixture.results().closed_paths.is_empty());
    drop(request);
    assert_eq!(fixture.results().closed_paths, vec![fixture.request_path()]);
}

#[test]
fn long_lived_failure_before_reply_ends_request() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    fixture.emit_response(2);
    assert_eq!(fixture.results_len(), 1);
    assert!(fixture.results().results[0].is_err());
    drop(request);
    fixture.reply_to_method_call(Some(fixture.request_path()));
    assert!(fixture.results().closed_paths.is_empty());
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
}

#[test]
fn long_lived_destroyed_before_reply_is_closed() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    drop(request);
    assert!(fixture.results().closed_paths.is_empty());
    fixture.reply_to_method_call(Some(fixture.request_path()));
    assert!(fixture.results().results.is_empty());
    assert_eq!(fixture.results().closed_paths, vec![fixture.request_path()]);
    assert!(fixture.results().removed_paths.is_empty());
}

#[test]
fn long_lived_destroyed_before_failed_reply() {
    let fixture = Fixture::new();
    let request = fixture.create_long_lived_request();
    drop(request);
    fixture.reply_to_method_call(None);
    assert!(fixture.results().closed_paths.is_empty());
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
}

#[test]
fn long_lived_old_portal_path_is_closed() {
    let fixture = Fixture::new();
    let old_path = path(OLD_PORTAL_REQUEST_PATH);
    let request = fixture.create_long_lived_request();
    fixture.reply_to_method_call(Some(old_path.clone()));
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
    assert!(!fixture.results().requested_paths.is_empty());
    assert_eq!(fixture.results().requested_paths.last(), Some(&old_path));
    drop(request);
    assert_eq!(fixture.results().closed_paths, vec![old_path]);
}

#[test]
fn long_lived_destroyed_before_old_portal_reply_is_closed() {
    let fixture = Fixture::new();
    let old_path = path(OLD_PORTAL_REQUEST_PATH);
    let request = fixture.create_long_lived_request();
    drop(request);
    fixture.reply_to_method_call(Some(old_path.clone()));
    assert_eq!(fixture.results().closed_paths, vec![old_path]);
    assert_eq!(
        fixture.results().removed_paths,
        vec![fixture.request_path()]
    );
}
