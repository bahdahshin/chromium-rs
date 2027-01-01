// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `chrome/browser/ash/login/oobe_quick_start/connectivity/
//! proto/aes_gcm_authentication_message.proto`, in `proto2` syntax, with the
//! `ash.quick_start.proto` package.
//!
//! No crate has the generated code of this file, so the three messages are
//! written here, with the fields that the handshake uses. They encode and
//! decode the protobuf wire format as `SerializeToString` and `ParseFromString`
//! do: fields are written in number order, a field that is set is written even
//! when it has its default value, unknown fields are skipped, and the last
//! value of a scalar or a bytes field wins. A message field that appears twice
//! is merged.

/// `AesGcmAuthenticationMessage::Version`. Proto2 closed enum: other numbers
/// are unknown fields, which the parser drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    UnknownVersion = 0,
    V1 = 1,
}

/// `AesGcmAuthenticationMessage`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AesGcmAuthenticationMessage {
    /// Field 1, `version`.
    pub version: Option<Version>,
    /// Field 2, `v1`.
    pub v1: Option<V1Message>,
}

/// `V1Message`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct V1Message {
    /// Field 1, `nonce`: a 12-byte random nonce.
    pub nonce: Option<Vec<u8>>,
    /// Field 2, `payload`: the encrypted payload.
    pub payload: Option<Vec<u8>>,
}

/// `V1Message::AuthenticationPayload`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthenticationPayload {
    /// Field 1, `role`: the role of the sender, 1 for target and 2 for source.
    pub role: Option<i32>,
    /// Field 2, `auth_string`. The C++ `std::string` holds bytes, so it is kept
    /// as bytes.
    pub auth_string: Option<Vec<u8>>,
}

/// Why a message did not parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError;

const WIRE_VARINT: u8 = 0;
const WIRE_FIXED64: u8 = 1;
const WIRE_LENGTH_DELIMITED: u8 = 2;
const WIRE_START_GROUP: u8 = 3;
const WIRE_END_GROUP: u8 = 4;
const WIRE_FIXED32: u8 = 5;

/// A reader of the wire format.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    fn varint(&mut self) -> Result<u64, ParseError> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let (&byte, rest) = self.bytes.split_first().ok_or(ParseError)?;
            self.bytes = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(ParseError)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], ParseError> {
        if len > self.bytes.len() {
            return Err(ParseError);
        }
        let (head, rest) = self.bytes.split_at(len);
        self.bytes = rest;
        Ok(head)
    }

    /// Reads a tag. Field number 0 is not valid.
    fn tag(&mut self) -> Result<(u32, u8), ParseError> {
        let tag = self.varint()?;
        let field = u32::try_from(tag >> 3).map_err(|_| ParseError)?;
        if field == 0 {
            return Err(ParseError);
        }
        Ok((field, (tag & 7) as u8))
    }

    fn length_delimited(&mut self) -> Result<&'a [u8], ParseError> {
        let len = usize::try_from(self.varint()?).map_err(|_| ParseError)?;
        self.take(len)
    }

    /// Skips a field of the given wire type. A group ends at the end group tag
    /// of the same field.
    fn skip(&mut self, field: u32, wire_type: u8) -> Result<(), ParseError> {
        match wire_type {
            WIRE_VARINT => {
                self.varint()?;
            }
            WIRE_FIXED64 => {
                self.take(8)?;
            }
            WIRE_LENGTH_DELIMITED => {
                self.length_delimited()?;
            }
            WIRE_START_GROUP => loop {
                let (inner_field, inner_type) = self.tag()?;
                if inner_type == WIRE_END_GROUP {
                    if inner_field != field {
                        return Err(ParseError);
                    }
                    break;
                }
                self.skip(inner_field, inner_type)?;
            },
            WIRE_FIXED32 => {
                self.take(4)?;
            }
            _ => return Err(ParseError),
        }
        Ok(())
    }
}

/// A writer of the wire format.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.bytes.push((value as u8) | 0x80);
            value >>= 7;
        }
        self.bytes.push(value as u8);
    }

    fn tag(&mut self, field: u32, wire_type: u8) {
        self.varint((u64::from(field) << 3) | u64::from(wire_type));
    }

    fn int32(&mut self, field: u32, value: i32) {
        self.tag(field, WIRE_VARINT);
        // A negative int32 is sign extended to 64 bits.
        self.varint(i64::from(value) as u64);
    }

    fn bytes(&mut self, field: u32, value: &[u8]) {
        self.tag(field, WIRE_LENGTH_DELIMITED);
        self.varint(value.len() as u64);
        self.bytes.extend_from_slice(value);
    }
}

