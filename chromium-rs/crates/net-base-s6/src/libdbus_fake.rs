// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An in-memory libdbus for the unit tests of this crate.
//!
//! The message arguments are a tree of [`Node`]s: basic values, and containers
//! that hold their children. An appender adds to the tree the way
//! `dbus_message_iter_append_basic()` and the container calls do, and a reader
//! walks it.
//!
//! Only the argument calls are real. The header calls store what they are
//! given, and the name checks accept any non-empty name, so they are not
//! validators. The tests of this crate do not reach them. There are no file
//! descriptors, so [`LibDbus::close_fd`] does nothing. The depth limits of the
//! D-Bus specification are not applied by [`LibDbus::validate_signature`].

use std::cell::RefCell;
use std::rc::Rc;

use dbus_s1::libdbus::{
    Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_METHOD_RETURN,
    DBUS_TYPE_ARRAY, DBUS_TYPE_DICT_ENTRY, DBUS_TYPE_INVALID, DBUS_TYPE_STRUCT, DBUS_TYPE_VARIANT,
};

/// A value in a message: a basic value, or a container with its children.
#[derive(Clone, Debug)]
pub enum Node {
    /// A basic value.
    Basic(Basic),
    /// A container. `kind` is its type code. `signature` is the element
    /// signature of an array, the inner signature of a variant, and unused
    /// otherwise.
    Container {
        kind: i32,
        signature: Option<String>,
        children: Vec<Node>,
    },
}

/// A list of values that an appender adds to, shared with the message.
type Values = Rc<RefCell<Vec<Node>>>;

/// A message. Its arguments are shared with the iterators that read or append
/// them.
#[derive(Clone, Debug)]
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
            body: Rc::new(RefCell::new(Vec::new())),
        }
    }
}

/// An iterator over the arguments of a message, or an appender for them.
#[derive(Clone, Debug)]
pub struct FakeIter {
    /// The values at this level.
    items: Values,
    /// The position of the current value, for reading.
    pos: usize,
    /// For a reader of an array: the element signature.
    element_signature: Option<String>,
    /// For an appender of a container: its type code and signature.
    open: Option<(i32, Option<String>)>,
    /// True for an appender, false for a reader.
    appender: bool,
}

impl FakeIter {
    /// Returns a clone of the value at the position, if there is one.
    fn current(&self) -> Option<Node> {
        self.items.borrow().get(self.pos).cloned()
    }
}

/// The in-memory libdbus. Its handles are the types of [`FakeMessage`] and
/// [`FakeIter`].
pub struct FakeBus;

