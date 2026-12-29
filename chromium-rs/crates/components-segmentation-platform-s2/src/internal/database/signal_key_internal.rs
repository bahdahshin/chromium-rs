// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_key_internal.{h,cc}`.
//!
//! `SignalKeyInternal` identifies a record of the signal database. Its binary
//! form is fixed for a device, and it is big endian, so that the binary keys
//! compare in byte order.
//!
//! The binary key is 32 bytes: `kind`, 7 zero bytes of padding, `name_hash`,
//! `time_range_end_sec` and `time_range_start_sec`. The prefix is the first 16
//! bytes. The padding is not a field here: it is always zero.

use std::fmt;

/// `SignalKeyInternal::Prefix`: the type and name of a record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignalKeyInternalPrefix {
    /// The type of record this key refers to, as a byte such as `u`, `h` or `e`.
    pub kind: u8,
    /// The hash of the sample identifier, for example of the histogram or the
    /// user action.
    pub name_hash: u64,
}

/// `SignalKeyInternal`: identifies a record in the signal database.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignalKeyInternal {
    pub prefix: SignalKeyInternalPrefix,
    /// The latest record timestamp this key refers to.
    pub time_range_end_sec: i64,
    /// The first record timestamp this key refers to.
    pub time_range_start_sec: i64,
}

/// The size of the binary prefix.
const PREFIX_SIZE: usize = 16;
/// The size of the binary key.
const KEY_SIZE: usize = 32;
/// The padding after `kind`.
const PADDING_SIZE: usize = 7;

/// Reads a big endian `u64` at `start`, or `None` when the input is too short.
fn read_u64_be(input: &[u8], start: usize) -> Option<u64> {
    let end = start.checked_add(8)?;
    let bytes: [u8; 8] = input.get(start..end)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

/// `ClearKeyPrefix`.
fn clear_key_prefix(prefix: &mut SignalKeyInternalPrefix) {
    prefix.kind = 0;
    prefix.name_hash = 0;
}

/// `ClearKey`.
fn clear_key(key: &mut SignalKeyInternal) {
    clear_key_prefix(&mut key.prefix);
    key.time_range_end_sec = 0;
    key.time_range_start_sec = 0;
}

/// `SignalKeyInternalToBinary`: the 32 byte binary key.
pub fn signal_key_internal_to_binary(input: &SignalKeyInternal) -> Vec<u8> {
    let mut out = Vec::with_capacity(KEY_SIZE);
    out.push(input.prefix.kind);
    out.extend_from_slice(&[0u8; PADDING_SIZE]);
    out.extend_from_slice(&input.prefix.name_hash.to_be_bytes());
    // A negative value keeps its bit pattern, and the reader converts it back.
    out.extend_from_slice(&input.time_range_end_sec.cast_unsigned().to_be_bytes());
    out.extend_from_slice(&input.time_range_start_sec.cast_unsigned().to_be_bytes());
    out
}

/// `SignalKeyInternalFromBinary`: parses a binary key into `output`. Returns
/// whether it succeeded. On failure `output` is cleared, as in C++.
#[must_use]
pub fn signal_key_internal_from_binary(input: &[u8], output: &mut SignalKeyInternal) -> bool {
    if input.len() != KEY_SIZE {
        clear_key(output);
        return false;
    }
    let (Some(&kind), Some(name_hash), Some(end), Some(start)) = (
        input.first(),
        read_u64_be(input, 8),
        read_u64_be(input, 16),
        read_u64_be(input, 24),
    ) else {
        clear_key(output);
        return false;
    };
    output.prefix.kind = kind;
    output.prefix.name_hash = name_hash;
    output.time_range_end_sec = end.cast_signed();
    output.time_range_start_sec = start.cast_signed();
    true
}

/// `SignalKeyInternalToDebugString`: `{{kind:name_hash}:end:start}`.
pub fn signal_key_internal_to_debug_string(input: &SignalKeyInternal) -> String {
    input.to_string()
}

/// `SignalKeyInternalPrefixToBinary`: the 16 byte binary prefix.
pub fn signal_key_internal_prefix_to_binary(input: &SignalKeyInternalPrefix) -> Vec<u8> {
    let mut out = Vec::with_capacity(PREFIX_SIZE);
    out.push(input.kind);
    out.extend_from_slice(&[0u8; PADDING_SIZE]);
    out.extend_from_slice(&input.name_hash.to_be_bytes());
    out
}

/// `SignalKeyInternalPrefixFromBinary`: parses a binary prefix into `output`.
/// On failure `output` is cleared, as in C++.
#[must_use]
pub fn signal_key_internal_prefix_from_binary(
    input: &[u8],
    output: &mut SignalKeyInternalPrefix,
) -> bool {
    if input.len() != PREFIX_SIZE {
        clear_key_prefix(output);
        return false;
    }
    let (Some(&kind), Some(name_hash)) = (input.first(), read_u64_be(input, 8)) else {
        clear_key_prefix(output);
        return false;
    };
    output.kind = kind;
    output.name_hash = name_hash;
    true
}

/// `SignalKeyInternalPrefixToDebugString`: `{kind:name_hash}`.
pub fn signal_key_internal_prefix_to_debug_string(input: &SignalKeyInternalPrefix) -> String {
    input.to_string()
}

impl fmt::Display for SignalKeyInternalPrefix {
    /// `operator<<`: `{kind:name_hash}`. The kind is printed as a character.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}:{}}}", char::from(self.kind), self.name_hash)
    }
}