impl AesGcmAuthenticationMessage {
    /// `ParseFromString`.
    pub fn parse(bytes: &[u8]) -> Result<Self, ParseError> {
        let mut message = Self::default();
        message.merge(bytes)?;
        Ok(message)
    }

    fn merge(&mut self, bytes: &[u8]) -> Result<(), ParseError> {
        let mut reader = Reader { bytes };
        while !reader.is_empty() {
            let (field, wire_type) = reader.tag()?;
            match (field, wire_type) {
                (1, WIRE_VARINT) => {
                    // Closed enum: only the known numbers are stored.
                    match reader.varint()? {
                        0 => self.version = Some(Version::UnknownVersion),
                        1 => self.version = Some(Version::V1),
                        _ => {}
                    }
                }
                (2, WIRE_LENGTH_DELIMITED) => {
                    let sub = reader.length_delimited()?;
                    self.v1.get_or_insert_with(V1Message::default).merge(sub)?;
                }
                _ => reader.skip(field, wire_type)?,
            }
        }
        Ok(())
    }

    /// `SerializeToString`.
    pub fn serialize(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        if let Some(version) = self.version {
            writer.int32(1, version as i32);
        }
        if let Some(v1) = &self.v1 {
            writer.bytes(2, &v1.serialize());
        }
        writer.bytes
    }
}

impl V1Message {
    fn merge(&mut self, bytes: &[u8]) -> Result<(), ParseError> {
        let mut reader = Reader { bytes };
        while !reader.is_empty() {
            let (field, wire_type) = reader.tag()?;
            match (field, wire_type) {
                (1, WIRE_LENGTH_DELIMITED) => {
                    self.nonce = Some(reader.length_delimited()?.to_vec());
                }
                (2, WIRE_LENGTH_DELIMITED) => {
                    self.payload = Some(reader.length_delimited()?.to_vec());
                }
                _ => reader.skip(field, wire_type)?,
            }
        }
        Ok(())
    }

    fn serialize(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        if let Some(nonce) = &self.nonce {
            writer.bytes(1, nonce);
        }
        if let Some(payload) = &self.payload {
            writer.bytes(2, payload);
        }
        writer.bytes
    }
}

impl AuthenticationPayload {
    /// `ParseFromString`.
    pub fn parse(bytes: &[u8]) -> Result<Self, ParseError> {
        let mut payload = Self::default();
        let mut reader = Reader { bytes };
        while !reader.is_empty() {
            let (field, wire_type) = reader.tag()?;
            match (field, wire_type) {
                (1, WIRE_VARINT) => {
                    // `int32`: the low 32 bits of the varint.
                    payload.role = Some(reader.varint()? as u32 as i32);
                }
                (2, WIRE_LENGTH_DELIMITED) => {
                    payload.auth_string = Some(reader.length_delimited()?.to_vec());
                }
                _ => reader.skip(field, wire_type)?,
            }
        }
        Ok(payload)
    }

    /// `SerializeToString`.
    pub fn serialize(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        if let Some(role) = self.role {
            writer.int32(1, role);
        }
        if let Some(auth_string) = &self.auth_string {
            writer.bytes(2, auth_string);
        }
        writer.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_every_set_field() {
        let message = AesGcmAuthenticationMessage {
            version: Some(Version::V1),
            v1: Some(V1Message {
                nonce: Some(vec![1; 12]),
                payload: Some(Vec::new()),
            }),
        };
        let bytes = message.serialize();
        assert_eq!(AesGcmAuthenticationMessage::parse(&bytes), Ok(message));
    }

    #[test]
    fn negative_role_is_ten_bytes_and_round_trips() {
        let payload = AuthenticationPayload {
            role: Some(-1),
            auth_string: None,
        };
        let bytes = payload.serialize();
        assert_eq!(bytes.len(), 11);
        assert_eq!(AuthenticationPayload::parse(&bytes), Ok(payload));
    }

    #[test]
    fn field_zero_is_an_error() {
        // The byte 0x01 is field 0 with wire type 1.
        assert_eq!(AuthenticationPayload::parse(&[0x01, 2, 3]), Err(ParseError));
    }

    #[test]
    fn truncated_bytes_field_is_an_error() {
        // Field 2 of length 5, with 2 bytes.
        assert_eq!(
            AesGcmAuthenticationMessage::parse(&[0x12, 5, 1, 2]),
            Err(ParseError)
        );
    }

    #[test]
    fn unknown_enum_number_is_dropped() {
        // Version 7 is an unknown field, so the message has no version.
        assert_eq!(
            AesGcmAuthenticationMessage::parse(&[0x08, 7]),
            Ok(AesGcmAuthenticationMessage::default())
        );
    }
}
