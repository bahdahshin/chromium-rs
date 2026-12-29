// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The chaps protocol messages that the Kcer chaps clients use:
//! `chaps::Attribute` and `chaps::AttributeList`, and the error codes and
//! attribute ids of chaps.
//!
//! The C++ messages are generated from the chaps and Kcer `.proto` files, which
//! are not in the source tree, and the generated headers are in no crate. So the
//! messages are written here by hand, with the layout that the C++ code uses:
//!
//! - `Attribute`: `optional uint32 type = 1`, `optional bytes value = 2`,
//!   `optional uint32 length = 3`.
//! - `AttributeList`: `repeated Attribute attributes = 1`.
//!
//! Both are proto2 messages, so a field that was never set is absent from the
//! wire, and `has_value()` tells whether `value` was set. The wire encoding and
//! the parser follow the protobuf rules: fields are written in number order,
//! unknown fields are skipped, a repeated field appends, and a singular field
//! takes its last value. A group is rejected.
//!
//! The field numbers and types are assumptions of this port. They must be compared
//! with the `.proto` files before the crate talks to the chaps daemon.

/// `chaps::CKR_DBUS_CLIENT_IS_NULL`.
///
/// A placeholder that this port chose: `dbus-constants.h`, which has the value,
/// is not in the source tree. It must be replaced by the value of that header
/// before the crate talks to the chaps daemon.
pub const CKR_DBUS_CLIENT_IS_NULL: u32 = 0xC000_0001;
/// `chaps::CKR_DBUS_DECODING_ERROR`. A placeholder, see above.
pub const CKR_DBUS_DECODING_ERROR: u32 = 0xC000_0002;
/// `chaps::CKR_FAILED_TO_OPEN_SESSION`. A placeholder, see above.
pub const CKR_FAILED_TO_OPEN_SESSION: u32 = 0xC000_0003;
/// `chaps::kKeyInSoftwareAttribute`. A placeholder, see above.
pub const KEY_IN_SOFTWARE_ATTRIBUTE: u32 = 0x8000_0001;
/// `pkcs11_custom_attributes::kCkaChromeOsKeyPermissions`. A placeholder
/// that this port chose: the header is not in the source tree.
pub const CKA_CHROMEOS_KEY_PERMISSIONS: u32 = 0x8000_0010;
/// `pkcs11_custom_attributes::kCkaChromeOsBuiltinProvisioningProfileId`. A
/// placeholder, see above.
pub const CKA_CHROMEOS_BUILTIN_PROVISIONING_PROFILE_ID: u32 = 0x8000_0011;
/// `pkcs11_custom_attributes::kCkaBrowserEnterpriseClientCertKey`. A
/// placeholder, see above.
pub const CKA_BROWSER_ENTERPRISE_CLIENT_CERT_KEY: u32 = 0x8000_0012;
/// `sizeof(chaps::KeyPermissions)`. The C++ value is the size of a generated
/// class, which is not known here. It is only a buffer size hint for chaps, so
/// the value changes only whether the two-step length query runs.
pub const KEY_PERMISSIONS_SIZE_HINT: u32 = 40;

/// `chaps::Attribute`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attribute {
    attr_type: Option<u32>,
    value: Option<Vec<u8>>,
    length: Option<u32>,
}

impl Attribute {
    /// `type()`: the attribute type, 0 if it was not set.
    pub fn attr_type(&self) -> u32 {
        self.attr_type.unwrap_or(0)
    }

    /// `set_type()`.
    pub fn set_type(&mut self, attr_type: u32) {
        self.attr_type = Some(attr_type);
    }

    /// `length()`: the length, 0 if it was not set.
    pub fn length(&self) -> u32 {
        self.length.unwrap_or(0)
    }

    /// `set_length()`.
    pub fn set_length(&mut self, length: u32) {
        self.length = Some(length);
    }

    /// `has_value()`.
    pub fn has_value(&self) -> bool {
        self.value.is_some()
    }

    /// `value()`: the value, empty if it was not set.
    pub fn value(&self) -> &[u8] {
        self.value.as_deref().unwrap_or(&[])
    }

    /// `set_value()`. Setting a value marks the field as set, even if it is empty.
    pub fn set_value(&mut self, value: Vec<u8>) {
        self.value = Some(value);
    }

    /// `clear_value()`.
    pub fn clear_value(&mut self) {
        self.value = None;
    }
}

/// `chaps::AttributeList`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttributeList {
    attributes: Vec<Attribute>,
}

impl AttributeList {
    /// `attributes_size()`.
    pub fn attributes_size(&self) -> usize {
        self.attributes.len()
    }

    /// `attributes(i)` for every entry.
    pub fn attributes(&self) -> &[Attribute] {
        &self.attributes
    }

    /// `mutable_attributes()` for every entry.
    pub fn attributes_mut(&mut self) -> &mut [Attribute] {
        &mut self.attributes
    }

    /// `mutable_attributes(i)`. Returns `None` if `i` is out of range.
    pub fn mutable_attributes(&mut self, index: usize) -> Option<&mut Attribute> {
        self.attributes.get_mut(index)
    }

    /// `add_attributes()`: appends an empty attribute and returns it.
    pub fn add_attributes(&mut self) -> &mut Attribute {
        self.attributes.push(Attribute::default());
        // The vector is not empty after the push.
        let last = self.attributes.len() - 1;
        &mut self.attributes[last]
    }

