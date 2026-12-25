// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/extras/preload_data/decoder.h` and `.cc`: decoding entries from
//! preloaded data, which is a Huffman-coded trie.
//!
//! C++ `char` is signed on the platforms Chromium builds for, so the
//! comparisons of characters below are signed too. The search string is bytes.
//!
//! Where C++ has a CHECK or NOTREACHED on the data, this port returns `false`
//! (a decoding error) instead. The data is built into the binary, so these do
//! not happen in practice.

/// `PreloadDecoder::kEndOfString`: the end of the search string, which is the
/// start of the search keyword since the keyword is read backwards.
pub const END_OF_STRING: u8 = 0;
/// `PreloadDecoder::kEndOfTable`: the end of a dispatch table.
pub const END_OF_TABLE: u8 = 127;

/// `PreloadDecoder::BitReader`: reads a byte string bit by bit, most
/// significant bit first.
#[derive(Clone, Debug)]
pub struct BitReader<'a> {
    bytes: &'a [u8],
    num_bits: usize,
    num_bytes: usize,
    current_byte_index: usize,
    current_byte: u8,
    num_bits_used: u32,
}

impl<'a> BitReader<'a> {
    /// Reads the first `num_bits` bits of `bytes`.
    pub fn new(bytes: &'a [u8], num_bits: usize) -> Self {
        Self {
            bytes,
            num_bits,
            num_bytes: num_bits.div_ceil(8),
            current_byte_index: 0,
            current_byte: 0,
            num_bits_used: 8,
        }
    }

    /// Sets `out` to the next bit. Returns false if no bits are left.
    pub fn next_bit(&mut self, out: &mut bool) -> bool {
        if self.num_bits_used == 8 {
            if self.current_byte_index >= self.num_bytes {
                return false;
            }
            let Some(&byte) = self.bytes.get(self.current_byte_index) else {
                return false;
            };
            self.current_byte = byte;
            self.current_byte_index += 1;
            self.num_bits_used = 0;
        }
        *out = (self.current_byte >> (7 - self.num_bits_used)) & 1 == 1;
        self.num_bits_used += 1;
        true
    }

    /// Sets the `num_bits` least significant bits of `out` to the next
    /// `num_bits` bits. Returns false if there are not enough bits. `num_bits`
    /// is at most 32; more is a failure here (the C++ DCHECKs it).
    pub fn read(&mut self, num_bits: u32, out: &mut u32) -> bool {
        if num_bits > 32 {
            return false;
        }
        let mut ret: u32 = 0;
        for i in 0..num_bits {
            let mut bit = false;
            if !self.next_bit(&mut bit) {
                return false;
            }
            ret |= u32::from(bit) << (num_bits - 1 - i);
        }
        *out = ret;
        true
    }

    /// Decodes a size from the reader. This is the inverse of
    /// `TrieBitBuffer::WriteSize`.
    ///
    /// The encoding is a prefix code for small values, used for the lengths of
    /// the prefixes in the HSTS preload trie. 0 is `0b00`, and 1, 2 and 3 are
    /// `0b100`, `0b101` and `0b110`. Values 4 and up use a unary-like code:
    /// `0b010` is 4, and the prefixes `0b01` (even values) and `0b111` (odd
    /// values) are followed by `1`s and a `0`. Returns false if the bits run
    /// out.
    pub fn decode_size(&mut self, out: &mut usize) -> bool {
        let mut bits: u8 = 0;
        if !read_bit(self, &mut bits) || !read_bit(self, &mut bits) {
            return false;
        }
        if bits == 0 {
            *out = 0;
            return true;
        }
        if !read_bit(self, &mut bits) {
            return false;
        }
        // Three bits have been read. Check every combination.
        let is_even = match bits {
            // Unreachable: the `bits == 0` case above handles the first two.
            0b000 | 0b001 => return false,
            // A specialization of the `0b01` prefix for unary-like even numbers.
            0b010 => {
                *out = 4;
                return true;
            }
            // Handled with the unary-like prefixes below.
            0b011 => true,
            0b100 => {
                *out = 1;
                return true;
            }
            0b101 => {
                *out = 2;
                return true;
            }
            0b110 => {
                *out = 3;
                return true;
            }
            // Handled with the unary-like prefixes below.
            0b111 => false,
            _ => return false,
        };

        let mut bit_length: usize = 3;
        loop {
            bit_length += 1;
            let mut bit = false;
            if !self.next_bit(&mut bit) {
                return false;
            }
            if !bit {
                break;
            }
        }
        let mut ret = (bit_length - 2) * 2;
        if !is_even {
            ret -= 1;
        }
        *out = ret;
        true
    }

