// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only fakes for this crate: an in-memory `LibDbus` and a `Transport`
//! over it. The `LibDbus` is the one of `device-bluetooth-s3`'s
//! `exported_callback_manager` tests, copied because test code is private to
//! its crate. The `Transport` has no connection, as the `NoConnection` of
//! `dbus-s2`'s tests has none.

use std::cell::RefCell;
use std::rc::Rc;

use dbus_s1::error::Error;
use dbus_s1::libdbus::{
    Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_METHOD_RETURN,
    DBUS_TYPE_INVALID,
};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::transport::{
    BusKind, ConnectionHooks, ExportedObject, FilterKey, HandlerResult, ObjectManager,
    ObjectPathVTable, Transport,
};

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

thread_local! {
    static SENT_CALLS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    static REPLIES: RefCell<std::collections::VecDeque<FakeMessage>> = RefCell::default();
}

/// The method calls that the bus has sent on this thread, as the object path
/// and the member of each call.
pub fn sent_calls() -> Vec<(String, String)> {
    SENT_CALLS.with(|sent| sent.borrow().clone())
}

/// A message: the header fields that the code reads, and the arguments.

#[derive(Clone)]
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
        let children: Vec<Value> = match values {
            FixedSlice::Byte(v) => v.iter().map(|x| Value::Basic(Basic::Byte(*x))).collect(),
            FixedSlice::Int32(v) => v.iter().map(|x| Value::Basic(Basic::Int32(*x))).collect(),
            FixedSlice::Uint32(v) => v.iter().map(|x| Value::Basic(Basic::Uint32(*x))).collect(),
            FixedSlice::Double(v) => v.iter().map(|x| Value::Basic(Basic::Double(*x))).collect(),
        };
        // The iterator is the array that was opened, so the elements go into it
        // directly, as `dbus_message_iter_append_fixed_array` does.
        iter.items.borrow_mut().extend(children);
        true
    }

    fn iter_get_fixed_array(iter: &FakeIter) -> Option<FixedVec> {
        // The iterator is over the elements of the array, as libdbus expects:
        // the fixed array is the rest of the elements, typed by the element
        // signature.
        let items = iter.items.borrow();
        let elements: Vec<&Value> = items.iter().skip(iter.index).collect();
        match iter.sig.as_str() {
            "y" => Some(FixedVec::Byte(collect_basic(&elements, |b| match b {
                Basic::Byte(v) => Some(*v),
                _ => None,
            }))),
            "i" => Some(FixedVec::Int32(collect_basic(&elements, |b| match b {
                Basic::Int32(v) => Some(*v),
                _ => None,
            }))),
            "u" => Some(FixedVec::Uint32(collect_basic(&elements, |b| match b {
                Basic::Uint32(v) => Some(*v),
                _ => None,
            }))),
            "d" => Some(FixedVec::Double(collect_basic(&elements, |b| match b {
                Basic::Double(v) => Some(*v),
                _ => None,
            }))),
            _ => None,
        }
    }

    fn close_fd(_fd: i32) {}
}

/// The `Transport` of the tests. It has no connection, so no call reaches a
/// peer. The tests of this crate never reach the bus functions that return an
/// exported object or an object manager, so those panic.
impl Transport for FakeLib {
    type Connection = ();
    type PendingCall = ();
    type Watch = usize;
    type Timeout = usize;
    type FdWatch = ();

