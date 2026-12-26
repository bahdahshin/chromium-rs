// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/message.h` and `dbus/message.cc`.
//!
//! The messages are generic over the [`LibDbus`] calls, which the caller
//! supplies. See the crate documentation for what is left out.

use std::ops::{Deref, DerefMut};

use chromium_proto::wire::Message as WireMessage;

use crate::libdbus::{
    Basic, FixedSlice, FixedVec, LibDbus, DBUS_MESSAGE_TYPE_ERROR, DBUS_MESSAGE_TYPE_METHOD_CALL,
    DBUS_MESSAGE_TYPE_METHOD_RETURN, DBUS_MESSAGE_TYPE_SIGNAL, DBUS_TYPE_ARRAY, DBUS_TYPE_BOOLEAN,
    DBUS_TYPE_BYTE, DBUS_TYPE_DICT_ENTRY, DBUS_TYPE_DOUBLE, DBUS_TYPE_INT16, DBUS_TYPE_INT32,
    DBUS_TYPE_INT64, DBUS_TYPE_INVALID, DBUS_TYPE_OBJECT_PATH, DBUS_TYPE_SIGNATURE,
    DBUS_TYPE_STRING, DBUS_TYPE_STRUCT, DBUS_TYPE_UINT16, DBUS_TYPE_UINT32, DBUS_TYPE_UINT64,
    DBUS_TYPE_UNIX_FD, DBUS_TYPE_VARIANT,
};
use crate::object_path::ObjectPath;

/// Returns true if Unix FD passing is supported by the libdbus version.
///
/// The check is done at run time, as the libdbus version in use may differ
/// from the one used at compile time.
pub fn is_dbus_type_unix_fd_supported<L: LibDbus>() -> bool {
    let (major, minor, _micro) = L::version();
    major >= 1 && minor >= 4
}

/// The message types. Unknown codes are read as `MessageInvalid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageType {
    /// `DBUS_MESSAGE_TYPE_INVALID`.
    MessageInvalid,
    /// `DBUS_MESSAGE_TYPE_METHOD_CALL`.
    MessageMethodCall,
    /// `DBUS_MESSAGE_TYPE_METHOD_RETURN`.
    MessageMethodReturn,
    /// `DBUS_MESSAGE_TYPE_SIGNAL`.
    MessageSignal,
    /// `DBUS_MESSAGE_TYPE_ERROR`.
    MessageError,
}

impl MessageType {
    fn from_code(code: i32) -> Self {
        match code {
            DBUS_MESSAGE_TYPE_METHOD_CALL => Self::MessageMethodCall,
            DBUS_MESSAGE_TYPE_METHOD_RETURN => Self::MessageMethodReturn,
            DBUS_MESSAGE_TYPE_SIGNAL => Self::MessageSignal,
            DBUS_MESSAGE_TYPE_ERROR => Self::MessageError,
            _ => Self::MessageInvalid,
        }
    }
}

/// The data types of D-Bus values. Unknown codes are read as `InvalidData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    /// `DBUS_TYPE_INVALID`, also the end of a message.
    InvalidData,
    /// `DBUS_TYPE_BYTE`.
    Byte,
    /// `DBUS_TYPE_BOOLEAN`.
    Bool,
    /// `DBUS_TYPE_INT16`.
    Int16,
    /// `DBUS_TYPE_UINT16`.
    Uint16,
    /// `DBUS_TYPE_INT32`.
    Int32,
    /// `DBUS_TYPE_UINT32`.
    Uint32,
    /// `DBUS_TYPE_INT64`.
    Int64,
    /// `DBUS_TYPE_UINT64`.
    Uint64,
    /// `DBUS_TYPE_DOUBLE`.
    Double,
    /// `DBUS_TYPE_STRING`.
    String,
    /// `DBUS_TYPE_OBJECT_PATH`.
    ObjectPath,
    /// `DBUS_TYPE_SIGNATURE`.
    Signature,
    /// `DBUS_TYPE_ARRAY`.
    Array,
    /// `DBUS_TYPE_STRUCT`.
    Struct,
    /// `DBUS_TYPE_DICT_ENTRY`.
    DictEntry,
    /// `DBUS_TYPE_VARIANT`.
    Variant,
    /// `DBUS_TYPE_UNIX_FD`.
    UnixFd,
}

impl DataType {
    fn from_code(code: i32) -> Self {
        match code {
            DBUS_TYPE_BYTE => Self::Byte,
            DBUS_TYPE_BOOLEAN => Self::Bool,
            DBUS_TYPE_INT16 => Self::Int16,
            DBUS_TYPE_UINT16 => Self::Uint16,
            DBUS_TYPE_INT32 => Self::Int32,
            DBUS_TYPE_UINT32 => Self::Uint32,
            DBUS_TYPE_INT64 => Self::Int64,
            DBUS_TYPE_UINT64 => Self::Uint64,
            DBUS_TYPE_DOUBLE => Self::Double,
            DBUS_TYPE_STRING => Self::String,
            DBUS_TYPE_OBJECT_PATH => Self::ObjectPath,
            DBUS_TYPE_SIGNATURE => Self::Signature,
            DBUS_TYPE_ARRAY => Self::Array,
            DBUS_TYPE_STRUCT => Self::Struct,
            DBUS_TYPE_DICT_ENTRY => Self::DictEntry,
            DBUS_TYPE_VARIANT => Self::Variant,
            DBUS_TYPE_UNIX_FD => Self::UnixFd,
            _ => Self::InvalidData,
        }
    }
}

/// Returns the C string that libdbus would see: the text up to the first NUL.
fn c_str(text: &str) -> &str {
    text.split('\0').next().unwrap_or_default()
}

