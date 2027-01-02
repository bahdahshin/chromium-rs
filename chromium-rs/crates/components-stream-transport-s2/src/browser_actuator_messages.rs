// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/stream_transport/internal/proto/transport_messages.proto`
//! that the upstream client sends: `SendSessionMessageRequest` and the
//! `ActuatorUpstreamMessage` inside it.
//!
//! The generated classes are not in `chromium-proto`, so this module holds
//! them with the field numbers of the `.proto` file. The wire format is the
//! one of `proto3`: a scalar that has its default value is not written, a
//! message field is written when it is set (`has_*`), and repeated fields are
//! written in order. Fields are written in the order of their numbers, as
//! `SerializeAsString()` does.
//!
//! Parsing accepts the fields that are known, skips the others, and fails on
//! data that is cut off, has an invalid wire type or a string that is not
//! UTF-8, as `ParseFromString()` does.

use std::fmt;

/// `browser_actuator.ActuatorUpstreamPayloadType`: the values of the enum.
/// An enum is an open number in proto3, so the fields hold an `i32`.
pub const ACTUATOR_UPSTREAM_PAYLOAD_TYPE_UNSPECIFIED: i32 = 0;
/// `ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND`.
pub const ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND: i32 = 1;
/// `ACTUATOR_UPSTREAM_PAYLOAD_TYPE_EXPERIMENTAL_TRIGGERING`.
pub const ACTUATOR_UPSTREAM_PAYLOAD_TYPE_EXPERIMENTAL_TRIGGERING: i32 = 2;
/// `ACTUATOR_UPSTREAM_PAYLOAD_TYPE_ACTUATION`.
pub const ACTUATOR_UPSTREAM_PAYLOAD_TYPE_ACTUATION: i32 = 3;
/// `ACTUATOR_UPSTREAM_PAYLOAD_TYPE_TASK_INGRESS`.
pub const ACTUATOR_UPSTREAM_PAYLOAD_TYPE_TASK_INGRESS: i32 = 4;
/// `ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE`.
pub const ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE: i32 = 5;

/// An error of parsing. The parse fails as a whole, and no partial message is
/// returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The data ends inside a field, or a varint is longer than 10 bytes.
    Truncated,
    /// A field has a wire type that the messages do not use, or a group.
    InvalidWireType,
    /// A string field is not valid UTF-8.
    InvalidUtf8,
    /// A field number is 0 or does not fit in 29 bits.
    InvalidFieldNumber,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ParseError::Truncated => "truncated message",
            ParseError::InvalidWireType => "invalid wire type",
            ParseError::InvalidUtf8 => "string is not UTF-8",
            ParseError::InvalidFieldNumber => "invalid field number",
        };
        f.write_str(text)
    }
}

/// `google.protobuf.MessageLite`, as far as the upstream client needs it: the
/// payload of an envelope is any message of this kind.
pub trait MessageLite {
    /// `GetTypeName()`: the full name of the message, without `type.googleapis.com/`.
    fn type_name(&self) -> &str;

    /// `SerializeAsString()`.
    fn serialize_as_string(&self) -> Vec<u8>;

    /// `ByteSizeLong()`: the length of `serialize_as_string()`.
    fn byte_size_long(&self) -> usize {
        self.serialize_as_string().len()
    }
}

/// `ActuatorUpstreamMessage.BrowserActuatorCapabilities`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserActuatorCapabilities {
    /// Field 1.
    pub chrome_major_version_number: i64,
    /// Field 2.
    pub supported_features: Vec<String>,
    /// Field 3.
    pub chrome_version: String,
}

/// `google.protobuf.Any`, the fields that the messages use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnyProto {
    /// Field 1.
    pub type_url: String,
    /// Field 2. Bytes: the serialized message, which is not text.
    pub value: Vec<u8>,
}

/// `ActuatorUpstreamTypedPayload`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActuatorUpstreamTypedPayload {
    /// Field 1. `has_proto_payload()` is `is_some()`.
    pub proto_payload: Option<AnyProto>,
    /// Field 2: one of the `ACTUATOR_UPSTREAM_PAYLOAD_TYPE_*` values.
    pub payload_type: i32,
}

/// `ActuatorUpstreamMessage`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActuatorUpstreamMessage {
    /// Field 1.
    pub session_id: String,
    /// Field 2.
    pub client_sequence_number: i64,
    /// Field 3, `optional`: `has_responding_to_sequence_number()` is `is_some()`.
    pub responding_to_sequence_number: Option<i64>,
    /// Field 4. `has_capabilities()` is `is_some()`.
    pub capabilities: Option<BrowserActuatorCapabilities>,
    /// Field 5.
    pub typed_payloads: Vec<ActuatorUpstreamTypedPayload>,
    /// Field 6.
    pub resend_attempt: i32,
}

