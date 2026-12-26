// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/public/cpp/bluetooth_uuid.h` and `.cc`: `BluetoothUUID`,
//! named `BluetoothUuid` here.
//!
//! The Windows `GUID` constructor and `GetCanonicalValueAsGUID` are not ported.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

/// `BluetoothUUID::Format`: the size of the text the UUID was made from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Format {
    /// `kFormatInvalid`.
    #[default]
    Invalid,
    /// `kFormat16Bit`.
    Bit16,
    /// `kFormat32Bit`.
    Bit32,
    /// `kFormat128Bit`.
    Bit128,
}

const COMMON_UUID_POSTFIX: &str = "-0000-1000-8000-00805f9b34fb";
const COMMON_UUID_PREFIX: &str = "0000";

/// `(start, end, destination)` of each group of hex digits in the canonical
/// 128-bit text, and the byte it starts at.
const CANONICAL_GROUPS: [(usize, usize, usize); 5] = [
    (0, 8, 0),
    (9, 13, 4),
    (14, 18, 6),
    (19, 23, 8),
    (24, 36, 10),
];

/// `BluetoothUUID`. A UUID is valid when its format is not `Invalid`.
#[derive(Clone, Debug, Default)]
pub struct BluetoothUuid {
    /// `format_`.
    format: Format,
    /// `value_`: the text as it was given, lower case. Empty for 128-bit UUIDs,
    /// where `value()` gives `canonical_value`.
    value: String,
    /// `canonical_value_`: the 128-bit text.
    canonical_value: String,
}

/// Canonicalises `uuid`, as `GetCanonicalUuid` does. Returns `(value,
/// canonical_value, format)`. All three are empty and invalid on failure.
fn get_canonical_uuid(uuid: &[u8]) -> (String, String, Format) {
    let invalid = (String::new(), String::new(), Format::Invalid);
    if uuid.is_empty() {
        return invalid;
    }
    let uuid = if uuid.len() < 11 {
        uuid.strip_prefix(b"0x").unwrap_or(uuid)
    } else {
        uuid
    };
    if !matches!(uuid.len(), 4 | 8 | 36) {
        return invalid;
    }
    for (i, &byte) in uuid.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if byte != b'-' {
                return invalid;
            }
        } else if !byte.is_ascii_hexdigit() {
            return invalid;
        }
    }
    let lower: String = uuid
        .iter()
        .map(|byte| char::from(byte.to_ascii_lowercase()))
        .collect();
    match uuid.len() {
        4 => {
            let canonical = format!("{COMMON_UUID_PREFIX}{lower}{COMMON_UUID_POSTFIX}");
            (lower, canonical, Format::Bit16)
        }
        8 => {
            let canonical = format!("{lower}{COMMON_UUID_POSTFIX}");
            (lower, canonical, Format::Bit32)
        }
        _ => (String::new(), lower, Format::Bit128),
    }
}

/// Decodes the hex digits of `src` into `dst`, two digits per byte. Either
/// case is accepted. Returns `false` when the lengths differ or a digit is not hex.
fn decode_hex(src: &[u8], dst: &mut [u8]) -> bool {
    if src.len() != dst.len().saturating_mul(2) {
        return false;
    }
    for (out, pair) in dst.iter_mut().zip(src.chunks_exact(2)) {
        match pair {
            [high, low] => {
                let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low)) else {
                    return false;
                };
                *out = high << 4 | low;
            }
            _ => return false,
        }
    }
    true
}

fn hex_digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

impl BluetoothUuid {
    /// `BluetoothUUID(std::string_view)`. Accepts `xxxx`, `0xxxxx`,
    /// `xxxxxxxx`, `0xxxxxxxxx` and the 36 character form. Anything else gives
    /// an invalid UUID. The text can be any bytes, so `&str` and `&[u8]` both work.
    pub fn new(uuid: impl AsRef<[u8]>) -> Self {
        let (value, canonical_value, format) = get_canonical_uuid(uuid.as_ref());
        Self {
            format,
            value,
            canonical_value,
        }
    }

