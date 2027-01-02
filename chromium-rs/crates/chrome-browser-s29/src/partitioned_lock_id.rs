// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/locks/partitioned_lock_id.{h,cc}`.

use std::fmt;

/// `PartitionedLockId`: a lock of one partition and one key. The fields are
/// compared in this order, as the C++ `operator<=>` does.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartitionedLockId {
    pub partition: i32,
    /// The key is bytes: it need not be UTF-8.
    pub key: Vec<u8>,
}

impl fmt::Display for PartitionedLockId {
    /// `operator<<(std::ostream&, const PartitionedLockId&)`.
    ///
    /// Each byte is written as a hexadecimal number of `int(byte)`, so a byte
    /// of 0x80 or more is a signed `char` and is written with eight digits, as
    /// the C++ does.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<PartitionedLockId>{{id: 0x")?;
        for &byte in &self.key {
            let signed = i32::from(i8::from_ne_bytes([byte]));
            write!(f, "{:02x}", signed as u32)?;
        }
        write!(f, ", partition: {}}}", self.partition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_writes_the_key_in_hex() {
        let id = PartitionedLockId {
            partition: 3,
            key: b"A\x01".to_vec(),
        };
        assert_eq!(
            id.to_string(),
            "<PartitionedLockId>{id: 0x4101, partition: 3}"
        );
    }

    #[test]
    fn display_writes_a_high_byte_as_a_signed_char() {
        let id = PartitionedLockId {
            partition: 0,
            key: vec![0x80],
        };
        assert_eq!(
            id.to_string(),
            "<PartitionedLockId>{id: 0xffffff80, partition: 0}"
        );
    }

    #[test]
    fn order_is_partition_then_key() {
        let a = PartitionedLockId {
            partition: 0,
            key: b"z".to_vec(),
        };
        let b = PartitionedLockId {
            partition: 1,
            key: Vec::new(),
        };
        assert!(a < b);
        let high = PartitionedLockId {
            partition: 0,
            key: vec![0xff],
        };
        assert!(a < high, "bytes compare as unsigned");
    }
}