    /// `SerializeAsString()`, `SerializeToArray()`: the wire encoding.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for attr in &self.attributes {
            let mut inner = Vec::new();
            if let Some(attr_type) = attr.attr_type {
                put_varint_field(&mut inner, 1, u64::from(attr_type));
            }
            if let Some(value) = &attr.value {
                put_tag(&mut inner, 2, WIRE_LENGTH_DELIMITED);
                put_varint(&mut inner, value.len() as u64);
                inner.extend_from_slice(value);
            }
            if let Some(length) = attr.length {
                put_varint_field(&mut inner, 3, u64::from(length));
            }
            put_tag(&mut out, 1, WIRE_LENGTH_DELIMITED);
            put_varint(&mut out, inner.len() as u64);
            out.extend_from_slice(&inner);
        }
        out
    }

    /// `ParseFromArray()`. Returns `None` if the bytes are not a valid message.
    pub fn parse(bytes: &[u8]) -> Option<AttributeList> {
        let mut list = AttributeList::default();
        let mut reader = Reader::new(bytes);
        while !reader.is_empty() {
            let (field, wire) = reader.read_tag()?;
            if field == 1 && wire == WIRE_LENGTH_DELIMITED {
                let sub = reader.read_length_delimited()?;
                list.attributes.push(parse_attribute(sub)?);
            } else {
                reader.skip(wire)?;
            }
        }
        Some(list)
    }
}

const WIRE_VARINT: u8 = 0;
const WIRE_FIXED64: u8 = 1;
const WIRE_LENGTH_DELIMITED: u8 = 2;
const WIRE_FIXED32: u8 = 5;

fn parse_attribute(bytes: &[u8]) -> Option<Attribute> {
    let mut attr = Attribute::default();
    let mut reader = Reader::new(bytes);
    while !reader.is_empty() {
        let (field, wire) = reader.read_tag()?;
        match (field, wire) {
            (1, WIRE_VARINT) => attr.attr_type = Some(reader.read_varint()? as u32),
            (2, WIRE_LENGTH_DELIMITED) => {
                attr.value = Some(reader.read_length_delimited()?.to_vec())
            }
            (3, WIRE_VARINT) => attr.length = Some(reader.read_varint()? as u32),
            _ => reader.skip(wire)?,
        }
    }
    Some(attr)
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn put_tag(out: &mut Vec<u8>, field: u32, wire: u8) {
    put_varint(out, (u64::from(field) << 3) | u64::from(wire));
}

fn put_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    put_tag(out, field, WIRE_VARINT);
    put_varint(out, value);
}

/// A cursor over protobuf wire data. Every read checks the bounds.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    fn read_varint(&mut self) -> Option<u64> {
        let mut value: u64 = 0;
        for shift in (0..70).step_by(7) {
            let (&byte, rest) = self.bytes.split_first()?;
            self.bytes = rest;
            value |= u64::from(byte & 0x7F).checked_shl(shift)?;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// Reads a tag and returns the field number and the wire type. A field
    /// number of 0 is an error.
    fn read_tag(&mut self) -> Option<(u32, u8)> {
        let tag = self.read_varint()?;
        let field = u32::try_from(tag >> 3).ok()?;
        if field == 0 {
            return None;
        }
        Some((field, (tag & 0x7) as u8))
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        if len > self.bytes.len() {
            return None;
        }
        let (head, rest) = self.bytes.split_at(len);
        self.bytes = rest;
        Some(head)
    }

    fn read_length_delimited(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.read_varint()?).ok()?;
        self.take(len)
    }

    /// Skips the value of a field with an unknown number. Groups are rejected.
    fn skip(&mut self, wire: u8) -> Option<()> {
        match wire {
            WIRE_VARINT => self.read_varint().map(|_| ()),
            WIRE_FIXED64 => self.take(8).map(|_| ()),
            WIRE_LENGTH_DELIMITED => self.read_length_delimited().map(|_| ()),
            WIRE_FIXED32 => self.take(4).map(|_| ()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AttributeList {
        let mut list = AttributeList::default();
        let attr = list.add_attributes();
        attr.set_type(0x120);
        attr.set_length(3);
        attr.set_value(vec![1, 2, 3]);
        list.add_attributes().set_type(7);
        list
    }

    #[test]
    fn round_trip_keeps_fields_and_presence() {
        let list = sample();
        let bytes = list.serialize();
        let parsed = AttributeList::parse(&bytes).expect("valid message");
        assert_eq!(parsed, list);
        assert_eq!(parsed.serialize(), bytes);
        assert!(parsed.attributes()[0].has_value());
        assert!(!parsed.attributes()[1].has_value());
        assert_eq!(parsed.attributes()[1].length(), 0);
    }

    #[test]
    fn empty_bytes_parse_to_empty_list() {
        let parsed = AttributeList::parse(&[]).expect("valid message");
        assert_eq!(parsed.attributes_size(), 0);
    }

    #[test]
    fn truncated_length_is_an_error() {
        // Field 1, length-delimited, claims 5 bytes but has 1.
        assert!(AttributeList::parse(&[0x0A, 0x05, 0x08]).is_none());
    }

    #[test]
    fn field_zero_is_an_error() {
        assert!(AttributeList::parse(&[0x00, 0x00]).is_none());
    }

    #[test]
    fn unknown_fields_are_skipped() {
        // Field 9, varint 5, followed by an empty attribute.
        let bytes = [0x48, 0x05, 0x0A, 0x00];
        let parsed = AttributeList::parse(&bytes).expect("valid message");
        assert_eq!(parsed.attributes_size(), 1);
    }

    #[test]
    fn overlong_varint_is_an_error() {
        let bytes = [0xFF; 11];
        assert!(AttributeList::parse(&bytes).is_none());
    }
}
