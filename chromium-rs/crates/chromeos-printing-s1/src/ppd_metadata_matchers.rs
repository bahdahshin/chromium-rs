// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/ppd_metadata_matchers.h`, the gmock matchers for
//! parsed PPD metadata. They are test helpers only.
//!
//! A matcher is a boxed predicate. [`unordered_elements_are`] is the
//! `testing::UnorderedElementsAre` of gmock: every element must match a
//! different matcher, and the counts must be equal.

use crate::ppd_metadata_parser::{
    ParsedIndexLeaf, ParsedIndexValues, ParsedPrinter, Restrictions, ReverseIndexLeaf,
};
use crate::version::Version;

/// A predicate over `T`, as a gmock matcher.
pub type Matcher<T> = Box<dyn Fn(&T) -> bool>;

/// `testing::UnorderedElementsAre`: true if `items` and `matchers` have the
/// same length and each matcher matches a different item.
pub fn unordered_elements_are<T>(items: &[T], matchers: &[Matcher<T>]) -> bool {
    if items.len() != matchers.len() {
        return false;
    }
    let mut used = vec![false; items.len()];
    assign(items, matchers, &mut used, 0)
}

fn assign<T>(items: &[T], matchers: &[Matcher<T>], used: &mut [bool], matcher: usize) -> bool {
    let Some(current) = matchers.get(matcher) else {
        return true;
    };
    for (index, item) in items.iter().enumerate() {
        if used[index] || !current(item) {
            continue;
        }
        used[index] = true;
        if assign(items, matchers, used, matcher + 1) {
            return true;
        }
        used[index] = false;
    }
    false
}

/// `UnorderedElementsAre` of a container, as a matcher of the container.
pub fn unordered<T: 'static>(matchers: Vec<Matcher<T>>) -> Matcher<Vec<T>> {
    Box::new(move |items: &Vec<T>| unordered_elements_are(items, &matchers))
}

/// `Field(&Class::member, matcher)`.
pub fn field<T: 'static, X: 'static>(
    get: impl Fn(&T) -> &X + 'static,
    matcher: Matcher<X>,
) -> Matcher<T> {
    Box::new(move |value: &T| matcher(get(value)))
}

/// `AllOf`.
pub fn all_of<T: 'static>(matchers: Vec<Matcher<T>>) -> Matcher<T> {
    Box::new(move |value: &T| matchers.iter().all(|matcher| matcher(value)))
}

/// `Pair(first, second)` of a key-value pair.
pub fn pair<A: 'static, B: 'static>(first: Matcher<A>, second: Matcher<B>) -> Matcher<(A, B)> {
    Box::new(move |(a, b): &(A, B)| first(a) && second(b))
}

/// `Eq(expected)`.
pub fn eq<T: PartialEq + 'static>(expected: T) -> Matcher<T> {
    Box::new(move |actual: &T| *actual == expected)
}

/// `StrEq(expected)` of a string.
pub fn str_eq(expected: &str) -> Matcher<String> {
    eq(expected.to_string())
}

/// `Optional(base::Version(NumberToString(n)))` of a milestone.
fn milestone_is(milestone: &Option<Version>, n: i32) -> bool {
    *milestone == Some(Version::new(&n.to_string()))
}

/// `RestrictionsWithMinMilestone`.
pub fn restrictions_with_min_milestone(n: i32) -> Matcher<Restrictions> {
    Box::new(move |r: &Restrictions| milestone_is(&r.min_milestone, n))
}

/// `RestrictionsWithMaxMilestone`.
pub fn restrictions_with_max_milestone(n: i32) -> Matcher<Restrictions> {
    Box::new(move |r: &Restrictions| milestone_is(&r.max_milestone, n))
}

/// `RestrictionsWithMinAndMaxMilestones`.
pub fn restrictions_with_min_and_max_milestones(min: i32, max: i32) -> Matcher<Restrictions> {
    all_of(vec![
        restrictions_with_min_milestone(min),
        restrictions_with_max_milestone(max),
    ])
}

/// `UnboundedRestrictions`: neither a minimum nor a maximum milestone.
pub fn unbounded_restrictions() -> Matcher<Restrictions> {
    Box::new(|r: &Restrictions| r.min_milestone.is_none() && r.max_milestone.is_none())
}

/// `ReverseIndexLeafLike`.
pub fn reverse_index_leaf_like(manufacturer: &str, model: &str) -> Matcher<ReverseIndexLeaf> {
    let manufacturer = manufacturer.to_string();
    let model = model.to_string();
    Box::new(move |leaf: &ReverseIndexLeaf| {
        leaf.manufacturer == manufacturer && leaf.model == model
    })
}

/// `ParsedIndexLeafWithPpdBasename`.
pub fn parsed_index_leaf_with_ppd_basename(ppd_basename: &str) -> Matcher<ParsedIndexLeaf> {
    let ppd_basename = ppd_basename.to_string();
    Box::new(move |leaf: &ParsedIndexLeaf| leaf.ppd_basename == ppd_basename)
}

/// `ParsedIndexEntryLike`: a key-value pair of a `ParsedIndex`, where the
/// values match `values`.
pub fn parsed_index_entry_like(
    emm: &str,
    values: Matcher<Vec<ParsedIndexLeaf>>,
) -> Matcher<(String, ParsedIndexValues)> {
    pair(
        str_eq(emm),
        field(|v: &ParsedIndexValues| &v.values, values),
    )
}

/// `ParsedPrinterLike`.
pub fn parsed_printer_like(name: &str, emm: &str) -> Matcher<ParsedPrinter> {
    let name = name.to_string();
    let emm = emm.to_string();
    Box::new(move |printer: &ParsedPrinter| {
        printer.user_visible_printer_name == name && printer.effective_make_and_model == emm
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unordered_elements_are_needs_a_matching_order() {
        let items = [1, 2];
        assert!(unordered_elements_are(&items, &[eq(2), eq(1)]));
        // The counts differ.
        assert!(!unordered_elements_are(&items, &[eq(1)]));
        // Both items match the same matcher, and no other matches the second.
        assert!(!unordered_elements_are(&items, &[eq(1), eq(1)]));
        assert!(!unordered_elements_are(&items, &[eq(3), eq(1)]));
    }

    #[test]
    fn restriction_matchers_compare_versions() {
        let restrictions = Restrictions {
            min_milestone: Some(Version::new("25")),
            max_milestone: None,
        };
        assert!(restrictions_with_min_milestone(25)(&restrictions));
        assert!(!restrictions_with_min_milestone(26)(&restrictions));
        assert!(!restrictions_with_max_milestone(25)(&restrictions));
        assert!(!unbounded_restrictions()(&restrictions));
        assert!(unbounded_restrictions()(&Restrictions::default()));
    }
}
