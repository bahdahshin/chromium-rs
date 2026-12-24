// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `sync_pb` messages of `autofill_entity_suppression_specifics.proto`,
//! with their proto2 wire format.
//!
//! Every field is optional in proto2, so each field here is an `Option`. A
//! `None` field is "not set", which is what `has_x()` reports in C++. Unknown
//! fields are kept as raw bytes and written back after the known fields, as the
//! C++ runtime does. The serialized size is the length of `serialize()`, which
//! gives the same answer as `ByteSizeLong()`.

use chromium_base::bytes::Reader;

const WIRE_VARINT: u8 = 0;
const WIRE_FIXED64: u8 = 1;
const WIRE_LENGTH_DELIMITED: u8 = 2;
const WIRE_FIXED32: u8 = 5;

/// The largest field number that protobuf accepts (2^29 - 1).
const MAX_FIELD_NUMBER: u64 = (1 << 29) - 1;

/// `sync_pb::EntitySuppressionKey`. Deprecated, kept for legacy records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntitySuppressionKey {
    pub entity_type_name: Option<String>,
    pub attributes: Vec<EntitySuppressionKeyAttribute>,
    pub unknown_fields: Vec<u8>,
}

/// `sync_pb::EntitySuppressionKey::Attribute`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntitySuppressionKeyAttribute {
    pub name: Option<String>,
    pub value_hash: Option<Vec<u8>>,
    pub unknown_fields: Vec<u8>,
}

/// `sync_pb::AutofillEntitySuppressionSpecifics::Suppression`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suppression {
    pub hash: Option<u32>,
    pub unknown_fields: Vec<u8>,
}

/// `sync_pb::AutofillEntitySuppressionSpecifics::Confirmation`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Confirmation {
    pub hash: Option<u32>,
    pub unknown_fields: Vec<u8>,
}

/// The `metadata_entry` oneof of `AutofillEntitySuppressionSpecifics`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MetadataEntry {
    #[default]
    NotSet,
    Suppression(Suppression),
    Confirmation(Confirmation),
}

/// `sync_pb::AutofillEntitySuppressionSpecifics`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutofillEntitySuppressionSpecifics {
    pub guid: Option<String>,
    pub entity_suppression_key: Option<EntitySuppressionKey>,
    pub creation_time_windows_epoch_micros: Option<i64>,
    pub entity_suppression_hash: Option<u32>,
    pub metadata_entry: MetadataEntry,
    pub unknown_fields: Vec<u8>,
}

impl AutofillEntitySuppressionSpecifics {
    /// `guid()`: the GUID, or the empty string if it is not set.
    pub fn guid(&self) -> &str {
        self.guid.as_deref().unwrap_or("")
    }

    /// Serializes the message. Known fields come first in field number order,
    /// then the unknown fields.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(guid) = &self.guid {
            put_length_delimited(&mut out, 1, guid.as_bytes());
        }
        if let Some(key) = &self.entity_suppression_key {
            put_length_delimited(&mut out, 2, &key.serialize());
        }
        if let Some(micros) = self.creation_time_windows_epoch_micros {
            put_tag(&mut out, 4, WIRE_VARINT);
            put_varint(&mut out, micros as u64);
        }
        if let Some(hash) = self.entity_suppression_hash {
            put_tag(&mut out, 5, WIRE_VARINT);
            put_varint(&mut out, u64::from(hash));
        }
        match &self.metadata_entry {
            MetadataEntry::NotSet => {}
            MetadataEntry::Suppression(suppression) => {
                put_length_delimited(&mut out, 6, &suppression.serialize());
            }
            MetadataEntry::Confirmation(confirmation) => {
                put_length_delimited(&mut out, 7, &confirmation.serialize());
            }
        }
        out.extend_from_slice(&self.unknown_fields);
        out
    }

    /// `ByteSizeLong()`.
    pub fn encoded_len(&self) -> usize {
        self.serialize().len()
    }

    /// `ParseFromString()`. Returns `None` if the bytes are not a valid message.
    ///
    /// A singular message field that appears more than once is merged, as in
    /// protobuf. The fields are collected first and parsed once, so the merge
    /// follows the rules of the concatenated encoding. A oneof member that
    /// appears after the other member replaces it.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader::new(bytes);
        let mut out = Self::default();
        let mut key_bytes: Option<Vec<u8>> = None;
        let mut oneof: Option<(u64, Vec<u8>)> = None;
        while !reader.remaining().is_empty() {
            let Field { number, value, raw } = next_field(&mut reader)?;
            match (number, value) {
                (1, Value::Bytes(bytes)) => out.guid = Some(utf8(bytes)?),
                (2, Value::Bytes(bytes)) => {
                    key_bytes
                        .get_or_insert_with(Vec::new)
                        .extend_from_slice(bytes);
                }
                (4, Value::Varint(micros)) => {
                    out.creation_time_windows_epoch_micros = Some(micros as i64);
                }
                (5, Value::Varint(hash)) => out.entity_suppression_hash = Some(hash as u32),
                (6 | 7, Value::Bytes(bytes)) => match oneof.as_mut() {
                    Some((member, existing)) if *member == number => {
                        existing.extend_from_slice(bytes);
                    }
                    _ => oneof = Some((number, bytes.to_vec())),
                },
                _ => out.unknown_fields.extend_from_slice(raw),
            }
        }
        if let Some(bytes) = key_bytes {
            out.entity_suppression_key = Some(EntitySuppressionKey::parse(&bytes)?);
        }
        if let Some((member, bytes)) = oneof {
            out.metadata_entry = if member == 6 {
                MetadataEntry::Suppression(Suppression::parse(&bytes)?)
            } else {
                MetadataEntry::Confirmation(Confirmation::parse(&bytes)?)
            };
        }
        Some(out)
    }
}