/// Returns the longest prefix of `text` of at most `max` bytes that ends on a
/// character boundary, as `base::TruncateUTF8ToByteSize()` does.
fn truncate_utf8_to_byte_size(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

fn append_string_header(header_name: &str, header_value: &str, output: &mut String) {
    if !header_value.is_empty() {
        *output += &format!("{header_name}: {header_value}\n");
    }
}

fn append_uint32_header(header_name: &str, header_value: u32, output: &mut String) {
    if header_value != 0 {
        *output += &format!("{header_name}: {header_value}\n");
    }
}

/// Returns the name of a message type, as `GetMessageTypeAsString()` does.
fn message_type_name(message_type: MessageType) -> &'static str {
    match message_type {
        MessageType::MessageInvalid => "MESSAGE_INVALID",
        MessageType::MessageMethodCall => "MESSAGE_METHOD_CALL",
        MessageType::MessageMethodReturn => "MESSAGE_METHOD_RETURN",
        MessageType::MessageSignal => "MESSAGE_SIGNAL",
        MessageType::MessageError => "MESSAGE_ERROR",
    }
}

/// Message is the base of D-Bus message types. Client code uses the subtypes
/// [`MethodCall`], [`Signal`], [`Response`] and [`ErrorResponse`].
pub struct Message<L: LibDbus> {
    raw: Option<L::Message>,
}

impl<L: LibDbus> Message<L> {
    /// Creates a message with no raw message. Used by the subtypes.
    fn new() -> Self {
        Self { raw: None }
    }

    /// Initializes the message with the given raw message.
    fn init(&mut self, raw: Option<L::Message>) {
        self.raw = raw;
    }

    /// Returns the type of the message. Returns `MessageInvalid` if there is
    /// no raw message.
    pub fn get_message_type(&self) -> MessageType {
        match self.raw.as_ref() {
            None => MessageType::MessageInvalid,
            Some(raw) => MessageType::from_code(L::message_type(raw)),
        }
    }

    /// Returns the type of the message as a string, such as
    /// `MESSAGE_METHOD_CALL`.
    pub fn get_message_type_as_string(&self) -> String {
        message_type_name(self.get_message_type()).to_string()
    }

    /// Returns the raw message, if any.
    pub fn raw_message(&self) -> Option<&L::Message> {
        self.raw.as_ref()
    }

    /// Sets the destination. Returns false if the name is invalid or the
    /// message cannot be changed.
    pub fn set_destination(&mut self, destination: &str) -> bool {
        let destination = c_str(destination);
        if !L::validate_bus_name(destination) {
            return false;
        }
        self.raw
            .as_mut()
            .is_some_and(|raw| L::message_set_destination(raw, destination))
    }

    /// Sets the path. Returns false if the path is invalid.
    pub fn set_path(&mut self, path: &ObjectPath) -> bool {
        if !path.is_valid() {
            return false;
        }
        let value = c_str(path.value());
        self.raw
            .as_mut()
            .is_some_and(|raw| L::message_set_path(raw, value))
    }

    /// Sets the interface. Returns false if the name is invalid.
    pub fn set_interface(&mut self, interface: &str) -> bool {
        let interface = c_str(interface);
        if !L::validate_interface(interface) {
            return false;
        }
        self.raw
            .as_mut()
            .is_some_and(|raw| L::message_set_interface(raw, interface))
    }

    /// Sets the member. Returns false if the name is invalid.
    pub fn set_member(&mut self, member: &str) -> bool {
        let member = c_str(member);
        if !L::validate_member(member) {
            return false;
        }
        self.raw
            .as_mut()
            .is_some_and(|raw| L::message_set_member(raw, member))
    }

    /// Sets the error name. Returns false if the name is invalid.
    pub fn set_error_name(&mut self, error_name: &str) -> bool {
        let error_name = c_str(error_name);
        if !L::validate_error_name(error_name) {
            return false;
        }
        self.raw
            .as_mut()
            .is_some_and(|raw| L::message_set_error_name(raw, error_name))
    }

    /// Sets the sender. Returns false if the name is invalid.
    pub fn set_sender(&mut self, sender: &str) -> bool {
        let sender = c_str(sender);
        if !L::validate_bus_name(sender) {
            return false;
        }
        self.raw
            .as_mut()
            .is_some_and(|raw| L::message_set_sender(raw, sender))
    }

    /// Sets the serial number.
    pub fn set_serial(&mut self, serial: u32) {
        if let Some(raw) = self.raw.as_mut() {
            L::message_set_serial(raw, serial);
        }
    }

    /// Sets the reply serial number.
    pub fn set_reply_serial(&mut self, reply_serial: u32) {
        if let Some(raw) = self.raw.as_mut() {
            L::message_set_reply_serial(raw, reply_serial);
        }
    }

    /// Controls whether the bus may start the destination service via D-Bus
    /// activation. Defaults to true.
    pub fn set_auto_start(&mut self, auto_start: bool) {
        if let Some(raw) = self.raw.as_mut() {
            L::message_set_auto_start(raw, auto_start);
        }
    }

    /// Returns the destination, or an empty string if not set.
    pub fn get_destination(&self) -> String {
        self.raw
            .as_ref()
            .and_then(L::message_destination)
            .unwrap_or_default()
    }

    /// Returns the path, or an empty path if not set.
    pub fn get_path(&self) -> ObjectPath {
        let path = self.raw.as_ref().and_then(L::message_path);
        ObjectPath::new(&path.unwrap_or_default())
    }

    /// Returns the interface, or an empty string if not set.
    pub fn get_interface(&self) -> String {
        self.raw
            .as_ref()
            .and_then(L::message_interface)
            .unwrap_or_default()
    }

    /// Returns the member, or an empty string if not set.
    pub fn get_member(&self) -> String {
        self.raw
            .as_ref()
            .and_then(L::message_member)
            .unwrap_or_default()
    }

    /// Returns the error name, or an empty string if not set.
    pub fn get_error_name(&self) -> String {
        self.raw
            .as_ref()
            .and_then(L::message_error_name)
            .unwrap_or_default()
    }

    /// Returns the sender, or an empty string if not set.
    pub fn get_sender(&self) -> String {
        self.raw
            .as_ref()
            .and_then(L::message_sender)
            .unwrap_or_default()
    }

    /// Returns the signature, or an empty string if not set.
    pub fn get_signature(&self) -> String {
        self.raw
            .as_ref()
            .and_then(L::message_signature)
            .unwrap_or_default()
    }

