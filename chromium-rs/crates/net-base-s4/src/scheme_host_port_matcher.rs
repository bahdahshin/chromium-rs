// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheme_host_port_matcher.h` and
//! `net/base/scheme_host_port_matcher.cc`.

use std::fmt;

use url_s2::gurl::GURL;

use crate::scheme_host_port_matcher_result::SchemeHostPortMatcherResult;
use crate::scheme_host_port_matcher_rule::SchemeHostPortMatcherRule;

/// The delimiter that the `Display` impl of [`SchemeHostPortMatcher`] puts after each rule.
pub const PRINT_RULE_LIST_DELIMITER: char = ';';

/// The delimiters to use when parsing rules.
pub const PARSE_RULE_LIST_DELIMITER_LIST: &str = ",;";

/// An ordered list of rules. Later rules override earlier rules.
#[derive(Default)]
pub struct SchemeHostPortMatcher {
    rules: Vec<Box<dyn SchemeHostPortMatcherRule>>,
}

impl fmt::Display for SchemeHostPortMatcher {
    /// Serializes the rules. Each rule is followed by [`PRINT_RULE_LIST_DELIMITER`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for rule in &self.rules {
            let text = rule.to_string();
            // As in C++, the check is for the delimiter sequence as a whole.
            debug_assert!(!text.contains(PARSE_RULE_LIST_DELIMITER_LIST));
            f.write_str(&text)?;
            write!(f, "{PRINT_RULE_LIST_DELIMITER}")?;
        }
        Ok(())
    }
}

impl SchemeHostPortMatcher {
    /// Creates a matcher with no rules.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a matcher from a raw string of rules, separated by the
    /// [`PARSE_RULE_LIST_DELIMITER_LIST`] characters.
    ///
    /// The rules are parsed by `parse`, which returns `None` for text that is
    /// not a rule. The caller supplies it, usually with
    /// [`scheme_host_port_matcher_rule::from_untrimmed_raw_string`], which needs
    /// the feature list and the URL authority parser. Each piece between delimiters is passed to `parse` as it is, with
    /// its whitespace. Empty pieces are skipped, as `base::StringTokenizer`
    /// skips them by default. Rejected pieces are dropped.
    pub fn from_raw_string(
        raw: &str,
        parse: impl Fn(&str) -> Option<Box<dyn SchemeHostPortMatcherRule>>,
    ) -> Self {
        let mut result = Self::new();
        for entry in raw.split(|c| PARSE_RULE_LIST_DELIMITER_LIST.contains(c)) {
            if entry.is_empty() {
                continue;
            }
            if let Some(rule) = parse(entry) {
                result.add_as_last_rule(rule);
            }
        }
        result
    }

    /// The current list of rules.
    pub fn rules(&self) -> &[Box<dyn SchemeHostPortMatcherRule>] {
        &self.rules
    }

    /// Adds `rule` as the first rule in the list.
    pub fn add_as_first_rule(&mut self, rule: Box<dyn SchemeHostPortMatcherRule>) {
        self.rules.insert(0, rule);
    }

    /// Adds `rule` as the last rule in the list.
    pub fn add_as_last_rule(&mut self, rule: Box<dyn SchemeHostPortMatcherRule>) {
        self.rules.push(rule);
    }

    /// Replaces the rule at `index`. An index past the end is a caller error and
    /// the rule is dropped.
    pub fn replace_rule(&mut self, index: usize, rule: Box<dyn SchemeHostPortMatcherRule>) {
        debug_assert!(index < self.rules.len());
        if let Some(slot) = self.rules.get_mut(index) {
            *slot = rule;
        }
    }

    /// Returns true if `url` was positively matched by the rules.
    pub fn includes(&self, url: &GURL) -> bool {
        self.evaluate(url) == SchemeHostPortMatcherResult::Include
    }

    /// Returns the result of evaluating the rule list. Later rules win, so the
    /// list is searched from the end and the search stops at the first match.
    pub fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult {
        for rule in self.rules.iter().rev() {
            let result = rule.evaluate(url);
            if result != SchemeHostPortMatcherResult::NoMatch {
                return result;
            }
        }
        SchemeHostPortMatcherResult::NoMatch
    }

