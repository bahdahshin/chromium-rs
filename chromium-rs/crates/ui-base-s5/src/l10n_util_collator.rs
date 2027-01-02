// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `l10n_util` sorting with an ICU collator.
//!
//! The ICU collator is not in the tree of this crate. The caller creates it
//! for a locale, and passes it as a `Collator`, or passes `None` where the C++
//! could not create one: then the strings are compared as plain UTF-16, as
//! the C++ does. The C++ `std::sort` is unstable, and here it is
//! `sort_unstable_by`. Equal elements may come out in another order.

use std::cmp::Ordering;

/// `icu::Collator` with `base::i18n::CompareString16WithCollator`.
pub trait Collator {
    /// Compares two UTF-16 strings with the collation rules of the locale.
    fn compare_string16(&self, lhs: &[u16], rhs: &[u16]) -> Ordering;
}

/// `StringMethodComparatorWithCollator<T, Method>`: compares elements by the
/// string that `method` returns.
pub struct StringMethodComparatorWithCollator<'a, T, M> {
    collator: &'a dyn Collator,
    method: M,
    _element: std::marker::PhantomData<fn(&T)>,
}

impl<'a, T, M: Fn(&T) -> Vec<u16>> StringMethodComparatorWithCollator<'a, T, M> {
    pub fn new(collator: &'a dyn Collator, method: M) -> Self {
        Self {
            collator,
            method,
            _element: std::marker::PhantomData,
        }
    }

    /// Compares the strings of `lhs` and `rhs` with the collator.
    pub fn compare(&self, lhs: &T, rhs: &T) -> Ordering {
        let lhs_string = (self.method)(lhs);
        let rhs_string = (self.method)(rhs);
        self.collator.compare_string16(&lhs_string, &rhs_string)
    }

    /// Returns true if `lhs` precedes `rhs`.
    pub fn less(&self, lhs: &T, rhs: &T) -> bool {
        self.compare(lhs, rhs) == Ordering::Less
    }
}

/// `StringMethodComparator<T, Method>`: compares elements by the string that
/// `method` returns, in plain UTF-16 order.
pub struct StringMethodComparator<T, M> {
    method: M,
    _element: std::marker::PhantomData<fn(&T)>,
}

impl<T, M: Fn(&T) -> Vec<u16>> StringMethodComparator<T, M> {
    pub fn new(method: M) -> Self {
        Self {
            method,
            _element: std::marker::PhantomData,
        }
    }

    /// Compares the strings of `lhs` and `rhs` in plain UTF-16 order.
    pub fn compare(&self, lhs: &T, rhs: &T) -> Ordering {
        (self.method)(lhs).cmp(&(self.method)(rhs))
    }

    /// Returns true if `lhs` precedes `rhs`.
    pub fn less(&self, lhs: &T, rhs: &T) -> bool {
        self.compare(lhs, rhs) == Ordering::Less
    }
}

/// `SortStringsUsingMethod`: sorts boxed elements by the string that `method`
/// returns. With no collator, the strings are compared in plain UTF-16 order.
pub fn sort_strings_using_method<T, M: Fn(&T) -> Vec<u16>>(
    collator: Option<&dyn Collator>,
    elements: &mut [Box<T>],
    method: M,
) {
    match collator {
        None => {
            let comparator = StringMethodComparator::new(method);
            elements.sort_unstable_by(|a, b| comparator.compare(a, b));
        }
        Some(collator) => {
            let comparator = StringMethodComparatorWithCollator::new(collator, method);
            elements.sort_unstable_by(|a, b| comparator.compare(a, b));
        }
    }
}

/// `StringComparator<Element>`: compares strings with the collator.
pub struct StringComparator<'a> {
    /// `None` when no collator could be created, as in the C++.
    collator: Option<&'a dyn Collator>,
}

impl<'a> StringComparator<'a> {
    pub fn new(collator: Option<&'a dyn Collator>) -> Self {
        Self { collator }
    }

    /// Compares two strings. Without a collator the plain UTF-16 order is used.
    pub fn compare(&self, lhs: &[u16], rhs: &[u16]) -> Ordering {
        match self.collator {
            None => lhs.cmp(rhs),
            Some(collator) => collator.compare_string16(lhs, rhs),
        }
    }
}

