// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls that the ports make to libdbus.
//!
//! libdbus is a third-party C library, so it is not ported. A port supplies an
//! implementation of [`LibDbus`], and the message types in this crate are
//! generic over it.
//!
//! Strings are passed as Rust strings. Where libdbus takes a C string, the
//! implementation sees the text up to the first NUL, as with `c_str()` in the
//! C++ code. Callers in this crate do that cut before calling.

/// `DBUS_TYPE_INVALID`, also the end of a message.
pub const DBUS_TYPE_INVALID: i32 = 0;
/// `DBUS_TYPE_BYTE`.
pub const DBUS_TYPE_BYTE: i32 = b'y' as i32;
/// `DBUS_TYPE_BOOLEAN`.
pub const DBUS_TYPE_BOOLEAN: i32 = b'b' as i32;
/// `DBUS_TYPE_INT16`.
pub const DBUS_TYPE_INT16: i32 = b'n' as i32;
/// `DBUS_TYPE_UINT16`.
pub const DBUS_TYPE_UINT16: i32 = b'q' as i32;
/// `DBUS_TYPE_INT32`.
pub const DBUS_TYPE_INT32: i32 = b'i' as i32;
/// `DBUS_TYPE_UINT32`.
pub const DBUS_TYPE_UINT32: i32 = b'u' as i32;
/// `DBUS_TYPE_INT64`.
pub const DBUS_TYPE_INT64: i32 = b'x' as i32;
/// `DBUS_TYPE_UINT64`.
pub const DBUS_TYPE_UINT64: i32 = b't' as i32;
/// `DBUS_TYPE_DOUBLE`.
pub const DBUS_TYPE_DOUBLE: i32 = b'd' as i32;
/// `DBUS_TYPE_STRING`.
pub const DBUS_TYPE_STRING: i32 = b's' as i32;
/// `DBUS_TYPE_OBJECT_PATH`.
pub const DBUS_TYPE_OBJECT_PATH: i32 = b'o' as i32;
/// `DBUS_TYPE_SIGNATURE`.
pub const DBUS_TYPE_SIGNATURE: i32 = b'g' as i32;
/// `DBUS_TYPE_UNIX_FD`.
pub const DBUS_TYPE_UNIX_FD: i32 = b'h' as i32;
/// `DBUS_TYPE_ARRAY`.
pub const DBUS_TYPE_ARRAY: i32 = b'a' as i32;
/// `DBUS_TYPE_STRUCT`.
pub const DBUS_TYPE_STRUCT: i32 = b'r' as i32;
/// `DBUS_TYPE_DICT_ENTRY`.
pub const DBUS_TYPE_DICT_ENTRY: i32 = b'e' as i32;
/// `DBUS_TYPE_VARIANT`.
pub const DBUS_TYPE_VARIANT: i32 = b'v' as i32;

/// `DBUS_MESSAGE_TYPE_INVALID`.
pub const DBUS_MESSAGE_TYPE_INVALID: i32 = 0;
/// `DBUS_MESSAGE_TYPE_METHOD_CALL`.
pub const DBUS_MESSAGE_TYPE_METHOD_CALL: i32 = 1;
/// `DBUS_MESSAGE_TYPE_METHOD_RETURN`.
pub const DBUS_MESSAGE_TYPE_METHOD_RETURN: i32 = 2;
/// `DBUS_MESSAGE_TYPE_ERROR`.
pub const DBUS_MESSAGE_TYPE_ERROR: i32 = 3;
/// `DBUS_MESSAGE_TYPE_SIGNAL`.
pub const DBUS_MESSAGE_TYPE_SIGNAL: i32 = 4;

/// A basic value, with the type that libdbus gives it.
#[derive(Clone, Debug, PartialEq)]
pub enum Basic {
    /// `DBUS_TYPE_BYTE`.
    Byte(u8),
    /// `DBUS_TYPE_BOOLEAN`.
    Boolean(bool),
    /// `DBUS_TYPE_INT16`.
    Int16(i16),
    /// `DBUS_TYPE_UINT16`.
    Uint16(u16),
    /// `DBUS_TYPE_INT32`.
    Int32(i32),
    /// `DBUS_TYPE_UINT32`.
    Uint32(u32),
    /// `DBUS_TYPE_INT64`.
    Int64(i64),
    /// `DBUS_TYPE_UINT64`.
    Uint64(u64),
    /// `DBUS_TYPE_DOUBLE`.
    Double(f64),
    /// `DBUS_TYPE_STRING`.
    String(String),
    /// `DBUS_TYPE_OBJECT_PATH`.
    ObjectPath(String),
    /// `DBUS_TYPE_SIGNATURE`.
    Signature(String),
    /// `DBUS_TYPE_UNIX_FD`. The descriptor is owned by the caller.
    UnixFd(i32),
}