    /// `BluetoothUUID(base::span<const uint8_t>)`: a 16 byte UUID. Any other
    /// length gives an invalid UUID.
    pub fn from_uuid_bytes(uuid_in_bytes: &[u8]) -> Self {
        if uuid_in_bytes.len() != 16 {
            return Self::default();
        }
        let mut canonical_value = String::with_capacity(36);
        for (i, byte) in uuid_in_bytes.iter().enumerate() {
            if matches!(i, 4 | 6 | 8 | 10) {
                canonical_value.push('-');
            }
            canonical_value.push_str(&format!("{byte:02x}"));
        }
        Self {
            format: Format::Bit128,
            value: String::new(),
            canonical_value,
        }
    }

    /// `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.format != Format::Invalid
    }

    /// `format()`: the format the UUID was made from.
    pub fn format(&self) -> Format {
        self.format
    }

    /// `value()`: the text in the format it was made from.
    pub fn value(&self) -> &str {
        if self.format == Format::Bit128 {
            &self.canonical_value
        } else {
            &self.value
        }
    }

    /// `canonical_value()`: the 128-bit text, `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
    pub fn canonical_value(&self) -> &str {
        &self.canonical_value
    }

    /// `GetBytes`: the 16 bytes of the canonical UUID, or an empty vector when
    /// the UUID is invalid.
    pub fn get_bytes(&self) -> Vec<u8> {
        if !self.is_valid() {
            return Vec::new();
        }
        let input = self.canonical_value.as_bytes();
        let mut bytes = vec![0u8; 16];
        for (start, end, at) in CANONICAL_GROUPS {
            if let (Some(src), Some(dst)) = (
                input.get(start..end),
                bytes.get_mut(at..at + (end - start) / 2),
            ) {
                decode_hex(src, dst);
            }
        }
        bytes
    }

    /// `Get16BitValue`: the 16-bit value when this UUID is in the Bluetooth
    /// Base UUID space (`0000xxxx-0000-1000-8000-00805f9b34fb`).
    pub fn get_16_bit_value(&self) -> Option<u16> {
        let canonical = self.canonical_value.as_str();
        if !canonical.starts_with(COMMON_UUID_PREFIX) || !canonical.ends_with(COMMON_UUID_POSTFIX) {
            return None;
        }
        let digits = canonical.get(4..8)?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u16::from_str_radix(digits, 16).ok()
    }
}

impl PartialEq for BluetoothUuid {
    /// Equal when the canonical text is equal, whatever the format.
    fn eq(&self, other: &Self) -> bool {
        self.canonical_value == other.canonical_value
    }
}

impl Eq for BluetoothUuid {}

impl PartialOrd for BluetoothUuid {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BluetoothUuid {
    fn cmp(&self, other: &Self) -> Ordering {
        self.canonical_value.cmp(&other.canonical_value)
    }
}

impl Hash for BluetoothUuid {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.canonical_value.hash(state);
    }
}

impl fmt::Display for BluetoothUuid {
    /// `operator<<`: prints the canonical value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical_value)
    }
}

/// `BluetoothUUIDHash`.
#[derive(Clone, Copy, Debug, Default)]
pub struct BluetoothUuidHash;

impl BluetoothUuidHash {
    /// Hashes the canonical value. The hash values differ from C++'s
    /// `std::hash<std::string>`, which is not observable from this crate's API.
    pub fn hash_uuid(&self, uuid: &BluetoothUuid) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        uuid.canonical_value.hash(&mut hasher);
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_128_BIT_0: &str = "12345678-1234-5678-9abc-def123456789";
    const VALID_128_BIT_1: &str = "00001101-0000-1000-8000-00805f9b34fb";

