// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `s2langquadtree_unittest.cc`.
//!
//! `S2CellId` is not in the tree. [`TestCell`] is a cell of a face, given by the
//! child positions from the face down, which is all that the tests build:
//! `FromFace(0)` and its `child(i)` descendants.

use super::{BitsetSerializedLanguageTree, S2Cell, S2LangQuadTreeNode, SerializedLanguageTree};

/// A cell given by its child positions from the face, such as
/// `S2CellId::FromFace(0).child(3)`.
#[derive(Clone, Debug, Default)]
struct TestCell {
    positions: Vec<i32>,
}

impl TestCell {
    /// `S2CellId::FromFace(face)`. The tests use face 0.
    fn from_face(face: i32) -> Self {
        assert_eq!(face, 0, "the tests only use face 0");
        Self::default()
    }

    /// `S2CellId::child(position)`.
    fn child(&self, position: i32) -> Self {
        let mut positions = self.positions.clone();
        positions.push(position);
        Self { positions }
    }
}

impl S2Cell for TestCell {
    fn level(&self) -> i32 {
        i32::try_from(self.positions.len()).unwrap_or(i32::MAX)
    }

    fn child_position(&self, level: i32) -> i32 {
        let index = usize::try_from(level - 1).expect("child_position needs a level of at least 1");
        self.positions[index]
    }
}

/// `GetTree`: the tree that the bit string and the languages give.
fn get_tree(languages: &[&str], bits: &str) -> S2LangQuadTreeNode {
    let languages = languages
        .iter()
        .map(|language| language.to_string())
        .collect();
    let serialized = BitsetSerializedLanguageTree::new(languages, bits);
    S2LangQuadTreeNode::deserialize(&serialized)
}

#[test]
fn root_is_empty_leaf() {
    let root = S2LangQuadTreeNode::new();
    let cell = TestCell::from_face(0);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert!(language.is_empty());
    assert_eq!(level, 0);
}

#[test]
fn root_is_leaf_face_is_present() {
    // The string is in reverse order.
    let root = get_tree(&["fr"], "11");
    let cell = TestCell::from_face(0);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert_eq!(language, "fr");
    assert_eq!(level, 0);
}

#[test]
fn root_is_leaf_face_child_gets_face_language() {
    let root = get_tree(&["fr"], "11");
    let cell = TestCell::from_face(0).child(0);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert_eq!(language, "fr");
    assert_eq!(level, 0);
}

#[test]
fn root_then_single_leaf_leaf_is_present() {
    let root = get_tree(&["fr"], "110101010");
    let cell = TestCell::from_face(0).child(3);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert_eq!(language, "fr");
    assert_eq!(level, 1);
}

#[test]
fn root_then_single_leaf_parent_is_absent() {
    let root = get_tree(&["fr"], "110101010");
    let cell = TestCell::from_face(0);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert!(language.is_empty());
    assert_eq!(level, -1);
}

#[test]
fn root_then_single_leaf_sibling_is_absent() {
    let root = get_tree(&["fr"], "110101010");
    let cell = TestCell::from_face(0).child(0);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert!(language.is_empty());
    assert_eq!(level, 1);
}

#[test]
fn root_then_all_leaves_leaves_are_present() {
    let root = get_tree(&["fr", "en"], "0111011011010");
    for leaf_index in 0..3 {
        let cell = TestCell::from_face(0).child(leaf_index);
        let mut level = 0;
        let language = root.get_with_level(&cell, &mut level);
        assert_eq!(language, "fr");
        assert_eq!(level, 1);
    }
    let cell = TestCell::from_face(0).child(3);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert_eq!(language, "en");
    assert_eq!(level, 1);
}

#[test]
fn root_then_all_leaves_parent_is_absent() {
    let root = get_tree(&["fr", "en"], "0111011011010");
    let cell = TestCell::from_face(0);
    let mut level = 0;
    let language = root.get_with_level(&cell, &mut level);
    assert!(language.is_empty());
    assert_eq!(level, -1);
}

#[test]
fn get_bits_per_language_index() {
    let bits_for = |languages: &[&str]| {
        let languages = languages
            .iter()
            .map(|language| language.to_string())
            .collect();
        BitsetSerializedLanguageTree::new(languages, "0").get_bits_per_language_index()
    };
    assert_eq!(bits_for(&[]), 0);
    assert_eq!(bits_for(&["en"]), 1);
    assert_eq!(bits_for(&["en", "fr"]), 2);
    assert_eq!(bits_for(&["en", "fr", "de"]), 2);
    assert_eq!(bits_for(&["en", "fr", "de", "es"]), 3);
}

#[test]
fn bits_beyond_the_data_do_not_make_a_loop() {
    // Data that is too short: the children without bits are empty leaves.
    let root = get_tree(&["fr"], "0");
    let cell = TestCell::from_face(0).child(0);
    let mut level = 0;
    assert!(root.get_with_level(&cell, &mut level).is_empty());
    assert_eq!(level, 1);
}