    /// Moves to bit number `offset`. Returns false if `offset` is not within
    /// the input.
    pub fn seek(&mut self, offset: usize) -> bool {
        if offset >= self.num_bits {
            return false;
        }
        self.current_byte_index = offset / 8;
        let Some(&byte) = self.bytes.get(self.current_byte_index) else {
            return false;
        };
        self.current_byte = byte;
        self.current_byte_index += 1;
        self.num_bits_used = (offset % 8) as u32;
        true
    }
}

/// `ReadBit` of the anonymous namespace: shifts `bits` left and adds the next
/// bit to its end.
fn read_bit(reader: &mut BitReader<'_>, bits: &mut u8) -> bool {
    let mut bit = false;
    if !reader.next_bit(&mut bit) {
        return false;
    }
    *bits <<= 1;
    if bit {
        *bits += 1;
    }
    true
}

/// `PreloadDecoder::HuffmanDecoder`. The tree is a series of two-byte nodes:
/// the first byte is the "0" pointer and the second the "1" pointer. A byte
/// with the high bit set is a value (its low seven bits). Otherwise it is an
/// offset of a node, in units of two bytes.
#[derive(Clone, Copy, Debug)]
pub struct HuffmanDecoder<'a> {
    tree: &'a [u8],
}

impl<'a> HuffmanDecoder<'a> {
    /// Creates a decoder for `tree`.
    pub fn new(tree: &'a [u8]) -> Self {
        Self { tree }
    }

    /// Decodes one value from `reader`. Returns `None` if the input ends or
    /// the tree is malformed.
    pub fn decode(&self, reader: &mut BitReader<'_>) -> Option<u8> {
        // `tree_.last<2>()`: the root node is the last two bytes.
        let len = self.tree.len();
        if len < 2 {
            return None;
        }
        let mut current: &[u8] = &self.tree[len - 2..];
        loop {
            let mut bit = false;
            if !reader.next_bit(&mut bit) {
                return None;
            }
            let b = *current.get(usize::from(bit))?;
            if b & 0x80 != 0 {
                return Some(b & 0x7f);
            }
            let offset = usize::from(b) * 2;
            if offset >= self.tree.len() {
                return None;
            }
            current = &self.tree[offset..];
        }
    }
}

/// The part of `PreloadDecoder` that a client implements: `ReadEntry`.
pub trait ReadEntry {
    /// Reads the entry at the current position of `reader`, which is at the
    /// "end of string" value of a dispatch table. `search` is the string being
    /// looked up, and `current_search_offset` is one more than the index of the
    /// next character of `search` to match. Sets `out_found` if an entry
    /// applies. Returns false on an internal error.
    fn read_entry(
        &mut self,
        reader: &mut BitReader<'_>,
        huffman_decoder: &HuffmanDecoder<'_>,
        search: &[u8],
        current_search_offset: usize,
        out_found: &mut bool,
    ) -> bool;
}

/// `PreloadDecoder`: looks up a search string in a trie of preloaded data. The
/// trie matches the string backwards.
#[derive(Clone, Debug)]
pub struct PreloadDecoder<'a> {
    huffman_decoder: HuffmanDecoder<'a>,
    bit_reader: BitReader<'a>,
    trie_root_position: usize,
}

impl<'a> PreloadDecoder<'a> {
    /// Creates a decoder. Returns `None` if `trie` is too short for `trie_bits`
    /// bits (the C++ CHECKs this).
    pub fn new(
        huffman_tree: &'a [u8],
        trie: &'a [u8],
        trie_bits: usize,
        trie_root_position: usize,
    ) -> Option<Self> {
        if trie_bits.div_ceil(8) > trie.len() {
            return None;
        }
        Some(Self {
            huffman_decoder: HuffmanDecoder::new(huffman_tree),
            bit_reader: BitReader::new(trie, trie_bits),
            trie_root_position,
        })
    }