impl EntitySuppressionKey {
    /// `entity_type_name()`: the name, or the empty string if it is not set.
    pub fn entity_type_name(&self) -> &str {
        self.entity_type_name.as_deref().unwrap_or("")
    }

    /// Serializes the message.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(name) = &self.entity_type_name {
            put_length_delimited(&mut out, 1, name.as_bytes());
        }
        for attribute in &self.attributes {
            put_length_delimited(&mut out, 2, &attribute.serialize());
        }
        out.extend_from_slice(&self.unknown_fields);
        out
    }

    /// `ByteSizeLong()`.
    pub fn encoded_len(&self) -> usize {
        self.serialize().len()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader::new(bytes);
        let mut out = Self::default();
        while !reader.remaining().is_empty() {
            let Field { number, value, raw } = next_field(&mut reader)?;
            match (number, value) {
                (1, Value::Bytes(bytes)) => out.entity_type_name = Some(utf8(bytes)?),
                (2, Value::Bytes(bytes)) => {
                    out.attributes
                        .push(EntitySuppressionKeyAttribute::parse(bytes)?);
                }
                _ => out.unknown_fields.extend_from_slice(raw),
            }
        }
        Some(out)
    }
}

impl EntitySuppressionKeyAttribute {
    /// `name()`: the name, or the empty string if it is not set.
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or("")
    }

    /// `value_hash()`: the bytes, or the empty slice if they are not set.
    pub fn value_hash(&self) -> &[u8] {
        self.value_hash.as_deref().unwrap_or(&[])
    }

    /// Serializes the message.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(name) = &self.name {
            put_length_delimited(&mut out, 1, name.as_bytes());
        }
        if let Some(value_hash) = &self.value_hash {
            put_length_delimited(&mut out, 2, value_hash);
        }
        out.extend_from_slice(&self.unknown_fields);
        out
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader::new(bytes);
        let mut out = Self::default();
        while !reader.remaining().is_empty() {
            let Field { number, value, raw } = next_field(&mut reader)?;
            match (number, value) {
                (1, Value::Bytes(bytes)) => out.name = Some(utf8(bytes)?),
                (2, Value::Bytes(bytes)) => out.value_hash = Some(bytes.to_vec()),
                _ => out.unknown_fields.extend_from_slice(raw),
            }
        }
        Some(out)
    }
}

impl Suppression {
    /// Serializes the message.
    pub fn serialize(&self) -> Vec<u8> {
        serialize_hash(self.hash, &self.unknown_fields)
    }

    /// `ByteSizeLong()`.
    pub fn encoded_len(&self) -> usize {
        self.serialize().len()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let (hash, unknown_fields) = parse_hash(bytes)?;
        Some(Self {
            hash,
            unknown_fields,
        })
    }
}

impl Confirmation {
    /// Serializes the message.
    pub fn serialize(&self) -> Vec<u8> {
        serialize_hash(self.hash, &self.unknown_fields)
    }

    /// `ByteSizeLong()`.
    pub fn encoded_len(&self) -> usize {
        self.serialize().len()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let (hash, unknown_fields) = parse_hash(bytes)?;
        Some(Self {
            hash,
            unknown_fields,
        })
    }
}

/// Both `Suppression` and `Confirmation` have one field, `uint32 hash = 1`.
fn serialize_hash(hash: Option<u32>, unknown_fields: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some(hash) = hash {
        put_tag(&mut out, 1, WIRE_VARINT);
        put_varint(&mut out, u64::from(hash));
    }
    out.extend_from_slice(unknown_fields);
    out
}

