// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `dbus::Bus`, `dbus::ObjectProxy`, `dbus::Message`,
//! `dbus::MessageReader` and `dbus::MessageWriter` that the files of
//! `components/dbus/utils` use.
//!
//! The C++ messages are typed. Here a message is a list of values, with the
//! types that these files read and write: booleans, 32-bit unsigned integers,
//! strings and arrays of strings. The libdbus calls stay with the caller, which
//! implements [`Bus`] and [`ObjectProxy`].

use std::rc::Rc;

/// `DBUS_TIMEOUT_USE_DEFAULT` of libdbus, which `ObjectProxy::TIMEOUT_USE_DEFAULT`
/// also equals.
pub const TIMEOUT_USE_DEFAULT: i32 = -1;

/// `DBUS_SERVICE_DBUS`.
pub const DBUS_SERVICE_DBUS: &str = "org.freedesktop.DBus";
/// `DBUS_PATH_DBUS`.
pub const DBUS_PATH_DBUS: &str = "/org/freedesktop/DBus";
/// `DBUS_INTERFACE_DBUS`.
pub const DBUS_INTERFACE_DBUS: &str = "org.freedesktop.DBus";

/// `DBUS_START_REPLY_SUCCESS`: the reply of `StartServiceByName` when the
/// service was started.
pub const DBUS_START_REPLY_SUCCESS: u32 = 1;
/// `DBUS_START_REPLY_ALREADY_RUNNING`: the reply of `StartServiceByName` when
/// the service was already running.
pub const DBUS_START_REPLY_ALREADY_RUNNING: u32 = 2;

/// One argument of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbusValue {
    Bool(bool),
    Uint32(u32),
    String(String),
    ArrayOfStrings(Vec<String>),
}

/// A `dbus::Message`: a method call or a response, with its values in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    interface: String,
    member: String,
    values: Vec<DbusValue>,
}

impl Message {
    /// `dbus::MethodCall(interface, member)`.
    pub fn method_call(interface: &str, member: &str) -> Self {
        Self {
            interface: interface.to_string(),
            member: member.to_string(),
            values: Vec::new(),
        }
    }

    /// `dbus::Response::CreateEmpty()`.
    pub fn empty_response() -> Self {
        Self::default()
    }

    /// `MethodCall::GetInterface()`.
    pub fn get_interface(&self) -> &str {
        &self.interface
    }

    /// `MethodCall::GetMember()`.
    pub fn get_member(&self) -> &str {
        &self.member
    }

    /// The values of the message, in order.
    pub fn values(&self) -> &[DbusValue] {
        &self.values
    }
}

/// `dbus::MessageWriter`: appends values to a message.
pub struct MessageWriter<'a> {
    message: &'a mut Message,
}

impl<'a> MessageWriter<'a> {
    pub fn new(message: &'a mut Message) -> Self {
        Self { message }
    }

    pub fn append_bool(&mut self, value: bool) {
        self.message.values.push(DbusValue::Bool(value));
    }

    pub fn append_uint32(&mut self, value: u32) {
        self.message.values.push(DbusValue::Uint32(value));
    }

    pub fn append_string(&mut self, value: &str) {
        self.message
            .values
            .push(DbusValue::String(value.to_string()));
    }

    pub fn append_array_of_strings(&mut self, strings: &[String]) {
        self.message
            .values
            .push(DbusValue::ArrayOfStrings(strings.to_vec()));
    }
}

/// `dbus::MessageReader`: pops values from a message, in order. A pop that
/// finds a value of another type leaves the reader where it was and returns
/// false.
pub struct MessageReader<'a> {
    message: &'a Message,
    position: usize,
}

impl<'a> MessageReader<'a> {
    pub fn new(message: &'a Message) -> Self {
        Self {
            message,
            position: 0,
        }
    }

    /// `MessageReader::HasMoreData()`.
    pub fn has_more_data(&self) -> bool {
        self.position < self.message.values.len()
    }

    fn pop<T>(&mut self, take: impl FnOnce(&DbusValue) -> Option<T>) -> Option<T> {
        let value = take(self.message.values.get(self.position)?)?;
        self.position += 1;
        Some(value)
    }

    pub fn pop_bool(&mut self, value: &mut bool) -> bool {
        match self.pop(|v| match v {
            DbusValue::Bool(b) => Some(*b),
            _ => None,
        }) {
            Some(read) => {
                *value = read;
                true
            }
            None => false,
        }
    }

    pub fn pop_uint32(&mut self, value: &mut u32) -> bool {
        match self.pop(|v| match v {
            DbusValue::Uint32(n) => Some(*n),
            _ => None,
        }) {
            Some(read) => {
                *value = read;
                true
            }
            None => false,
        }
    }

    pub fn pop_string(&mut self, value: &mut String) -> bool {
        match self.pop(|v| match v {
            DbusValue::String(s) => Some(s.clone()),
            _ => None,
        }) {
            Some(read) => {
                *value = read;
                true
            }
            None => false,
        }
    }

    pub fn pop_array_of_strings(&mut self, strings: &mut Vec<String>) -> bool {
        match self.pop(|v| match v {
            DbusValue::ArrayOfStrings(list) => Some(list.clone()),
            _ => None,
        }) {
            Some(read) => {
                *strings = read;
                true
            }
            None => false,
        }
    }
}

/// `dbus::ObjectProxy`: the calls of one object of a service.
pub trait ObjectProxy {
    /// `CallMethod`. `callback` gets the response, or `None` on an error.
    fn call_method(
        &self,
        method_call: &Message,
        timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<Message>)>,
    );

    /// `CallMethodWithErrorResponse`. `callback` gets the response, or `None`,
    /// and the error response, or `None`.
    fn call_method_with_error_response(
        &self,
        method_call: &Message,
        timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<Message>, Option<Message>)>,
    );
}

/// `dbus::Bus`: the bus calls that these files make.
pub trait Bus {
    /// `GetObjectProxy(service_name, object_path)`.
    fn get_object_proxy(&self, service_name: &str, object_path: &str) -> Rc<dyn ObjectProxy>;
}
