// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/css/invalidation/invalidation_flags.h`
//! and `invalidation_flags.cc`.

/// The flags of an invalidation set. Each flag is a bit in the C++ class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InvalidationFlags {
    /// If true, all descendants which are custom pseudo-elements must be
    /// invalidated.
    invalidate_custom_pseudo: bool,
    /// If true, all descendants might be invalidated, so a full subtree recalc
    /// is required.
    whole_subtree_invalid: bool,
    /// If true, the invalidation must traverse into ShadowRoots with this set.
    tree_boundary_crossing: bool,
    /// If true, insertion point descendants must be invalidated.
    insertion_point_crossing: bool,
    /// If true, distributed nodes of `<slot>` elements need to be invalidated.
    invalidates_slotted: bool,
    /// If true, parts inside this node's shadow tree need to be invalidated.
    invalidates_parts: bool,
    /// If true, elements whose style depends on tree-counting functions need to
    /// be invalidated.
    invalidates_tree_counting: bool,
    /// If true, the focused element needs to be invalidated.
    invalidates_focused: bool,
}

impl InvalidationFlags {
    /// Merges `other` into `self` by or-ing all fields.
    pub fn merge(&mut self, other: &InvalidationFlags) {
        self.invalidate_custom_pseudo |= other.invalidate_custom_pseudo;
        self.tree_boundary_crossing |= other.tree_boundary_crossing;
        self.insertion_point_crossing |= other.insertion_point_crossing;
        self.whole_subtree_invalid |= other.whole_subtree_invalid;
        self.invalidates_slotted |= other.invalidates_slotted;
        self.invalidates_parts |= other.invalidates_parts;
        self.invalidates_tree_counting |= other.invalidates_tree_counting;
        self.invalidates_focused |= other.invalidates_focused;
    }

    pub fn whole_subtree_invalid(&self) -> bool {
        self.whole_subtree_invalid
    }

    pub fn set_whole_subtree_invalid(&mut self, value: bool) {
        self.whole_subtree_invalid = value;
    }

    pub fn tree_boundary_crossing(&self) -> bool {
        self.tree_boundary_crossing
    }

    pub fn set_tree_boundary_crossing(&mut self, value: bool) {
        self.tree_boundary_crossing = value;
    }

    pub fn insertion_point_crossing(&self) -> bool {
        self.insertion_point_crossing
    }

    pub fn set_insertion_point_crossing(&mut self, value: bool) {
        self.insertion_point_crossing = value;
    }

    pub fn invalidates_slotted(&self) -> bool {
        self.invalidates_slotted
    }

    pub fn set_invalidates_slotted(&mut self, value: bool) {
        self.invalidates_slotted = value;
    }

    pub fn invalidates_parts(&self) -> bool {
        self.invalidates_parts
    }

    pub fn set_invalidates_parts(&mut self, value: bool) {
        self.invalidates_parts = value;
    }

    pub fn invalidates_tree_counting(&self) -> bool {
        self.invalidates_tree_counting
    }

    pub fn set_invalidates_tree_counting(&mut self, value: bool) {
        self.invalidates_tree_counting = value;
    }

    pub fn invalidates_focused(&self) -> bool {
        self.invalidates_focused
    }

    pub fn set_invalidates_focused(&mut self, value: bool) {
        self.invalidates_focused = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_or_s_all_fields() {
        let mut a = InvalidationFlags::default();
        let mut b = InvalidationFlags::default();
        b.set_whole_subtree_invalid(true);
        b.set_invalidates_focused(true);
        a.merge(&b);
        assert!(a.whole_subtree_invalid());
        assert!(a.invalidates_focused());
        assert!(!a.tree_boundary_crossing());
        assert_eq!(a, b);
    }

    #[test]
    fn setters_and_getters() {
        let mut f = InvalidationFlags::default();
        f.set_tree_boundary_crossing(true);
        f.set_insertion_point_crossing(true);
        f.set_invalidates_slotted(true);
        f.set_invalidates_parts(true);
        f.set_invalidates_tree_counting(true);
        assert!(f.tree_boundary_crossing());
        assert!(f.insertion_point_crossing());
        assert!(f.invalidates_slotted());
        assert!(f.invalidates_parts());
        assert!(f.invalidates_tree_counting());
        f.set_invalidates_parts(false);
        assert!(!f.invalidates_parts());
    }

    #[test]
    fn equality_compares_every_field() {
        let a = InvalidationFlags::default();
        let mut b = InvalidationFlags::default();
        assert_eq!(a, b);
        b.set_invalidates_tree_counting(true);
        assert_ne!(a, b);
    }
}