    /// Returns the serial number, or 0 if not set.
    pub fn get_serial(&self) -> u32 {
        self.raw.as_ref().map_or(0, L::message_serial)
    }

    /// Returns the reply serial number, or 0 if not set.
    pub fn get_reply_serial(&self) -> u32 {
        self.raw.as_ref().map_or(0, L::message_reply_serial)
    }

    /// Returns whether the bus may start the destination service.
    pub fn get_auto_start(&self) -> bool {
        self.raw.as_ref().is_some_and(L::message_auto_start)
    }

    /// Returns a string for debugging. Long strings are truncated.
    ///
    /// The string is the headers that are set, then a blank line, then the
    /// payload.
    pub fn debug_string(&self) -> String {
        if self.raw.is_none() {
            return String::new();
        }
        // Generate headers first.
        let mut headers = String::new();
        append_string_header(
            "message_type",
            &self.get_message_type_as_string(),
            &mut headers,
        );
        append_string_header("destination", &self.get_destination(), &mut headers);
        append_string_header("path", self.get_path().value(), &mut headers);
        append_string_header("interface", &self.get_interface(), &mut headers);
        append_string_header("member", &self.get_member(), &mut headers);
        append_string_header("error_name", &self.get_error_name(), &mut headers);
        append_string_header("sender", &self.get_sender(), &mut headers);
        append_string_header("signature", &self.get_signature(), &mut headers);
        append_uint32_header("serial", self.get_serial(), &mut headers);
        append_uint32_header("reply_serial", self.get_reply_serial(), &mut headers);

        // Generate the payload.
        let mut reader = MessageReader::new(Some(self));
        format!("{headers}\n{}", self.to_string_internal("", &mut reader))
    }

    /// Returns the payload, one value per line, indented by `indent`.
    fn to_string_internal(&self, indent: &str, reader: &mut MessageReader<L>) -> String {
        const BROKEN_MESSAGE: &str = "[broken message]";
        // A failed read gives the broken message alone, as in the C++ code.
        let mut output = String::new();
        while reader.has_more_data() {
            match reader.get_data_type() {
                DataType::Byte => {
                    let mut value = 0u8;
                    if !reader.pop_byte(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}byte {value}\n");
                }
                DataType::Bool => {
                    let mut value = false;
                    if !reader.pop_bool(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    let text = if value { "true" } else { "false" };
                    output += &format!("{indent}bool {text}\n");
                }
                DataType::Int16 => {
                    let mut value = 0i16;
                    if !reader.pop_int16(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}int16_t {value}\n");
                }
                DataType::Uint16 => {
                    let mut value = 0u16;
                    if !reader.pop_uint16(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}uint16_t {value}\n");
                }
                DataType::Int32 => {
                    let mut value = 0i32;
                    if !reader.pop_int32(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}int32_t {value}\n");
                }
                DataType::Uint32 => {
                    let mut value = 0u32;
                    if !reader.pop_uint32(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}uint32_t {value}\n");
                }
                DataType::Int64 => {
                    let mut value = 0i64;
                    if !reader.pop_int64(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}int64_t {value}\n");
                }
                DataType::Uint64 => {
                    let mut value = 0u64;
                    if !reader.pop_uint64(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}uint64_t {value}\n");
                }
                DataType::Double => {
                    let mut value = 0f64;
                    if !reader.pop_double(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}double {value}\n");
                }
                DataType::String => {
                    let mut value = String::new();
                    if !reader.pop_string(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    // Truncate if the string is longer than the limit.
                    const TRUNCATE_LENGTH: usize = 100;
                    if value.len() < TRUNCATE_LENGTH {
                        output += &format!("{indent}string \"{value}\"\n");
                    } else {
                        let truncated = truncate_utf8_to_byte_size(&value, TRUNCATE_LENGTH);
                        output += &format!(
                            "{indent}string \"{truncated}... ({} bytes in total)\"\n",
                            value.len()
                        );
                    }
                }
                DataType::ObjectPath => {
                    let mut value = ObjectPath::default();
                    if !reader.pop_object_path(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}object_path \"{}\"\n", value.value());
                }
                DataType::Signature => {
                    let mut value = String::new();
                    if !reader.pop_signature(&mut value) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}signature \"{value}\"\n");
                }
                DataType::Array => {
                    let mut sub_reader = MessageReader::new(Some(self));
                    if !reader.pop_array(&mut sub_reader) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}array [\n");
                    output += &self.to_string_internal(&format!("{indent}  "), &mut sub_reader);
                    output += &format!("{indent}]\n");
                }
                DataType::Struct => {
                    let mut sub_reader = MessageReader::new(Some(self));
                    if !reader.pop_struct(&mut sub_reader) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}struct {{\n");
                    output += &self.to_string_internal(&format!("{indent}  "), &mut sub_reader);
                    output += &format!("{indent}}}\n");
                }
                DataType::DictEntry => {
                    let mut sub_reader = MessageReader::new(Some(self));
                    if !reader.pop_dict_entry(&mut sub_reader) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}dict entry {{\n");
                    output += &self.to_string_internal(&format!("{indent}  "), &mut sub_reader);
                    output += &format!("{indent}}}\n");
                }
                DataType::Variant => {
                    let mut sub_reader = MessageReader::new(Some(self));
                    if !reader.pop_variant(&mut sub_reader) {
                        return BROKEN_MESSAGE.to_string();
                    }
                    output += &format!("{indent}variant ");
                    output += &self.to_string_internal(&format!("{indent}  "), &mut sub_reader);
                }
                DataType::UnixFd => {
                    // CHECK(IsDBusTypeUnixFdSupported()) in the C++ code.
                    if !is_dbus_type_unix_fd_supported::<L>() {
                        return BROKEN_MESSAGE.to_string();
                    }
                    let Some(fd) = reader.pop_file_descriptor() else {
                        return BROKEN_MESSAGE.to_string();
                    };
                    output += &format!("{indent}fd#{fd}\n");
                    // The C++ code owns the descriptor and closes it here.
                    L::close_fd(fd);
                }
                // LOG(FATAL) in the C++ code.
                DataType::InvalidData => return BROKEN_MESSAGE.to_string(),
            }
        }
        output
    }
}

/// MethodCall is a message that calls a method over D-Bus.
pub struct MethodCall<L: LibDbus> {
    message: Message<L>,
}

impl<L: LibDbus> MethodCall<L> {
    /// Creates a method call for the interface and method names. For instance,
    /// `MethodCall::new("org.freedesktop.DBus.Introspectable", "Get")`.
    ///
    /// If a name is invalid, the call is made without that name, where the
    /// C++ code would abort.
    pub fn new(interface_name: &str, method_name: &str) -> Self {
        let mut method_call = Self::empty();
        method_call
            .message
            .init(L::message_new(DBUS_MESSAGE_TYPE_METHOD_CALL));
        method_call.message.set_interface(interface_name);
        method_call.message.set_member(method_name);
        method_call
    }