/// Returns the D-Bus signature of a value, as libdbus gives it.
fn node_signature(node: &Node) -> String {
    match node {
        Node::Basic(value) => char::from(value.dbus_type() as u8).to_string(),
        Node::Container {
            kind,
            signature,
            children,
        } => match *kind {
            DBUS_TYPE_ARRAY => format!("a{}", signature.as_deref().unwrap_or_default()),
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

/// Returns true if `c` is the type code of a basic type.
fn is_basic_signature_char(c: u8) -> bool {
    b"ybnqiuxtdsogh".contains(&c)
}

/// Parses one complete type of a signature starting at `pos`, as the D-Bus
/// specification defines it. Returns false if there is none.
fn parse_complete_type(signature: &[u8], pos: &mut usize) -> bool {
    let Some(&c) = signature.get(*pos) else {
        return false;
    };
    *pos += 1;
    match c {
        b'v' => true,
        b'a' => parse_complete_type(signature, pos),
        b'(' => {
            let mut members = 0;
            loop {
                if signature.get(*pos) == Some(&b')') {
                    *pos += 1;
                    return members > 0;
                }
                if !parse_complete_type(signature, pos) {
                    return false;
                }
                members += 1;
            }
        }
        b'{' => {
            let key_ok = match signature.get(*pos) {
                Some(&key) if is_basic_signature_char(key) => {
                    *pos += 1;
                    true
                }
                _ => false,
            };
            if !key_ok || !parse_complete_type(signature, pos) {
                return false;
            }
            if signature.get(*pos) == Some(&b'}') {
                *pos += 1;
                true
            } else {
                false
            }
        }
        _ => is_basic_signature_char(c),
    }
}

/// Returns the elements of a fixed-size array of the element signature.
/// Returns `None` if an element is a container or has another type.
fn fixed_vec(element_signature: &str, items: &[Node]) -> Option<FixedVec> {
    let basics = items
        .iter()
        .map(|node| match node {
            Node::Basic(value) => Some(value),
            Node::Container { .. } => None,
        })
        .collect::<Option<Vec<&Basic>>>()?;
    match element_signature {
        "y" => basics
            .iter()
            .map(|value| match value {
                Basic::Byte(v) => Some(*v),
                _ => None,
            })
            .collect::<Option<Vec<u8>>>()
            .map(FixedVec::Byte),
        "i" => basics
            .iter()
            .map(|value| match value {
                Basic::Int32(v) => Some(*v),
                _ => None,
            })
            .collect::<Option<Vec<i32>>>()
            .map(FixedVec::Int32),
        "u" => basics
            .iter()
            .map(|value| match value {
                Basic::Uint32(v) => Some(*v),
                _ => None,
            })
            .collect::<Option<Vec<u32>>>()
            .map(FixedVec::Uint32),
        "d" => basics
            .iter()
            .map(|value| match value {
                Basic::Double(v) => Some(*v),
                _ => None,
            })
            .collect::<Option<Vec<f64>>>()
            .map(FixedVec::Double),
        _ => None,
    }
}

impl LibDbus for FakeBus {
    type Message = FakeMessage;
    type Iter = FakeIter;

    fn version() -> (i32, i32, i32) {
        (1, 12, 0)
    }

    fn message_new(message_type: i32) -> Option<FakeMessage> {
        Some(FakeMessage::new(message_type))
    }

    fn message_new_method_return(_call: &FakeMessage) -> Option<FakeMessage> {
        Some(FakeMessage::new(DBUS_MESSAGE_TYPE_METHOD_RETURN))
    }

    fn message_new_error(_call: &FakeMessage, name: &str, text: &str) -> Option<FakeMessage> {
        let mut message = FakeMessage::new(DBUS_MESSAGE_TYPE_ERROR);
        message.error_name = Some(name.to_string());
        message
            .body
            .borrow_mut()
            .push(Node::Basic(Basic::String(text.to_string())));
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
        let signature: String = message.body.borrow().iter().map(node_signature).collect();
        (!signature.is_empty()).then_some(signature)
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
        !value.is_empty()
    }

    fn validate_interface(value: &str) -> bool {
        !value.is_empty()
    }

    fn validate_member(value: &str) -> bool {
        !value.is_empty()
    }

    fn validate_error_name(value: &str) -> bool {
        !value.is_empty()
    }

    fn validate_signature(value: &str) -> bool {
        let bytes = value.as_bytes();
        let mut pos = 0;
        while pos < bytes.len() {
            if !parse_complete_type(bytes, &mut pos) {
                return false;
            }
        }
        bytes.len() <= 255
    }

    fn iter_init(message: &FakeMessage) -> FakeIter {
        FakeIter {
            items: Rc::clone(&message.body),
            pos: 0,
            element_signature: None,
            open: None,
            appender: false,
        }
    }

    fn iter_init_append(message: &mut FakeMessage) -> FakeIter {
        FakeIter {
            items: Rc::clone(&message.body),
            pos: 0,
            element_signature: None,
            open: None,
            appender: true,
        }
    }

    fn iter_arg_type(iter: &FakeIter) -> i32 {
        if iter.appender {
            return DBUS_TYPE_INVALID;
        }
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
        if iter.appender {
            return false;
        }
        if iter.pos < iter.items.borrow().len() {
            iter.pos += 1;
        }
        iter.pos < iter.items.borrow().len()
    }

    fn iter_recurse(iter: &FakeIter) -> FakeIter {
        let (children, element_signature) = match iter.current() {
            Some(Node::Container {
                kind,
                signature,
                children,
            }) => (
                children,
                if kind == DBUS_TYPE_ARRAY {
                    signature
                } else {
                    None
                },
            ),
            _ => (Vec::new(), None),
        };
        FakeIter {
            items: Rc::new(RefCell::new(children)),
            pos: 0,
            element_signature,
            open: None,
            appender: false,
        }
    }

    fn iter_signature(iter: &FakeIter) -> Option<String> {
        if iter.appender {
            return None;
        }
        iter.current().as_ref().map(node_signature)
    }

    fn iter_append_basic(iter: &mut FakeIter, value: &Basic) -> bool {
        if !iter.appender {
            return false;
        }
        iter.items.borrow_mut().push(Node::Basic(value.clone()));
        true
    }

    fn iter_open_container(
        iter: &mut FakeIter,
        container_type: i32,
        signature: Option<&str>,
    ) -> Option<FakeIter> {
        if !iter.appender {
            return None;
        }
        Some(FakeIter {
            items: Rc::new(RefCell::new(Vec::new())),
            pos: 0,
            element_signature: None,
            open: Some((container_type, signature.map(str::to_string))),
            appender: true,
        })
    }

    fn iter_close_container(iter: &mut FakeIter, sub: &mut FakeIter) -> bool {
        let Some((kind, signature)) = sub.open.clone() else {
            return false;
        };
        if !iter.appender || !sub.appender {
            return false;
        }
        let children = std::mem::take(&mut *sub.items.borrow_mut());
        iter.items.borrow_mut().push(Node::Container {
            kind,
            signature,
            children,
        });
        true
    }

    fn iter_append_fixed_array(iter: &mut FakeIter, values: FixedSlice) -> bool {
        if !iter.appender {
            return false;
        }
        let nodes: Vec<Node> = match values {
            FixedSlice::Byte(v) => v.iter().map(|x| Node::Basic(Basic::Byte(*x))).collect(),
            FixedSlice::Int32(v) => v.iter().map(|x| Node::Basic(Basic::Int32(*x))).collect(),
            FixedSlice::Uint32(v) => v.iter().map(|x| Node::Basic(Basic::Uint32(*x))).collect(),
            FixedSlice::Double(v) => v.iter().map(|x| Node::Basic(Basic::Double(*x))).collect(),
        };
        iter.items.borrow_mut().extend(nodes);
        true
    }

    fn iter_get_fixed_array(iter: &FakeIter) -> Option<FixedVec> {
        if iter.appender {
            return None;
        }
        let element_signature = iter.element_signature.as_deref()?;
        let items = iter.items.borrow();
        let rest = items.get(iter.pos..)?;
        fixed_vec(element_signature, rest)
    }

    fn close_fd(_fd: i32) {}
}
