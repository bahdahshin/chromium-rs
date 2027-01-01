// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/url_pattern_set.{h,cc}`.
//!
//! The patterns are kept in a `BTreeSet`, ordered as `std::set<URLPattern>` is
//! in C++. The case-insensitive matching takes the ICU calls as a
//! [`CaseCanonicalizer`] argument, as `extensions_common_s3::url_pattern` does.
//!
//! Logging of an invalid pattern in [`UrlPatternSet::populate`] is not ported:
//! without an `error` argument the result is the same.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::OnceLock;

use chromium_base::value::{List, Value};
use extensions_common_s3::error_utils::ErrorUtils;
use extensions_common_s3::url_pattern::{CaseCanonicalizer, ParseResult, UrlPattern};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

const INVALID_URL_PATTERN_ERROR: &str = "Invalid url pattern '*'";
/// `url::kFileScheme`.
const FILE_SCHEME: &str = "file";

/// How [`UrlPatternSet::create_intersection`] intersects two sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntersectionBehavior {
    /// The patterns that are equal in both sets.
    StringComparison,
    /// The patterns that each set contains, which the other set also contains.
    PatternsContainedByBoth,
    /// Also the intersections of the patterns that are not in both sets.
    Detailed,
}

/// A set of URL patterns, such as the host permissions of an extension.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlPatternSet {
    patterns: BTreeSet<UrlPattern>,
}

