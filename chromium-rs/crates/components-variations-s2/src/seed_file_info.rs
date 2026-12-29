// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The contents of a seed file: `StoredSeedInfo` with the seed data as bytes.
//!
//! In `stored_seed_info.proto` the `data` field is a proto2 `string`. C++ keeps
//! any bytes in it, and the seed is a serialized `VariationsSeed`, which is
//! binary. The generated Rust type is `Option<String>`, and its decoder rejects
//! bytes that are not UTF-8. So this module keeps the data as `Vec<u8>`, and
//! writes and reads that one field itself. The other fields are the generated
//! `StoredSeedInfo` fields. On the wire the data is field 1, written first, as
//! C++ writes it, and the rest of the message follows.

use chromium_proto::components::variations::proto::stored_seed_info::StoredSeedInfo;
use chromium_proto::wire::{Error, Message};

/// The wire tag of field 1 with wire type 2 (length-delimited).
const DATA_TAG: u8 = 0x0a;

/// `StoredSeedInfo`, with the seed data as bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoredSeedFileInfo {
    /// The seed data. `None` when the data is not in memory: the seed was
    /// purged, or it was never read. `Some(empty)` when there is no seed.
    pub data: Option<Vec<u8>>,
    /// The other fields. The `data` field of this message is always unset.
    pub fields: StoredSeedInfo,
}

impl StoredSeedFileInfo {
    /// `has_data()`.
    pub fn has_data(&self) -> bool {
        self.data.is_some()
    }

    /// `data()`: the data, or nothing when it is not in memory.
    pub fn data_bytes(&self) -> &[u8] {
        self.data.as_deref().unwrap_or(&[])
    }

    /// `SerializeAsString()`.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(data) = &self.data {
            out.push(DATA_TAG);
            put_varint(&mut out, data.len() as u64);
            out.extend_from_slice(data);
        }
        self.fields.encode_to(&mut out);
        out
    }

    /// `ParseFromString()`.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.first() != Some(&DATA_TAG) {
            return Ok(Self {
                data: None,
                fields: StoredSeedInfo::decode(bytes)?,
            });
        }
        let mut rest = bytes.get(1..).ok_or(Error::Malformed)?;
        let len = get_varint(&mut rest)?;
        // C++ reads lengths as int32.
        let len = i32::try_from(len).map_err(|_| Error::Malformed)?;
        let len = usize::try_from(len).map_err(|_| Error::Malformed)?;
        if len > rest.len() {
            return Err(Error::Malformed);
        }
        let (data, rest) = rest.split_at(len);
        Ok(Self {
            data: Some(data.to_vec()),
            fields: StoredSeedInfo::decode(rest)?,
        })
    }
}

/// Appends `value` as a protobuf varint.
fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Reads a protobuf varint from the front of `data`, which it shortens.
fn get_varint(data: &mut &[u8]) -> Result<u64, Error> {
    let mut value = 0u64;
    for (index, byte) in data.iter().enumerate().take(10) {
        if index == 9 && *byte > 1 {
            return Err(Error::Malformed);
        }
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            *data = &data[index + 1..];
            return Ok(value);
        }
    }
    Err(Error::Malformed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_binary_data() {
        let info = StoredSeedFileInfo {
            data: Some(vec![0xff, 0x00, 0x80, b'a']),
            fields: StoredSeedInfo {
                signature: Some("sig".to_owned()),
                milestone: Some(92),
                ..StoredSeedInfo::default()
            },
        };
        let bytes = info.encode();
        assert_eq!(StoredSeedFileInfo::decode(&bytes), Ok(info));
    }

    #[test]
    fn data_is_absent_when_the_field_is_not_written() {
        let info = StoredSeedFileInfo {
            data: None,
            fields: StoredSeedInfo {
                milestone: Some(3),
                ..StoredSeedInfo::default()
            },
        };
        let decoded = StoredSeedFileInfo::decode(&info.encode());
        assert_eq!(decoded, Ok(info));
    }

    #[test]
    fn empty_data_is_present() {
        let info = StoredSeedFileInfo {
            data: Some(Vec::new()),
            fields: StoredSeedInfo::default(),
        };
        assert_eq!(info.encode(), vec![DATA_TAG, 0]);
        assert_eq!(StoredSeedFileInfo::decode(&[DATA_TAG, 0]), Ok(info));
    }

    #[test]
    fn length_past_the_end_is_malformed() {
        assert_eq!(
            StoredSeedFileInfo::decode(&[DATA_TAG, 5, 1]),
            Err(Error::Malformed)
        );
    }
}
