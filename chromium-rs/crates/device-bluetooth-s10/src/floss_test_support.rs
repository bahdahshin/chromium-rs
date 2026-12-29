// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only fakes of the bus of the Floss clients: [`FakeBus`], which answers
//! method calls with handlers and implements [`FlossClientBus`] and
//! [`ExportCallbackBus`], and [`FakeExported`], which keeps the exported
//! callbacks. Both use the in-memory `LibDbus` of [`crate::test_support`].
//!
//! The C++ tests use gmock mocks of `dbus::Bus`, `dbus::ObjectProxy` and
//! `dbus::ExportedObject`. A method call with no handler gets no reply, as a
//! gmock expectation without an action does.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use dbus_s1::exported_object::{MethodCallCallback, OnExportedCallback, ResponseSender};
use dbus_s1::message::{MessageReader, MessageType, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s3::exported_callback_manager::{ExportCallbackBus, ExportMethodTarget};

use crate::floss_client::{ErrorResponseCallback, FlossClientBus};
use crate::test_support::FakeLib;

/// The reply of a handler: `None` sends no reply.
pub type Reply = Option<Box<Response<FakeLib>>>;

/// A handler of the method calls of one member.
pub type Handler = Rc<dyn Fn(&MethodCall<FakeLib>) -> Reply>;

/// Makes a reply, which `write` fills in.
pub fn reply_with(write: impl FnOnce(&mut MessageWriter<FakeLib>)) -> Reply {
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        write(&mut writer);
    }
    Some(response)
}

/// A reply with no value.
pub fn empty_reply() -> Reply {
    reply_with(|_| {})
}

/// A reply with one `u32`, as the registration methods give.
pub fn uint32_reply(value: u32) -> Reply {
    reply_with(|writer| writer.append_uint32(value))
}

/// The bus of the tests. Its object proxies are the `(service, path)` pairs
/// given to [`FakeBus::new`], and its exported object is at one path.
pub struct FakeBus {
    /// The `(service, path)` pairs that have an object proxy.
    proxies: Vec<(String, String)>,
    /// The only path that has an exported object.
    exported_path: String,
    /// The handler of each member, which answers every call.
    handlers: RefCell<HashMap<String, Handler>>,
    /// Handlers that answer the next call of a member, in order.
    once: RefCell<HashMap<String, VecDeque<Handler>>>,
    /// How many times each member was called.
    calls: RefCell<HashMap<String, usize>>,
    /// The exported object of `exported_path`.
    pub exported: Rc<FakeExported>,
    /// The object paths that were unregistered.
    pub unregistered: RefCell<Vec<String>>,
    /// The method calls that were sent, as `(service, path, member)`.
    pub sent: RefCell<Vec<(String, String, String)>>,
    /// The members whose replies are held: their callbacks are kept, and the
    /// test runs them with [`Self::take_held`].
    hold: RefCell<Vec<String>>,
    /// The callbacks of the held calls, by member.
    held: RefCell<HashMap<String, VecDeque<ErrorResponseCallback<FakeLib>>>>,
}

impl FakeBus {
    /// A bus with the object proxies `proxies`, and an exported object at
    /// `exported_path`.
    pub fn new(proxies: &[(&str, &str)], exported_path: &str) -> Rc<Self> {
        Rc::new(Self {
            proxies: proxies
                .iter()
                .map(|(service, path)| (service.to_string(), path.to_string()))
                .collect(),
            exported_path: exported_path.to_string(),
            handlers: RefCell::new(HashMap::new()),
            once: RefCell::new(HashMap::new()),
            calls: RefCell::new(HashMap::new()),
            exported: Rc::new(FakeExported::default()),
            unregistered: RefCell::new(Vec::new()),
            sent: RefCell::new(Vec::new()),
            hold: RefCell::new(Vec::new()),
            held: RefCell::new(HashMap::new()),
        })
    }

    /// Answers every call of `member` with `handler`.
    pub fn on_call(&self, member: &str, handler: impl Fn(&MethodCall<FakeLib>) -> Reply + 'static) {
        self.handlers
            .borrow_mut()
            .insert(member.to_string(), Rc::new(handler));
    }

    /// Keeps the reply of the calls of `member` until [`Self::take_held`].
    pub fn hold(&self, member: &str) {
        self.hold.borrow_mut().push(member.to_string());
    }

