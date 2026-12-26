// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An in-memory libdbus for the unit tests of this crate.
//!
//! Messages keep their arguments as a tree of [`Node`]s, with containers as
//! nodes that hold their children. The iterators walk that tree and append to
//! it the way libdbus does. [`FakeBus`] is the libdbus and the transport at
//! once, as in `dbus-s2`'s own tests. It has no connections: a bus cannot be
//! opened, and the calls that need one fail.

use std::cell::RefCell;
use std::rc::Rc;

use dbus_s1::error::Error;
use dbus_s1::libdbus::{
    Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_METHOD_RETURN,
    DBUS_TYPE_ARRAY, DBUS_TYPE_DICT_ENTRY, DBUS_TYPE_INVALID, DBUS_TYPE_STRUCT, DBUS_TYPE_VARIANT,
};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::transport::{
    BusKind, ConnectionHooks, ExportedObject, FilterKey, HandlerResult, ObjectManager,
    ObjectPathVTable, Transport,
};

/// A value in a message, a basic value or a container with its children.
#[derive(Clone, Debug)]
pub enum Node {
    /// A basic value.
    Basic(Basic),
    /// A container. `signature` is the element type for an array, the inner
    /// type for a variant, and unused otherwise.
    Container {
        kind: i32,
        signature: Option<String>,
        children: Vec<Node>,
    },
}

/// Shared list of values, so that an iterator appends to the message it came
/// from.
type Values = Rc<RefCell<Vec<Node>>>;

/// A message. Clones share the arguments, as a `DBusMessage*` does.
#[derive(Clone, Debug, Default)]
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
    body: Values,
}

impl FakeMessage {
    /// Returns the signature of the arguments, the `DBusMessage` signature.
    pub fn signature(&self) -> String {
        self.body.borrow().iter().map(node_signature).collect()
    }
}

/// Returns the D-Bus signature of a value.
fn node_signature(node: &Node) -> String {
    match node {
        Node::Basic(value) => char::from(value.dbus_type() as u8).to_string(),
        Node::Container {
            kind,
            signature,
            children,
        } => match *kind {
            DBUS_TYPE_ARRAY => format!("a{}", signature.clone().unwrap_or_default()),
            DBUS_TYPE_VARIANT => "v".to_string(),
            DBUS_TYPE_STRUCT => format!(
                "({})",
                children.iter().map(node_signature).collect::<String>()
            ),
            DBUS_TYPE_DICT_ENTRY => format!(
                "{{{}}}",
                children.iter().map(node_signature).collect::<String>()
            ),
            _ => String::new(),
        },
    }
}

/// An iterator over the values of a message, or the appender for them.
#[derive(Clone, Debug)]
pub struct FakeIter {
    /// The values at this level.
    items: Values,
    /// The position of the current value, for reading.
    pos: usize,
    /// For an appender of a container: its type and signature. None at the
    /// top level.
    open: Option<(i32, Option<String>)>,
}

impl FakeIter {
    fn empty() -> Self {
        Self {
            items: Rc::new(RefCell::new(Vec::new())),
            pos: 0,
            open: None,
        }
    }

    /// Returns a clone of the current value, if there is one.
    fn current(&self) -> Option<Node> {
        self.items.borrow().get(self.pos).cloned()
    }
}

/// The in-memory libdbus.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeBus;

/// A connection that a [`FakeBus`] never makes.
pub type NoConnection = ();

/// The `ExportedObject` of [`FakeBus`], which has nothing to unregister.
pub struct NoExportedObject;

impl ExportedObject for NoExportedObject {
    fn unregister(&self) {}
}

/// The `ObjectManager` of [`FakeBus`], which has nothing to clean up.
pub struct NoObjectManager;

impl ObjectManager for NoObjectManager {
    fn clean_up(&self) {}
}

/// Returns the elements of a fixed-size array, all of one basic type. The
/// type comes from the first element, so an empty list has none.
fn fixed_vec_of(children: &[Node]) -> Option<FixedVec> {
    let basics: Vec<&Basic> = children
        .iter()
        .map(|node| match node {
            Node::Basic(value) => Some(value),
            Node::Container { .. } => None,
        })
        .collect::<Option<Vec<&Basic>>>()?;
    match basics.first()? {
        Basic::Byte(_) => basics
            .iter()
            .map(|value| match value {
                Basic::Byte(byte) => Some(*byte),
                _ => None,
            })
            .collect::<Option<Vec<u8>>>()
            .map(FixedVec::Byte),
        Basic::Int32(_) => basics
            .iter()
            .map(|value| match value {
                Basic::Int32(number) => Some(*number),
                _ => None,
            })
            .collect::<Option<Vec<i32>>>()
            .map(FixedVec::Int32),
        Basic::Uint32(_) => basics
            .iter()
            .map(|value| match value {
                Basic::Uint32(number) => Some(*number),
                _ => None,
            })
            .collect::<Option<Vec<u32>>>()
            .map(FixedVec::Uint32),
        Basic::Double(_) => basics
            .iter()
            .map(|value| match value {
                Basic::Double(number) => Some(*number),
                _ => None,
            })
            .collect::<Option<Vec<f64>>>()
            .map(FixedVec::Double),
        _ => None,
    }
}