impl fmt::Display for SignalKeyInternal {
    /// `operator<<`: `{{kind:name_hash}:end:start}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{{}:{}:{}}}",
            self.prefix, self.time_range_end_sec, self.time_range_start_sec
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(kind: u8, name_hash: u64, end: i64, start: i64) -> SignalKeyInternal {
        SignalKeyInternal {
            prefix: SignalKeyInternalPrefix { kind, name_hash },
            time_range_end_sec: end,
            time_range_start_sec: start,
        }
    }

    fn prefix(kind: u8, name_hash: u64) -> SignalKeyInternalPrefix {
        SignalKeyInternalPrefix { kind, name_hash }
    }

    #[test]
    fn test_key_conversion_to_and_from_binary() {
        let key = key(b'u', 42, 1_577_836_800_000, 1_609_459_200_000);
        let binary = signal_key_internal_to_binary(&key);
        let mut result = SignalKeyInternal::default();
        assert!(signal_key_internal_from_binary(&binary, &mut result));
        assert_eq!(key, result);
    }

    #[test]
    fn test_key_conversion_failure_from_binary() {
        let key = key(b'u', 42, 1_577_836_800_000, 1_609_459_200_000);
        let binary = signal_key_internal_to_binary(&key);
        {
            let shorter = &binary[..binary.len() - 1];
            let mut result = SignalKeyInternal::default();
            assert!(!signal_key_internal_from_binary(shorter, &mut result));
            assert_eq!(SignalKeyInternal::default(), result);
        }
        {
            let mut longer = binary.clone();
            longer.push(b'x');
            let mut result = SignalKeyInternal::default();
            assert!(!signal_key_internal_from_binary(&longer, &mut result));
            assert_eq!(SignalKeyInternal::default(), result);
        }
        {
            let mut result = SignalKeyInternal::default();
            assert!(!signal_key_internal_from_binary(&[], &mut result));
            assert_eq!(SignalKeyInternal::default(), result);
        }
    }

    #[test]
    fn test_prefix_conversion_to_and_from_binary() {
        let prefix = prefix(b'u', 42);
        let binary = signal_key_internal_prefix_to_binary(&prefix);
        let mut result = SignalKeyInternalPrefix::default();
        assert!(signal_key_internal_prefix_from_binary(&binary, &mut result));
        assert_eq!(prefix, result);
    }

    #[test]
    fn test_prefix_conversion_failure_from_binary() {
        let binary = signal_key_internal_prefix_to_binary(&prefix(b'u', 42));
        {
            let shorter = &binary[..binary.len() - 1];
            let mut result = SignalKeyInternalPrefix::default();
            assert!(!signal_key_internal_prefix_from_binary(
                shorter,
                &mut result
            ));
            assert_eq!(SignalKeyInternalPrefix::default(), result);
        }
        {
            let mut longer = binary.clone();
            longer.push(b'x');
            let mut result = SignalKeyInternalPrefix::default();
            assert!(!signal_key_internal_prefix_from_binary(
                &longer,
                &mut result
            ));
            assert_eq!(SignalKeyInternalPrefix::default(), result);
        }
        {
            let mut result = SignalKeyInternalPrefix::default();
            assert!(!signal_key_internal_prefix_from_binary(&[], &mut result));
            assert_eq!(SignalKeyInternalPrefix::default(), result);
        }
    }

    #[test]
    fn test_changing_any_key_field_makes_not_equal() {
        let original = key(b'u', 42, 1_577_836_800_000, 1_609_459_200_000);
        let mut result = SignalKeyInternal::default();
        assert!(signal_key_internal_from_binary(
            &signal_key_internal_to_binary(&original),
            &mut result
        ));
        assert_eq!(original, result);

        let variants = [
            key(b'r', 42, 1_577_836_800_000, 1_609_459_200_000),
            key(b'u', 84, 1_577_836_800_000, 1_609_459_200_000),
            key(b'u', 42, 1_546_300_800_000, 1_609_459_200_000),
            key(b'u', 42, 1_577_836_800_000, 1_546_300_800_000),
        ];
        for different in variants {
            assert!(signal_key_internal_from_binary(
                &signal_key_internal_to_binary(&different),
                &mut result
            ));
            assert_ne!(original, result);
        }
    }

