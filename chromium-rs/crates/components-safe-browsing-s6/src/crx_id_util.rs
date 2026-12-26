// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The two functions of `components/crx_file/id_util.cc` that the store
//! calls. That file belongs to another slice, so the two are copied here.

/// The size of an ID in bytes, before it is written as hex.
const ID_SIZE: usize = 16;

/// `crx_file::id_util::IdIsValid`: whether `id` is 32 characters from `a` to
/// `p`, in either case.
pub fn id_is_valid(id: &[u8]) -> bool {
    if id.len() != ID_SIZE * 2 {
        return false;
    }
    id.iter()
        .all(|ch| (b'a'..=b'p').contains(&ch.to_ascii_lowercase()))
}

/// `crx_file::id_util::GenerateIdFromHash`: the first 16 bytes of `hash`, as
/// hex digits in the alphabet `a` to `p`.
///
/// # Panics
///
/// Panics if `hash` has fewer than 16 bytes, as the C++ `span::first` CHECK does.
pub fn generate_id_from_hash(hash: &[u8]) -> String {
    assert!(hash.len() >= ID_SIZE, "hash is shorter than an ID");
    let mut id = String::with_capacity(ID_SIZE * 2);
    for byte in hash.iter().take(ID_SIZE) {
        // `HexEncode` gives lowercase digits, and the ID alphabet is `a` + value.
        for nibble in [byte >> 4, byte & 0x0f] {
            id.push(char::from(b'a' + nibble));
        }
    }
    id
}
