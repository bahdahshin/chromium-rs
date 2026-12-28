// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/language_packs/diff.{h,cc}`.
//!
//! The C++ takes two `base::flat_set<std::string>`. Those are sorted and
//! unique by type, which Rust's `BTreeSet` also guarantees. The names are
//! generic over `Ord`, so that the names may be any type that orders them as
//! the C++ does.

use std::collections::BTreeSet;

/// `language_packs::StringsDiff`: the names to remove and to add. Both are
/// sorted and unique.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringsDiff<T: Ord> {
    pub remove: BTreeSet<T>,
    pub add: BTreeSet<T>,
}

impl<T: Ord> StringsDiff<T> {
    /// The constructor, which takes the two sets as they are.
    pub fn new(remove: BTreeSet<T>, add: BTreeSet<T>) -> Self {
        Self { remove, add }
    }
}

/// `ComputeStringsDiff`: the names in `current` that are not in `target` are
/// removed, and the names in `target` that are not in `current` are added.
pub fn compute_strings_diff<T: Ord>(current: BTreeSet<T>, target: BTreeSet<T>) -> StringsDiff<T> {
    // Both sets are walked in order, and their items are moved out, so no
    // sort or unique pass is needed.
    let mut current_it = current.into_iter().peekable();
    let mut target_it = target.into_iter().peekable();
    let mut remove = BTreeSet::new();
    let mut add = BTreeSet::new();

    loop {
        match (current_it.peek(), target_it.peek()) {
            (Some(current_item), Some(target_item)) => {
                if current_item < target_item {
                    // `target_item` could still be in `current`, but
                    // `current_item` is definitely not in `target`. Remove it.
                    if let Some(item) = current_it.next() {
                        remove.insert(item);
                    }
                } else if current_item > target_item {
                    // `current_item` could still be in `target`, but
                    // `target_item` is definitely not in `current`. Add it.
                    if let Some(item) = target_it.next() {
                        add.insert(item);
                    }
                } else {
                    // Both sets hold the same item: nothing to do.
                    current_it.next();
                    target_it.next();
                }
            }
            // At least one of `current` and `target` is empty. What is left in
            // `current` is removed, and what is left in `target` is added.
            (Some(_), None) => {
                if let Some(item) = current_it.next() {
                    remove.insert(item);
                }
            }
            (None, Some(_)) => {
                if let Some(item) = target_it.next() {
                    add.insert(item);
                }
            }
            (None, None) => break,
        }
    }

    StringsDiff { remove, add }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    /// `ComputeStringsDiffTests`: each case gives the sets, and the expected
    /// remove and add sets.
    fn check(current: &[&str], target: &[&str], expected_remove: &[&str], expected_add: &[&str]) {
        let result = compute_strings_diff(set(current), set(target));
        assert_eq!(result.add, set(expected_add));
        assert_eq!(result.remove, set(expected_remove));
    }

    #[test]
    fn all_empty() {
        check(&[], &[], &[], &[]);
    }

    #[test]
    fn current_empty() {
        check(&[], &["foo", "bar", "baz"], &[], &["foo", "bar", "baz"]);
    }

    #[test]
    fn target_empty() {
        check(&["foo", "bar", "baz"], &[], &["foo", "bar", "baz"], &[]);
    }

    #[test]
    fn current_duplicate() {
        // The duplicate is one name in a set.
        check(&["foo", "bar", "foo"], &["bar"], &["foo"], &[]);
    }

    #[test]
    fn current_duplicate_noop() {
        check(&["foo", "bar", "foo"], &["foo", "bar"], &[], &[]);
    }

    #[test]
    fn target_duplicate() {
        check(&["bar"], &["foo", "bar", "foo"], &[], &["foo"]);
    }

    #[test]
    fn target_duplicate_noop() {
        check(&["foo", "bar"], &["foo", "bar", "foo"], &[], &[]);
    }

    #[test]
    fn remove_and_add_overlap() {
        check(&["foo", "bar"], &["bar", "baz"], &["foo"], &["baz"]);
    }

    #[test]
    fn remove_and_add_no_overlap() {
        check(
            &["foo", "bar"],
            &["baz", "qux"],
            &["foo", "bar"],
            &["baz", "qux"],
        );
    }
}