/// Returns true if `value` only has the characters of a D-Bus name.
fn is_name(value: &str, extra: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || extra.contains(c))
}

impl LibDbus for FakeBus {
    type Message = FakeMessage;
    type Iter = FakeIter;

    fn version() -> (i32, i32, i32) {
        (1, 12, 0)
    }

    fn message_new(message_type: i32) -> Option<FakeMessage> {
        Some(FakeMessage {
            message_type,
            ..FakeMessage::default()
        })
    }

    fn message_new_method_return(call: &FakeMessage) -> Option<FakeMessage> {
        Some(FakeMessage {
            message_type: DBUS_MESSAGE_TYPE_METHOD_RETURN,
            destination: call.sender.clone(),
            reply_serial: call.serial,
            ..FakeMessage::default()
        })
    }

    fn message_new_error(call: &FakeMessage, name: &str, text: &str) -> Option<FakeMessage> {
        let error = FakeMessage {
            message_type: DBUS_MESSAGE_TYPE_ERROR,
            destination: call.sender.clone(),
            error_name: Some(name.to_string()),
            reply_serial: call.serial,
            ..FakeMessage::default()
        };
        error
            .body
            .borrow_mut()
            .push(Node::Basic(Basic::String(text.to_string())));
        Some(error)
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
        Some(message.signature())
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

    fn validate_bus_name(value: &str) -> bool {
        is_name(value, ".-:")
    }

    fn validate_interface(value: &str) -> bool {
        is_name(value, ".")
    }

    fn validate_member(value: &str) -> bool {
        is_name(value, "")
    }

    fn validate_error_name(value: &str) -> bool {
        is_name(value, ".")
    }

    fn validate_signature(value: &str) -> bool {
        value.chars().all(|c| "ybnqiuxtdsogvhar(){}".contains(c))
    }

    fn iter_init(message: &FakeMessage) -> FakeIter {
        FakeIter {
            items: Rc::clone(&message.body),
            pos: 0,
            open: None,
        }
    }

    fn iter_init_append(message: &mut FakeMessage) -> FakeIter {
        FakeIter {
            items: Rc::clone(&message.body),
            pos: 0,
            open: None,
        }
    }

    fn iter_arg_type(iter: &FakeIter) -> i32 {
        match iter.current() {
            Some(Node::Basic(value)) => value.dbus_type(),
            Some(Node::Container { kind, .. }) => kind,
            None => DBUS_TYPE_INVALID,
        }
    }

    fn iter_get_basic(iter: &FakeIter) -> Option<Basic> {
        match iter.current() {
            Some(Node::Basic(value)) => Some(value),
            _ => None,
        }
    }

    fn iter_next(iter: &mut FakeIter) -> bool {
        iter.pos = iter.pos.saturating_add(1);
        iter.pos < iter.items.borrow().len()
    }

    fn iter_recurse(iter: &FakeIter) -> FakeIter {
        match iter.current() {
            Some(Node::Container { children, .. }) => FakeIter {
                items: Rc::new(RefCell::new(children)),
                pos: 0,
                open: None,
            },
            _ => FakeIter::empty(),
        }
    }

    fn iter_signature(iter: &FakeIter) -> Option<String> {
        iter.current().as_ref().map(node_signature)
    }

    fn iter_append_basic(iter: &mut FakeIter, value: &Basic) -> bool {
        iter.items.borrow_mut().push(Node::Basic(value.clone()));
        true
    }

    fn iter_open_container(
        _iter: &mut FakeIter,
        container_type: i32,
        signature: Option<&str>,
    ) -> Option<FakeIter> {
        Some(FakeIter {
            items: Rc::new(RefCell::new(Vec::new())),
            pos: 0,
            open: Some((container_type, signature.map(str::to_string))),
        })
    }

    fn iter_close_container(iter: &mut FakeIter, sub: &mut FakeIter) -> bool {
        let Some((kind, signature)) = sub.open.clone() else {
            return false;
        };
        let children = sub.items.borrow().clone();
        iter.items.borrow_mut().push(Node::Container {
            kind,
            signature,
            children,
        });
        true
    }

    fn iter_append_fixed_array(iter: &mut FakeIter, values: FixedSlice) -> bool {
        let children: Vec<Node> = match values {
            FixedSlice::Byte(items) => items.iter().map(|&v| Node::Basic(Basic::Byte(v))).collect(),
            FixedSlice::Int32(items) => items
                .iter()
                .map(|&v| Node::Basic(Basic::Int32(v)))
                .collect(),
            FixedSlice::Uint32(items) => items
                .iter()
                .map(|&v| Node::Basic(Basic::Uint32(v)))
                .collect(),
            FixedSlice::Double(items) => items
                .iter()
                .map(|&v| Node::Basic(Basic::Double(v)))
                .collect(),
        };
        iter.items.borrow_mut().extend(children);
        true
    }

    fn iter_get_fixed_array(iter: &FakeIter) -> Option<FixedVec> {
        let items = iter.items.borrow();
        fixed_vec_of(items.get(iter.pos..)?)
    }

    fn close_fd(_fd: i32) {}
}

impl Transport for FakeBus {
    type Connection = NoConnection;
    type PendingCall = ();
    type Watch = usize;
    type Timeout = usize;
    type FdWatch = ();