/// `SendSessionMessageRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendSessionMessageRequest {
    /// Field 1.
    pub request_id: String,
    /// Field 2. `has_actuator_upstream_message()` is `is_some()`.
    pub actuator_upstream_message: Option<ActuatorUpstreamMessage>,
}

// Wire types of proto3.
const WIRE_VARINT: u32 = 0;
const WIRE_FIXED64: u32 = 1;
const WIRE_LENGTH_DELIMITED: u32 = 2;
const WIRE_FIXED32: u32 = 5;

/// The largest field number, 2^29 - 1.
const MAX_FIELD_NUMBER: u32 = (1 << 29) - 1;

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn put_tag(out: &mut Vec<u8>, field: u32, wire_type: u32) {
    put_varint(out, u64::from((field << 3) | wire_type));
}

fn put_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    put_tag(out, field, WIRE_VARINT);
    put_varint(out, value);
}

fn put_bytes_field(out: &mut Vec<u8>, field: u32, value: &[u8]) {
    put_tag(out, field, WIRE_LENGTH_DELIMITED);
    put_varint(out, value.len() as u64);
    out.extend_from_slice(value);
}

/// An `int64` or `int32` field of proto3: written only when it is not zero.
/// A negative `int32` is written as a 64-bit varint, as proto does.
fn put_int_field(out: &mut Vec<u8>, field: u32, value: i64) {
    if value != 0 {
        put_varint_field(out, field, value as u64);
    }
}

/// A `string` field of proto3: written only when it is not empty.
fn put_string_field(out: &mut Vec<u8>, field: u32, value: &str) {
    if !value.is_empty() {
        put_bytes_field(out, field, value.as_bytes());
    }
}

/// A message field, written when it is set, even if it is empty.
fn put_message_field(out: &mut Vec<u8>, field: u32, message: &[u8]) {
    put_bytes_field(out, field, message);
}

impl BrowserActuatorCapabilities {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_int_field(&mut out, 1, self.chrome_major_version_number);
        for feature in &self.supported_features {
            put_bytes_field(&mut out, 2, feature.as_bytes());
        }
        put_string_field(&mut out, 3, &self.chrome_version);
        out
    }
}

impl AnyProto {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_string_field(&mut out, 1, &self.type_url);
        if !self.value.is_empty() {
            put_bytes_field(&mut out, 2, &self.value);
        }
        out
    }
}

impl ActuatorUpstreamTypedPayload {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(proto_payload) = &self.proto_payload {
            put_message_field(&mut out, 1, &proto_payload.encode());
        }
        put_int_field(&mut out, 2, i64::from(self.payload_type));
        out
    }
}

impl ActuatorUpstreamMessage {
    /// `SerializeAsString()` of the message.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_string_field(&mut out, 1, &self.session_id);
        put_int_field(&mut out, 2, self.client_sequence_number);
        if let Some(responding_to) = self.responding_to_sequence_number {
            put_varint_field(&mut out, 3, responding_to as u64);
        }
        if let Some(capabilities) = &self.capabilities {
            put_message_field(&mut out, 4, &capabilities.encode());
        }
        for payload in &self.typed_payloads {
            put_message_field(&mut out, 5, &payload.encode());
        }
        put_int_field(&mut out, 6, i64::from(self.resend_attempt));
        out
    }

    /// `ParseFromString()` of the message.
    pub fn parse(data: &[u8]) -> Result<Self, ParseError> {
        let mut message = ActuatorUpstreamMessage::default();
        let mut reader = Reader::new(data);
        while let Some((field, wire_type)) = reader.next_tag()? {
            match (field, wire_type) {
                (1, WIRE_LENGTH_DELIMITED) => message.session_id = reader.string()?,
                (2, WIRE_VARINT) => message.client_sequence_number = reader.varint()? as i64,
                (3, WIRE_VARINT) => {
                    message.responding_to_sequence_number = Some(reader.varint()? as i64)
                }
                (4, WIRE_LENGTH_DELIMITED) => {
                    let body = reader.bytes()?;
                    message.capabilities = Some(parse_capabilities(body)?);
                }
                (5, WIRE_LENGTH_DELIMITED) => {
                    let body = reader.bytes()?;
                    message.typed_payloads.push(parse_typed_payload(body)?);
                }
                (6, WIRE_VARINT) => message.resend_attempt = reader.varint()? as i32,
                _ => reader.skip(wire_type)?,
            }
        }
        Ok(message)
    }
}