    const VALID_128_BIT_IN_BYTES_0: [u8; 16] = [
        0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf1, 0x23, 0x45, 0x67,
        0x89,
    ];
    const VALID_128_BIT_IN_BYTES_1: [u8; 16] = [
        0x00, 0x00, 0x11, 0x01, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0x80, 0x5f, 0x9b, 0x34,
        0xfb,
    ];

    #[test]
    fn bluetooth_uuid() {
        let uuid0 = BluetoothUuid::new(VALID_128_BIT_0);
        assert!(uuid0.is_valid());
        assert_eq!(Format::Bit128, uuid0.format());
        assert_eq!(uuid0.value(), uuid0.canonical_value());
        assert_eq!(uuid0.get_bytes(), VALID_128_BIT_IN_BYTES_0.to_vec());

        let uuid1 = BluetoothUuid::new(VALID_128_BIT_1);
        assert!(uuid1.is_valid());
        assert_eq!(Format::Bit128, uuid1.format());
        assert_eq!(uuid1.value(), uuid1.canonical_value());
        assert_eq!(uuid1.get_bytes(), VALID_128_BIT_IN_BYTES_1.to_vec());
        assert_ne!(uuid0, uuid1);

        // Invalid 128-bit UUID: 36 characters, but the first group is short.
        let uuid2 = BluetoothUuid::new("1234567-1234-5678-9abc-def123456789");
        assert!(!uuid2.is_valid());
        assert_eq!(Format::Invalid, uuid2.format());
        assert!(uuid2.value().is_empty());
        assert!(uuid2.canonical_value().is_empty());
        assert!(uuid2.get_bytes().is_empty());

        // Invalid 128-bit UUID: the 0x prefix is not allowed in 36 characters.
        let uuid3 = BluetoothUuid::new("0x00001101-0000-1000-8000-00805f9b34fb");
        assert!(!uuid3.is_valid());
        assert_eq!(Format::Invalid, uuid3.format());
        assert!(uuid3.value().is_empty());
        assert!(uuid3.canonical_value().is_empty());
        assert!(uuid3.get_bytes().is_empty());

        // Invalid 16-bit UUID.
        let uuid4 = BluetoothUuid::new("Z101");
        assert!(!uuid4.is_valid());
        assert_eq!(Format::Invalid, uuid4.format());
        assert!(uuid4.value().is_empty());
        assert!(uuid4.canonical_value().is_empty());
        assert!(uuid4.get_bytes().is_empty());

        // Valid 16-bit UUID.
        let uuid5 = BluetoothUuid::new("0x1101");
        assert!(uuid5.is_valid());
        assert_eq!(Format::Bit16, uuid5.format());
        assert_ne!(uuid5.value(), uuid5.canonical_value());
        assert_eq!("1101", uuid5.value());
        assert_eq!(VALID_128_BIT_1, uuid5.canonical_value());
        assert_eq!(uuid5.get_bytes(), VALID_128_BIT_IN_BYTES_1.to_vec());

        // Valid 32-bit UUID.
        let uuid6 = BluetoothUuid::new("00001101");
        assert!(uuid6.is_valid());
        assert_eq!(Format::Bit32, uuid6.format());
        assert_ne!(uuid6.value(), uuid6.canonical_value());
        assert_eq!("00001101", uuid6.value());
        assert_eq!(VALID_128_BIT_1, uuid6.canonical_value());
        assert_eq!(uuid6.get_bytes(), VALID_128_BIT_IN_BYTES_1.to_vec());

        // uuid5, uuid6, and uuid1 are equivalent.
        assert_eq!(uuid5, uuid6);
        assert_eq!(uuid1, uuid5);
        assert_eq!(uuid1, uuid6);

        // Valid byte array.
        let uuid7 = BluetoothUuid::from_uuid_bytes(&VALID_128_BIT_IN_BYTES_0);
        assert_eq!(uuid7, uuid0);
        assert_ne!(uuid7, uuid1);

        // Valid byte array.
        let uuid8 = BluetoothUuid::from_uuid_bytes(&VALID_128_BIT_IN_BYTES_1);
        assert_eq!(uuid8, uuid1);
        assert_ne!(uuid8, uuid0);

        // Invalid byte arrays: 15 and 17 bytes.
        let invalid0 = [
            0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf1, 0x23, 0x45,
            0x67,
        ];
        let uuid9 = BluetoothUuid::from_uuid_bytes(&invalid0);
        assert!(!uuid9.is_valid());
        assert_eq!(Format::Invalid, uuid9.format());
        assert!(uuid9.value().is_empty());
        assert!(uuid9.canonical_value().is_empty());
        assert!(uuid9.get_bytes().is_empty());

        let mut invalid1 = VALID_128_BIT_IN_BYTES_1.to_vec();
        invalid1.push(0x00);
        let uuid10 = BluetoothUuid::from_uuid_bytes(&invalid1);
        assert!(!uuid10.is_valid());
        assert_eq!(Format::Invalid, uuid10.format());
        assert!(uuid10.value().is_empty());
        assert!(uuid10.canonical_value().is_empty());
        assert!(uuid10.get_bytes().is_empty());
    }

