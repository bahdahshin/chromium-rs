// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/exported_callback_manager_unittest.cc`.
//!
//! The C++ test uses a mock bus and a mock exported object. The mocks here are
//! a `LibDbus` that keeps the message arguments as values, and a bus that keeps
//! the handlers that are exported.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use dbus_s1::exported_object::{MethodCallCallback, OnExportedCallback, ResponseSender};
use dbus_s1::libdbus::{
    Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_METHOD_RETURN,
    DBUS_TYPE_ARRAY, DBUS_TYPE_INVALID,
};
use dbus_s1::message::{MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;

use super::{ExportCallbackBus, ExportMethodTarget, ExportedCallbackManager};
use crate::floss_dbus_client::FlossDBusClient;

const EXPORTED_CALLBACK_PATH: &str = "/org/chromium/some/callback";
const TEST_SENDER: &str = ":0.1";

/// One value of a message: a basic value, or a container with its children.
#[derive(Clone)]
enum Value {
    Basic(Basic),
    Container {
        kind: i32,
        sig: String,
        children: Rc<RefCell<Vec<Value>>>,
    },
}

fn value_type(value: &Value) -> i32 {
    match value {
        Value::Basic(basic) => basic.dbus_type(),
        Value::Container { kind, .. } => *kind,
    }
}

fn type_char(dbus_type: i32) -> String {
    char::from(u8::try_from(dbus_type).unwrap_or(b'?')).to_string()
}

fn value_signature(value: &Value) -> String {
    match value {
        Value::Basic(basic) => type_char(basic.dbus_type()),
        Value::Container { kind, sig, .. } => format!("{}{}", type_char(*kind), sig),
    }
}

/// A message: the header fields that the code reads, and the arguments.
pub struct FakeMessage {
    message_type: i32,
    destination: Option<String>,
    path: Option<String>,
    interface: Option<String>,
    member: Option<String>,
    error_name: Option<String>,
    sender: Option<String>,
    serial: u32,
    reply_serial: u32,
    auto_start: bool,
    args: Rc<RefCell<Vec<Value>>>,
}

impl FakeMessage {
    fn new(message_type: i32) -> Self {
        Self {
            message_type,
            destination: None,
            path: None,
            interface: None,
            member: None,
            error_name: None,
            sender: None,
            serial: 0,
            reply_serial: 0,
            auto_start: true,
            args: Rc::new(RefCell::new(Vec::new())),
        }
    }
}

/// An iterator over the arguments of a message, or over the children of a
/// container. `index` is the current value.
pub struct FakeIter {
    items: Rc<RefCell<Vec<Value>>>,
    index: usize,
    kind: i32,
    sig: String,
}

fn empty_iter() -> FakeIter {
    FakeIter {
        items: Rc::new(RefCell::new(Vec::new())),
        index: 0,
        kind: DBUS_TYPE_INVALID,
        sig: String::new(),
    }
}

/// The `LibDbus` of the tests.
pub struct FakeLib;

impl LibDbus for FakeLib {
    type Message = FakeMessage;
    type Iter = FakeIter;

    fn version() -> (i32, i32, i32) {
        (1, 12, 0)
    }

    fn message_new(message_type: i32) -> Option<FakeMessage> {
        Some(FakeMessage::new(message_type))
    }

    fn message_new_method_return(call: &FakeMessage) -> Option<FakeMessage> {
        let mut message = FakeMessage::new(DBUS_MESSAGE_TYPE_METHOD_RETURN);
        message.reply_serial = call.serial;
        message.destination = call.sender.clone();
        Some(message)
    }

    fn message_new_error(call: &FakeMessage, name: &str, text: &str) -> Option<FakeMessage> {
        let mut message = FakeMessage::new(DBUS_MESSAGE_TYPE_ERROR);
        message.reply_serial = call.serial;
        message.destination = call.sender.clone();
        message.error_name = Some(name.to_string());
        message
            .args
            .borrow_mut()
            .push(Value::Basic(Basic::String(text.to_string())));
        Some(message)
    }

    fn message_type(message: &FakeMessage) -> i32 {
        message.message_type
    }

    fn message_destination(message: &FakeMessage) -> Option<String> {
        message.destination.clone()
    }

    fn message_path(message: &FakeMessage) -> Option<String> {
        message.path.clone()
    }

    fn message_interface(message: &FakeMessage) -> Option<String> {
        message.interface.clone()
    }

    fn message_member(message: &FakeMessage) -> Option<String> {
        message.member.clone()
    }

    fn message_error_name(message: &FakeMessage) -> Option<String> {
        message.error_name.clone()
    }

    fn message_sender(message: &FakeMessage) -> Option<String> {
        message.sender.clone()
    }

    fn message_signature(message: &FakeMessage) -> Option<String> {
        Some(message.args.borrow().iter().map(value_signature).collect())
    }

    fn message_serial(message: &FakeMessage) -> u32 {
        message.serial
    }

    fn message_reply_serial(message: &FakeMessage) -> u32 {
        message.reply_serial
    }

    fn message_auto_start(message: &FakeMessage) -> bool {
        message.auto_start
    }

    fn message_set_destination(message: &mut FakeMessage, value: &str) -> bool {
        message.destination = Some(value.to_string());
        true
    }

    fn message_set_path(message: &mut FakeMessage, value: &str) -> bool {
        message.path = Some(value.to_string());
        true
    }

    fn message_set_interface(message: &mut FakeMessage, value: &str) -> bool {
        message.interface = Some(value.to_string());
        true
    }

    fn message_set_member(message: &mut FakeMessage, value: &str) -> bool {
        message.member = Some(value.to_string());
        true
    }

    fn message_set_error_name(message: &mut FakeMessage, value: &str) -> bool {
        message.error_name = Some(value.to_string());
        true
    }

    fn message_set_sender(message: &mut FakeMessage, value: &str) -> bool {
        message.sender = Some(value.to_string());
        true
    }

    fn message_set_serial(message: &mut FakeMessage, serial: u32) {
        message.serial = serial;
    }

    fn message_set_reply_serial(message: &mut FakeMessage, serial: u32) {
        message.reply_serial = serial;
    }

    fn message_set_auto_start(message: &mut FakeMessage, auto_start: bool) {
        message.auto_start = auto_start;
    }

    fn validate_bus_name(_value: &str) -> bool {
        true
    }

    fn validate_interface(_value: &str) -> bool {
        true
    }

    fn validate_member(_value: &str) -> bool {
        true
    }

    fn validate_error_name(_value: &str) -> bool {
        true
    }

    fn validate_signature(_value: &str) -> bool {
        true
    }

    fn iter_init(message: &FakeMessage) -> FakeIter {
        FakeIter {
            items: Rc::clone(&message.args),
            index: 0,
            kind: DBUS_TYPE_INVALID,
            sig: String::new(),
        }
    }

    fn iter_init_append(message: &mut FakeMessage) -> FakeIter {
        FakeIter {
            items: Rc::clone(&message.args),
            index: 0,
            kind: DBUS_TYPE_INVALID,
            sig: String::new(),
        }
    }

    fn iter_arg_type(iter: &FakeIter) -> i32 {
        let items = iter.items.borrow();
        items.get(iter.index).map_or(DBUS_TYPE_INVALID, value_type)
    }

    fn iter_get_basic(iter: &FakeIter) -> Option<Basic> {
        let items = iter.items.borrow();
        match items.get(iter.index) {
            Some(Value::Basic(basic)) => Some(basic.clone()),
            _ => None,
        }
    }

    fn iter_next(iter: &mut FakeIter) -> bool {
        iter.index += 1;
        iter.index < iter.items.borrow().len()
    }

    fn iter_recurse(iter: &FakeIter) -> FakeIter {
        let items = iter.items.borrow();
        match items.get(iter.index) {
            Some(Value::Container {
                kind,
                sig,
                children,
            }) => FakeIter {
                items: Rc::clone(children),
                index: 0,
                kind: *kind,
                sig: sig.clone(),
            },
            _ => empty_iter(),
        }
    }

    fn iter_signature(iter: &FakeIter) -> Option<String> {
        let items = iter.items.borrow();
        items.get(iter.index).map(value_signature)
    }

    fn iter_append_basic(iter: &mut FakeIter, value: &Basic) -> bool {
        iter.items.borrow_mut().push(Value::Basic(value.clone()));
        true
    }

    fn iter_open_container(
        _iter: &mut FakeIter,
        container_type: i32,
        signature: Option<&str>,
    ) -> Option<FakeIter> {
        Some(FakeIter {
            items: Rc::new(RefCell::new(Vec::new())),
            index: 0,
            kind: container_type,
            sig: signature.unwrap_or("").to_string(),
        })
    }

    fn iter_close_container(iter: &mut FakeIter, sub: &mut FakeIter) -> bool {
        iter.items.borrow_mut().push(Value::Container {
            kind: sub.kind,
            sig: sub.sig.clone(),
            children: Rc::clone(&sub.items),
        });
        true
    }

    fn iter_append_fixed_array(iter: &mut FakeIter, values: FixedSlice<'_>) -> bool {
        let (sig, children): (&str, Vec<Value>) = match values {
            FixedSlice::Byte(v) => (
                "y",
                v.iter().map(|x| Value::Basic(Basic::Byte(*x))).collect(),
            ),
            FixedSlice::Int32(v) => (
                "i",
                v.iter().map(|x| Value::Basic(Basic::Int32(*x))).collect(),
            ),
            FixedSlice::Uint32(v) => (
                "u",
                v.iter().map(|x| Value::Basic(Basic::Uint32(*x))).collect(),
            ),
            FixedSlice::Double(v) => (
                "d",
                v.iter().map(|x| Value::Basic(Basic::Double(*x))).collect(),
            ),
        };
        iter.items.borrow_mut().push(Value::Container {
            kind: DBUS_TYPE_ARRAY,
            sig: sig.to_string(),
            children: Rc::new(RefCell::new(children)),
        });
        true
    }

    fn iter_get_fixed_array(iter: &FakeIter) -> Option<FixedVec> {
        let items = iter.items.borrow();
        let Some(Value::Container {
            kind,
            sig,
            children,
        }) = items.get(iter.index)
        else {
            return None;
        };
        if *kind != DBUS_TYPE_ARRAY {
            return None;
        }
        let children = children.borrow();
        match sig.as_str() {
            "y" => Some(FixedVec::Byte(
                children
                    .iter()
                    .filter_map(|v| match v {
                        Value::Basic(Basic::Byte(b)) => Some(*b),
                        _ => None,
                    })
                    .collect(),
            )),
            "i" => Some(FixedVec::Int32(
                children
                    .iter()
                    .filter_map(|v| match v {
                        Value::Basic(Basic::Int32(b)) => Some(*b),
                        _ => None,
                    })
                    .collect(),
            )),
            "u" => Some(FixedVec::Uint32(
                children
                    .iter()
                    .filter_map(|v| match v {
                        Value::Basic(Basic::Uint32(b)) => Some(*b),
                        _ => None,
                    })
                    .collect(),
            )),
            "d" => Some(FixedVec::Double(
                children
                    .iter()
                    .filter_map(|v| match v {
                        Value::Basic(Basic::Double(b)) => Some(*b),
                        _ => None,
                    })
                    .collect(),
            )),
            _ => None,
        }
    }

    fn close_fd(_fd: i32) {}
}

/// The exported object of the test. Exporting records the handler and reports
/// success at once, as `FakeExportMethod` does.
#[derive(Default)]
pub struct FakeExportedObject {
    handlers: RefCell<HashMap<String, MethodCallCallback<FakeLib>>>,
}

impl ExportMethodTarget<FakeLib> for FakeExportedObject {
    fn export_method(
        self: Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: MethodCallCallback<FakeLib>,
        on_exported_callback: OnExportedCallback,
    ) {
        self.handlers
            .borrow_mut()
            .insert(method_name.to_string(), method_call_callback);
        on_exported_callback(interface_name, method_name, true);
    }
}

/// The bus of the test. It makes one exported object for each path.
#[derive(Default)]
pub struct FakeBus {
    exported: RefCell<HashMap<String, Rc<FakeExportedObject>>>,
}

impl ExportCallbackBus<FakeLib> for FakeBus {
    fn get_exported_object(
        &self,
        object_path: &ObjectPath,
    ) -> Option<Rc<dyn ExportMethodTarget<FakeLib>>> {
        let object = Rc::clone(
            self.exported
                .borrow_mut()
                .entry(object_path.value().to_string())
                .or_default(),
        );
        Some(object as Rc<dyn ExportMethodTarget<FakeLib>>)
    }

    fn unregister_exported_object(&self, object_path: &ObjectPath) {
        self.exported.borrow_mut().remove(object_path.value());
    }
}

/// The callback interface, `ISomeCallback` in the C++ test.
trait ISomeCallback {
    fn on_something_happened(&self, name: String, number: u32, status: bool);
    fn some_method(&self);
}

#[derive(Default)]
struct SomeCallback {
    // For test inspections.
    last_something_happened: RefCell<Option<(String, u32, bool)>>,
    some_method_called: Cell<bool>,
}

impl ISomeCallback for SomeCallback {
    fn on_something_happened(&self, name: String, number: u32, status: bool) {
        *self.last_something_happened.borrow_mut() = Some((name, number, status));
    }

    fn some_method(&self) {
        self.some_method_called.set(true);
    }
}

/// A method call to `member` on the exported callback path.
fn method_call(member: &str) -> MethodCall<FakeLib> {
    let mut call = MethodCall::<FakeLib>::new("some.interface", member);
    call.set_path(&ObjectPath::new(EXPORTED_CALLBACK_PATH));
    call.set_sender(TEST_SENDER);
    call.set_serial(1);
    call
}

/// Runs the exported handler for `method` and returns its reply.
fn call_handler(
    bus: &FakeBus,
    method: &str,
    call: &MethodCall<FakeLib>,
) -> Option<Box<Response<FakeLib>>> {
    let object = Rc::clone(bus.exported.borrow().get(EXPORTED_CALLBACK_PATH)?);
    let reply: Rc<RefCell<Option<Box<Response<FakeLib>>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&reply);
    {
        let handlers = object.handlers.borrow();
        let handler = handlers.get(method)?;
        handler.run(
            call,
            Box::new(move |response: Option<Box<Response<FakeLib>>>| {
                *sink.borrow_mut() = response;
            }) as ResponseSender<FakeLib>,
        );
    }
    let response = reply.borrow_mut().take();
    response
}

