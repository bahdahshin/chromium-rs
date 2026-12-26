// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/public/cpp/bluetooth_address.h` and `.cc`.
//!
//! The C++ has two `CanonicalizeBluetoothAddress` overloads. Here they are
//! [`canonicalize_bluetooth_address`] (text) and
//! [`canonicalize_bluetooth_address_bytes`] (six bytes).

/// Decodes exactly `dst.len() * 2` hex digits of `src` into `dst`.
/// Returns `false` when the length is different or a digit is not hex.
fn hex_to_span(src: &[u8], dst: &mut [u8]) -> bool {
    if src.len() != dst.len().saturating_mul(2) {
        return false;
    }
    for (out, pair) in dst.iter_mut().zip(src.chunks_exact(2)) {
        let [high, low] = pair else {
            return false;
        };
        let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low)) else {
            return false;
        };
        *out = high << 4 | low;
    }
    true
}

fn hex_digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// `ParseBluetoothAddress`. `input` is either 12 hex digits, or six pairs
/// separated by `:` or `-` (the same separator throughout). `output` must be
/// six bytes long, and is written only on success.
pub fn parse_bluetooth_address(input: &[u8], output: &mut [u8]) -> bool {
    if output.len() != 6 {
        return false;
    }
    // Addresses without separators, like "1A2B3C4D5E6F".
    if input.len() == 12 {
        return hex_to_span(input, output);
    }
    // Separator can be either '-' or ':', but must be the same throughout.
    if input.len() == 17 {
        let Some(&separator) = input.get(2) else {
            return false;
        };
        if separator != b'-' && separator != b':' {
            return false;
        }
        let separators_match = [5, 8, 11, 14]
            .iter()
            .all(|&at| input.get(at) == Some(&separator));
        if !separators_match {
            return false;
        }
        // Stops at the first pair that is not hex, as the C++ `&&` chain does,
        // so the bytes after it are not written.
        for (index, start) in [0usize, 3, 6, 9, 12, 15].into_iter().enumerate() {
            let (Some(digits), Some(byte)) = (
                input.get(start..start + 2),
                output.get_mut(index..index + 1),
            ) else {
                return false;
            };
            if !hex_to_span(digits, byte) {
                return false;
            }
        }
        return true;
    }
    false
}

/// `CanonicalizeBluetoothAddress(std::string_view)`: the address in upper
/// case, `XX:XX:XX:XX:XX:XX`, or an empty string when it does not parse.
pub fn canonicalize_bluetooth_address(address: impl AsRef<[u8]>) -> String {
    let mut bytes = [0u8; 6];
    if !parse_bluetooth_address(address.as_ref(), &mut bytes) {
        return String::new();
    }
    canonicalize_bluetooth_address_bytes(&bytes)
}

/// `CanonicalizeBluetoothAddress(base::span<const uint8_t, 6>)`.
pub fn canonicalize_bluetooth_address_bytes(address_bytes: &[u8; 6]) -> String {
    address_bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_with_and_without_separators() {
        let mut out = [0u8; 6];
        assert!(parse_bluetooth_address(b"1A2B3C4D5E6F", &mut out));
        assert_eq!(out, [0x1a, 0x2b, 0x3c, 0x4d, 0x5e, 0x6f]);
        assert!(parse_bluetooth_address(b"00:11:22:33:44:55", &mut out));
        assert_eq!(out, [0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        assert!(parse_bluetooth_address(b"AA-BB-CC-DD-EE-FF", &mut out));
        assert_eq!(out, [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
    }

    #[test]
    fn parse_rejects_bad_input() {
        let mut out = [0u8; 6];
        // Mixed separators.
        assert!(!parse_bluetooth_address(b"00:11-22:33:44:55", &mut out));
        // Other separator.
        assert!(!parse_bluetooth_address(b"00.11.22.33.44.55", &mut out));
        // Not hex.
        assert!(!parse_bluetooth_address(b"0G:11:22:33:44:55", &mut out));
        // Wrong length, and output of the wrong size.
        assert!(!parse_bluetooth_address(b"0011223344", &mut out));
        assert!(!parse_bluetooth_address(b"1A2B3C4D5E6F", &mut [0u8; 5]));
        // Bytes before the bad pair are written, and the bytes after it are not.
        let mut partly = [0xee; 6];
        assert!(!parse_bluetooth_address(b"00:11:2G:33:44:55", &mut partly));
        assert_eq!(partly, [0x00, 0x11, 0xee, 0xee, 0xee, 0xee]);
        // Non-ASCII bytes do not panic.
        assert!(!parse_bluetooth_address(
            "é1:11:22:33:44:55".as_bytes(),
            &mut out
        ));
    }

    #[test]
    fn canonicalize() {
        assert_eq!(
            canonicalize_bluetooth_address("1a2b3c4d5e6f"),
            "1A:2B:3C:4D:5E:6F"
        );
        assert_eq!(canonicalize_bluetooth_address("zz"), "");
        assert_eq!(
            canonicalize_bluetooth_address_bytes(&[0, 1, 2, 3, 0xfe, 0xff]),
            "00:01:02:03:FE:FF"
        );
    }
}