    /// The Huffman decoder, as the protected accessor of C++.
    pub fn huffman_decoder(&self) -> &HuffmanDecoder<'a> {
        &self.huffman_decoder
    }

    /// Looks up `search`. Returns false on an internal error. On success
    /// `out_found` is true iff an entry was found. `entry` reads the entries.
    pub fn decode<E: ReadEntry + ?Sized>(
        &mut self,
        entry: &mut E,
        search: &[u8],
        out_found: &mut bool,
    ) -> bool {
        let mut bit_offset = self.trie_root_position;
        *out_found = false;

        // One more than the index of the current character of `search`, so
        // that zero is the position before the start.
        let mut current_search_offset = search.len();
        loop {
            // Go to the node.
            if !self.bit_reader.seek(bit_offset) {
                return false;
            }

            // The length of the common prefix.
            let mut prefix_length: usize = 0;
            if !self.bit_reader.decode_size(&mut prefix_length) {
                return false;
            }

            // Match each character of the prefix.
            for _ in 0..prefix_length {
                if current_search_offset == 0 {
                    // The terminator cannot match a prefix string.
                    return true;
                }
                let Some(c) = self.huffman_decoder.decode(&mut self.bit_reader) else {
                    return false;
                };
                if search[current_search_offset - 1] != c {
                    return true;
                }
                current_search_offset -= 1;
            }

            let mut is_first_offset = true;
            let mut current_offset: usize = 0;

            // Then the dispatch table.
            loop {
                let Some(c) = self.huffman_decoder.decode(&mut self.bit_reader) else {
                    return false;
                };
                if c == END_OF_TABLE {
                    // No exact match.
                    return true;
                }
                if c == END_OF_STRING {
                    if !entry.read_entry(
                        &mut self.bit_reader,
                        &self.huffman_decoder,
                        search,
                        current_search_offset,
                        out_found,
                    ) {
                        return false;
                    }
                    if current_search_offset == 0 {
                        // C++ CHECKs `*out_found` here.
                        return *out_found;
                    }
                    continue;
                }

                // The entries of a dispatch table are in order, so a larger
                // character means that there is no match. Signed, as `char`.
                if current_search_offset == 0
                    || (search[current_search_offset - 1] as i8) < (c as i8)
                {
                    return true;
                }

                if is_first_offset {
                    // The first offset is backwards from the current position.
                    let mut jump_delta_bits: u32 = 0;
                    let mut jump_delta: u32 = 0;
                    if !self.bit_reader.read(5, &mut jump_delta_bits)
                        || !self.bit_reader.read(jump_delta_bits, &mut jump_delta)
                    {
                        return false;
                    }
                    let jump_delta = usize::try_from(jump_delta).unwrap_or(usize::MAX);
                    if bit_offset < jump_delta {
                        return false;
                    }
                    current_offset = bit_offset - jump_delta;
                    is_first_offset = false;
                } else {
                    // The later offsets are forward from the target of the first.
                    let mut is_long_jump: u32 = 0;
                    if !self.bit_reader.read(1, &mut is_long_jump) {
                        return false;
                    }
                    let mut jump_delta: u32 = 0;
                    if is_long_jump == 0 {
                        if !self.bit_reader.read(7, &mut jump_delta) {
                            return false;
                        }
                    } else {
                        let mut jump_delta_bits: u32 = 0;
                        if !self.bit_reader.read(4, &mut jump_delta_bits)
                            || !self.bit_reader.read(jump_delta_bits + 8, &mut jump_delta)
                        {
                            return false;
                        }
                    }
                    let jump_delta = usize::try_from(jump_delta).unwrap_or(usize::MAX);
                    current_offset = match current_offset.checked_add(jump_delta) {
                        Some(offset) => offset,
                        None => return false,
                    };
                    if current_offset >= bit_offset {
                        return false;
                    }
                }

                // `current_search_offset` is above zero here, since zero returned above.
                if search[current_search_offset - 1] == c {
                    bit_offset = current_offset;
                    current_search_offset -= 1;
                    break;
                }
            }
        }
    }
}