impl UrlPatternSet {
    /// `URLPatternSet::Empty`: a set with no patterns.
    pub fn empty() -> &'static UrlPatternSet {
        static EMPTY: OnceLock<UrlPatternSet> = OnceLock::new();
        EMPTY.get_or_init(UrlPatternSet::new)
    }

    /// The patterns of `set1` that are not in `set2`.
    pub fn create_difference(set1: &UrlPatternSet, set2: &UrlPatternSet) -> UrlPatternSet {
        UrlPatternSet {
            patterns: set1.patterns.difference(&set2.patterns).cloned().collect(),
        }
    }

    /// The intersection of two sets, as `behavior` says.
    pub fn create_intersection(
        set1: &UrlPatternSet,
        set2: &UrlPatternSet,
        intersection_behavior: IntersectionBehavior,
    ) -> UrlPatternSet {
        if intersection_behavior == IntersectionBehavior::StringComparison {
            return UrlPatternSet {
                patterns: set1
                    .patterns
                    .intersection(&set2.patterns)
                    .cloned()
                    .collect(),
            };
        }

        let mut result = UrlPatternSet::new();
        let mut unique_set1: Vec<&UrlPattern> = Vec::new();
        for pattern in &set1.patterns {
            if set2.contains_pattern(pattern) {
                result.patterns.insert(pattern.clone());
            } else {
                unique_set1.push(pattern);
            }
        }
        let mut unique_set2: Vec<&UrlPattern> = Vec::new();
        for pattern in &set2.patterns {
            if set1.contains_pattern(pattern) {
                result.patterns.insert(pattern.clone());
            } else {
                unique_set2.push(pattern);
            }
        }

        if intersection_behavior == IntersectionBehavior::PatternsContainedByBoth {
            return result;
        }
        debug_assert_eq!(intersection_behavior, IntersectionBehavior::Detailed);
        for pattern in &unique_set1 {
            for pattern2 in &unique_set2 {
                if let Some(intersection) = pattern.create_intersection(pattern2) {
                    result.patterns.insert(intersection);
                }
            }
        }
        result
    }

    /// The patterns of both sets.
    pub fn create_union(set1: &UrlPatternSet, set2: &UrlPatternSet) -> UrlPatternSet {
        UrlPatternSet {
            patterns: set1.patterns.union(&set2.patterns).cloned().collect(),
        }
    }

    /// Creates an empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a set with `patterns`.
    pub fn from_patterns(patterns: BTreeSet<UrlPattern>) -> Self {
        UrlPatternSet { patterns }
    }

    /// Returns the patterns, in order.
    pub fn patterns(&self) -> &BTreeSet<UrlPattern> {
        &self.patterns
    }

    /// Iterates over the patterns, in order.
    pub fn iter(&self) -> impl Iterator<Item = &UrlPattern> {
        self.patterns.iter()
    }

    /// Removes `pattern`. Returns true if it was in the set.
    pub fn erase(&mut self, pattern: &UrlPattern) -> bool {
        self.patterns.remove(pattern)
    }

    /// Returns true if there are no patterns.
    pub fn is_empty(&self) -> bool {
        self.patterns.is_empty()
    }

    /// Returns the number of patterns.
    pub fn size(&self) -> usize {
        self.patterns.len()
    }

    /// Adds `pattern`. Returns false if an equal pattern was already there.
    pub fn add_pattern(&mut self, pattern: &UrlPattern) -> bool {
        self.patterns.insert(pattern.clone())
    }

    /// Adds all the patterns of `set`.
    pub fn add_patterns(&mut self, set: &UrlPatternSet) {
        self.patterns.extend(set.patterns.iter().cloned());
    }

    /// Removes all the patterns.
    pub fn clear_patterns(&mut self) {
        self.patterns.clear();
    }

    /// Adds the pattern of the URL `origin`, which matches the origin and all
    /// paths under it. Returns false for an empty or invalid origin.
    pub fn add_origin_url(&mut self, valid_schemes: i32, origin: &GURL) -> bool {
        if origin.is_empty() {
            return false;
        }
        let deps = Url::default();
        let real_origin = Origin::create(&deps, origin);
        debug_assert!(real_origin.is_same_origin_with(&Origin::create(
            &deps,
            &origin.deprecated_get_origin_as_url(&deps)
        )));

        let Ok(spec) = std::str::from_utf8(origin.spec()) else {
            return false;
        };
        let mut origin_pattern = UrlPattern::new(valid_schemes);
        if origin_pattern.parse(spec) != ParseResult::Success {
            return false;
        }
        origin_pattern.set_path("/*");
        self.add_pattern(&origin_pattern)
    }

    /// Adds the pattern of `origin`, which matches the origin and all paths
    /// under it. Returns false if the serialized origin is not a valid pattern.
    ///
    /// # Panics
    ///
    /// Panics in a debug build if `origin` is opaque.
    pub fn add_origin(&mut self, valid_schemes: i32, origin: &Origin) -> bool {
        debug_assert!(!origin.opaque());
        let mut origin_pattern = UrlPattern::new(valid_schemes);
        let mut string_pattern = origin.serialize();
        string_pattern.extend_from_slice(b"/*");
        // A pattern is text. Bytes that are not UTF-8 are not a valid pattern.
        let Ok(string_pattern) = String::from_utf8(string_pattern) else {
            return false;
        };
        if origin_pattern.parse(&string_pattern) != ParseResult::Success {
            return false;
        }
        self.add_pattern(&origin_pattern)
    }

    /// Returns true if every pattern of `other` is contained in a pattern of
    /// this set.
    pub fn contains(&self, other: &UrlPatternSet) -> bool {
        other.iter().all(|pattern| self.contains_pattern(pattern))
    }

    /// Returns true if some pattern of this set contains `pattern`.
    pub fn contains_pattern(&self, pattern: &UrlPattern) -> bool {
        self.iter().any(|it| it.contains(pattern))
    }

    /// Returns true if some pattern matches `url`, case sensitively.
    pub fn matches_url(&self, url: &GURL) -> bool {
        self.patterns.iter().any(|pattern| pattern.matches_url(url))
    }

    /// Returns true if some pattern matches `url`. Without
    /// `case_sensitive`, the path is compared with the caseless matching of
    /// `icu`.
    pub fn matches_url_with_case(
        &self,
        url: &GURL,
        case_sensitive: bool,
        icu: &dyn CaseCanonicalizer,
    ) -> bool {
        self.patterns
            .iter()
            .any(|pattern| pattern.matches_url_with_case(url, case_sensitive, icu))
    }

    /// Returns true if a pattern matches all URLs: `<all_urls>`, or a pattern
    /// with subdomain matching and no host.
    pub fn matches_all_urls(&self) -> bool {
        self.iter().any(|host| {
            host.match_all_urls() || (host.match_subdomains() && host.host().is_empty())
        })
    }

    /// Returns true if a pattern matches the host of `test`. With
    /// `require_match_subdomains`, only patterns that match subdomains count.
    /// An invalid URL matches nothing.
    pub fn matches_host(&self, test: &GURL, require_match_subdomains: bool) -> bool {
        if !test.is_valid() {
            return false;
        }
        self.patterns.iter().any(|pattern| {
            pattern.matches_host_url(test)
                && (!require_match_subdomains || pattern.match_subdomains())
        })
    }

    /// Returns true if a pattern matches the security origin of `origin`.
    pub fn matches_security_origin(&self, origin: &GURL) -> bool {
        self.patterns
            .iter()
            .any(|pattern| pattern.matches_security_origin(origin))
    }

    /// Returns true if a pattern of this set overlaps a pattern of `other`.
    pub fn overlaps_with(&self, other: &UrlPatternSet) -> bool {
        self.patterns.iter().any(|pattern| {
            other
                .patterns
                .iter()
                .any(|other_pattern| pattern.overlaps_with(other_pattern))
        })
    }

    /// Returns the patterns as a list of strings, without repeats.
    pub fn to_value(&self) -> Value {
        let mut result: List = Vec::new();
        for pattern in &self.patterns {
            let pattern_str_value = pattern.get_as_string();
            let already = result
                .iter()
                .any(|item| item.as_str() == Some(pattern_str_value.as_str()));
            if !already {
                result.push(Value::String(pattern_str_value));
            }
        }
        Value::List(result)
    }

    /// Replaces the patterns with those in `value`. Returns false if an item is
    /// not a string, and the set keeps the patterns it had.
    pub fn populate_from_list(
        &mut self,
        value: &List,
        valid_schemes: i32,
        allow_file_access: bool,
        error: Option<&mut String>,
    ) -> bool {
        let mut patterns = Vec::new();
        for pattern in value {
            let Some(item) = pattern.as_str() else {
                return false;
            };
            patterns.push(item.to_string());
        }
        self.populate(&patterns, valid_schemes, allow_file_access, error)
    }

    /// Returns the patterns as strings, in order.
    pub fn to_string_vector(&self) -> Vec<String> {
        self.iter().map(UrlPattern::get_as_string).collect()
    }

    /// Replaces the patterns with those parsed from `patterns`. On an invalid
    /// pattern, returns false, and `error` (if given) says which one.
    ///
    /// A `file` scheme is removed from the pattern unless `allow_file_access`.
    pub fn populate(
        &mut self,
        patterns: &[String],
        valid_schemes: i32,
        allow_file_access: bool,
        error: Option<&mut String>,
    ) -> bool {
        self.clear_patterns();
        for item in patterns {
            let mut pattern = UrlPattern::new(valid_schemes);
            if pattern.parse(item) != ParseResult::Success {
                if let Some(error) = error {
                    *error = ErrorUtils::format_error_message(INVALID_URL_PATTERN_ERROR, &[item]);
                }
                return false;
            }
            if !allow_file_access && pattern.matches_scheme(FILE_SCHEME) {
                pattern.set_valid_schemes(pattern.valid_schemes() & !UrlPattern::SCHEME_FILE);
            }
            self.add_pattern(&pattern);
        }
        true
    }
}