    #[test]
    fn test_changing_any_prefix_field_makes_not_equal() {
        let original = prefix(b'u', 42);
        let mut result = SignalKeyInternalPrefix::default();
        assert!(signal_key_internal_prefix_from_binary(
            &signal_key_internal_prefix_to_binary(&original),
            &mut result
        ));
        assert_eq!(original, result);

        for different in [prefix(b'r', 42), prefix(b'u', 84)] {
            assert!(signal_key_internal_prefix_from_binary(
                &signal_key_internal_prefix_to_binary(&different),
                &mut result
            ));
            assert_ne!(original, result);
        }
    }

    #[test]
    fn test_key_debug_string_representation() {
        let key1 = key(b'u', 1, 3, 2);
        assert_eq!("{{u:1}:3:2}", signal_key_internal_to_debug_string(&key1));
        assert_eq!("{{u:1}:3:2}", key1.to_string());

        let key2 = key(b'u', 1, -2, -3);
        assert_eq!("{{u:1}:-2:-3}", signal_key_internal_to_debug_string(&key2));
        assert_eq!("{{u:1}:-2:-3}", key2.to_string());
    }

    #[test]
    fn test_prefix_debug_string_representation() {
        let prefix = prefix(b'u', 1);
        assert_eq!("{u:1}", signal_key_internal_prefix_to_debug_string(&prefix));
        assert_eq!("{u:1}", prefix.to_string());
    }

    #[test]
    fn test_binary_key_lexicographical_comparison() {
        // Big endian makes the binary key compare in byte order, as in C++.
        let original = signal_key_internal_to_binary(&key(b'u', 1 << 8, 1 << 24, 1 << 8));
        let other = signal_key_internal_to_binary(&key(b'u', 1 << 8, 1 << 24, 1 << 8));
        assert_eq!(original, other);

        let bin = |k| signal_key_internal_to_binary(&k);
        assert!(original > bin(key(b'a', 1 << 8, 1 << 24, 1 << 8)));
        assert!(original < bin(key(b'z', 1 << 8, 1 << 24, 1 << 8)));
        assert!(original > bin(key(b'u', 1, 1 << 24, 1 << 8)));
        assert!(original < bin(key(b'u', 1 << 16, 1 << 24, 1 << 8)));
        assert!(original > bin(key(b'u', 1 << 8, 1 << 16, 1 << 8)));
        assert!(original < bin(key(b'u', 1 << 8, 1i64 << 32, 1 << 8)));
        assert!(original > bin(key(b'u', 1 << 8, 1 << 24, 1)));
        assert!(original < bin(key(b'u', 1 << 8, 1 << 24, 1 << 16)));
    }

    #[test]
    fn test_binary_key_field_order() {
        // Each field is changed in turn. Later fields must not decide the order.
        let original = signal_key_internal_to_binary(&key(b'u', 1 << 8, 1 << 8, 1 << 8));
        let bin = |k| signal_key_internal_to_binary(&k);
        assert!(original > bin(key(b'a', 1 << 16, 1 << 16, 1 << 16)));
        assert!(original < bin(key(b'z', 1, 1, 1)));
        assert!(original > bin(key(b'u', 1, 1 << 16, 1 << 16)));
        assert!(original < bin(key(b'u', 1 << 16, 1, 1)));
        assert!(original > bin(key(b'u', 1 << 8, 1, 1 << 16)));
        assert!(original < bin(key(b'u', 1 << 8, 1 << 16, 1)));
        assert!(original > bin(key(b'u', 1 << 8, 1 << 8, 1)));
        assert!(original < bin(key(b'u', 1 << 8, 1 << 8, 1 << 16)));
    }

    #[test]
    fn test_binary_prefix_lexicographical_comparison() {
        let original = signal_key_internal_prefix_to_binary(&prefix(b'u', 1 << 8));
        assert_eq!(
            original,
            signal_key_internal_prefix_to_binary(&prefix(b'u', 1 << 8))
        );
        let bin = |p| signal_key_internal_prefix_to_binary(&p);
        assert!(original > bin(prefix(b'a', 1 << 8)));
        assert!(original < bin(prefix(b'z', 1 << 8)));
        assert!(original > bin(prefix(b'u', 1)));
        assert!(original < bin(prefix(b'u', 1 << 16)));
    }

    #[test]
    fn test_binary_prefix_field_order() {
        let original = signal_key_internal_prefix_to_binary(&prefix(b'u', 1 << 8));
        let bin = |p| signal_key_internal_prefix_to_binary(&p);
        assert!(original > bin(prefix(b'a', 1 << 16)));
        assert!(original < bin(prefix(b'z', 1)));
        assert!(original > bin(prefix(b'u', 1)));
        assert!(original < bin(prefix(b'u', 1 << 16)));
    }
}