fn parse_hash(bytes: &[u8]) -> Option<(Option<u32>, Vec<u8>)> {
    let mut reader = Reader::new(bytes);
    let mut hash = None;
    let mut unknown_fields = Vec::new();
    while !reader.remaining().is_empty() {
        let Field { number, value, raw } = next_field(&mut reader)?;
        match (number, value) {
            (1, Value::Varint(value)) => hash = Some(value as u32),
            _ => unknown_fields.extend_from_slice(raw),
        }
    }
    Some((hash, unknown_fields))
}

/// The value of one field, as read from the wire.
enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    /// Fixed-width fields. Their payload is only needed for unknown fields,
    /// which are kept through `Field::raw`.
    Fixed,
}

/// One field of a message. `raw` is the whole encoded field, tag included.
struct Field<'a> {
    number: u64,
    value: Value<'a>,
    raw: &'a [u8],
}

fn next_field<'a>(reader: &mut Reader<'a>) -> Option<Field<'a>> {
    let before = reader.remaining();
    let tag = read_varint(reader)?;
    let number = tag >> 3;
    if number == 0 || number > MAX_FIELD_NUMBER {
        return None;
    }
    let value = match (tag & 7) as u8 {
        WIRE_VARINT => Value::Varint(read_varint(reader)?),
        WIRE_FIXED64 => {
            reader.read(8)?;
            Value::Fixed
        }
        WIRE_LENGTH_DELIMITED => {
            let length = usize::try_from(read_varint(reader)?).ok()?;
            Value::Bytes(reader.read(length)?)
        }
        WIRE_FIXED32 => {
            reader.read(4)?;
            Value::Fixed
        }
        // Groups (wire types 3 and 4) are not used by these messages. The
        // parse fails, as it would for a malformed message.
        _ => return None,
    };
    let consumed = before.len() - reader.remaining().len();
    let raw = before.get(..consumed)?;
    Some(Field { number, value, raw })
}

fn read_varint(reader: &mut Reader<'_>) -> Option<u64> {
    let mut value = 0u64;
    for shift in 0..10u32 {
        let byte = reader.u8()?;
        value |= u64::from(byte & 0x7f) << (7 * shift);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    // A varint is at most 10 bytes long.
    None
}

fn utf8(bytes: &[u8]) -> Option<String> {
    // proto2 does not require UTF-8 when parsing. This port rejects invalid
    // UTF-8 instead, since the strings here are GUIDs, type names and
    // attribute names.
    String::from_utf8(bytes.to_vec()).ok()
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn put_tag(out: &mut Vec<u8>, number: u64, wire_type: u8) {
    put_varint(out, (number << 3) | u64::from(wire_type));
}

fn put_length_delimited(out: &mut Vec<u8>, number: u64, bytes: &[u8]) {
    put_tag(out, number, WIRE_LENGTH_DELIMITED);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_message_has_zero_size() {
        assert_eq!(
            AutofillEntitySuppressionSpecifics::default().encoded_len(),
            0
        );
    }

    #[test]
    fn round_trip_keeps_fields_and_unknown_fields() {
        let mut specifics = AutofillEntitySuppressionSpecifics {
            guid: Some("guid-1".to_string()),
            creation_time_windows_epoch_micros: Some(-5),
            entity_suppression_hash: Some(0xFFFFF),
            metadata_entry: MetadataEntry::Suppression(Suppression {
                hash: Some(42),
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        };
        specifics.unknown_fields = vec![0x80, 0x01, 0x00];
        let bytes = specifics.serialize();
        assert_eq!(
            AutofillEntitySuppressionSpecifics::parse(&bytes),
            Some(specifics)
        );
    }

    #[test]
    fn oneof_last_member_wins() {
        let confirmation = Confirmation {
            hash: Some(7),
            unknown_fields: Vec::new(),
        };
        let mut bytes = AutofillEntitySuppressionSpecifics {
            metadata_entry: MetadataEntry::Suppression(Suppression {
                hash: Some(1),
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        }
        .serialize();
        bytes.extend_from_slice(
            &AutofillEntitySuppressionSpecifics {
                metadata_entry: MetadataEntry::Confirmation(confirmation.clone()),
                ..Default::default()
            }
            .serialize(),
        );
        let parsed = AutofillEntitySuppressionSpecifics::parse(&bytes);
        assert_eq!(
            parsed.map(|specifics| specifics.metadata_entry),
            Some(MetadataEntry::Confirmation(confirmation))
        );
    }

    #[test]
    fn truncated_message_fails_to_parse() {
        // Field 1, length-delimited, with a length of 5 and only 2 bytes.
        assert_eq!(
            AutofillEntitySuppressionSpecifics::parse(&[0x0a, 0x05, b'a', b'b']),
            None
        );
    }

    #[test]
    fn field_number_zero_fails_to_parse() {
        assert_eq!(
            AutofillEntitySuppressionSpecifics::parse(&[0x00, 0x00]),
            None
        );
    }
}