fn parse_capabilities(data: &[u8]) -> Result<BrowserActuatorCapabilities, ParseError> {
    let mut capabilities = BrowserActuatorCapabilities::default();
    let mut reader = Reader::new(data);
    while let Some((field, wire_type)) = reader.next_tag()? {
        match (field, wire_type) {
            (1, WIRE_VARINT) => capabilities.chrome_major_version_number = reader.varint()? as i64,
            (2, WIRE_LENGTH_DELIMITED) => capabilities.supported_features.push(reader.string()?),
            (3, WIRE_LENGTH_DELIMITED) => capabilities.chrome_version = reader.string()?,
            _ => reader.skip(wire_type)?,
        }
    }
    Ok(capabilities)
}

fn parse_any(data: &[u8]) -> Result<AnyProto, ParseError> {
    let mut any = AnyProto::default();
    let mut reader = Reader::new(data);
    while let Some((field, wire_type)) = reader.next_tag()? {
        match (field, wire_type) {
            (1, WIRE_LENGTH_DELIMITED) => any.type_url = reader.string()?,
            (2, WIRE_LENGTH_DELIMITED) => any.value = reader.bytes()?.to_vec(),
            _ => reader.skip(wire_type)?,
        }
    }
    Ok(any)
}

fn parse_typed_payload(data: &[u8]) -> Result<ActuatorUpstreamTypedPayload, ParseError> {
    let mut payload = ActuatorUpstreamTypedPayload::default();
    let mut reader = Reader::new(data);
    while let Some((field, wire_type)) = reader.next_tag()? {
        match (field, wire_type) {
            (1, WIRE_LENGTH_DELIMITED) => {
                let body = reader.bytes()?;
                payload.proto_payload = Some(parse_any(body)?);
            }
            (2, WIRE_VARINT) => payload.payload_type = reader.varint()? as i32,
            _ => reader.skip(wire_type)?,
        }
    }
    Ok(payload)
}

impl SendSessionMessageRequest {
    /// `SerializeAsString()` of the request.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_string_field(&mut out, 1, &self.request_id);
        if let Some(message) = &self.actuator_upstream_message {
            put_message_field(&mut out, 2, &message.serialize());
        }
        out
    }

    /// `ParseFromString()` of the request.
    pub fn parse(data: &[u8]) -> Result<Self, ParseError> {
        let mut request = SendSessionMessageRequest::default();
        let mut reader = Reader::new(data);
        while let Some((field, wire_type)) = reader.next_tag()? {
            match (field, wire_type) {
                (1, WIRE_LENGTH_DELIMITED) => request.request_id = reader.string()?,
                (2, WIRE_LENGTH_DELIMITED) => {
                    let body = reader.bytes()?;
                    request.actuator_upstream_message = Some(ActuatorUpstreamMessage::parse(body)?);
                }
                _ => reader.skip(wire_type)?,
            }
        }
        Ok(request)
    }
}

/// Reads fields from a byte slice, which it shortens from the front.
struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// The next field number and wire type, or `None` at the end of the data.
    fn next_tag(&mut self) -> Result<Option<(u32, u32)>, ParseError> {
        if self.data.is_empty() {
            return Ok(None);
        }
        let tag = self.varint()?;
        let field = tag >> 3;
        if field == 0 || field > u64::from(MAX_FIELD_NUMBER) {
            return Err(ParseError::InvalidFieldNumber);
        }
        Ok(Some((field as u32, (tag & 7) as u32)))
    }

    fn varint(&mut self) -> Result<u64, ParseError> {
        let mut value: u64 = 0;
        for index in 0..10 {
            let (&byte, rest) = self.data.split_first().ok_or(ParseError::Truncated)?;
            self.data = rest;
            value |= u64::from(byte & 0x7f) << (7 * index);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(ParseError::Truncated)
    }

    fn bytes(&mut self) -> Result<&'a [u8], ParseError> {
        let length = usize::try_from(self.varint()?).map_err(|_| ParseError::Truncated)?;
        if length > self.data.len() {
            return Err(ParseError::Truncated);
        }
        let (value, rest) = self.data.split_at(length);
        self.data = rest;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, ParseError> {
        let bytes = self.bytes()?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| ParseError::InvalidUtf8)
    }

    fn skip(&mut self, wire_type: u32) -> Result<(), ParseError> {
        match wire_type {
            WIRE_VARINT => {
                self.varint()?;
            }
            WIRE_FIXED64 => self.take(8)?,
            WIRE_LENGTH_DELIMITED => {
                self.bytes()?;
            }
            WIRE_FIXED32 => self.take(4)?,
            _ => return Err(ParseError::InvalidWireType),
        }
        Ok(())
    }

    fn take(&mut self, count: usize) -> Result<(), ParseError> {
        self.data = self.data.get(count..).ok_or(ParseError::Truncated)?;
        Ok(())
    }
}
