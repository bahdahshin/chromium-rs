// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/remote_apps/id_generator.{h,cc}`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// `IdGenerator`: makes the ids of remote apps.
pub trait IdGenerator {
    fn generate_id(&mut self) -> String;
}

/// `GuidIdGenerator`: random version 4 UUIDs, in lowercase.
#[derive(Debug, Default)]
pub struct GuidIdGenerator;

impl GuidIdGenerator {
    pub fn new() -> Self {
        Self
    }

    /// Sixteen random bytes. The standard library seeds each `RandomState` from
    /// the operating system, and each hasher gives 64 bits of it.
    fn random_bytes() -> [u8; 16] {
        let state = RandomState::new();
        let mut bytes = [0_u8; 16];
        for (i, chunk) in bytes.chunks_mut(8).enumerate() {
            let mut hasher = state.build_hasher();
            hasher.write_usize(i);
            chunk.copy_from_slice(&hasher.finish().to_le_bytes());
        }
        bytes
    }
}

impl IdGenerator for GuidIdGenerator {
    /// `GenerateRandomV4().AsLowercaseString()`: the version and variant bits are
    /// set, and the text is 8-4-4-4-12 hexadecimal digits.
    fn generate_id(&mut self) -> String {
        let mut bytes = Self::random_bytes();
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let mut text = String::with_capacity(36);
        for (i, byte) in bytes.iter().enumerate() {
            if matches!(i, 4 | 6 | 8 | 10) {
                text.push('-');
            }
            text.push_str(&format!("{byte:02x}"));
        }
        text
    }
}

/// `FakeIdGenerator`: returns the ids it was given, in order.
#[derive(Debug, Default)]
pub struct FakeIdGenerator {
    ids: Vec<String>,
    index: usize,
}

impl FakeIdGenerator {
    pub fn new(ids: &[String]) -> Self {
        Self {
            ids: ids.to_vec(),
            index: 0,
        }
    }
}

impl IdGenerator for FakeIdGenerator {
    /// Returns the next id. After the last id, returns an empty string, where the
    /// C++ reads past the end of the vector.
    fn generate_id(&mut self) -> String {
        let id = self.ids.get(self.index).cloned().unwrap_or_default();
        self.index += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_returns_ids_in_order() {
        let mut generator = FakeIdGenerator::new(&["a".to_owned(), "b".to_owned()]);
        assert_eq!("a", generator.generate_id());
        assert_eq!("b", generator.generate_id());
    }

    #[test]
    fn guid_has_version_four_layout() {
        let mut generator = GuidIdGenerator::new();
        let id = generator.generate_id();
        assert_eq!(36, id.len());
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(
            vec![8, 4, 4, 4, 12],
            parts.iter().map(|p| p.len()).collect::<Vec<_>>()
        );
        assert!(id
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(parts[2].starts_with('4'));
        assert!(matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'));
        assert_ne!(id, generator.generate_id());
    }
}