    /// Creates a method call with no raw message. Only used internally.
    fn empty() -> Self {
        Self {
            message: Message::new(),
        }
    }

    /// Returns a method call for a raw message of the type
    /// `DBUS_MESSAGE_TYPE_METHOD_CALL`. Takes ownership of `raw_message`.
    pub fn from_raw_message(raw_message: L::Message) -> Box<Self> {
        let mut method_call = Self::empty();
        method_call.message.init(Some(raw_message));
        Box::new(method_call)
    }
}

impl<L: LibDbus> Deref for MethodCall<L> {
    type Target = Message<L>;

    fn deref(&self) -> &Message<L> {
        &self.message
    }
}

impl<L: LibDbus> DerefMut for MethodCall<L> {
    fn deref_mut(&mut self) -> &mut Message<L> {
        &mut self.message
    }
}

/// Signal is a message that sends a signal.
pub struct Signal<L: LibDbus> {
    message: Message<L>,
}

impl<L: LibDbus> Signal<L> {
    /// Creates a signal for the interface and signal names.
    ///
    /// If a name is invalid, the signal is made without that name, where the
    /// C++ code would abort.
    pub fn new(interface_name: &str, method_name: &str) -> Self {
        let mut signal = Self::empty();
        signal
            .message
            .init(L::message_new(DBUS_MESSAGE_TYPE_SIGNAL));
        signal.message.set_interface(interface_name);
        signal.message.set_member(method_name);
        signal
    }

    /// Creates a signal with no raw message. Only used internally.
    fn empty() -> Self {
        Self {
            message: Message::new(),
        }
    }

    /// Returns a signal for a raw message of the type `DBUS_MESSAGE_TYPE_SIGNAL`.
    /// Takes ownership of `raw_message`.
    pub fn from_raw_message(raw_message: L::Message) -> Box<Self> {
        let mut signal = Self::empty();
        signal.message.init(Some(raw_message));
        Box::new(signal)
    }
}

impl<L: LibDbus> Deref for Signal<L> {
    type Target = Message<L>;

    fn deref(&self) -> &Message<L> {
        &self.message
    }
}

impl<L: LibDbus> DerefMut for Signal<L> {
    fn deref_mut(&mut self) -> &mut Message<L> {
        &mut self.message
    }
}

/// Response is a message that returns the result of a method call.
pub struct Response<L: LibDbus> {
    message: Message<L>,
}

impl<L: LibDbus> Response<L> {
    /// Creates a response with no raw message.
    fn empty() -> Self {
        Self {
            message: Message::new(),
        }
    }

    /// Returns a response for a raw message of the type
    /// `DBUS_MESSAGE_TYPE_METHOD_RETURN`. Takes ownership of `raw_message`.
    pub fn from_raw_message(raw_message: L::Message) -> Box<Self> {
        let mut response = Self::empty();
        response.message.init(Some(raw_message));
        Box::new(response)
    }

    /// Returns a response to a method call, for exported methods. Does not
    /// take ownership of `method_call`.
    pub fn from_method_call(method_call: &MethodCall<L>) -> Box<Self> {
        let mut response = Self::empty();
        let raw = method_call
            .raw_message()
            .and_then(L::message_new_method_return);
        response.message.init(raw);
        Box::new(response)
    }

    /// Returns a response with an empty payload. Useful for testing.
    pub fn create_empty() -> Box<Self> {
        let mut response = Self::empty();
        response
            .message
            .init(L::message_new(DBUS_MESSAGE_TYPE_METHOD_RETURN));
        Box::new(response)
    }
}

impl<L: LibDbus> Deref for Response<L> {
    type Target = Message<L>;

    fn deref(&self) -> &Message<L> {
        &self.message
    }
}

impl<L: LibDbus> DerefMut for Response<L> {
    fn deref_mut(&mut self) -> &mut Message<L> {
        &mut self.message
    }
}

/// ErrorResponse is a response that returns an error to the caller of a method.
pub struct ErrorResponse<L: LibDbus> {
    response: Response<L>,
}

impl<L: LibDbus> ErrorResponse<L> {
    fn empty() -> Self {
        Self {
            response: Response::empty(),
        }
    }

    /// Returns the error reply as a plain response, as the C++ code passes an
    /// `ErrorResponse` where a `Response` is expected.
    pub fn into_response(self) -> Box<Response<L>> {
        Box::new(self.response)
    }

    /// Returns an error response for a raw message of the type
    /// `DBUS_MESSAGE_TYPE_ERROR`. Takes ownership of `raw_message`.
    pub fn from_raw_message(raw_message: L::Message) -> Box<Self> {
        let mut response = Self::empty();
        response.response.message.init(Some(raw_message));
        Box::new(response)
    }

    /// Returns an error response to a method call, with an error name such as
    /// `org.freedesktop.DBus.Error.Failed` and a message. Does not take
    /// ownership of `method_call`.
    pub fn from_method_call(
        method_call: &MethodCall<L>,
        error_name: &str,
        error_message: &str,
    ) -> Box<Self> {
        let mut response = Self::empty();
        let raw = method_call
            .raw_message()
            .and_then(|raw| L::message_new_error(raw, c_str(error_name), c_str(error_message)));
        response.response.message.init(raw);
        Box::new(response)
    }
}

impl<L: LibDbus> Deref for ErrorResponse<L> {
    type Target = Response<L>;

