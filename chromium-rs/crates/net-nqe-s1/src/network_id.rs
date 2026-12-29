// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/network_id.h` and `.cc`.
//!
//! The C++ code serializes a `NetworkIDProto` (`net/nqe/proto/network_id_proto.proto`)
//! with protocol buffers and encodes it as base64. No crate has that message, so
//! this module reads and writes its three fields with the protocol buffer wire
//! format directly:
//!
//! - field 1, `connection_type`, `int32`
//! - field 2, `id`, `string`
//! - field 3, `signal_strength`, `int32`

use net_base_s5::network_change_notifier::ConnectionType;

use chromium_base::strings::{base64_decode, base64_encode};

/// `NetworkID`: uniquely identifies a network, by its connection type and name.
///
/// A network is identified by its `type` and `id`. Networks with the same name
/// (for example two Wi-Fi networks with the same SSID) cannot be told apart.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetworkID {
    /// Connection type of the network.
    pub r#type: ConnectionType,
    /// Name of this network. This is the Wi-Fi SSID, or the MCC/MNC code of the
    /// cellular carrier, or "Ethernet", or empty. The C++ `std::string` may hold
    /// any bytes, so this is a byte vector.
    pub id: Vec<u8>,
    /// Signal strength of the network. `i32::MIN` when the value is unavailable.
    /// Otherwise it is between 0 and 4 (both inclusive).
    pub signal_strength: i32,
}

/// `INT32_MIN`: the signal strength when it is unavailable.
const SIGNAL_STRENGTH_UNAVAILABLE: i32 = i32::MIN;

/// The protocol buffer field numbers of `NetworkIDProto`.
const CONNECTION_TYPE_FIELD: u64 = 1;
const ID_FIELD: u64 = 2;
const SIGNAL_STRENGTH_FIELD: u64 = 3;

/// Wire types of the protocol buffer format.
const WIRE_VARINT: u64 = 0;
const WIRE_FIXED64: u64 = 1;
const WIRE_LENGTH_DELIMITED: u64 = 2;
const WIRE_FIXED32: u64 = 5;

/// Maps a `ConnectionType` number, as `static_cast<ConnectionType>` does in C++,
/// to the enum. A number that is not a connection type gives
/// `ConnectionType::Unknown`, because the enum cannot hold any other value.
fn connection_type_from_i32(value: i32) -> ConnectionType {
    match value {
        0 => ConnectionType::Unknown,
        1 => ConnectionType::Ethernet,
        2 => ConnectionType::Wifi,
        3 => ConnectionType::Cellular2G,
        4 => ConnectionType::Cellular3G,
        5 => ConnectionType::Cellular4G,
        6 => ConnectionType::None,
        7 => ConnectionType::Bluetooth,
        8 => ConnectionType::Cellular5G,
        _ => ConnectionType::Unknown,
    }
}

/// Reads a base-128 varint at `*pos`, and advances `*pos` past it. Returns
/// `None` if the input ends first or the varint is longer than ten bytes.
fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    for shift in (0..70).step_by(7) {
        let byte = *bytes.get(*pos)?;
        *pos += 1;
        if shift < 64 {
            result |= u64::from(byte & 0x7f) << shift;
        }
        if byte & 0x80 == 0 {
            return Some(result);
        }
    }
    None
}

/// Reads `len` bytes at `*pos`, and advances `*pos` past them. Returns `None`
/// if fewer bytes are left.
fn read_bytes<'a>(bytes: &'a [u8], pos: &mut usize, len: u64) -> Option<&'a [u8]> {
    let len = usize::try_from(len).ok()?;
    let end = pos.checked_add(len)?;
    let slice = bytes.get(*pos..end)?;
    *pos = end;
    Some(slice)
}

/// Parses a `NetworkIDProto`. Returns `None` if the bytes are not a valid
/// message. Missing fields take their proto2 defaults, unknown fields are
/// skipped, and the last occurrence of a repeated scalar wins. Groups are not
/// supported and make the parse fail.
fn parse_network_id_proto(bytes: &[u8]) -> Option<(i32, Vec<u8>, i32)> {
    let mut connection_type = 0;
    let mut id = Vec::new();
    let mut signal_strength = 0;
    let mut pos = 0;
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let field = tag >> 3;
        let wire_type = tag & 7;
        if field == 0 {
            return None;
        }
        match (field, wire_type) {
            (CONNECTION_TYPE_FIELD, WIRE_VARINT) => {
                connection_type = read_varint(bytes, &mut pos)? as i32;
            }
            (ID_FIELD, WIRE_LENGTH_DELIMITED) => {
                let len = read_varint(bytes, &mut pos)?;
                id = read_bytes(bytes, &mut pos, len)?.to_vec();
            }
            (SIGNAL_STRENGTH_FIELD, WIRE_VARINT) => {
                signal_strength = read_varint(bytes, &mut pos)? as i32;
            }
            (_, WIRE_VARINT) => {
                read_varint(bytes, &mut pos)?;
            }
            (_, WIRE_FIXED64) => {
                read_bytes(bytes, &mut pos, 8)?;
            }
            (_, WIRE_LENGTH_DELIMITED) => {
                let len = read_varint(bytes, &mut pos)?;
                read_bytes(bytes, &mut pos, len)?;
            }
            (_, WIRE_FIXED32) => {
                read_bytes(bytes, &mut pos, 4)?;
            }
            _ => return None,
        }
    }
    Some((connection_type, id, signal_strength))
}