#[test]
fn test_method_handler() {
    // TEST_F(ExportedCallbackManagerTest, TestMethodHandler).
    let bus = Rc::new(FakeBus::default());
    let mut manager =
        ExportedCallbackManager::<FakeLib, dyn ISomeCallback>::new("org.example.interface");
    manager.init(bus.clone());

    manager.add_method(
        "OnSomethingHappened",
        |target: &(dyn ISomeCallback + 'static), (name, number, status): (String, u32, bool)| {
            target.on_something_happened(name, number, status);
        },
    );
    manager.add_method(
        "SomeMethod",
        |target: &(dyn ISomeCallback + 'static), (): ()| {
            target.some_method();
        },
    );

    let some_callback = Rc::new(SomeCallback::default());
    let some_callback_dyn: Rc<dyn ISomeCallback> = some_callback.clone();
    assert!(manager.export_callback(
        &ObjectPath::new(EXPORTED_CALLBACK_PATH),
        Rc::downgrade(&some_callback_dyn),
        Box::new(|| {}),
    ));

    // TestSomethingHappenedWrongParameters.
    {
        let mut call = method_call("OnSomethingHappened");
        {
            let mut writer = MessageWriter::new(Some(&mut *call));
            writer.append_string("foo");
            // Wrong data type, uint32 expected.
            writer.append_bool(true);
        }

        let saved_response = call_handler(&bus, "OnSomethingHappened", &call);
        let saved_response = saved_response.expect("the handler replies");
        assert_eq!(
            FlossDBusClient::ERROR_INVALID_PARAMETERS,
            saved_response.get_error_name()
        );

        let mut error_message = String::new();
        let mut reader = MessageReader::new(Some(&**saved_response));
        let _ = reader.pop_string(&mut error_message);
        assert_eq!(
            "Cannot parse the 2th parameter, expected type signature 'u' (uint32), got 'b'",
            error_message
        );
    }

    // TestSomethingHappenedRightParameters.
    {
        let mut call = method_call("OnSomethingHappened");
        {
            let mut writer = MessageWriter::new(Some(&mut *call));
            writer.append_string("foo");
            writer.append_uint32(10);
            writer.append_bool(true);
        }

        let saved_response = call_handler(&bus, "OnSomethingHappened", &call);
        let saved_response = saved_response.expect("the handler replies");
        assert_eq!("", saved_response.get_error_name());

        assert_eq!(
            Some(("foo".to_string(), 10, true)),
            *some_callback.last_something_happened.borrow()
        );
    }

    // TestSomeMethod.
    {
        let call = method_call("SomeMethod");
        let saved_response = call_handler(&bus, "SomeMethod", &call);
        let saved_response = saved_response.expect("the handler replies");
        assert_eq!("", saved_response.get_error_name());

        assert!(some_callback.some_method_called.get());
    }

    // The callback is gone, so the handler replies that it does not exist.
    drop(some_callback_dyn);
    drop(some_callback);
    {
        let call = method_call("SomeMethod");
        let saved_response = call_handler(&bus, "SomeMethod", &call);
        let saved_response = saved_response.expect("the handler replies");
        assert_eq!(
            FlossDBusClient::ERROR_DOES_NOT_EXIST,
            saved_response.get_error_name()
        );
    }
}