    /// The callback of the oldest held call of `member`, which the test runs
    /// with its reply.
    pub fn take_held(&self, member: &str) -> Option<ErrorResponseCallback<FakeLib>> {
        self.held
            .borrow_mut()
            .get_mut(member)
            .and_then(VecDeque::pop_front)
    }

    /// How many times `member` was called.
    pub fn calls(&self, member: &str) -> usize {
        self.calls.borrow().get(member).copied().unwrap_or(0)
    }
}

impl FlossClientBus<FakeLib> for FakeBus {
    fn has_object_proxy(&self, service_name: &str, object_path: &ObjectPath) -> bool {
        self.proxies
            .iter()
            .any(|(service, path)| service == service_name && path == object_path.value())
    }

    fn call_method_with_error_response(
        &self,
        service_name: &str,
        object_path: &ObjectPath,
        method_call: &mut MethodCall<FakeLib>,
        _timeout_ms: i32,
        callback: ErrorResponseCallback<FakeLib>,
    ) {
        let member = method_call.get_member();
        *self.calls.borrow_mut().entry(member.clone()).or_insert(0) += 1;
        self.sent.borrow_mut().push((
            service_name.to_string(),
            object_path.value().to_string(),
            member.clone(),
        ));
        if self.hold.borrow().contains(&member) {
            self.held
                .borrow_mut()
                .entry(member.clone())
                .or_default()
                .push_back(callback);
            return;
        }
        let once = self
            .once
            .borrow_mut()
            .get_mut(&member)
            .and_then(VecDeque::pop_front);
        let handler = match once {
            Some(handler) => Some(handler),
            None => self.handlers.borrow().get(&member).cloned(),
        };
        let Some(handler) = handler else {
            return;
        };
        if let Some(response) = handler(&*method_call) {
            callback(Some(&*response), None);
        }
    }
}

impl ExportCallbackBus<FakeLib> for FakeBus {
    fn get_exported_object(
        &self,
        object_path: &ObjectPath,
    ) -> Option<Rc<dyn ExportMethodTarget<FakeLib>>> {
        if object_path.value() != self.exported_path {
            return None;
        }
        Some(Rc::clone(&self.exported) as Rc<dyn ExportMethodTarget<FakeLib>>)
    }

    fn unregister_exported_object(&self, object_path: &ObjectPath) {
        self.unregistered
            .borrow_mut()
            .push(object_path.value().to_string());
    }
}

/// The exported callbacks, by interface and method name. Each export is
/// reported as successful.
#[derive(Default)]
pub struct FakeExported {
    exports: RefCell<HashMap<(String, String), MethodCallCallback<FakeLib>>>,
    /// How many methods were exported.
    pub export_count: Cell<usize>,
}

impl FakeExported {
    /// Calls the exported method `method` on `interface`, as the daemon does.
    pub fn invoke(
        &self,
        interface: &str,
        method: &str,
        method_call: &MethodCall<FakeLib>,
        response_sender: ResponseSender<FakeLib>,
    ) {
        let callback = self
            .exports
            .borrow()
            .get(&(interface.to_string(), method.to_string()))
            .cloned();
        let Some(callback) = callback else {
            panic!("{method} is not exported");
        };
        callback.run(method_call, response_sender);
    }

    /// Whether `method` on `interface` is exported.
    pub fn is_exported(&self, interface: &str, method: &str) -> bool {
        self.exports
            .borrow()
            .contains_key(&(interface.to_string(), method.to_string()))
    }
}

impl ExportMethodTarget<FakeLib> for FakeExported {
    fn export_method(
        self: Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: MethodCallCallback<FakeLib>,
        on_exported_callback: OnExportedCallback,
    ) {
        self.exports.borrow_mut().insert(
            (interface_name.to_string(), method_name.to_string()),
            method_call_callback,
        );
        self.export_count.set(self.export_count.get() + 1);
        on_exported_callback(interface_name, method_name, true);
    }
}

/// A response sender that expects a normal reply.
pub fn expect_normal_response() -> ResponseSender<FakeLib> {
    Box::new(|response: Option<Box<Response<FakeLib>>>| {
        let response = response.expect("the reply is sent");
        assert_ne!(response.get_message_type(), MessageType::MessageError);
    })
}

/// Reads the arguments of a call with `read`, and reports whether all of them
/// were read and no data is left.
pub fn read_all_args(
    method_call: &MethodCall<FakeLib>,
    read: impl FnOnce(&mut MessageReader<FakeLib>) -> bool,
) -> bool {
    let mut reader = MessageReader::new(Some(&**method_call));
    read(&mut reader) && !reader.has_more_data()
}
