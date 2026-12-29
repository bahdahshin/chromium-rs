// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/security_key/security_key_message.{h,cc}`.
//!
//! The message format is `{header: u32}{control code: u8}{payload}`. The
//! header is not part of the message data that `ParseMessage` takes.

use std::rc::Rc;

/// The largest message that is accepted, in bytes (`kMaxSecurityKeyMessageByteCount`).
const MAX_SECURITY_KEY_MESSAGE_BYTE_COUNT: u32 = 256 * 1024;

/// The number of bytes used to represent the header (`kHeaderSizeBytes`).
pub const HEADER_SIZE_BYTES: i32 = 4;
/// The number of bytes used to represent the message type
/// (`kMessageTypeSizeBytes`).
pub const MESSAGE_TYPE_SIZE_BYTES: i32 = 1;

/// `SecurityKeyMessageType`. The values are the control codes on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SecurityKeyMessageType {
    Invalid = 0,
    /// Asks the remote_security_key process to connect to a security key
    /// enabled session of the current user. Payload length: 0.
    Connect = 1,
    /// Response to `Connect`. Payload: one byte, 1 if connected, 0 if no
    /// session was found.
    ConnectResponse = 2,
    /// Error while detecting or connecting to a session. Payload: ASCII text.
    ConnectError = 3,
    /// Asks the remote_security_key process to forward a security key request.
    /// Payload: the request in length-value format.
    Request = 4,
    /// The response from the remote machine. Payload: length-value format.
    RequestResponse = 5,
    /// Error while sending a request or receiving its response. Payload: ASCII.
    RequestError = 6,
    /// Sent when an unknown command is received. Payload length: 0.
    UnknownCommand = 254,
    /// Error that does not fit another category. Payload: ASCII text.
    UnknownError = 255,
}

/// `kConnectResponseNoSession`.
pub const CONNECT_RESPONSE_NO_SESSION: u8 = 0;
/// `kConnectResponseActiveSession`.
pub const CONNECT_RESPONSE_ACTIVE_SESSION: u8 = 1;

/// `SecurityKeyMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityKeyMessage {
    type_: SecurityKeyMessageType,
    payload: Vec<u8>,
}

impl Default for SecurityKeyMessage {
    fn default() -> Self {
        Self {
            type_: SecurityKeyMessageType::Invalid,
            payload: Vec::new(),
        }
    }
}

impl SecurityKeyMessage {
    /// `SecurityKeyMessage::IsValidMessageSize`. The size is the number of
    /// bytes of the control code and the payload.
    pub fn is_valid_message_size(message_size: u32) -> bool {
        message_size > 0 && message_size <= MAX_SECURITY_KEY_MESSAGE_BYTE_COUNT
    }

    /// `SecurityKeyMessage::MessageTypeFromValue`. Returns `Invalid` for every
    /// value that is not a message type. The C++ logs an error for those.
    pub fn message_type_from_value(value: i32) -> SecurityKeyMessageType {
        match value {
            1 => SecurityKeyMessageType::Connect,
            2 => SecurityKeyMessageType::ConnectResponse,
            3 => SecurityKeyMessageType::ConnectError,
            4 => SecurityKeyMessageType::Request,
            5 => SecurityKeyMessageType::RequestResponse,
            6 => SecurityKeyMessageType::RequestError,
            254 => SecurityKeyMessageType::UnknownCommand,
            255 => SecurityKeyMessageType::UnknownError,
            _ => SecurityKeyMessageType::Invalid,
        }
    }

    /// `SecurityKeyMessage::CreateMessageForTest`. No validation is done.
    pub fn create_message_for_test(type_: SecurityKeyMessageType, payload: &[u8]) -> Self {
        Self {
            type_,
            payload: payload.to_vec(),
        }
    }

    /// `SecurityKeyMessage::ParseMessage`. Returns true if `message_data` was
    /// parsed and the instance was set. If the size is not valid, nothing
    /// changes. If the control code is not a message type, the type is set to
    /// `Invalid` and the payload is kept, as the C++ does.
    ///
    /// The control code is read as a signed `char` in the C++, as on x86: a
    /// byte from 0x80 to 0xFF is then negative and is not a message type. Where
    /// `char` is unsigned, 254 and 255 would be accepted. This port follows
    /// the signed rule on all platforms.
    ///
    /// The size is passed as `uint32_t` in the C++, so a length above 4 GiB is
    /// truncated to its low 32 bits. This port does the same.
    pub fn parse_message(&mut self, message_data: &[u8]) -> bool {
        if !Self::is_valid_message_size(message_data.len() as u32) {
            return false;
        }
        let Some(&first) = message_data.first() else {
            return false;
        };
        let value = i32::from(first as i8);
        self.type_ = Self::message_type_from_value(value);
        if self.type_ == SecurityKeyMessageType::Invalid {
            return false;
        }
        self.payload.clear();
        if message_data.len() > MESSAGE_TYPE_SIZE_BYTES as usize {
            self.payload = message_data[MESSAGE_TYPE_SIZE_BYTES as usize..].to_vec();
        }
        true
    }