/// Formats as `{ "pattern1", "pattern2" }`, or `{ }` when empty.
impl fmt::Display for UrlPatternSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{ ")?;
        let mut first = true;
        for pattern in &self.patterns {
            if !first {
                write!(f, ", ")?;
            }
            write!(f, "{pattern}")?;
            first = false;
        }
        if !self.patterns.is_empty() {
            write!(f, " ")?;
        }
        write!(f, "}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn add_pattern(set: &mut UrlPatternSet, pattern: &str) {
        set.add_pattern(&UrlPattern::with_pattern(UrlPattern::SCHEME_ALL, pattern));
    }

    fn parse_set(patterns: &[&str]) -> UrlPatternSet {
        let mut set = UrlPatternSet::new();
        for pattern in patterns {
            let mut parsed = UrlPattern::new(UrlPattern::SCHEME_ALL);
            assert_eq!(
                parsed.parse(pattern),
                ParseResult::Success,
                "Failed to parse: {pattern}"
            );
            set.add_pattern(&parsed);
        }
        set
    }

    #[test]
    fn empty() {
        let set = UrlPatternSet::new();
        assert!(!set.matches_url(&gurl("http://www.foo.com/bar")));
        assert!(!set.matches_url(&GURL::default()));
        assert!(!set.matches_url(&gurl("invalid")));
    }

