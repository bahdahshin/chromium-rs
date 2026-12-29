// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/url_matcher/regex_set_matcher.{h,cc}`.
//!
//! The C++ class uses `re2::FilteredRE2`. RE2 is not in the tree, so the
//! calls that the class makes on it are the trait [`FilteredRe2`], which the
//! caller supplies.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use substring_set_matcher::{MatcherStringPattern, SubstringSetMatcher};

/// The calls that [`RegexSetMatcher`] makes on `re2::FilteredRE2`.
///
/// A matcher starts empty (`Default`). Regexes are added in the order of their
/// pattern IDs, and each successful `add` returns the next regex ID, starting
/// at 0, as `FilteredRE2::Add` does.
pub trait FilteredRe2: Default {
    /// `Add(pattern, RE2::DefaultOptions, &re2_id)`: adds a regex and returns
    /// its ID. Returns `None` if the pattern does not parse.
    fn add(&mut self, pattern: &[u8]) -> Option<usize>;

    /// `Compile(&strings_to_match)`: returns the literal strings, one per
    /// prefilter atom, in the order of their indices. Each atom is lowercase,
    /// and the text is matched against it after it is lowercased.
    fn compile(&mut self) -> Vec<Vec<u8>>;

    /// `AllMatches(text, atoms, &matching_regexes)`: returns the IDs of the
    /// regexes that match `text`. `atoms` are the indices of the atoms that
    /// occur in the lowercased text.
    fn all_matches(&self, text: &[u8], atoms: &[usize]) -> Vec<usize>;
}

/// Efficiently matches URLs against a collection of regular expressions,
/// using a [`FilteredRe2`] to reduce the number of regexes that must be
/// matched, with a prefilter of substring matching.
#[derive(Default)]
pub struct RegexSetMatcher<F: FilteredRe2> {
    // Mapping of regex pattern IDs to regexes.
    regexes: BTreeMap<usize, Rc<MatcherStringPattern>>,
    // Mapping of regex IDs from the filter (assigned in order) to pattern IDs.
    re2_id_map: Vec<usize>,
    filtered_re2: F,
    substring_matcher: SubstringSetMatcher,
}

impl<F: FilteredRe2> RegexSetMatcher<F> {
    /// `RegexSetMatcher()`: an empty matcher.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the regex patterns in `regex_list`. Also rebuilds the filter, so
    /// prefer adding several patterns at once. The patterns are shared with the
    /// caller.
    ///
    /// # Panics
    ///
    /// Panics if the substring matcher cannot be built, which is the CHECK in
    /// the C++ code. That happens only when there are too many patterns.
    pub fn add_patterns(&mut self, regex_list: &[Rc<MatcherStringPattern>]) {
        if regex_list.is_empty() {
            return;
        }
        for regex in regex_list {
            self.regexes.insert(regex.id(), Rc::clone(regex));
        }
        self.rebuild_matcher();
    }

    /// Removes all regex patterns.
    pub fn clear_patterns(&mut self) {
        self.regexes.clear();
        self.rebuild_matcher();
    }

    /// Adds to `matches` the IDs of the regexes that match `text`. Returns
    /// whether `matches` grew.
    pub fn match_text(&self, text: &[u8], matches: &mut BTreeSet<usize>) -> bool {
        let old_number_of_matches = matches.len();
        if self.regexes.is_empty() {
            return false;
        }
        // The filter expects lowercase, but the regexes still match
        // case-sensitively.
        let atoms: Vec<usize> = self.find_substring_matches(&text.to_ascii_lowercase());
        for re2_id in self.filtered_re2.all_matches(text, &atoms) {
            // The C++ indexes the map directly. Filter IDs are always in range
            // here, so a missing entry is skipped.
            if let Some(&id) = self.re2_id_map.get(re2_id) {
                matches.insert(id);
            }
        }
        old_number_of_matches != matches.len()
    }

    /// Returns whether there are no regex patterns.
    pub fn is_empty(&self) -> bool {
        self.regexes.is_empty()
    }