impl Basic {
    /// Returns the D-Bus type code of the value.
    pub fn dbus_type(&self) -> i32 {
        match self {
            Basic::Byte(_) => DBUS_TYPE_BYTE,
            Basic::Boolean(_) => DBUS_TYPE_BOOLEAN,
            Basic::Int16(_) => DBUS_TYPE_INT16,
            Basic::Uint16(_) => DBUS_TYPE_UINT16,
            Basic::Int32(_) => DBUS_TYPE_INT32,
            Basic::Uint32(_) => DBUS_TYPE_UINT32,
            Basic::Int64(_) => DBUS_TYPE_INT64,
            Basic::Uint64(_) => DBUS_TYPE_UINT64,
            Basic::Double(_) => DBUS_TYPE_DOUBLE,
            Basic::String(_) => DBUS_TYPE_STRING,
            Basic::ObjectPath(_) => DBUS_TYPE_OBJECT_PATH,
            Basic::Signature(_) => DBUS_TYPE_SIGNATURE,
            Basic::UnixFd(_) => DBUS_TYPE_UNIX_FD,
        }
    }
}

/// A fixed-size array to append. Elements are copied into the message.
#[derive(Clone, Copy, Debug)]
pub enum FixedSlice<'a> {
    /// Elements of type `DBUS_TYPE_BYTE`.
    Byte(&'a [u8]),
    /// Elements of type `DBUS_TYPE_INT32`.
    Int32(&'a [i32]),
    /// Elements of type `DBUS_TYPE_UINT32`.
    Uint32(&'a [u32]),
    /// Elements of type `DBUS_TYPE_DOUBLE`.
    Double(&'a [f64]),
}

/// A fixed-size array read from a message. The elements are copied out.
#[derive(Clone, Debug, PartialEq)]
pub enum FixedVec {
    /// Elements of type `DBUS_TYPE_BYTE`.
    Byte(Vec<u8>),
    /// Elements of type `DBUS_TYPE_INT32`.
    Int32(Vec<i32>),
    /// Elements of type `DBUS_TYPE_UINT32`.
    Uint32(Vec<u32>),
    /// Elements of type `DBUS_TYPE_DOUBLE`.
    Double(Vec<f64>),
}

/// The libdbus calls that the message code makes.
///
/// Handles are opaque: `Message` is a `DBusMessage*` and `Iter` is a
/// `DBusMessageIter`. Dropping a `Message` handle unrefs it, as
/// `dbus_message_unref()` does. Getters return `None` where libdbus returns
/// `NULL`.
pub trait LibDbus {
    /// A `DBusMessage`.
    type Message: 'static;
    /// A `DBusMessageIter`.
    type Iter;

    /// Returns the libdbus version as major, minor and micro numbers.
    fn version() -> (i32, i32, i32);

    /// Creates a message of the given type, as `dbus_message_new()` does.
    fn message_new(message_type: i32) -> Option<Self::Message>;
    /// Creates a method return for a method call.
    fn message_new_method_return(call: &Self::Message) -> Option<Self::Message>;
    /// Creates an error reply for a method call.
    fn message_new_error(call: &Self::Message, name: &str, text: &str) -> Option<Self::Message>;

    /// Returns the type code of the message.
    fn message_type(message: &Self::Message) -> i32;
    /// Returns the destination header, if set.
    fn message_destination(message: &Self::Message) -> Option<String>;
    /// Returns the path header, if set.
    fn message_path(message: &Self::Message) -> Option<String>;
    /// Returns the interface header, if set.
    fn message_interface(message: &Self::Message) -> Option<String>;
    /// Returns the member header, if set.
    fn message_member(message: &Self::Message) -> Option<String>;
    /// Returns the error name header, if set.
    fn message_error_name(message: &Self::Message) -> Option<String>;
    /// Returns the sender header, if set.
    fn message_sender(message: &Self::Message) -> Option<String>;
    /// Returns the signature of the arguments, if any.
    fn message_signature(message: &Self::Message) -> Option<String>;
    /// Returns the serial number, or 0 if not set.
    fn message_serial(message: &Self::Message) -> u32;
    /// Returns the reply serial number, or 0 if not set.
    fn message_reply_serial(message: &Self::Message) -> u32;
    /// Returns whether the bus may start the destination service.
    fn message_auto_start(message: &Self::Message) -> bool;

    /// Sets the destination header. Returns false on failure.
    fn message_set_destination(message: &mut Self::Message, value: &str) -> bool;
    /// Sets the path header. Returns false on failure.
    fn message_set_path(message: &mut Self::Message, value: &str) -> bool;
    /// Sets the interface header. Returns false on failure.
    fn message_set_interface(message: &mut Self::Message, value: &str) -> bool;
    /// Sets the member header. Returns false on failure.
    fn message_set_member(message: &mut Self::Message, value: &str) -> bool;
    /// Sets the error name header. Returns false on failure.
    fn message_set_error_name(message: &mut Self::Message, value: &str) -> bool;
    /// Sets the sender header. Returns false on failure.
    fn message_set_sender(message: &mut Self::Message, value: &str) -> bool;
    /// Sets the serial number.
    fn message_set_serial(message: &mut Self::Message, serial: u32);
    /// Sets the reply serial number.
    fn message_set_reply_serial(message: &mut Self::Message, serial: u32);
    /// Sets whether the bus may start the destination service.
    fn message_set_auto_start(message: &mut Self::Message, auto_start: bool);

    /// Returns true if `value` is a valid bus name.
    fn validate_bus_name(value: &str) -> bool;
    /// Returns true if `value` is a valid interface name.
    fn validate_interface(value: &str) -> bool;
    /// Returns true if `value` is a valid member name.
    fn validate_member(value: &str) -> bool;
    /// Returns true if `value` is a valid error name.
    fn validate_error_name(value: &str) -> bool;
    /// Returns true if `value` is a valid D-Bus type signature.
    fn validate_signature(value: &str) -> bool;

    /// Makes an iterator over the arguments of a message. If the message has
    /// no arguments, the iterator's type is `DBUS_TYPE_INVALID`.
    fn iter_init(message: &Self::Message) -> Self::Iter;
    /// Makes an iterator that appends arguments to a message.
    fn iter_init_append(message: &mut Self::Message) -> Self::Iter;
    /// Returns the type code of the value at the iterator.
    fn iter_arg_type(iter: &Self::Iter) -> i32;
    /// Returns the basic value at the iterator, if its type is basic.
    fn iter_get_basic(iter: &Self::Iter) -> Option<Basic>;
    /// Moves the iterator to the next value. Returns false at the end.
    fn iter_next(iter: &mut Self::Iter) -> bool;
    /// Makes an iterator over the contents of the container at the iterator.
    fn iter_recurse(iter: &Self::Iter) -> Self::Iter;
    /// Returns the signature of the value at the iterator, if any.
    fn iter_signature(iter: &Self::Iter) -> Option<String>;
    /// Appends a basic value. Returns false on failure.
    fn iter_append_basic(iter: &mut Self::Iter, value: &Basic) -> bool;
    /// Opens a container for appending. `signature` is used for arrays and
    /// variants only.
    fn iter_open_container(
        iter: &mut Self::Iter,
        container_type: i32,
        signature: Option<&str>,
    ) -> Option<Self::Iter>;
    /// Closes a container opened with `iter_open_container`.
    fn iter_close_container(iter: &mut Self::Iter, sub: &mut Self::Iter) -> bool;
    /// Appends all elements of a fixed-size array. Returns false on failure.
    fn iter_append_fixed_array(iter: &mut Self::Iter, values: FixedSlice) -> bool;
    /// Returns all elements of the array at the iterator, if it is a fixed-size
    /// array of a supported element type.
    fn iter_get_fixed_array(iter: &Self::Iter) -> Option<FixedVec>;

    /// Closes a file descriptor that a message reader handed out.
    fn close_fd(fd: i32);
}