    fn deref(&self) -> &Response<L> {
        &self.response
    }
}

impl<L: LibDbus> DerefMut for ErrorResponse<L> {
    fn deref_mut(&mut self) -> &mut Response<L> {
        &mut self.response
    }
}

/// MessageWriter writes outgoing values for method calls and signals.
///
/// Values are appended in order. A container is opened with one of the
/// `open_*` methods, filled through the writer it is given, and closed with
/// [`MessageWriter::close_container`].
pub struct MessageWriter<L: LibDbus> {
    iter: Option<L::Iter>,
}

impl<L: LibDbus> MessageWriter<L> {
    /// Appends to `message`. Pass `None` to make a writer for a container.
    pub fn new(message: Option<&mut Message<L>>) -> Self {
        let iter = message
            .and_then(|message| message.raw.as_mut())
            .map(L::iter_init_append);
        Self { iter }
    }

    /// Appends a byte.
    pub fn append_byte(&mut self, value: u8) {
        self.append_basic(&Basic::Byte(value));
    }

    /// Appends a boolean.
    pub fn append_bool(&mut self, value: bool) {
        self.append_basic(&Basic::Boolean(value));
    }

    /// Appends a 16-bit signed integer.
    pub fn append_int16(&mut self, value: i16) {
        self.append_basic(&Basic::Int16(value));
    }

    /// Appends a 16-bit unsigned integer.
    pub fn append_uint16(&mut self, value: u16) {
        self.append_basic(&Basic::Uint16(value));
    }

    /// Appends a 32-bit signed integer.
    pub fn append_int32(&mut self, value: i32) {
        self.append_basic(&Basic::Int32(value));
    }

    /// Appends a 32-bit unsigned integer.
    pub fn append_uint32(&mut self, value: u32) {
        self.append_basic(&Basic::Uint32(value));
    }

    /// Appends a 64-bit signed integer.
    pub fn append_int64(&mut self, value: i64) {
        self.append_basic(&Basic::Int64(value));
    }

    /// Appends a 64-bit unsigned integer.
    pub fn append_uint64(&mut self, value: u64) {
        self.append_basic(&Basic::Uint64(value));
    }

    /// Appends a double.
    pub fn append_double(&mut self, value: f64) {
        self.append_basic(&Basic::Double(value));
    }

    /// Appends a string. The text is cut at the first NUL, as libdbus does.
    ///
    /// # Panics
    ///
    /// Panics if `value` has a Unicode noncharacter, as the C++ `CHECK` does.
    pub fn append_string(&mut self, value: &str) {
        assert!(chromium_base::strings::is_string_utf8(value));
        self.append_basic(&Basic::String(c_str(value).to_string()));
    }

    /// Appends an object path. An invalid path is not appended.
    pub fn append_object_path(&mut self, value: &ObjectPath) {
        if !value.is_valid() {
            return;
        }
        self.append_basic(&Basic::ObjectPath(c_str(value.value()).to_string()));
    }

    /// Appends a D-Bus type signature, such as "", "s" or "a{sv}". An invalid
    /// signature is not appended.
    pub fn append_signature(&mut self, value: &str) {
        let value = c_str(value);
        if !L::validate_signature(value) {
            return;
        }
        self.append_basic(&Basic::Signature(value.to_string()));
    }

    /// Appends a file descriptor. The message duplicates it, so the caller
    /// still closes the original.
    pub fn append_file_descriptor(&mut self, value: i32) {
        if !is_dbus_type_unix_fd_supported::<L>() {
            return;
        }
        self.append_basic(&Basic::UnixFd(value));
    }

    /// Opens an array of values with the given signature, as `"s"` for strings.
    /// The contents go through `writer`, which is closed with
    /// [`MessageWriter::close_container`].
    pub fn open_array(&mut self, signature: &str, writer: &mut MessageWriter<L>) {
        self.open_container(DBUS_TYPE_ARRAY, Some(signature), writer);
    }

    /// Opens a variant with the given signature.
    pub fn open_variant(&mut self, signature: &str, writer: &mut MessageWriter<L>) {
        self.open_container(DBUS_TYPE_VARIANT, Some(signature), writer);
    }

    /// Opens a struct. Structs have no signature.
    pub fn open_struct(&mut self, writer: &mut MessageWriter<L>) {
        self.open_container(DBUS_TYPE_STRUCT, None, writer);
    }

    /// Opens a dictionary entry. Dictionary entries have no signature.
    pub fn open_dict_entry(&mut self, writer: &mut MessageWriter<L>) {
        self.open_container(DBUS_TYPE_DICT_ENTRY, None, writer);
    }

    /// Closes a container that `writer` was opened for.
    pub fn close_container(&mut self, writer: &mut MessageWriter<L>) {
        if let (Some(parent), Some(sub)) = (self.iter.as_mut(), writer.iter.as_mut()) {
            L::iter_close_container(parent, sub);
        }
    }

    /// Appends an array of bytes.
    pub fn append_array_of_bytes(&mut self, values: &[u8]) {
        let mut array_writer = MessageWriter::new(None);
        self.open_array("y", &mut array_writer);
        array_writer.append_fixed_array(FixedSlice::Byte(values));
        self.close_container(&mut array_writer);
    }

    /// Appends an array of 32-bit signed integers.
    pub fn append_array_of_int32s(&mut self, values: &[i32]) {
        let mut array_writer = MessageWriter::new(None);
        self.open_array("i", &mut array_writer);
        array_writer.append_fixed_array(FixedSlice::Int32(values));
        self.close_container(&mut array_writer);
    }

    /// Appends an array of 32-bit unsigned integers.
    pub fn append_array_of_uint32s(&mut self, values: &[u32]) {
        let mut array_writer = MessageWriter::new(None);
        self.open_array("u", &mut array_writer);
        array_writer.append_fixed_array(FixedSlice::Uint32(values));
        self.close_container(&mut array_writer);
    }