/// Appends a base-128 varint.
fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Serializes a `NetworkIDProto` with its three fields, in field order.
fn serialize_network_id_proto(connection_type: i32, id: &[u8], signal_strength: i32) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, (CONNECTION_TYPE_FIELD << 3) | WIRE_VARINT);
    // int32 fields are sign-extended to 64 bits, as protocol buffers does.
    write_varint(&mut out, i64::from(connection_type) as u64);
    write_varint(&mut out, (ID_FIELD << 3) | WIRE_LENGTH_DELIMITED);
    write_varint(&mut out, id.len() as u64);
    out.extend_from_slice(id);
    write_varint(&mut out, (SIGNAL_STRENGTH_FIELD << 3) | WIRE_VARINT);
    write_varint(&mut out, i64::from(signal_strength) as u64);
    out
}

impl NetworkID {
    /// `NetworkID::FromString`: parses the base64 encoding that
    /// [`NetworkID::encode`] returns. Returns a network with
    /// `ConnectionType::Unknown`, an empty id and `i32::MIN` as signal strength
    /// if the text cannot be parsed.
    ///
    /// The C++ code applies a DCHECK to the signal strength. Here it is not
    /// applied, because the value comes from outside, and a DCHECK there could
    /// abort. The value is kept as it was read.
    pub fn from_string(network_id: &str) -> NetworkID {
        let unknown = NetworkID {
            r#type: ConnectionType::Unknown,
            id: Vec::new(),
            signal_strength: SIGNAL_STRENGTH_UNAVAILABLE,
        };
        let Some(decoded) = base64_decode(network_id) else {
            return unknown;
        };
        let Some((connection_type, id, signal_strength)) = parse_network_id_proto(&decoded) else {
            return unknown;
        };
        NetworkID {
            r#type: connection_type_from_i32(connection_type),
            id,
            signal_strength,
        }
    }

    /// `NetworkID::NetworkID`. The signal strength must be `i32::MIN` or between
    /// 0 and 4 (both inclusive).
    pub fn new(type_: ConnectionType, id: impl Into<Vec<u8>>, signal_strength: i32) -> NetworkID {
        // A valid value of `signal_strength` is between 0 and 4 (both inclusive).
        debug_assert!(
            (0..=4).contains(&signal_strength) || SIGNAL_STRENGTH_UNAVAILABLE == signal_strength
        );
        NetworkID {
            r#type: type_,
            id: id.into(),
            signal_strength,
        }
    }

    /// `NetworkID::ToString`: returns the base64 encoding of the serialized
    /// `NetworkIDProto`, which [`NetworkID::from_string`] reads back.
    pub fn encode(&self) -> String {
        let serialized =
            serialize_network_id_proto(self.r#type as i32, &self.id, self.signal_strength);
        base64_encode(&serialized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_round_trips() {
        let network_id = NetworkID::new(ConnectionType::Cellular2G, "test1", 2);
        let serialized = network_id.encode();
        assert_eq!(network_id, NetworkID::from_string(&serialized));
    }

    #[test]
    fn round_trips_negative_and_empty_fields() {
        let network_id = NetworkID::new(
            ConnectionType::None,
            Vec::new(),
            SIGNAL_STRENGTH_UNAVAILABLE,
        );
        assert_eq!(network_id, NetworkID::from_string(&network_id.encode()));
    }

    #[test]
    fn round_trips_non_utf8_ids() {
        let network_id = NetworkID::new(ConnectionType::Wifi, vec![0xff, 0x00, 0x80], 4);
        assert_eq!(network_id, NetworkID::from_string(&network_id.encode()));
    }

    #[test]
    fn from_string_rejects_invalid_base64() {
        let parsed = NetworkID::from_string("not base64!");
        assert_eq!(parsed.r#type, ConnectionType::Unknown);
        assert!(parsed.id.is_empty());
        assert_eq!(parsed.signal_strength, i32::MIN);
    }

    #[test]
    fn from_string_rejects_truncated_messages() {
        // The field 2 tag, then a length of 5 with no bytes after it.
        let encoded = base64_encode(&[0x12, 0x05]);
        assert_eq!(NetworkID::from_string(&encoded).signal_strength, i32::MIN);
        // A varint that does not end.
        let encoded = base64_encode(&[0x08, 0x80]);
        assert_eq!(NetworkID::from_string(&encoded).signal_strength, i32::MIN);
    }

    #[test]
    fn from_string_uses_defaults_for_missing_fields() {
        // An empty message: connection type 0, empty id, signal strength 0.
        let parsed = NetworkID::from_string(&base64_encode(&[]));
        assert_eq!(parsed.r#type, ConnectionType::Unknown);
        assert!(parsed.id.is_empty());
        assert_eq!(parsed.signal_strength, 0);
    }

    #[test]
    fn from_string_skips_unknown_fields() {
        // Field 4 as a varint (7), then field 2 "ab", then field 1 as 2 (Wi-Fi).
        let bytes = [0x20, 0x07, 0x12, 0x02, b'a', b'b', 0x08, 0x02];
        let parsed = NetworkID::from_string(&base64_encode(&bytes));
        assert_eq!(parsed.r#type, ConnectionType::Wifi);
        assert_eq!(parsed.id, b"ab".to_vec());
        assert_eq!(parsed.signal_strength, 0);
    }

    #[test]
    fn encoding_is_stable() {
        let network_id = NetworkID::new(ConnectionType::Wifi, "ab", 1);
        // type 2 as field 1, "ab" as field 2, signal strength 1 as field 3.
        let expected = base64_encode(&[0x08, 0x02, 0x12, 0x02, b'a', b'b', 0x18, 0x01]);
        assert_eq!(network_id.encode(), expected);
    }

    #[test]
    fn ordering_compares_type_then_id_then_strength() {
        let a = NetworkID::new(ConnectionType::Wifi, "a", 1);
        let b = NetworkID::new(ConnectionType::Wifi, "b", 0);
        assert!(a < b);
        let c = NetworkID::new(ConnectionType::Wifi, "a", 2);
        assert!(a < c);
    }
}