    /// `SecurityKeyMessage::type`.
    pub fn type_(&self) -> SecurityKeyMessageType {
        self.type_
    }

    /// `SecurityKeyMessage::payload`.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

/// `SecurityKeyMessageCallback`: a repeating callback that gets a message.
pub type SecurityKeyMessageCallback = Rc<dyn Fn(Box<SecurityKeyMessage>)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_wire_format() {
        assert_eq!(HEADER_SIZE_BYTES, 4);
        assert_eq!(MESSAGE_TYPE_SIZE_BYTES, 1);
        assert_eq!(CONNECT_RESPONSE_NO_SESSION, 0);
        assert_eq!(CONNECT_RESPONSE_ACTIVE_SESSION, 1);
        assert_eq!(SecurityKeyMessageType::UnknownError as u8, 255);
    }

    #[test]
    fn message_size_limits() {
        assert!(!SecurityKeyMessage::is_valid_message_size(0));
        assert!(SecurityKeyMessage::is_valid_message_size(1));
        assert!(SecurityKeyMessage::is_valid_message_size(256 * 1024));
        assert!(!SecurityKeyMessage::is_valid_message_size(256 * 1024 + 1));
    }

    #[test]
    fn type_from_value() {
        use SecurityKeyMessageType as T;
        assert_eq!(SecurityKeyMessage::message_type_from_value(1), T::Connect);
        assert_eq!(
            SecurityKeyMessage::message_type_from_value(6),
            T::RequestError
        );
        assert_eq!(
            SecurityKeyMessage::message_type_from_value(254),
            T::UnknownCommand
        );
        assert_eq!(SecurityKeyMessage::message_type_from_value(0), T::Invalid);
        assert_eq!(SecurityKeyMessage::message_type_from_value(7), T::Invalid);
        assert_eq!(SecurityKeyMessage::message_type_from_value(-1), T::Invalid);
        assert_eq!(SecurityKeyMessage::message_type_from_value(256), T::Invalid);
    }

    #[test]
    fn parse_message_sets_type_and_payload() {
        let mut message = SecurityKeyMessage::default();
        assert!(message.parse_message(&[4, b'a', b'b']));
        assert_eq!(message.type_(), SecurityKeyMessageType::Request);
        assert_eq!(message.payload(), b"ab");
    }

    #[test]
    fn parse_message_without_payload_clears_it() {
        let mut message =
            SecurityKeyMessage::create_message_for_test(SecurityKeyMessageType::Request, b"old");
        assert!(message.parse_message(&[1]));
        assert_eq!(message.type_(), SecurityKeyMessageType::Connect);
        assert!(message.payload().is_empty());
    }

    #[test]
    fn parse_message_rejects_bad_input_and_keeps_state() {
        let mut message =
            SecurityKeyMessage::create_message_for_test(SecurityKeyMessageType::Connect, b"keep");
        // A size that is not valid changes nothing.
        assert!(!message.parse_message(&[]));
        assert_eq!(message.type_(), SecurityKeyMessageType::Connect);
        assert_eq!(message.payload(), b"keep");
        // A control code that is not a message type sets the type to Invalid,
        // and keeps the payload.
        assert!(!message.parse_message(&[0, 1, 2]));
        assert_eq!(message.type_(), SecurityKeyMessageType::Invalid);
        assert_eq!(message.payload(), b"keep");
        assert!(!message.parse_message(&[7]));
        assert_eq!(message.type_(), SecurityKeyMessageType::Invalid);
        // Bytes 0x80 and above are negative as a signed char on x86.
        assert!(!message.parse_message(&[254]));
        assert!(!message.parse_message(&[255]));
        assert_eq!(message.type_(), SecurityKeyMessageType::Invalid);
    }

    #[test]
    fn default_is_invalid_and_empty() {
        let message = SecurityKeyMessage::default();
        assert_eq!(message.type_(), SecurityKeyMessageType::Invalid);
        assert!(message.payload().is_empty());
    }
}