    #[test]
    fn one() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "http://www.google.com/*");
        assert!(set.matches_url(&gurl("http://www.google.com/")));
        assert!(set.matches_url(&gurl("http://www.google.com/monkey")));
        assert!(!set.matches_url(&gurl("https://www.google.com/")));
        assert!(!set.matches_url(&gurl("https://www.microsoft.com/")));
    }

    #[test]
    fn two() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "http://www.google.com/*");
        add_pattern(&mut set, "http://www.yahoo.com/*");
        assert!(set.matches_url(&gurl("http://www.google.com/monkey")));
        assert!(set.matches_url(&gurl("http://www.yahoo.com/monkey")));
        assert!(!set.matches_url(&gurl("https://www.apple.com/monkey")));
    }

    #[test]
    fn stream_operator_empty() {
        assert_eq!(UrlPatternSet::new().to_string(), "{ }");
    }

    #[test]
    fn stream_operator_one() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "http://www.google.com/*");
        assert_eq!(set.to_string(), "{ \"http://www.google.com/*\" }");
    }

    #[test]
    fn stream_operator_two() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "http://www.google.com/*");
        add_pattern(&mut set, "http://www.yahoo.com/*");
        assert_eq!(
            set.to_string(),
            "{ \"http://www.google.com/*\", \"http://www.yahoo.com/*\" }"
        );
    }

    #[test]
    fn overlaps_with() {
        let mut set1 = UrlPatternSet::new();
        add_pattern(&mut set1, "http://www.google.com/f*");
        add_pattern(&mut set1, "http://www.yahoo.com/b*");
        let mut set2 = UrlPatternSet::new();
        add_pattern(&mut set2, "http://www.reddit.com/f*");
        add_pattern(&mut set2, "http://www.yahoo.com/z*");
        let mut set3 = UrlPatternSet::new();
        add_pattern(&mut set3, "http://www.google.com/q/*");
        add_pattern(&mut set3, "http://www.yahoo.com/b/*");
        assert!(!set1.overlaps_with(&set2));
        assert!(!set2.overlaps_with(&set1));
        assert!(set1.overlaps_with(&set3));
        assert!(set3.overlaps_with(&set1));
    }

    #[test]
    fn create_difference() {
        let mut expected = UrlPatternSet::new();
        let mut set1 = UrlPatternSet::new();
        let mut set2 = UrlPatternSet::new();
        add_pattern(&mut set1, "http://www.google.com/f*");
        add_pattern(&mut set1, "http://www.yahoo.com/b*");

        // Subtract an empty set.
        let mut result = UrlPatternSet::create_difference(&set1, &set2);
        assert_eq!(set1, result);

        // Subtract a real set.
        add_pattern(&mut set2, "http://www.reddit.com/f*");
        add_pattern(&mut set2, "http://www.yahoo.com/z*");
        add_pattern(&mut set2, "http://www.google.com/f*");
        add_pattern(&mut expected, "http://www.yahoo.com/b*");
        result = UrlPatternSet::create_difference(&set1, &set2);
        assert_eq!(expected, result);
        assert!(!result.is_empty());
        assert!(set1.contains(&result));
        assert!(!result.contains(&set2));
        assert!(!set2.contains(&result));
        let intersection = UrlPatternSet::create_intersection(
            &result,
            &set2,
            IntersectionBehavior::StringComparison,
        );
        assert!(intersection.is_empty());
    }

    #[test]
    fn create_intersection_string_comparison() {
        let empty_set = UrlPatternSet::new();
        let mut expected = UrlPatternSet::new();
        let mut set1 = UrlPatternSet::new();
        add_pattern(&mut set1, "http://www.google.com/f*");
        add_pattern(&mut set1, "http://www.yahoo.com/b*");

        // Intersection with an empty set.
        let mut result = UrlPatternSet::create_intersection(
            &set1,
            &empty_set,
            IntersectionBehavior::StringComparison,
        );
        assert_eq!(expected, result);
        assert!(result.is_empty());
        assert!(empty_set.contains(&result));
        assert!(result.contains(&empty_set));
        assert!(set1.contains(&result));

        // Intersection with a real set.
        let mut set2 = UrlPatternSet::new();
        add_pattern(&mut set2, "http://www.reddit.com/f*");
        add_pattern(&mut set2, "http://www.yahoo.com/z*");
        add_pattern(&mut set2, "http://www.google.com/f*");
        add_pattern(&mut expected, "http://www.google.com/f*");
        result = UrlPatternSet::create_intersection(
            &set1,
            &set2,
            IntersectionBehavior::StringComparison,
        );
        assert_eq!(expected, result);
        assert!(!result.is_empty());
        assert!(set1.contains(&result));
        assert!(set2.contains(&result));
    }

    #[test]
    fn create_intersection_patterns_contained_by_both() {
        {
            let mut set1 = UrlPatternSet::new();
            add_pattern(&mut set1, "http://*.google.com/*");
            add_pattern(&mut set1, "http://*.yahoo.com/*");
            let mut set2 = UrlPatternSet::new();
            add_pattern(&mut set2, "http://google.com/*");

            // The semantic intersection should contain only those patterns that are
            // in both set 1 and set 2, or "http://google.com/*".
            let intersection = UrlPatternSet::create_intersection(
                &set1,
                &set2,
                IntersectionBehavior::PatternsContainedByBoth,
            );
            assert_eq!(1, intersection.size());
            assert_eq!(
                "http://google.com/*",
                intersection
                    .iter()
                    .next()
                    .map(UrlPattern::get_as_string)
                    .unwrap_or_default()
            );
        }
        {
            // PatternsContainedByBoth doesn't handle funny intersections, where the
            // resultant pattern is neither of the two compared patterns. So the
            // intersection of these two is not http://www.google.com/*, but rather
            // nothing.
            let mut set1 = UrlPatternSet::new();
            add_pattern(&mut set1, "http://*/*");
            let mut set2 = UrlPatternSet::new();
            add_pattern(&mut set2, "*://www.google.com/*");
            assert!(UrlPatternSet::create_intersection(
                &set1,
                &set2,
                IntersectionBehavior::PatternsContainedByBoth,
            )
            .is_empty());
        }
    }

    #[test]
    fn create_intersection_detailed() {
        let test_cases: [(&[&str], &[&str], &[&str]); 7] = [
            (
                &["https://*.google.com/*", "https://chromium.org/*"],
                &["*://maps.google.com/*", "*://chromium.org/foo"],
                &["https://maps.google.com/*", "https://chromium.org/foo"],
            ),
            (
                &["https://*/*", "http://*/*"],
                &["*://google.com/*", "*://chromium.org/*"],
                &[
                    "https://google.com/*",
                    "http://google.com/*",
                    "https://chromium.org/*",
                    "http://chromium.org/*",
                ],
            ),
            (
                &["<all_urls>"],
                &["https://chromium.org/*", "*://google.com/*"],
                &["https://chromium.org/*", "*://google.com/*"],
            ),
            (
                &["*://*/maps", "*://*.example.com/*"],
                &["https://*.google.com/*", "https://www.example.com/*"],
                &["https://*.google.com/maps", "https://www.example.com/*"],
            ),
            (
                &["https://*/maps", "https://*.google.com/*"],
                &["https://*.google.com/*"],
                &["https://*.google.com/*"],
            ),
            (&["http://*/*"], &["https://*/*"], &[]),
            (
                &["https://*.google.com/*", "https://maps.google.com/*"],
                &["https://*.google.com/*", "https://*/*"],
                // No additional "collapsing" step runs after finding the intersection,
                // so the result keeps both patterns.
                &["https://*.google.com/*", "https://maps.google.com/*"],
            ),
        ];
        for (set1_patterns, set2_patterns, expected_patterns) in test_cases {
            let set1 = parse_set(set1_patterns);
            let set2 = parse_set(set2_patterns);
            let intersection1 =
                UrlPatternSet::create_intersection(&set1, &set2, IntersectionBehavior::Detailed);
            let intersection2 =
                UrlPatternSet::create_intersection(&set2, &set1, IntersectionBehavior::Detailed);
            let mut expected: Vec<String> =
                expected_patterns.iter().map(|s| s.to_string()).collect();
            let mut actual1 = intersection1.to_string_vector();
            let mut actual2 = intersection2.to_string_vector();
            expected.sort();
            actual1.sort();
            actual2.sort();
            assert_eq!(
                actual1, expected,
                "set1={set1_patterns:?} set2={set2_patterns:?}"
            );
            assert_eq!(
                actual2, expected,
                "set1={set1_patterns:?} set2={set2_patterns:?}"
            );
        }
    }

    #[test]
    fn create_union() {
        let empty_set = UrlPatternSet::new();
        let mut set1 = UrlPatternSet::new();
        add_pattern(&mut set1, "http://www.google.com/f*");
        add_pattern(&mut set1, "http://www.yahoo.com/b*");
        let mut expected = UrlPatternSet::new();
        add_pattern(&mut expected, "http://www.google.com/f*");
        add_pattern(&mut expected, "http://www.yahoo.com/b*");

        // Union with an empty set.
        let mut result = UrlPatternSet::create_union(&set1, &empty_set);
        assert_eq!(expected, result);

        // Union with a real set.
        let mut set2 = UrlPatternSet::new();
        add_pattern(&mut set2, "http://www.reddit.com/f*");
        add_pattern(&mut set2, "http://www.yahoo.com/z*");
        add_pattern(&mut set2, "http://www.google.com/f*");
        add_pattern(&mut expected, "http://www.reddit.com/f*");
        add_pattern(&mut expected, "http://www.yahoo.com/z*");
        result = UrlPatternSet::create_union(&set1, &set2);
        assert_eq!(expected, result);
    }

    #[test]
    fn contains() {
        let mut set1 = UrlPatternSet::new();
        let mut set2 = UrlPatternSet::new();
        let empty_set = UrlPatternSet::new();
        add_pattern(&mut set1, "http://www.google.com/*");
        add_pattern(&mut set1, "http://www.yahoo.com/*");
        add_pattern(&mut set2, "http://www.reddit.com/*");
        assert!(!set1.contains(&set2));
        assert!(set1.contains(&empty_set));
        assert!(!empty_set.contains(&set1));
        add_pattern(&mut set2, "http://www.yahoo.com/*");
        assert!(!set1.contains(&set2));
        assert!(!set2.contains(&set1));
        add_pattern(&mut set2, "http://www.google.com/*");
        assert!(!set1.contains(&set2));
        assert!(set2.contains(&set1));

        // This checks if individual patterns contain other patterns, not just
        // equality.
        add_pattern(&mut set1, "http://*.reddit.com/*");
        assert!(set1.contains(&set2));
        assert!(!set2.contains(&set1));
    }

    #[test]
    fn duplicates() {
        let mut set1 = UrlPatternSet::new();
        let mut set2 = UrlPatternSet::new();
        add_pattern(&mut set1, "http://www.google.com/*");
        add_pattern(&mut set2, "http://www.google.com/*");
        add_pattern(&mut set1, "http://www.google.com/*");
        // The sets should still be equal after adding a duplicate.
        assert_eq!(set2, set1);
    }

    #[test]
    fn to_value_and_populate() {
        let mut set1 = UrlPatternSet::new();
        let mut set2 = UrlPatternSet::new();
        let patterns = vec![
            "http://www.google.com/*".to_string(),
            "http://www.yahoo.com/*".to_string(),
        ];
        for pattern in &patterns {
            add_pattern(&mut set1, pattern);
        }
        let mut error = String::new();
        let allow_file_access = false;
        let Value::List(value) = set1.to_value() else {
            panic!("ToValue gives a list");
        };
        set2.populate_from_list(
            &value,
            UrlPattern::SCHEME_ALL,
            allow_file_access,
            Some(&mut error),
        );
        assert_eq!(set1, set2);
        set2.clear_patterns();
        set2.populate(
            &patterns,
            UrlPattern::SCHEME_ALL,
            allow_file_access,
            Some(&mut error),
        );
        assert_eq!(set1, set2);
    }

    #[test]
    fn populate_reports_the_invalid_pattern() {
        let mut set = UrlPatternSet::new();
        let mut error = String::new();
        let patterns = vec![
            "http://www.google.com/*".to_string(),
            "not a pattern".to_string(),
        ];
        assert!(!set.populate(&patterns, UrlPattern::SCHEME_ALL, false, Some(&mut error)));
        assert_eq!(error, "Invalid url pattern 'not a pattern'");
    }

    #[test]
    fn populate_from_list_rejects_a_non_string_item() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "http://www.google.com/*");
        let list: List = vec![Value::String("http://a.com/*".to_string()), Value::Int(3)];
        assert!(!set.populate_from_list(&list, UrlPattern::SCHEME_ALL, false, None));
    }

    #[test]
    fn populate_drops_file_scheme_without_file_access() {
        let mut set = UrlPatternSet::new();
        assert!(set.populate(
            &["file:///*".to_string()],
            UrlPattern::SCHEME_ALL,
            false,
            None,
        ));
        let pattern = set.iter().next().cloned().unwrap_or_default();
        assert_eq!(pattern.valid_schemes() & UrlPattern::SCHEME_FILE, 0);
    }

    #[test]
    fn add_origin() {
        let mut set = UrlPatternSet::new();
        assert!(set.add_origin_url(UrlPattern::SCHEME_ALL, &gurl("https://www.google.com/")));
        assert!(set.matches_url(&gurl("https://www.google.com/foo/bar")));
        assert!(!set.matches_url(&gurl("http://www.google.com/foo/bar")));
        assert!(!set.matches_url(&gurl("https://en.google.com/foo/bar")));

        set.clear_patterns();
        assert!(set.add_origin_url(UrlPattern::SCHEME_ALL, &gurl("https://google.com/")));
        assert!(!set.matches_url(&gurl("https://www.google.com/foo/bar")));
        assert!(set.matches_url(&gurl("https://google.com/foo/bar")));
        assert!(!set.add_origin_url(UrlPattern::SCHEME_HTTP, &gurl("https://google.com/")));
        assert!(!set.add_origin_url(UrlPattern::SCHEME_ALL, &GURL::default()));
    }

    #[test]
    fn add_origin_ipv6() {
        {
            let mut set = UrlPatternSet::new();
            assert!(set.add_origin_url(
                UrlPattern::SCHEME_HTTP,
                &gurl("http://[2607:f8b0:4005:805::200e]/*"),
            ));
        }
        {
            let mut set = UrlPatternSet::new();
            assert!(set.add_origin_url(
                UrlPattern::SCHEME_HTTP,
                &gurl("http://[2607:f8b0:4005:805::200e]/"),
            ));
        }
    }

    #[test]
    fn add_origin_object_uses_the_serialized_origin() {
        let mut set = UrlPatternSet::new();
        let origin = Origin::create(&Url::default(), &gurl("https://example.com/path"));
        assert!(set.add_origin(UrlPattern::SCHEME_HTTPS, &origin));
        assert!(set.matches_url(&gurl("https://example.com/other")));
        assert!(!set.matches_url(&gurl("https://sub.example.com/other")));
    }

    #[test]
    fn to_string_vector() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "https://google.com/");
        add_pattern(&mut set, "https://google.com/");
        add_pattern(&mut set, "https://yahoo.com/");
        let string_vector = set.to_string_vector();
        assert_eq!(2, string_vector.len());
        assert!(string_vector.iter().any(|s| s == "https://google.com/"));
        assert!(string_vector.iter().any(|s| s == "https://yahoo.com/"));
    }

    #[test]
    fn matches_host() {
        let mut set = UrlPatternSet::new();
        add_pattern(&mut set, "https://example.com/");
        add_pattern(&mut set, "https://*.google.com/");
        add_pattern(&mut set, "https://*.sub.yahoo.com/");
        let test_cases = [
            // Simple cases to test if the url's host is contained within any
            // patterns in `set`.
            ("http://example.com", false, true),
            ("http://images.google.com/path", false, true),
            // Test subdomain matching for patterns in `set`.
            ("http://example.com", true, false),
            ("http://yahoo.com", true, false),
            ("http://sub.yahoo.com", true, true),
            ("http://asdf.sub.yahoo.com", true, true),
            ("http://google.com", true, true),
        ];
        for (url, require_match_subdomains, expect_matches_host) in test_cases {
            assert_eq!(
                expect_matches_host,
                set.matches_host(&gurl(url), require_match_subdomains),
                "{url}"
            );
        }

        // Test subdomain matching for a pattern that matches any .com site, and a
        // pattern that matches with all urls.
        add_pattern(&mut set, "https://*.com/");
        assert!(set.matches_host(&gurl("http://anything.com"), true));
        assert!(!set.matches_host(&gurl("http://anything.ca"), false));
        add_pattern(&mut set, "<all_urls>");
        assert!(set.matches_host(&gurl("http://anything.ca"), true));
    }
}