    #[test]
    fn bluetooth_uuid_case_insensitive() {
        let k_16_bit = "1abc";
        let k_32_bit = "00001abc";
        let k_128_bit = "00001abc-0000-1000-8000-00805f9b34fb";
        let test_cases = [
            ("1abc", k_16_bit),
            ("1ABC", k_16_bit),
            ("1aBc", k_16_bit),
            ("00001abc", k_32_bit),
            ("00001ABC", k_32_bit),
            ("00001aBc", k_32_bit),
            ("00001abc-0000-1000-8000-00805f9b34fb", k_128_bit),
            ("00001ABC-0000-1000-8000-00805F9B34FB", k_128_bit),
            ("00001aBc-0000-1000-8000-00805F9b34fB", k_128_bit),
        ];
        for (input, expected_value) in test_cases {
            let uuid = BluetoothUuid::new(input);
            assert!(uuid.is_valid(), "input {input}");
            assert_eq!(expected_value, uuid.value(), "input {input}");
            assert_eq!(k_128_bit, uuid.canonical_value(), "input {input}");
        }
    }

    #[test]
    fn bluetooth_uuid_stream_insertion_operator() {
        let uuid_str = "00001abc-0000-1000-8000-00805f9b34fb";
        let uuid = BluetoothUuid::new(uuid_str);
        assert_eq!(uuid_str, uuid.to_string());
    }

    #[test]
    fn get_16_bit_value() {
        assert_eq!(Some(0x1101), BluetoothUuid::new("1101").get_16_bit_value());
        let base_uuid = BluetoothUuid::new("0000110e-0000-1000-8000-00805f9b34fb");
        assert_eq!(Some(0x110e), base_uuid.get_16_bit_value());
        let uppercase_uuid = BluetoothUuid::new("0000ABCD-0000-1000-8000-00805F9B34FB");
        assert_eq!(Some(0xabcd), uppercase_uuid.get_16_bit_value());
        let base_32bit_uuid = BluetoothUuid::new("12345678-0000-1000-8000-00805f9b34fb");
        assert_eq!(None, base_32bit_uuid.get_16_bit_value());
        // Differs from the Base UUID in the last digit.
        let near_base_uuid = BluetoothUuid::new("0000110e-0000-1000-8000-00805f9b34fc");
        assert_eq!(None, near_base_uuid.get_16_bit_value());
        let custom_uuid = BluetoothUuid::new("12345678-1234-5678-9abc-def123456789");
        assert_eq!(None, custom_uuid.get_16_bit_value());
        assert_eq!(None, BluetoothUuid::default().get_16_bit_value());
        assert_eq!(None, BluetoothUuid::new("invalid").get_16_bit_value());
    }
}
