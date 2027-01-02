// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/language/content/browser/ulp_language_code_locator/s2langquadtree.h`
//! and `.cc`: a quadtree over S2 cells whose leaves hold language codes. The
//! tree is deserialized from a bit string and a list of languages.
//!
//! Differences from the C++:
//!
//! - `S2CellId` is in the S2 library (`third_party/s2cellid`), which is not in
//!   the source tree and which no crate has. The tree takes only
//!   what it calls, as the trait [`S2Cell`]: the level and the child position
//!   of a cell.
//! - `std::bitset<N>` is a `Vec<bool>` here. [`BitsetSerializedLanguageTree`]
//!   is built from the bit string of the bitset constructor, whose first
//!   character is the most significant bit, and the bit at position `i` is the
//!   character at `len - 1 - i`.
//! - A bit or a language index that is outside the data is read as no bit and
//!   no language. A leaf with no language is then built, so the deserialization
//!   always ends after a finite number of steps.
//! - The language codes are `String`: they are ASCII codes from the data file.

/// The part of `S2CellId` that the tree uses.
pub trait S2Cell {
    /// `S2CellId::level()`.
    fn level(&self) -> i32;
    /// `S2CellId::child_position(level)`: the position, from 0 to 3, of the
    /// ancestor of the cell at `level` among the children of its parent.
    fn child_position(&self, level: i32) -> i32;
}

/// `SerializedLanguageTree`: the data that a tree is deserialized from.
pub trait SerializedLanguageTree {
    /// `GetLanguageAt(pos)`. `None` if there is no language at `pos`.
    fn get_language_at(&self, pos: usize) -> Option<String>;
    /// `GetNumLanguages()`.
    fn get_num_languages(&self) -> usize;
    /// `GetBitAt(pos)`. `None` if there is no bit at `pos`.
    fn get_bit_at(&self, pos: usize) -> Option<bool>;

    /// `GetBitsPerLanguageIndex()`: `std::bit_width(GetNumLanguages())`.
    fn get_bits_per_language_index(&self) -> i32 {
        let n = self.get_num_languages();
        (usize::BITS - n.leading_zeros()) as i32
    }
}

/// `BitsetSerializedLanguageTree<numbits>`.
pub struct BitsetSerializedLanguageTree {
    languages: Vec<String>,
    bits: Vec<bool>,
}

impl BitsetSerializedLanguageTree {
    /// `BitsetSerializedLanguageTree(languages, bits)`, where `bits` is the
    /// bit string of a `std::bitset` of the same length.
    pub fn new(languages: Vec<String>, bits: &str) -> Self {
        let text = bits.as_bytes();
        let bits = (0..text.len())
            .map(|i| text[text.len() - 1 - i] == b'1')
            .collect();
        Self { languages, bits }
    }
}

impl SerializedLanguageTree for BitsetSerializedLanguageTree {
    fn get_language_at(&self, pos: usize) -> Option<String> {
        self.languages.get(pos).cloned()
    }

    fn get_num_languages(&self) -> usize {
        self.languages.len()
    }

    fn get_bit_at(&self, pos: usize) -> Option<bool> {
        self.bits.get(pos).copied()
    }
}

/// `S2LangQuadTreeNode`: a node of the tree. A node with no children is a leaf,
/// and its language is empty for a null leaf.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct S2LangQuadTreeNode {
    children: Vec<S2LangQuadTreeNode>,
    language: String,
}

impl S2LangQuadTreeNode {
    /// `S2LangQuadTreeNode()`: an empty leaf.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Get(cell, level_ptr)`: the language of the leaf that contains `cell`,
    /// and the level of that leaf in `level`. The language is empty for a null
    /// leaf, and `level` is -1 when `cell` matches an internal node.
    pub fn get_with_level(&self, cell: &impl S2Cell, level: &mut i32) -> String {
        let mut node = self;
        for current_level in 0..=cell.level() {
            if node.is_leaf() {
                *level = current_level;
                return node.language.clone();
            }
            if current_level < cell.level() {
                let index = cell.child_position(current_level + 1);
                let child = usize::try_from(index)
                    .ok()
                    .and_then(|index| node.children.get(index));
                match child {
                    Some(child) => node = child,
                    None => break,
                }
            }
        }
        *level = -1;
        String::new()
    }

    /// `Get(cell)`: the language of the leaf that contains `cell`.
    pub fn get(&self, cell: &impl S2Cell) -> String {
        let mut level = 0;
        self.get_with_level(cell, &mut level)
    }

    /// `Deserialize(serialized_langtree)`: reconstructs the tree.
    pub fn deserialize(serialized_langtree: &dyn SerializedLanguageTree) -> Self {
        let mut root = Self::new();
        let bits_per_lang_index =
            usize::try_from(serialized_langtree.get_bits_per_language_index()).unwrap_or(0);
        deserialize_subtree(serialized_langtree, bits_per_lang_index, 0, &mut root);
        root
    }

    /// `IsLeaf()`.
    fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }
}

/// `DeserializeSubtree`: reads the subtree at `bit_offset`, and returns the
/// number of bits it takes.
fn deserialize_subtree(
    serialized_langtree: &dyn SerializedLanguageTree,
    bits_per_lang_index: usize,
    bit_offset: usize,
    root: &mut S2LangQuadTreeNode,
) -> usize {
    let bit_at = |pos: usize| serialized_langtree.get_bit_at(pos).unwrap_or(false);
    // No bit at this position: the data ends here, and the node is an empty leaf.
    let Some(flag) = serialized_langtree.get_bit_at(bit_offset) else {
        return 1;
    };
    if flag {
        // A leaf: its language index follows the flag bit.
        let mut index: usize = 0;
        for bit_index in 1..=bits_per_lang_index {
            index = index.wrapping_shl(1);
            index += usize::from(bit_at(bit_offset + bit_index));
        }
        if index != 0 {
            if let Some(language) = serialized_langtree.get_language_at(index - 1) {
                root.language = language;
            }
        }
        bits_per_lang_index + 1
    } else {
        // An internal node: four subtrees follow one another.
        let mut subtree_size: usize = 1;
        root.children.reserve(4);
        for _ in 0..4 {
            let mut child = S2LangQuadTreeNode::new();
            subtree_size += deserialize_subtree(
                serialized_langtree,
                bits_per_lang_index,
                bit_offset + subtree_size,
                &mut child,
            );
            root.children.push(child);
        }
        subtree_size
    }
}

#[cfg(test)]
mod tests;