    /// Appends an array of doubles.
    pub fn append_array_of_doubles(&mut self, values: &[f64]) {
        let mut array_writer = MessageWriter::new(None);
        self.open_array("d", &mut array_writer);
        array_writer.append_fixed_array(FixedSlice::Double(values));
        self.close_container(&mut array_writer);
    }

    /// Appends an array of strings.
    pub fn append_array_of_strings(&mut self, strings: &[String]) {
        let mut array_writer = MessageWriter::new(None);
        self.open_array("s", &mut array_writer);
        for string in strings {
            array_writer.append_string(string);
        }
        self.close_container(&mut array_writer);
    }

    /// Appends an array of object paths.
    pub fn append_array_of_object_paths(&mut self, object_paths: &[ObjectPath]) {
        let mut array_writer = MessageWriter::new(None);
        self.open_array("o", &mut array_writer);
        for object_path in object_paths {
            array_writer.append_object_path(object_path);
        }
        self.close_container(&mut array_writer);
    }

    /// Appends a protocol buffer as an array of bytes. Returns true.
    ///
    /// The C++ code returns false if serialization fails. Encoding here cannot
    /// fail, so this always returns true.
    pub fn append_proto_as_array_of_bytes<P: WireMessage>(&mut self, protobuf: &P) -> bool {
        let serialized = protobuf.encode();
        self.append_array_of_bytes(&serialized);
        true
    }

    /// Appends a byte inside a variant.
    pub fn append_variant_of_byte(&mut self, value: u8) {
        self.append_variant_of_basic(&Basic::Byte(value));
    }

    /// Appends a boolean inside a variant.
    pub fn append_variant_of_bool(&mut self, value: bool) {
        self.append_variant_of_basic(&Basic::Boolean(value));
    }

    /// Appends a 16-bit signed integer inside a variant.
    pub fn append_variant_of_int16(&mut self, value: i16) {
        self.append_variant_of_basic(&Basic::Int16(value));
    }

    /// Appends a 16-bit unsigned integer inside a variant.
    pub fn append_variant_of_uint16(&mut self, value: u16) {
        self.append_variant_of_basic(&Basic::Uint16(value));
    }

    /// Appends a 32-bit signed integer inside a variant.
    pub fn append_variant_of_int32(&mut self, value: i32) {
        self.append_variant_of_basic(&Basic::Int32(value));
    }

    /// Appends a 32-bit unsigned integer inside a variant.
    pub fn append_variant_of_uint32(&mut self, value: u32) {
        self.append_variant_of_basic(&Basic::Uint32(value));
    }

    /// Appends a 64-bit signed integer inside a variant.
    pub fn append_variant_of_int64(&mut self, value: i64) {
        self.append_variant_of_basic(&Basic::Int64(value));
    }

    /// Appends a 64-bit unsigned integer inside a variant.
    pub fn append_variant_of_uint64(&mut self, value: u64) {
        self.append_variant_of_basic(&Basic::Uint64(value));
    }

    /// Appends a double inside a variant.
    pub fn append_variant_of_double(&mut self, value: f64) {
        self.append_variant_of_basic(&Basic::Double(value));
    }

    /// Appends a string inside a variant.
    pub fn append_variant_of_string(&mut self, value: &str) {
        self.append_variant_of_basic(&Basic::String(c_str(value).to_string()));
    }

    /// Appends an object path inside a variant.
    pub fn append_variant_of_object_path(&mut self, value: &ObjectPath) {
        self.append_variant_of_basic(&Basic::ObjectPath(c_str(value.value()).to_string()));
    }

    /// Appends a basic value. A failed append is dropped.
    fn append_basic(&mut self, value: &Basic) {
        if let Some(iter) = self.iter.as_mut() {
            L::iter_append_basic(iter, value);
        }
    }

    /// Appends a fixed-size array of elements.
    fn append_fixed_array(&mut self, values: FixedSlice) {
        if let Some(iter) = self.iter.as_mut() {
            L::iter_append_fixed_array(iter, values);
        }
    }

    /// Appends a basic value inside a variant of its type.
    fn append_variant_of_basic(&mut self, value: &Basic) {
        let signature = char::from(value.dbus_type() as u8).to_string();
        let mut variant_writer = MessageWriter::new(None);
        self.open_variant(&signature, &mut variant_writer);
        variant_writer.append_basic(value);
        self.close_container(&mut variant_writer);
    }

    fn open_container(
        &mut self,
        container_type: i32,
        signature: Option<&str>,
        writer: &mut MessageWriter<L>,
    ) {
        let signature = signature.map(c_str);
        let sub = self
            .iter
            .as_mut()
            .and_then(|iter| L::iter_open_container(iter, container_type, signature));
        writer.iter = sub;
    }
}

/// MessageReader reads incoming values, such as the results of method calls.
///
/// Each `pop_*` method reads the value at the current position and moves past
/// it on success.
pub struct MessageReader<L: LibDbus> {
    iter: Option<L::Iter>,
}

impl<L: LibDbus> MessageReader<L> {
    /// Reads from `message`. Pass `None` to make a reader for a container.
    pub fn new(message: Option<&Message<L>>) -> Self {
        let iter = message
            .and_then(|message| message.raw.as_ref())
            .map(L::iter_init);
        Self { iter }
    }

    /// Returns true if there is more data to read.
    pub fn has_more_data(&self) -> bool {
        self.iter
            .as_ref()
            .is_some_and(|iter| L::iter_arg_type(iter) != DBUS_TYPE_INVALID)
    }

