// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `MergeMode` enum in autofill_structured_address_component.h.
//!
//! The C++ type is an unscoped enum that is combined as bit flags in an
//! `unsigned int`, so the values are plain `u32` constants here.

/// Unset merge mode (shouldn't ever be merged individually).
pub const NONE: u32 = 0;
/// If one component has an empty value, use the non-empty one.
pub const REPLACE_EMPTY: u32 = 1;
/// Recursively merge two components that have the same tokens in arbitrary
/// order. This is used as the default merge mode.
pub const RECURSIVELY_MERGE_TOKEN_EQUIVALENT_VALUES: u32 = 1 << 1;
/// If both tokens have the same normalized value, use the one with the better
/// verification status. If both statuses are the same, use the newer one.
pub const USE_BETTER_OR_NEWER_FOR_SAME_VALUE: u32 = 1 << 2;
/// If one component is a subset of the other, use the superset.
pub const REPLACE_SUBSET: u32 = 1 << 3;
/// If one is a substring of the other use the most recent one.
pub const USE_MOST_RECENT_SUBSTRING: u32 = 1 << 4;
/// If the tokens match or one is a subset of the other, pick the shorter one.
pub const PICK_SHORTER_IF_ONE_CONTAINS_THE_OTHER: u32 = 1 << 5;
/// Merge the child nodes and reformat the node from its children after merge
/// if the value has changed.
pub const MERGE_CHILDREN_AND_REFORMAT_IF_NEEDED: u32 = 1 << 6;
/// Make a merge decision based on canonicalized values.
pub const MERGE_BASED_ON_CANONICALIZED_VALUES: u32 = 1 << 7;
/// Defines the default merging behavior.
pub const DEFAULT: u32 = RECURSIVELY_MERGE_TOKEN_EQUIVALENT_VALUES;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp_enum() {
        assert_eq!(NONE, 0);
        assert_eq!(REPLACE_EMPTY, 1);
        assert_eq!(RECURSIVELY_MERGE_TOKEN_EQUIVALENT_VALUES, 2);
        assert_eq!(USE_BETTER_OR_NEWER_FOR_SAME_VALUE, 4);
        assert_eq!(REPLACE_SUBSET, 8);
        assert_eq!(USE_MOST_RECENT_SUBSTRING, 16);
        assert_eq!(PICK_SHORTER_IF_ONE_CONTAINS_THE_OTHER, 32);
        assert_eq!(MERGE_CHILDREN_AND_REFORMAT_IF_NEEDED, 64);
        assert_eq!(MERGE_BASED_ON_CANONICALIZED_VALUES, 128);
        assert_eq!(DEFAULT, RECURSIVELY_MERGE_TOKEN_EQUIVALENT_VALUES);
    }
}