    /// Removes all the rules.
    pub fn clear(&mut self) {
        self.rules.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A rule that only has its text. It never matches.
    struct NamedRule(String);

    impl SchemeHostPortMatcherRule for NamedRule {
        fn evaluate(&self, _url: &GURL) -> SchemeHostPortMatcherResult {
            SchemeHostPortMatcherResult::NoMatch
        }

        fn to_string(&self) -> String {
            self.0.clone()
        }
    }

    fn named(text: &str) -> Box<dyn SchemeHostPortMatcherRule> {
        Box::new(NamedRule(text.to_string()))
    }

    #[test]
    fn from_raw_string_skips_empty_pieces() {
        // `base::StringTokenizer` does not return empty tokens, so the parser
        // must never see one.
        let seen = RefCell::new(Vec::new());
        let matcher = SchemeHostPortMatcher::from_raw_string(",a;;b,,", |piece| {
            seen.borrow_mut().push(piece.to_string());
            Some(named(piece))
        });
        assert_eq!(*seen.borrow(), vec!["a".to_string(), "b".to_string()]);
        assert_eq!(matcher.rules().len(), 2);
    }

    #[test]
    fn from_raw_string_keeps_whitespace_and_drops_rejected_pieces() {
        // Whitespace is not trimmed here. The parser does the trimming.
        let matcher = SchemeHostPortMatcher::from_raw_string("a, ;b", |piece| {
            if piece == "b" {
                None
            } else {
                Some(named(piece))
            }
        });
        let texts: Vec<String> = matcher.rules().iter().map(|r| r.to_string()).collect();
        assert_eq!(texts, vec!["a".to_string(), " ".to_string()]);
    }

    #[test]
    fn display_writes_each_rule_followed_by_the_delimiter() {
        let mut matcher = SchemeHostPortMatcher::new();
        matcher.add_as_last_rule(named("a"));
        matcher.add_as_first_rule(named("b"));
        assert_eq!(matcher.to_string(), "b;a;");
    }
}

#[cfg(test)]
mod unittest_port {
    use url_parse_s1::gurl;

    use crate::scheme_host_port_matcher_result::SchemeHostPortMatcherResult;
    use crate::scheme_host_port_matcher_rule::from_untrimmed_raw_string;
    use crate::scheme_host_port_matcher_rule::test_support::TestAuthority;

    use super::*;

    use chromium_base::feature::FeatureList;

    /// The matcher of `raw`, parsed with the default features.
    fn matcher(raw: &str) -> SchemeHostPortMatcher {
        let features = FeatureList::default();
        SchemeHostPortMatcher::from_raw_string(raw, |piece| {
            from_untrimmed_raw_string(&features, &TestAuthority, piece)
        })
    }

    #[test]
    fn parse_multiple_rules() {
        let matcher = matcher(".google.com , .foobar.com:30");
        assert_eq!(matcher.rules().len(), 2);
        assert!(matcher.includes(&gurl("http://baz.google.com:40")));
        assert!(!matcher.includes(&gurl("http://google.com:40")));
        assert!(matcher.includes(&gurl("http://bar.foobar.com:30")));
        assert!(!matcher.includes(&gurl("http://bar.foobar.com")));
        assert!(!matcher.includes(&gurl("http://bar.foobar.com:33")));
    }

    #[test]
    fn with_bad_inputs() {
        let matcher = matcher(":// , , .google.com , , http://baz");
        assert_eq!(matcher.rules().len(), 2);
        assert_eq!(matcher.rules()[0].to_string(), "*.google.com");
        assert_eq!(matcher.rules()[1].to_string(), "http://baz");
        assert!(matcher.includes(&gurl("http://baz.google.com:40")));
        assert!(matcher.includes(&gurl("http://baz")));
        assert!(!matcher.includes(&gurl("http://google.com")));
    }

    /// The matcher does not include the logic of the proxy host matching rules:
    /// `<-loopback>` and `<local>` are hostname rules, and nothing matches
    /// localhost or link-local addresses implicitly.
    #[test]
    fn does_not_mimic_proxy_host_matching_rules() {
        let matcher_loopback = matcher("<-loopback>");
        assert_eq!(matcher_loopback.rules().len(), 1);
        assert_eq!(matcher_loopback.rules()[0].to_string(), "<-loopback>");

        let matcher_local = matcher("<local>");
        assert_eq!(matcher_local.rules().len(), 1);
        assert_eq!(matcher_local.rules()[0].to_string(), "<local>");

        let matcher_example = matcher("www.example.com");
        assert_eq!(
            matcher_example.evaluate(&gurl("http://localhost")),
            SchemeHostPortMatcherResult::NoMatch
        );
        assert_eq!(
            matcher_example.evaluate(&gurl("http://169.254.1.1")),
            SchemeHostPortMatcherResult::NoMatch
        );
    }
}