    /// Reads a byte.
    pub fn pop_byte(&mut self, value: &mut u8) -> bool {
        match self.pop_basic(DBUS_TYPE_BYTE) {
            Some(Basic::Byte(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a boolean. On failure `value` is set to false.
    pub fn pop_bool(&mut self, value: &mut bool) -> bool {
        let popped = self.pop_basic(DBUS_TYPE_BOOLEAN);
        *value = matches!(popped, Some(Basic::Boolean(true)));
        popped.is_some()
    }

    /// Reads a 16-bit signed integer.
    pub fn pop_int16(&mut self, value: &mut i16) -> bool {
        match self.pop_basic(DBUS_TYPE_INT16) {
            Some(Basic::Int16(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 16-bit unsigned integer.
    pub fn pop_uint16(&mut self, value: &mut u16) -> bool {
        match self.pop_basic(DBUS_TYPE_UINT16) {
            Some(Basic::Uint16(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 32-bit signed integer.
    pub fn pop_int32(&mut self, value: &mut i32) -> bool {
        match self.pop_basic(DBUS_TYPE_INT32) {
            Some(Basic::Int32(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 32-bit unsigned integer.
    pub fn pop_uint32(&mut self, value: &mut u32) -> bool {
        match self.pop_basic(DBUS_TYPE_UINT32) {
            Some(Basic::Uint32(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 64-bit signed integer.
    pub fn pop_int64(&mut self, value: &mut i64) -> bool {
        match self.pop_basic(DBUS_TYPE_INT64) {
            Some(Basic::Int64(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 64-bit unsigned integer.
    pub fn pop_uint64(&mut self, value: &mut u64) -> bool {
        match self.pop_basic(DBUS_TYPE_UINT64) {
            Some(Basic::Uint64(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a double.
    pub fn pop_double(&mut self, value: &mut f64) -> bool {
        match self.pop_basic(DBUS_TYPE_DOUBLE) {
            Some(Basic::Double(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a string.
    pub fn pop_string(&mut self, value: &mut String) -> bool {
        match self.pop_basic(DBUS_TYPE_STRING) {
            Some(Basic::String(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads an object path.
    pub fn pop_object_path(&mut self, value: &mut ObjectPath) -> bool {
        match self.pop_basic(DBUS_TYPE_OBJECT_PATH) {
            Some(Basic::ObjectPath(v)) => {
                *value = ObjectPath::new(&v);
                true
            }
            _ => false,
        }
    }

    /// Reads a type signature.
    pub fn pop_signature(&mut self, value: &mut String) -> bool {
        match self.pop_basic(DBUS_TYPE_SIGNATURE) {
            Some(Basic::Signature(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a file descriptor. The caller owns the returned descriptor and
    /// must close it.
    ///
    /// The C++ code returns a `base::ScopedFD`. Safe Rust cannot wrap a raw
    /// descriptor without unsafe code, so this returns it as a plain number.
    pub fn pop_file_descriptor(&mut self) -> Option<i32> {
        if !is_dbus_type_unix_fd_supported::<L>() {
            return None;
        }
        match self.pop_basic(DBUS_TYPE_UNIX_FD) {
            Some(Basic::UnixFd(fd)) => Some(fd),
            _ => None,
        }
    }

    /// Opens the array at the current position into `sub_reader`.
    pub fn pop_array(&mut self, sub_reader: &mut MessageReader<L>) -> bool {
        self.pop_container(DBUS_TYPE_ARRAY, sub_reader)
    }

    /// Opens the struct at the current position into `sub_reader`.
    pub fn pop_struct(&mut self, sub_reader: &mut MessageReader<L>) -> bool {
        self.pop_container(DBUS_TYPE_STRUCT, sub_reader)
    }

    /// Opens the dictionary entry at the current position into `sub_reader`.
    pub fn pop_dict_entry(&mut self, sub_reader: &mut MessageReader<L>) -> bool {
        self.pop_container(DBUS_TYPE_DICT_ENTRY, sub_reader)
    }

    /// Opens the variant at the current position into `sub_reader`.
    pub fn pop_variant(&mut self, sub_reader: &mut MessageReader<L>) -> bool {
        self.pop_container(DBUS_TYPE_VARIANT, sub_reader)
    }

    /// Reads an array of bytes. An empty array gives an empty vector.
    ///
    /// The C++ code returns a span into the message. The bytes are copied here.
    pub fn pop_array_of_bytes(&mut self, bytes: &mut Vec<u8>) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !self.pop_array(&mut array_reader) {
            return false;
        }
        // An empty array is allowed.
        if !array_reader.has_more_data() {
            bytes.clear();
            return true;
        }
        if !array_reader.check_data_type(DBUS_TYPE_BYTE) {
            return false;
        }
        match array_reader.get_fixed_array() {
            Some(FixedVec::Byte(values)) => {
                *bytes = values;
                true
            }
            _ => false,
        }
    }

    /// Reads an array of 32-bit signed integers. The values are copied.
    pub fn pop_array_of_int32s(&mut self, signed_ints: &mut Vec<i32>) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !self.pop_array(&mut array_reader) {
            return false;
        }
        // An empty array is allowed.
        if !array_reader.has_more_data() {
            signed_ints.clear();
            return true;
        }
        if !array_reader.check_data_type(DBUS_TYPE_INT32) {
            return false;
        }
        match array_reader.get_fixed_array() {
            Some(FixedVec::Int32(values)) => {
                *signed_ints = values;
                true
            }
            _ => false,
        }
    }

    /// Reads an array of 32-bit unsigned integers. The values are copied.
    pub fn pop_array_of_uint32s(&mut self, unsigned_ints: &mut Vec<u32>) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !self.pop_array(&mut array_reader) {
            return false;
        }
        // An empty array is allowed.
        if !array_reader.has_more_data() {
            unsigned_ints.clear();
            return true;
        }
        if !array_reader.check_data_type(DBUS_TYPE_UINT32) {
            return false;
        }
        match array_reader.get_fixed_array() {
            Some(FixedVec::Uint32(values)) => {
                *unsigned_ints = values;
                true
            }
            _ => false,
        }
    }

    /// Reads an array of doubles. The values are copied.
    pub fn pop_array_of_doubles(&mut self, doubles: &mut Vec<f64>) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !self.pop_array(&mut array_reader) {
            return false;
        }
        if !array_reader.has_more_data() {
            doubles.clear();
            return true;
        }
        if !array_reader.check_data_type(DBUS_TYPE_DOUBLE) {
            return false;
        }
        match array_reader.get_fixed_array() {
            Some(FixedVec::Double(values)) => {
                *doubles = values;
                true
            }
            _ => false,
        }
    }

    /// Reads an array of strings. `strings` is cleared first.
    pub fn pop_array_of_strings(&mut self, strings: &mut Vec<String>) -> bool {
        strings.clear();
        let mut array_reader = MessageReader::new(None);
        if !self.pop_array(&mut array_reader) {
            return false;
        }
        while array_reader.has_more_data() {
            let mut string = String::new();
            if !array_reader.pop_string(&mut string) {
                return false;
            }
            strings.push(string);
        }
        true
    }

    /// Reads an array of object paths. `object_paths` is cleared first.
    pub fn pop_array_of_object_paths(&mut self, object_paths: &mut Vec<ObjectPath>) -> bool {
        object_paths.clear();
        let mut array_reader = MessageReader::new(None);
        if !self.pop_array(&mut array_reader) {
            return false;
        }
        while array_reader.has_more_data() {
            let mut object_path = ObjectPath::default();
            if !array_reader.pop_object_path(&mut object_path) {
                return false;
            }
            object_paths.push(object_path);
        }
        true
    }

    /// Reads an array of bytes and parses it as a protocol buffer.
    pub fn pop_array_of_bytes_as_proto<P: WireMessage>(&mut self, protobuf: &mut P) -> bool {
        let mut bytes = Vec::new();
        if !self.pop_array_of_bytes(&mut bytes) {
            return false;
        }
        match P::decode(&bytes) {
            Ok(decoded) => {
                *protobuf = decoded;
                true
            }
            Err(_) => false,
        }
    }

    /// Reads a byte inside a variant.
    pub fn pop_variant_of_byte(&mut self, value: &mut u8) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_BYTE) {
            Some(Basic::Byte(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a boolean inside a variant. On failure `value` is set to false.
    pub fn pop_variant_of_bool(&mut self, value: &mut bool) -> bool {
        let popped = self.pop_variant_of_basic(DBUS_TYPE_BOOLEAN);
        *value = matches!(popped, Some(Basic::Boolean(true)));
        popped.is_some()
    }

    /// Reads a 16-bit signed integer inside a variant.
    pub fn pop_variant_of_int16(&mut self, value: &mut i16) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_INT16) {
            Some(Basic::Int16(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 16-bit unsigned integer inside a variant.
    pub fn pop_variant_of_uint16(&mut self, value: &mut u16) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_UINT16) {
            Some(Basic::Uint16(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 32-bit signed integer inside a variant.
    pub fn pop_variant_of_int32(&mut self, value: &mut i32) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_INT32) {
            Some(Basic::Int32(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 32-bit unsigned integer inside a variant.
    pub fn pop_variant_of_uint32(&mut self, value: &mut u32) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_UINT32) {
            Some(Basic::Uint32(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 64-bit signed integer inside a variant.
    pub fn pop_variant_of_int64(&mut self, value: &mut i64) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_INT64) {
            Some(Basic::Int64(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a 64-bit unsigned integer inside a variant.
    pub fn pop_variant_of_uint64(&mut self, value: &mut u64) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_UINT64) {
            Some(Basic::Uint64(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a double inside a variant.
    pub fn pop_variant_of_double(&mut self, value: &mut f64) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_DOUBLE) {
            Some(Basic::Double(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads a string inside a variant.
    pub fn pop_variant_of_string(&mut self, value: &mut String) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_STRING) {
            Some(Basic::String(v)) => {
                *value = v;
                true
            }
            _ => false,
        }
    }

    /// Reads an object path inside a variant.
    pub fn pop_variant_of_object_path(&mut self, value: &mut ObjectPath) -> bool {
        match self.pop_variant_of_basic(DBUS_TYPE_OBJECT_PATH) {
            Some(Basic::ObjectPath(v)) => {
                *value = ObjectPath::new(&v);
                true
            }
            _ => false,
        }
    }

    /// Returns the data type at the current position. `InvalidData` at the end
    /// of the message.
    pub fn get_data_type(&self) -> DataType {
        self.iter.as_ref().map_or(DataType::InvalidData, |iter| {
            DataType::from_code(L::iter_arg_type(iter))
        })
    }

    /// Returns the D-Bus signature at the current position, or an empty string
    /// at the end of the message.
    pub fn get_data_signature(&self) -> String {
        self.iter
            .as_ref()
            .and_then(L::iter_signature)
            .unwrap_or_default()
    }

    /// Returns true if the data type at the current position is `dbus_type`.
    fn check_data_type(&self, dbus_type: i32) -> bool {
        let actual_type = self
            .iter
            .as_ref()
            .map_or(DBUS_TYPE_INVALID, L::iter_arg_type);
        actual_type == dbus_type
    }

    /// Reads a basic value of type `dbus_type` and moves past it.
    fn pop_basic(&mut self, dbus_type: i32) -> Option<Basic> {
        if !self.check_data_type(dbus_type) {
            return None;
        }
        let iter = self.iter.as_mut()?;
        let value = L::iter_get_basic(iter);
        L::iter_next(iter);
        value
    }

    /// Opens the container of type `dbus_type` at the current position into
    /// `sub_reader` and moves past it.
    fn pop_container(&mut self, dbus_type: i32, sub_reader: &mut MessageReader<L>) -> bool {
        if !self.check_data_type(dbus_type) {
            return false;
        }
        let Some(iter) = self.iter.as_mut() else {
            return false;
        };
        sub_reader.iter = Some(L::iter_recurse(iter));
        L::iter_next(iter);
        true
    }

    /// Reads a basic value inside a variant of type `dbus_type`.
    fn pop_variant_of_basic(&mut self, dbus_type: i32) -> Option<Basic> {
        let mut variant_reader = MessageReader::new(None);
        if !self.pop_variant(&mut variant_reader) {
            return None;
        }
        variant_reader.pop_basic(dbus_type)
    }

    /// Returns all elements of the array at the current position.
    fn get_fixed_array(&self) -> Option<FixedVec> {
        self.iter.as_ref().and_then(L::iter_get_fixed_array)
    }
}
