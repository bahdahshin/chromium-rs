// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/autofill_sync_bridge_util.h`.
//!
//! The C++ template takes a comparison and a projection for each side. The
//! projections return owned values, which the C++ copies into the sorted
//! vectors as well.

use std::cmp::Ordering;

/// `AreAnyItemsDifferent`: whether the two lists differ, ignoring their order.
///
/// `comp` is a "less than" on the projected values, `old_proj` and `new_proj`
/// project each item. Items compare as equal when neither is less than the
/// other. Use identity projections (`|x| x.clone()`) for the default case.
pub fn are_any_items_different<T, OldItem, NewItem>(
    old_data: &[OldItem],
    new_data: &[NewItem],
    comp: impl Fn(&T, &T) -> bool,
    old_proj: impl Fn(&OldItem) -> T,
    new_proj: impl Fn(&NewItem) -> T,
) -> bool {
    if old_data.len() != new_data.len() {
        return true;
    }
    let mut old_sorted: Vec<T> = old_data.iter().map(&old_proj).collect();
    let mut new_sorted: Vec<T> = new_data.iter().map(&new_proj).collect();
    let order = |a: &T, b: &T| {
        if comp(a, b) {
            Ordering::Less
        } else if comp(b, a) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    };
    old_sorted.sort_by(order);
    new_sorted.sort_by(order);
    old_sorted
        .iter()
        .zip(new_sorted.iter())
        .any(|(a, b)| comp(a, b) || comp(b, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct LessComparableItem {
        id: i32,
        value: String,
    }

    fn item(id: i32, value: &str) -> LessComparableItem {
        LessComparableItem {
            id,
            value: value.to_owned(),
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct ComparableItem {
        id: i32,
        value: String,
    }

    impl ComparableItem {
        fn compare(&self, other: &ComparableItem) -> i32 {
            if self.id != other.id {
                return if self.id < other.id { -1 } else { 1 };
            }
            match self.value.cmp(&other.value) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            }
        }
    }

    fn compare_less(a: &ComparableItem, b: &ComparableItem) -> bool {
        a.compare(b) < 0
    }

    #[derive(Clone, Debug)]
    struct SerializableItem {
        data: String,
    }

    impl SerializableItem {
        fn serialize_as_string(&self) -> String {
            self.data.clone()
        }
    }

    #[test]
    fn are_any_items_different_comparison_operators() {
        // Test empty vectors.
        let mut old_items: Vec<LessComparableItem> = Vec::new();
        let mut new_items: Vec<LessComparableItem> = Vec::new();
        let check = |old: &[LessComparableItem], new: &[LessComparableItem]| {
            are_any_items_different(old, new, |a, b| a < b, |x| x.clone(), |x| x.clone())
        };
        assert!(!check(&old_items, &new_items));
        // Test different sizes.
        new_items.push(item(1, "a"));
        assert!(check(&old_items, &new_items));
        // Test same elements, same order.
        old_items.push(item(1, "a"));
        assert!(!check(&old_items, &new_items));
        // Test same elements, different order.
        old_items.push(item(2, "b"));
        new_items.insert(0, item(2, "b"));
        assert!(!check(&old_items, &new_items));
        // Test different elements.
        new_items[0].value = "c".to_owned();
        assert!(check(&old_items, &new_items));
    }

    #[test]
    fn are_any_items_different_unique_ptr_with_comparator_and_projection() {
        // Test empty vectors.
        let mut old_items: Vec<Box<ComparableItem>> = Vec::new();
        let mut new_items: Vec<ComparableItem> = Vec::new();
        let check = |old: &[Box<ComparableItem>], new: &[ComparableItem]| {
            are_any_items_different(
                old,
                new,
                compare_less,
                |b| ComparableItem::clone(b),
                |x: &ComparableItem| x.clone(),
            )
        };
        assert!(!check(&old_items, &new_items));
        // Test different sizes.
        new_items.push(ComparableItem {
            id: 1,
            value: "a".into(),
        });
        assert!(check(&old_items, &new_items));
        // Test same elements, same order.
        old_items.push(Box::new(ComparableItem {
            id: 1,
            value: "a".into(),
        }));
        assert!(!check(&old_items, &new_items));
        // Test same elements, different order.
        old_items.push(Box::new(ComparableItem {
            id: 2,
            value: "b".into(),
        }));
        new_items.insert(
            0,
            ComparableItem {
                id: 2,
                value: "b".into(),
            },
        );
        assert!(!check(&old_items, &new_items));
        // Test different elements.
        new_items[0].value = "c".to_owned();
        assert!(check(&old_items, &new_items));
    }

    #[test]
    fn are_any_items_different_serialized_comparison() {
        // Test empty vectors.
        let mut old_items: Vec<SerializableItem> = Vec::new();
        let mut new_items: Vec<SerializableItem> = Vec::new();
        let check = |old: &[SerializableItem], new: &[SerializableItem]| {
            are_any_items_different(
                old,
                new,
                |a: &String, b: &String| a < b,
                SerializableItem::serialize_as_string,
                SerializableItem::serialize_as_string,
            )
        };
        assert!(!check(&old_items, &new_items));
        // Test different sizes.
        new_items.push(SerializableItem { data: "a".into() });
        assert!(check(&old_items, &new_items));
        // Test same elements, same order.
        old_items.push(SerializableItem { data: "a".into() });
        assert!(!check(&old_items, &new_items));
        // Test same elements, different order.
        old_items.push(SerializableItem { data: "b".into() });
        new_items.insert(0, SerializableItem { data: "b".into() });
        assert!(!check(&old_items, &new_items));
        // Test different elements.
        new_items[0].data = "c".to_owned();
        assert!(check(&old_items, &new_items));
    }

    #[test]
    fn are_any_items_different_duplicates() {
        let old_items = vec![item(1, "a"), item(1, "a"), item(2, "b")];
        let mut new_items = vec![item(1, "a"), item(2, "b"), item(2, "b")];
        let check = |old: &[LessComparableItem], new: &[LessComparableItem]| {
            are_any_items_different(old, new, |a, b| a < b, |x| x.clone(), |x| x.clone())
        };
        assert!(check(&old_items, &new_items));
        new_items = vec![item(2, "b"), item(1, "a"), item(1, "a")];
        assert!(!check(&old_items, &new_items));
    }
}