    fn bus_get(_kind: BusKind, _private: bool) -> Result<NoConnection, Error> {
        Err(Error::default())
    }

    fn connection_open(_address: &str, _private: bool) -> Result<NoConnection, Error> {
        Err(Error::default())
    }

    fn bus_register(_connection: &NoConnection) -> Result<(), Error> {
        Err(Error::default())
    }

    fn set_exit_on_disconnect(_connection: &NoConnection, _exit: bool) {}

    fn close(_connection: &NoConnection) {}

    fn add_filter(
        _connection: &NoConnection,
        _key: FilterKey,
        _filter: Rc<dyn Fn(&FakeMessage) -> HandlerResult>,
    ) -> bool {
        true
    }

    fn remove_filter(_connection: &NoConnection, _key: FilterKey) {}

    fn add_match(_connection: &NoConnection, _rule: &str) -> Result<(), Error> {
        Ok(())
    }

    fn remove_match(_connection: &NoConnection, _rule: &str) -> Result<(), Error> {
        Ok(())
    }

    fn request_name(_connection: &NoConnection, _name: &str, _flags: i32) -> i32 {
        0
    }

    fn release_name(_connection: &NoConnection, _name: &str) -> i32 {
        0
    }

    fn send_with_reply_and_block(
        _connection: &NoConnection,
        _request: &FakeMessage,
        _timeout_ms: i32,
    ) -> Result<FakeMessage, Option<Error>> {
        Err(None)
    }

    fn send_with_reply(
        _connection: &NoConnection,
        _request: &FakeMessage,
        _timeout_ms: i32,
    ) -> Option<()> {
        None
    }

    fn send(_connection: &NoConnection, _request: &FakeMessage) -> Option<u32> {
        None
    }

    fn message_ref(message: &FakeMessage) -> FakeMessage {
        message.clone()
    }

    fn pending_set_notify(_pending: &(), _notify: Box<dyn FnOnce(&())>) -> bool {
        true
    }

    fn pending_steal_reply(_pending: &()) -> Option<FakeMessage> {
        None
    }

    fn pending_cancel(_pending: &()) {}

    fn pending_key(_pending: &()) -> usize {
        0
    }

    fn set_connection_hooks(
        _connection: &NoConnection,
        _hooks: Rc<dyn ConnectionHooks<Self>>,
    ) -> bool {
        true
    }

    fn try_register_object_path(
        _connection: &NoConnection,
        _path: &str,
        _vtable: Rc<dyn ObjectPathVTable<Self>>,
        _fallback: bool,
    ) -> Result<(), Error> {
        Ok(())
    }

    fn unregister_object_path(_connection: &NoConnection, _path: &str) -> bool {
        true
    }

    fn unique_name(_connection: &NoConnection) -> Option<String> {
        None
    }

    fn dispatch_status_data_remains(_connection: &NoConnection) -> bool {
        false
    }

    fn dispatch(_connection: &NoConnection) -> bool {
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
        Rc::new(NoExportedObject)
    }

    fn new_object_manager(
        _bus: &Rc<Bus<Self>>,
        _service: &str,
        _path: &ObjectPath,
    ) -> Rc<dyn ObjectManager> {
        Rc::new(NoObjectManager)
    }
}
