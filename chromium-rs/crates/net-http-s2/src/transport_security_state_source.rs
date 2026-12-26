// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/transport_security_state_source.h`: the generated HSTS
//! preload data, which is a Huffman-coded trie.

/// `TransportSecurityStateSource`: where the HSTS preload trie is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransportSecurityStateSource {
    /// The Huffman tree of the trie.
    pub huffman_tree: &'static [u8],
    /// The bits of the trie.
    pub preloaded_data: &'static [u8],
    /// The number of bits in `preloaded_data`.
    pub preloaded_bits: usize,
    /// The bit position of the root node of the trie.
    pub root_position: usize,
}