/// An element that has a string key, `GetStringKey()`.
pub trait StringKey {
    fn string_key(&self) -> &[u16];
}

/// `SortVectorWithStringKey`, for the elements `[begin_index, end_index)`.
/// `needs_stable_sort` chooses `stable_sort` over `sort`.
///
/// # Panics
///
/// Panics unless `begin_index < end_index <= elements.len()`.
pub fn sort_vector_with_string_key<E: StringKey>(
    collator: Option<&dyn Collator>,
    elements: &mut [E],
    begin_index: usize,
    end_index: usize,
    needs_stable_sort: bool,
) {
    assert!(
        begin_index < end_index,
        "begin_index must be less than end_index"
    );
    assert!(
        end_index <= elements.len(),
        "end_index must not exceed the size"
    );
    let Some(range) = elements.get_mut(begin_index..end_index) else {
        return;
    };
    let comparator = StringComparator::new(collator);
    let by_key = |a: &E, b: &E| comparator.compare(a.string_key(), b.string_key());
    if needs_stable_sort {
        range.sort_by(by_key);
    } else {
        range.sort_unstable_by(by_key);
    }
}

/// `SortVectorWithStringKey`, for all the elements.
pub fn sort_vector_with_string_key_all<E: StringKey>(
    collator: Option<&dyn Collator>,
    elements: &mut [E],
    needs_stable_sort: bool,
) {
    let end = elements.len();
    sort_vector_with_string_key(collator, elements, 0, end, needs_stable_sort);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A collator that compares ASCII letters without regard to case first.
    struct CaseFolding;

    impl Collator for CaseFolding {
        fn compare_string16(&self, lhs: &[u16], rhs: &[u16]) -> Ordering {
            let fold = |s: &[u16]| -> Vec<u16> {
                s.iter()
                    .map(|&c| {
                        if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) {
                            c + 32
                        } else {
                            c
                        }
                    })
                    .collect()
            };
            fold(lhs).cmp(&fold(rhs))
        }
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    struct Named(Vec<u16>);

    impl StringKey for Named {
        fn string_key(&self) -> &[u16] {
            &self.0
        }
    }

    #[test]
    fn plain_order_without_collator() {
        let mut names: Vec<Box<String>> = ["b", "C", "a"]
            .iter()
            .map(|s| Box::new((*s).to_owned()))
            .collect();
        sort_strings_using_method(None, &mut names, |s: &String| utf16(s));
        let sorted: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        assert_eq!(sorted, vec!["C", "a", "b"]);
    }

    #[test]
    fn collator_order_ignores_case() {
        let mut names: Vec<Box<String>> = ["b", "C", "a"]
            .iter()
            .map(|s| Box::new((*s).to_owned()))
            .collect();
        sort_strings_using_method(Some(&CaseFolding), &mut names, |s: &String| utf16(s));
        let sorted: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        assert_eq!(sorted, vec!["a", "b", "C"]);
    }

    #[test]
    fn sort_range_keeps_the_other_elements() {
        let mut items = vec![
            Named(utf16("z")),
            Named(utf16("c")),
            Named(utf16("b")),
            Named(utf16("a")),
        ];
        sort_vector_with_string_key(Some(&CaseFolding), &mut items, 1, 3, true);
        let keys: Vec<Vec<u16>> = items.iter().map(|i| i.0.clone()).collect();
        assert_eq!(keys, vec![utf16("z"), utf16("b"), utf16("c"), utf16("a")]);
    }

    #[test]
    fn sort_all_without_collator() {
        let mut items = vec![Named(utf16("b")), Named(utf16("a")), Named(utf16("c"))];
        sort_vector_with_string_key_all(None, &mut items, false);
        let keys: Vec<Vec<u16>> = items.iter().map(|i| i.0.clone()).collect();
        assert_eq!(keys, vec![utf16("a"), utf16("b"), utf16("c")]);
    }

    #[test]
    #[should_panic(expected = "begin_index must be less than end_index")]
    fn empty_range_panics() {
        let mut items = vec![Named(utf16("a"))];
        sort_vector_with_string_key(None, &mut items, 0, 0, false);
    }
}