    fn bus_get(_kind: BusKind, _private: bool) -> Result<(), Error> {
        Ok(())
    }
    fn connection_open(_address: &str, _private: bool) -> Result<(), Error> {
        Err(Error::default())
    }
    fn bus_register(_connection: &()) -> Result<(), Error> {
        Err(Error::default())
    }
    fn set_exit_on_disconnect(_connection: &(), _exit: bool) {}
    fn close(_connection: &()) {}
    fn add_filter(
        _connection: &(),
        _key: FilterKey,
        _filter: Rc<dyn Fn(&FakeMessage) -> HandlerResult>,
    ) -> bool {
        true
    }
    fn remove_filter(_connection: &(), _key: FilterKey) {}
    fn add_match(_connection: &(), _rule: &str) -> Result<(), Error> {
        Ok(())
    }
    fn remove_match(_connection: &(), _rule: &str) -> Result<(), Error> {
        Ok(())
    }
    fn request_name(_connection: &(), _name: &str, _flags: i32) -> i32 {
        0
    }
    fn release_name(_connection: &(), _name: &str) -> i32 {
        0
    }
    fn send_with_reply_and_block(
        _connection: &(),
        _request: &FakeMessage,
        _timeout_ms: i32,
    ) -> Result<FakeMessage, Option<Error>> {
        Err(None)
    }
    fn send_with_reply(_connection: &(), request: &FakeMessage, _timeout_ms: i32) -> Option<()> {
        SENT_CALLS.with(|sent| {
            sent.borrow_mut().push((
                Self::message_path(request).unwrap_or_default(),
                Self::message_member(request).unwrap_or_default(),
            ))
        });
        let reply = Self::message_new_method_return(request)?;
        REPLIES.with(|replies| replies.borrow_mut().push_back(reply));
        Some(())
    }
    fn send(_connection: &(), _request: &FakeMessage) -> Option<u32> {
        None
    }
    fn message_ref(message: &FakeMessage) -> FakeMessage {
        message.clone()
    }
    fn pending_set_notify(_pending: &(), notify: Box<dyn FnOnce(&())>) -> bool {
        // The reply is already there, so the notification runs at once.
        notify(&());
        true
    }
    fn pending_steal_reply(_pending: &()) -> Option<FakeMessage> {
        REPLIES.with(|replies| replies.borrow_mut().pop_front())
    }
    fn pending_cancel(_pending: &()) {}
    fn pending_key(_pending: &()) -> usize {
        0
    }
    fn set_connection_hooks(_connection: &(), _hooks: Rc<dyn ConnectionHooks<Self>>) -> bool {
        true
    }
    fn try_register_object_path(
        _connection: &(),
        _path: &str,
        _vtable: Rc<dyn ObjectPathVTable<Self>>,
        _fallback: bool,
    ) -> Result<(), Error> {
        Ok(())
    }
    fn unregister_object_path(_connection: &(), _path: &str) -> bool {
        true
    }
    fn unique_name(_connection: &()) -> Option<String> {
        None
    }
    fn dispatch_status_data_remains(_connection: &()) -> bool {
        false
    }
    fn dispatch(_connection: &()) -> bool {
        false
    }
    fn watch_key(watch: &usize) -> usize {
        *watch
    }
    fn watch_enabled(_watch: &usize) -> bool {
        true
    }
    fn watch_flags(_watch: &usize) -> u32 {
        0
    }
    fn watch_unix_fd(_watch: &usize) -> i32 {
        -1
    }
    fn watch_handle(_watch: &usize, _flags: u32) -> bool {
        true
    }
    fn watch_fd(_fd: i32, _writable: bool, _on_ready: Rc<dyn Fn()>) {}
    fn timeout_key(timeout: &usize) -> usize {
        *timeout
    }
    fn timeout_enabled(_timeout: &usize) -> bool {
        true
    }
    fn timeout_interval_ms(_timeout: &usize) -> i64 {
        0
    }
    fn timeout_handle(_timeout: &usize) -> bool {
        true
    }
    fn new_exported_object(_bus: &Rc<Bus<Self>>, _path: &ObjectPath) -> Rc<dyn ExportedObject> {
        unreachable!("the tests of this crate do not export objects through the bus")
    }
    fn new_object_manager(
        _bus: &Rc<Bus<Self>>,
        _service: &str,
        _path: &ObjectPath,
    ) -> Rc<dyn ObjectManager> {
        unreachable!("the tests of this crate do not create object managers")
    }
}

/// The values of the basic elements that `pick` accepts, in order.
fn collect_basic<T>(elements: &[&Value], pick: impl Fn(&Basic) -> Option<T>) -> Vec<T> {
    elements
        .iter()
        .filter_map(|v| match v {
            Value::Basic(b) => pick(b),
            _ => None,
        })
        .collect()
}
