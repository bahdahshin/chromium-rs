// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/indexed_db/locks/partitioned_lock_id.h`.

use std::fmt;

/// Identifies a lockable entity: a partition and a key. The key is bytes, as in
/// the C++ `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartitionedLockId {
    pub partition: i32,
    pub key: Vec<u8>,
}

impl fmt::Display for PartitionedLockId {
    /// The C++ `operator<<`. The stream stays in hex mode after the key, so the
    /// partition is printed in hex too. `char` is signed in Chromium, so a byte
    /// from 0x80 to 0xff is converted to a negative `int` and prints as eight
    /// hex digits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<PartitionedLockId>{{id: 0x")?;
        for &byte in &self.key {
            write!(f, "{:02x}", i32::from(byte as i8) as u32)?;
        }
        write!(f, ", partition: {:x}}}", self.partition as u32)
    }
}