    // Uses the substring matcher to find which literal atoms occur in `text`.
    fn find_substring_matches(&self, text: &[u8]) -> Vec<usize> {
        self.substring_matcher
            .find_matches(text)
            .into_iter()
            .collect()
    }

    // Rebuilds the filter from scratch, since it has no incremental update.
    //
    // # Panics
    //
    // Panics if the substring matcher cannot be built (a CHECK in C++).
    fn rebuild_matcher(&mut self) {
        self.re2_id_map.clear();
        self.filtered_re2 = F::default();
        if self.regexes.is_empty() {
            return;
        }
        for (id, pattern) in &self.regexes {
            // The C++ logs an error for a pattern that does not parse. Such
            // patterns are rejected before they reach this class.
            if let Some(re2_id) = self.filtered_re2.add(pattern.pattern()) {
                debug_assert_eq!(re2_id, self.re2_id_map.len());
                self.re2_id_map.push(*id);
            }
        }
        let strings_to_match = self.filtered_re2.compile();
        let substring_patterns: Vec<MatcherStringPattern> = strings_to_match
            .into_iter()
            .enumerate()
            .map(|(i, string)| MatcherStringPattern::new(string, i))
            .collect();
        self.substring_matcher = match SubstringSetMatcher::build(&substring_patterns) {
            Ok(matcher) => matcher,
            Err(error) => panic!("CHECK failed: building the substring matcher: {error}"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A filter for patterns that are plain strings, with no regex operators.
    // It has the same two steps as FilteredRE2: an atom is a lowercase
    // substring that the text must contain, and a regex matches only if its
    // full string occurs in the text, case-sensitively.
    #[derive(Default)]
    struct LiteralFilter {
        literals: Vec<Vec<u8>>,
        // The distinct lowercase atoms, as returned by `compile`.
        atoms: Vec<Vec<u8>>,
    }

    impl FilteredRe2 for LiteralFilter {
        fn add(&mut self, pattern: &[u8]) -> Option<usize> {
            if pattern.iter().any(|byte| b"\\.^$|()[]{}*+?".contains(byte)) {
                return None;
            }
            self.literals.push(pattern.to_vec());
            Some(self.literals.len() - 1)
        }

        fn compile(&mut self) -> Vec<Vec<u8>> {
            let mut atoms: Vec<Vec<u8>> = Vec::new();
            for literal in &self.literals {
                let atom = literal.to_ascii_lowercase();
                if !atoms.contains(&atom) {
                    atoms.push(atom);
                }
            }
            self.atoms = atoms.clone();
            atoms
        }

        fn all_matches(&self, text: &[u8], atoms: &[usize]) -> Vec<usize> {
            self.literals
                .iter()
                .enumerate()
                .filter(|(_, literal)| {
                    let atom = literal.to_ascii_lowercase();
                    let atom_found = self
                        .atoms
                        .iter()
                        .position(|a| *a == atom)
                        .is_some_and(|index| atoms.contains(&index));
                    atom_found && text.windows(literal.len()).any(|w| w == &literal[..])
                })
                .map(|(id, _)| id)
                .collect()
        }
    }

    // The C++ test RegexSetMatcherTest.MatchRegexes is not ported here. It
    // needs RE2 (".*", "*" and alternation), and RE2 is not in the source tree.

    #[test]
    fn case_sensitivity() {
        let pattern_1 = Rc::new(MatcherStringPattern::new(b"AAA".to_vec(), 51));
        let pattern_2 = Rc::new(MatcherStringPattern::new(b"aaA".to_vec(), 57));
        let mut matcher = RegexSetMatcher::<LiteralFilter>::new();
        matcher.add_patterns(&[pattern_1, pattern_2]);

        let mut result1 = BTreeSet::new();
        assert!(!matcher.match_text(b"http://aaa.net/", &mut result1));
        assert_eq!(result1.len(), 0);

        let mut result2 = BTreeSet::new();
        assert!(matcher.match_text(b"http://aaa.net/quaaACK", &mut result2));
        assert_eq!(result2.len(), 1);
        assert!(result2.contains(&57));
    }
}
