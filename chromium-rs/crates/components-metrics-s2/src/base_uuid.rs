// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
//!
//! `base/uuid.h` is not ported in any crate, so the part that this slice uses
//! is here. The random bits come from the caller's [`Random`] source. Use
//! [`SystemRandom`] for the same kind of randomness as `base::RandBytes`.

use chromium_base::token::Random;

/// Returns a random version 4 UUID in lower case, as `8-4-4-4-12` hex digits.
pub fn generate_random_v4_lowercase(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    for chunk in bytes.chunks_mut(8) {
        let word = random.next_u64().to_be_bytes();
        for (byte, value) in chunk.iter_mut().zip(word) {
            *byte = value;
        }
    }
    // The version (4) and the RFC 4122 variant.
    if let Some(byte) = bytes.get_mut(6) {
        *byte = (*byte & 0x0f) | 0x40;
    }
    if let Some(byte) = bytes.get_mut(8) {
        *byte = (*byte & 0x3f) | 0x80;
    }
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;

    #[test]
    fn has_the_version_4_layout() {
        let text = generate_random_v4_lowercase(&TestRandom::default());
        assert_eq!(36, text.len());
        let groups: Vec<&str> = text.split('-').collect();
        assert_eq!(
            vec![8, 4, 4, 4, 12],
            groups.iter().map(|g| g.len()).collect::<Vec<_>>()
        );
        assert!(text
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(groups.get(2).is_some_and(|g| g.starts_with('4')));
        assert!(groups
            .get(3)
            .is_some_and(|g| matches!(g.chars().next(), Some('8' | '9' | 'a' | 'b'))));
    }

    #[test]
    fn differs_for_different_random_values() {
        let random = TestRandom::default();
        let first = generate_random_v4_lowercase(&random);
        let second = generate_random_v4_lowercase(&random);
        assert_ne!(first, second);
    }
}
