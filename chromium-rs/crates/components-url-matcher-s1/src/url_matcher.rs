// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/url_matcher/url_matcher.{h,cc}`.
//!
//! The URL matching conditions are reduced to substring patterns, which are
//! found in one pass with an Aho-Corasick matcher. Regular expressions go
//! through a [`RegexSetMatcher`], whose engine the caller supplies.
//!
//! Functions that read the canonical form of a [`GURL`] for a port, a host
//! that is an IP address, or a replaced URL take the `UrlFunctions` value
//! `deps`, which the URL library needs. It is only passed on.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use net_base_s1::ip_address::{ip_address_matches_prefix, parse_cidr_block, IPAddress};
use substring_set_matcher::{MatcherStringPattern, SubstringSetMatcher};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::regex_set_matcher::{FilteredRe2, RegexSetMatcher};

// Markers that do not occur in the 7-bit ASCII of a GURL.
const BEGINNING_OF_URL: u8 = 0xFF;
const END_OF_DOMAIN: u8 = 0xFE;
const END_OF_PATH: u8 = 0xFD;
const QUERY_COMPONENT_DELIMITER: u8 = 0xFC;
const END_OF_URL: u8 = 0xFB;

// The delimiter for query parameters.
const QUERY_SEPARATOR: u8 = b'&';

/// `URLMatcherCondition::Criterion`. The order is the order of the C++ enum,
/// which the conditions are sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Criterion {
    HostPrefix,
    HostSuffix,
    HostContains,
    HostEquals,
    PathPrefix,
    PathSuffix,
    PathContains,
    PathEquals,
    QueryPrefix,
    QuerySuffix,
    QueryContains,
    QueryEquals,
    HostSuffixPathPrefix,
    HostEqualsPathPrefix,
    UrlPrefix,
    UrlSuffix,
    UrlContains,
    UrlEquals,
    UrlMatches,
    /// Matches the URL minus its query string.
    OriginAndPathMatches,
}

/// A single URL matching condition, such as a match on the host suffix, or the
/// containment of a string in the query of a URL.
///
/// Also supported is matching regular expressions against the URL
/// (`URL_MATCHES`).
#[derive(Clone, Debug)]
pub struct URLMatcherCondition {
    criterion: Criterion,
    // `None` only for a default condition, where C++ has `nullptr`.
    string_pattern: Option<Rc<MatcherStringPattern>>,
}

impl Default for URLMatcherCondition {
    /// `URLMatcherCondition()`: a `HOST_PREFIX` condition with no pattern.
    fn default() -> Self {
        Self {
            criterion: Criterion::HostPrefix,
            string_pattern: None,
        }
    }
}

impl URLMatcherCondition {
    /// `URLMatcherCondition(criterion, string_pattern)`.
    pub fn new(criterion: Criterion, string_pattern: Option<Rc<MatcherStringPattern>>) -> Self {
        Self {
            criterion,
            string_pattern,
        }
    }

    pub fn criterion(&self) -> Criterion {
        self.criterion
    }

    pub fn string_pattern(&self) -> Option<&Rc<MatcherStringPattern>> {
        self.string_pattern.as_ref()
    }

    /// Whether this condition needs to be run on the full URL, rather than on
    /// the components (see [`URLMatcherConditionFactory`]).
    pub fn is_full_url_condition(&self) -> bool {
        matches!(
            self.criterion,
            Criterion::HostContains
                | Criterion::PathContains
                | Criterion::QueryContains
                | Criterion::UrlPrefix
                | Criterion::UrlSuffix
                | Criterion::UrlContains
                | Criterion::UrlEquals
        )
    }

    /// Whether this condition is a regular expression for the regex matcher.
    pub fn is_regex_condition(&self) -> bool {
        is_regex_criterion(self.criterion)
    }

    /// Whether this condition is a regular expression that is run on the URL
    /// without its query.
    pub fn is_origin_and_path_regex_condition(&self) -> bool {
        is_origin_and_path_regex_criterion(self.criterion)
    }

    /// Whether this condition is fulfilled, given the IDs of the patterns that
    /// matched the URL.
    pub fn is_match(&self, matching_patterns: &BTreeSet<usize>, url: &GURL) -> bool {
        // The C++ DCHECKs that there is a pattern. Without one the condition
        // cannot be fulfilled.
        let Some(pattern) = self.string_pattern.as_ref() else {
            return false;
        };
        if !matching_patterns.contains(&pattern.id()) {
            return false;
        }
        // The criteria HOST_CONTAINS, PATH_CONTAINS and QUERY_CONTAINS are a
        // substring match on the full URL. The match must also be in the right
        // component.
        match self.criterion {
            Criterion::HostContains => find(&url.get_host(), pattern.pattern(), 0).is_some(),
            Criterion::PathContains => find(&url.get_path(), pattern.pattern(), 0).is_some(),
            Criterion::QueryContains => find(&url.get_query(), pattern.pattern(), 0).is_some(),
            _ => true,
        }
    }
}

impl PartialEq for URLMatcherCondition {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for URLMatcherCondition {}

impl PartialOrd for URLMatcherCondition {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for URLMatcherCondition {
    /// `operator<`. Compares the criteria, then the patterns. A condition with
    /// no pattern is less than one with a pattern. Two other pairs compare as
    /// equal, as in C++.
    fn cmp(&self, other: &Self) -> Ordering {
        match self.criterion.cmp(&other.criterion) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
        match (&self.string_pattern, &other.string_pattern) {
            (Some(lhs), Some(rhs)) => lhs.cmp(rhs),
            (None, Some(_)) => Ordering::Less,
            _ => Ordering::Equal,
        }
    }
}

/// Maps the problem of finding {host, path, query} {prefixes, suffixes,
/// containments, and equality} in GURLs to the substring matching problem.
///
/// For example, "the path of the URL starts with /index.html" is found by
/// searching for `END_OF_DOMAIN/index.html` in the URL as preprocessed by
/// [`URLMatcherConditionFactory::canonicalize_url_for_component_searches`].
///
/// The factory owns the patterns that its conditions refer to. The patterns
/// are shared through `Rc`, so a condition keeps its pattern after the factory
/// forgets it.
#[derive(Default)]
pub struct URLMatcherConditionFactory {
    // Counter that makes all created patterns have unique IDs. Substring
    // patterns and regex patterns share it.
    id_counter: usize,
    // One pattern for each content of a pattern string, in each of the three
    // maps.
    substring_pattern_singletons: BTreeMap<Vec<u8>, Rc<MatcherStringPattern>>,
    regex_pattern_singletons: BTreeMap<Vec<u8>, Rc<MatcherStringPattern>>,
    origin_and_path_regex_pattern_singletons: BTreeMap<Vec<u8>, Rc<MatcherStringPattern>>,
}

impl URLMatcherConditionFactory {
    /// `URLMatcherConditionFactory()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Canonicalizes a URL for the `create_{host,path,query}_*_condition`
    /// searches.
    pub fn canonicalize_url_for_component_searches<D: UrlFunctions>(
        &self,
        _deps: &D,
        url: &GURL,
    ) -> Vec<u8> {
        let query = if url.has_query() {
            canonicalize_query(&url.get_query(), true, true)
        } else {
            Vec::new()
        };
        cat(&[
            &[BEGINNING_OF_URL],
            &canonicalize_hostname(&url.get_host()),
            &[END_OF_DOMAIN],
            &url.get_path(),
            &[END_OF_PATH],
            &query,
            &[END_OF_URL],
        ])
    }

    /// `CreateHostPrefixCondition`.
    pub fn create_host_prefix_condition(&mut self, prefix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[&[BEGINNING_OF_URL], &canonicalize_host_prefix(prefix)]);
        self.create_condition(Criterion::HostPrefix, pattern)
    }

    /// `CreateHostSuffixCondition`.
    pub fn create_host_suffix_condition(&mut self, suffix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[&canonicalize_host_suffix(suffix), &[END_OF_DOMAIN]]);
        self.create_condition(Criterion::HostSuffix, pattern)
    }

    /// `CreateHostContainsCondition`.
    pub fn create_host_contains_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        self.create_condition(Criterion::HostContains, str.to_vec())
    }

    /// `CreateHostEqualsCondition`.
    pub fn create_host_equals_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[
            &[BEGINNING_OF_URL],
            &canonicalize_hostname(str),
            &[END_OF_DOMAIN],
        ]);
        self.create_condition(Criterion::HostEquals, pattern)
    }

    /// `CreatePathPrefixCondition`.
    pub fn create_path_prefix_condition(&mut self, prefix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[&[END_OF_DOMAIN], prefix]);
        self.create_condition(Criterion::PathPrefix, pattern)
    }

    /// `CreatePathSuffixCondition`.
    pub fn create_path_suffix_condition(&mut self, suffix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[suffix, &[END_OF_PATH]]);
        self.create_condition(Criterion::PathSuffix, pattern)
    }

    /// `CreatePathContainsCondition`.
    pub fn create_path_contains_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        self.create_condition(Criterion::PathContains, str.to_vec())
    }

    /// `CreatePathEqualsCondition`.
    pub fn create_path_equals_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[&[END_OF_DOMAIN], str, &[END_OF_PATH]]);
        self.create_condition(Criterion::PathEquals, pattern)
    }

    /// `CreateQueryPrefixCondition`. A leading `?` is ignored.
    pub fn create_query_prefix_condition(&mut self, prefix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[
            &[END_OF_PATH],
            &canonicalize_query(strip_question(prefix), true, false),
        ]);
        self.create_condition(Criterion::QueryPrefix, pattern)
    }

    /// `CreateQuerySuffixCondition`. A suffix that starts with `?` makes an
    /// equals condition.
    pub fn create_query_suffix_condition(&mut self, suffix: &[u8]) -> URLMatcherCondition {
        if starts_with_question(suffix) {
            return self.create_query_equals_condition(suffix);
        }
        let pattern = cat(&[&canonicalize_query(suffix, false, true), &[END_OF_URL]]);
        self.create_condition(Criterion::QuerySuffix, pattern)
    }

    /// `CreateQueryContainsCondition`. A string that starts with `?` makes a
    /// prefix condition.
    pub fn create_query_contains_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        if starts_with_question(str) {
            return self.create_query_prefix_condition(str);
        }
        self.create_condition(Criterion::QueryContains, str.to_vec())
    }

    /// `CreateQueryEqualsCondition`. A leading `?` is ignored.
    pub fn create_query_equals_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[
            &[END_OF_PATH],
            &canonicalize_query(strip_question(str), true, true),
            &[END_OF_URL],
        ]);
        self.create_condition(Criterion::QueryEquals, pattern)
    }

    /// `CreateHostSuffixPathPrefixCondition`. Matches a domain such as
    /// "foobar.com" and a path prefix, with or without the leading dot.
    pub fn create_host_suffix_path_prefix_condition(
        &mut self,
        host_suffix: &[u8],
        path_prefix: &[u8],
    ) -> URLMatcherCondition {
        let pattern = cat(&[
            &canonicalize_host_suffix(host_suffix),
            &[END_OF_DOMAIN],
            path_prefix,
        ]);
        self.create_condition(Criterion::HostSuffixPathPrefix, pattern)
    }

    /// `CreateHostEqualsPathPrefixCondition`.
    pub fn create_host_equals_path_prefix_condition(
        &mut self,
        host: &[u8],
        path_prefix: &[u8],
    ) -> URLMatcherCondition {
        let pattern = cat(&[
            &[BEGINNING_OF_URL],
            &canonicalize_hostname(host),
            &[END_OF_DOMAIN],
            path_prefix,
        ]);
        self.create_condition(Criterion::HostEqualsPathPrefix, pattern)
    }

    /// Canonicalizes a URL for the `create_url_*_condition` searches, without
    /// the port if it is the default port of the scheme.
    pub fn canonicalize_url_for_full_searches<D: UrlFunctions>(
        &self,
        deps: &D,
        url: &GURL,
    ) -> Vec<u8> {
        let mut replacements = Replacements::default();
        replacements.clear_password();
        replacements.clear_username();
        replacements.clear_ref();
        clear_implicit_port(deps, url, &mut replacements);
        let replaced = url.replace_components(deps, &replacements);
        cat(&[&[BEGINNING_OF_URL], replaced.spec(), &[END_OF_URL]])
    }

    /// Canonicalizes a URL for `create_url_matches_condition` searches.
    pub fn canonicalize_url_for_regex_searches<D: UrlFunctions>(
        &self,
        deps: &D,
        url: &GURL,
    ) -> Vec<u8> {
        canonicalize_for_regex_searches_helper(deps, url, false)
    }

    /// Canonicalizes a URL for `create_origin_and_path_matches_condition`
    /// searches.
    pub fn canonicalize_url_for_origin_and_path_regex_searches<D: UrlFunctions>(
        &self,
        deps: &D,
        url: &GURL,
    ) -> Vec<u8> {
        canonicalize_for_regex_searches_helper(deps, url, true)
    }

    /// `CreateURLPrefixCondition`.
    pub fn create_url_prefix_condition(&mut self, prefix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[&[BEGINNING_OF_URL], prefix]);
        self.create_condition(Criterion::UrlPrefix, pattern)
    }

    /// `CreateURLSuffixCondition`.
    pub fn create_url_suffix_condition(&mut self, suffix: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[suffix, &[END_OF_URL]]);
        self.create_condition(Criterion::UrlSuffix, pattern)
    }

    /// `CreateURLContainsCondition`.
    pub fn create_url_contains_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        self.create_condition(Criterion::UrlContains, str.to_vec())
    }

    /// `CreateURLEqualsCondition`.
    pub fn create_url_equals_condition(&mut self, str: &[u8]) -> URLMatcherCondition {
        let pattern = cat(&[&[BEGINNING_OF_URL], str, &[END_OF_URL]]);
        self.create_condition(Criterion::UrlEquals, pattern)
    }

    /// `CreateURLMatchesCondition`: a regular expression for the URL.
    pub fn create_url_matches_condition(&mut self, regex: &[u8]) -> URLMatcherCondition {
        self.create_condition(Criterion::UrlMatches, regex.to_vec())
    }

    /// `CreateOriginAndPathMatchesCondition`: a regular expression for the URL
    /// without its query.
    pub fn create_origin_and_path_matches_condition(
        &mut self,
        regex: &[u8],
    ) -> URLMatcherCondition {
        self.create_condition(Criterion::OriginAndPathMatches, regex.to_vec())
    }

    /// Removes all patterns that are not in `used_patterns`. They are no longer
    /// referenced, and are freed.
    pub fn forget_unused_patterns(&mut self, used_patterns: &BTreeSet<usize>) {
        for singletons in [
            &mut self.substring_pattern_singletons,
            &mut self.regex_pattern_singletons,
            &mut self.origin_and_path_regex_pattern_singletons,
        ] {
            singletons.retain(|_, pattern| used_patterns.contains(&pattern.id()));
        }
    }

    /// Returns whether this object retains no allocated data. Only for
    /// debugging.
    pub fn is_empty(&self) -> bool {
        self.substring_pattern_singletons.is_empty()
            && self.regex_pattern_singletons.is_empty()
            && self.origin_and_path_regex_pattern_singletons.is_empty()
    }

    // Creates a condition for the criterion, with the singleton pattern for
    // `pattern`.
    fn create_condition(&mut self, criterion: Criterion, pattern: Vec<u8>) -> URLMatcherCondition {
        URLMatcherCondition::new(criterion, Some(self.singleton(criterion, pattern)))
    }

    // Returns the pattern for `pattern` in the map of `criterion`, creating it
    // with a new ID if there is none.
    fn singleton(&mut self, criterion: Criterion, pattern: Vec<u8>) -> Rc<MatcherStringPattern> {
        let existing = self.singletons_for(criterion).get(&pattern).map(Rc::clone);
        if let Some(existing) = existing {
            return existing;
        }
        let id = self.next_id();
        let new_pattern = Rc::new(MatcherStringPattern::new(pattern.clone(), id));
        self.singletons_for(criterion)
            .insert(pattern, Rc::clone(&new_pattern));
        new_pattern
    }

    fn singletons_for(
        &mut self,
        criterion: Criterion,
    ) -> &mut BTreeMap<Vec<u8>, Rc<MatcherStringPattern>> {
        if is_regex_criterion(criterion) {
            &mut self.regex_pattern_singletons
        } else if is_origin_and_path_regex_criterion(criterion) {
            &mut self.origin_and_path_regex_pattern_singletons
        } else {
            &mut self.substring_pattern_singletons
        }
    }

    // `GetNextID`. The ID that means "no pattern" is skipped.
    fn next_id(&mut self) -> usize {
        self.id_counter = self.id_counter.wrapping_add(1);
        if self.id_counter == MatcherStringPattern::INVALID_ID {
            self.id_counter = self.id_counter.wrapping_add(1);
        }
        self.id_counter
    }
}

/// `URLQueryElementMatcherCondition::Type`: which occurrences of a key must
/// have the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum QueryMatchType {
    /// Any occurrence of the key has the value.
    MatchAny,
    /// The first occurrence of the key has the value.
    MatchFirst,
    /// The last occurrence of the key has the value.
    MatchLast,
    /// Every occurrence of the key has the value.
    MatchAll,
}

/// `QueryValueMatchType`: whether the value must end at a delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryValueMatchType {
    /// The value starts and ends at a delimiter or a border.
    Exact,
    /// The value starts at a delimiter or a border.
    Prefix,
}

/// `QueryElementType`: whether the query parameter is `&key=value&` or `&key&`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryElementType {
    KeyValue,
    Key,
}

/// A single URL query matching condition. The match is a search for a key and
/// optionally a value. It uses the substring of the URL that
/// `canonicalize_url_for_component_searches` makes, so that the key starts and
/// ends with the right marker.
#[derive(Clone, Debug)]
pub struct URLQueryElementMatcherCondition {
    match_type: QueryMatchType,
    key: Vec<u8>,
    value: Vec<u8>,
    key_length: usize,
    value_length: usize,
    string_pattern: Rc<MatcherStringPattern>,
}

impl URLQueryElementMatcherCondition {
    /// `URLQueryElementMatcherCondition(key, value, ...)`.
    pub fn new(
        key: &[u8],
        value: &[u8],
        query_value_match_type: QueryValueMatchType,
        query_element_type: QueryElementType,
        match_type: QueryMatchType,
        factory: &mut URLMatcherConditionFactory,
    ) -> Self {
        let (key, mut value) = match query_element_type {
            QueryElementType::KeyValue => (
                cat(&[&[QUERY_COMPONENT_DELIMITER], key, b"="]),
                value.to_vec(),
            ),
            QueryElementType::Key => (cat(&[&[QUERY_COMPONENT_DELIMITER], key]), Vec::new()),
        };
        if query_value_match_type == QueryValueMatchType::Exact {
            value.push(QUERY_COMPONENT_DELIMITER);
        }
        // An empty value needs no search for the key and its value. Finding the
        // key is enough, which MATCH_ANY does.
        let match_type = if value.is_empty() {
            QueryMatchType::MatchAny
        } else {
            match_type
        };
        // With MATCH_ANY, the combination of key and value is searched for. The
        // substring matcher then verifies it.
        let search = if match_type == QueryMatchType::MatchAny {
            cat(&[&key, &value])
        } else {
            key.clone()
        };
        let string_pattern = factory.singleton(Criterion::QueryContains, search);
        Self {
            match_type,
            key_length: key.len(),
            value_length: value.len(),
            key,
            value,
            string_pattern,
        }
    }

    /// Returns the pattern for the substring matcher.
    pub fn string_pattern(&self) -> &Rc<MatcherStringPattern> {
        &self.string_pattern
    }

    /// Returns whether the query satisfies the key and value constraint.
    /// `url_for_component_searches` is what
    /// [`URLMatcherConditionFactory::canonicalize_url_for_component_searches`]
    /// returns.
    pub fn is_match(&self, url_for_component_searches: &[u8]) -> bool {
        let url = url_for_component_searches;
        match self.match_type {
            // The substring matcher has verified that the key occurs.
            QueryMatchType::MatchAny => true,
            QueryMatchType::MatchAll => {
                let mut start = 0;
                let mut found = false;
                while let Some(offset) = find(url, &self.key, start) {
                    if !compare_at(
                        url,
                        offset + self.key_length,
                        self.value_length,
                        &self.value,
                    ) {
                        return false;
                    }
                    found = true;
                    start = (offset + self.key_length + self.value_length).saturating_sub(1);
                }
                found
            }
            QueryMatchType::MatchFirst => {
                // The key is always found, since its pattern matched. A missing
                // key wraps the position, as the C++ arithmetic does.
                let offset = find(url, &self.key, 0).unwrap_or(usize::MAX);
                compare_at(
                    url,
                    offset.wrapping_add(self.key_length),
                    self.value_length,
                    &self.value,
                )
            }
            QueryMatchType::MatchLast => {
                let offset = rfind(url, &self.key).unwrap_or(usize::MAX);
                compare_at(
                    url,
                    offset.wrapping_add(self.key_length),
                    self.value_length,
                    &self.value,
                )
            }
        }
    }
}

impl PartialEq for URLQueryElementMatcherCondition {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for URLQueryElementMatcherCondition {}

impl PartialOrd for URLQueryElementMatcherCondition {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for URLQueryElementMatcherCondition {
    /// `operator<`. Compares the match types, then the patterns. The key and
    /// value do not take part, as in C++.
    fn cmp(&self, other: &Self) -> Ordering {
        match self.match_type.cmp(&other.match_type) {
            Ordering::Equal => self.string_pattern.cmp(&other.string_pattern),
            ordering => ordering,
        }
    }
}

/// A filter for the URL scheme to be hooked up into a
/// [`URLMatcherConditionSet`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct URLMatcherSchemeFilter {
    filters: Vec<Vec<u8>>,
}

impl URLMatcherSchemeFilter {
    /// `URLMatcherSchemeFilter(const std::string& filter)`. As in C++, the
    /// filters start with one empty entry, so the empty scheme also matches.
    pub fn new(filter: &[u8]) -> Self {
        Self {
            filters: vec![Vec::new(), filter.to_vec()],
        }
    }

    /// `URLMatcherSchemeFilter(const std::vector<std::string>& filters)`.
    pub fn with_filters(filters: Vec<Vec<u8>>) -> Self {
        Self { filters }
    }

    pub fn is_match(&self, url: &GURL) -> bool {
        self.filters.contains(&url.get_scheme())
    }
}

/// A range of ports, both ends included.
pub type PortRange = (i32, i32);

/// A filter for port numbers to be hooked up into a
/// [`URLMatcherConditionSet`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct URLMatcherPortFilter {
    ranges: Vec<PortRange>,
}

impl URLMatcherPortFilter {
    /// `URLMatcherPortFilter(const std::vector<Range>& ranges)`.
    pub fn new(ranges: Vec<PortRange>) -> Self {
        Self { ranges }
    }

    pub fn is_match<D: UrlFunctions>(&self, deps: &D, url: &GURL) -> bool {
        let port = url.effective_int_port(deps);
        self.ranges
            .iter()
            .any(|&(first, last)| first <= port && port <= last)
    }

    /// Creates a port range `[from, to]`, both ends included.
    pub fn create_range(from: i32, to: i32) -> PortRange {
        (from, to)
    }

    /// Creates a port range that holds one port. This is `CreateRange(port)`.
    pub fn create_port_range(port: i32) -> PortRange {
        (port, port)
    }
}

/// An IP range in CIDR notation, and its prefix length in bits.
pub type CidrBlock = (IPAddress, usize);

/// A filter for CIDR blocks to be hooked up into a [`URLMatcherConditionSet`].
#[derive(Clone, Debug)]
pub struct URLMatcherCidrBlockFilter {
    cidr_blocks: Vec<CidrBlock>,
}

impl URLMatcherCidrBlockFilter {
    /// `URLMatcherCidrBlockFilter(std::vector<CidrBlock>&& cidr_blocks)`.
    pub fn new(cidr_blocks: Vec<CidrBlock>) -> Self {
        Self { cidr_blocks }
    }

    pub fn is_match<D: UrlFunctions>(&self, deps: &D, url: &GURL) -> bool {
        // The host must be an IP address.
        if !url.host_is_ip_address(deps) {
            return false;
        }
        // Parse the IP literal. A host that is not UTF-8 is not an IP literal.
        let Ok(literal) = std::str::from_utf8(url.host_no_brackets_piece()) else {
            return false;
        };
        let mut ip_address = IPAddress::default();
        if !ip_address.assign_from_ip_literal(literal) {
            return false;
        }
        self.cidr_blocks
            .iter()
            .any(|(prefix, bits)| ip_address_matches_prefix(&ip_address, prefix, *bits))
    }

    /// `CreateCidrBlock`: parses an entry such as `10.10.3.1/20`.
    pub fn create_cidr_block(entry: &str) -> Result<CidrBlock, String> {
        let mut ip_address = IPAddress::default();
        let mut prefix_length_in_bits = 0;
        if !parse_cidr_block(entry, &mut ip_address, &mut prefix_length_in_bits) {
            return Err("Failed parsing CIDR".to_string());
        }
        Ok((ip_address, prefix_length_in_bits))
    }
}

/// The conditions that are in a [`URLMatcherConditionSet`].
pub type Conditions = BTreeSet<URLMatcherCondition>;

/// The query conditions that are in a [`URLMatcherConditionSet`].
pub type QueryConditions = BTreeSet<URLQueryElementMatcherCondition>;

/// A list of condition sets, as `URLMatcherConditionSet::Vector`.
pub type URLMatcherConditionSetVector = Vec<Rc<URLMatcherConditionSet>>;

/// A set of conditions that all need to match on a given URL, for the URL to
/// be a match.
#[derive(Debug)]
pub struct URLMatcherConditionSet {
    id: usize,
    conditions: Conditions,
    query_conditions: QueryConditions,
    scheme_filter: Option<URLMatcherSchemeFilter>,
    port_filter: Option<URLMatcherPortFilter>,
    cidr_block_filter: Option<URLMatcherCidrBlockFilter>,
}

impl URLMatcherConditionSet {
    /// `URLMatcherConditionSet(id, conditions)`: matches if all conditions are
    /// fulfilled.
    pub fn new(id: usize, conditions: Conditions) -> Self {
        Self {
            id,
            conditions,
            query_conditions: QueryConditions::new(),
            scheme_filter: None,
            port_filter: None,
            cidr_block_filter: None,
        }
    }

    /// Matches if all conditions, and the scheme, port and CIDR block filters
    /// that are present, are fulfilled.
    pub fn with_filters(
        id: usize,
        conditions: Conditions,
        scheme_filter: Option<URLMatcherSchemeFilter>,
        port_filter: Option<URLMatcherPortFilter>,
        cidr_block_filter: Option<URLMatcherCidrBlockFilter>,
    ) -> Self {
        Self {
            id,
            conditions,
            query_conditions: QueryConditions::new(),
            scheme_filter,
            port_filter,
            cidr_block_filter,
        }
    }

    /// Matches if all conditions, all query conditions, and the scheme and port
    /// filters that are present, are fulfilled.
    pub fn with_query_conditions(
        id: usize,
        conditions: Conditions,
        query_conditions: QueryConditions,
        scheme_filter: Option<URLMatcherSchemeFilter>,
        port_filter: Option<URLMatcherPortFilter>,
    ) -> Self {
        Self {
            id,
            conditions,
            query_conditions,
            scheme_filter,
            port_filter,
            cidr_block_filter: None,
        }
    }

    pub fn id(&self) -> usize {
        self.id
    }

    pub fn conditions(&self) -> &Conditions {
        &self.conditions
    }

    pub fn query_conditions(&self) -> &QueryConditions {
        &self.query_conditions
    }

    /// `IsMatch(matching_patterns, url)`.
    pub fn is_match<D: UrlFunctions>(
        &self,
        deps: &D,
        matching_patterns: &BTreeSet<usize>,
        url: &GURL,
    ) -> bool {
        self.is_match_with_component_searches(deps, matching_patterns, url, &[])
    }

    /// `IsMatch(matching_patterns, url, url_for_component_searches)`.
    pub fn is_match_with_component_searches<D: UrlFunctions>(
        &self,
        deps: &D,
        matching_patterns: &BTreeSet<usize>,
        url: &GURL,
        url_for_component_searches: &[u8],
    ) -> bool {
        if self
            .conditions
            .iter()
            .any(|condition| !condition.is_match(matching_patterns, url))
        {
            return false;
        }
        if let Some(filter) = &self.scheme_filter {
            if !filter.is_match(url) {
                return false;
            }
        }
        if let Some(filter) = &self.port_filter {
            if !filter.is_match(deps, url) {
                return false;
            }
        }
        if let Some(filter) = &self.cidr_block_filter {
            if !filter.is_match(deps, url) {
                return false;
            }
        }
        if self.query_conditions.is_empty() {
            return true;
        }
        // The loop is run twice, as in C++. If a query element is not found,
        // there is no need to check the values.
        if self
            .query_conditions
            .iter()
            .any(|query| !matching_patterns.contains(&query.string_pattern.id()))
        {
            return false;
        }
        self.query_conditions
            .iter()
            .all(|query| query.is_match(url_for_component_searches))
    }
}

/// Allows matching one URL against a large set of
/// [`URLMatcherConditionSet`]s at the same time.
///
/// `F` is the regex engine that the caller supplies.
#[derive(Default)]
pub struct URLMatcher<F: FilteredRe2> {
    condition_factory: URLMatcherConditionFactory,
    // Maps the ID of a condition set to the condition set.
    url_matcher_condition_sets: BTreeMap<usize, Rc<URLMatcherConditionSet>>,
    // Maps a pattern ID to the IDs of the condition sets that must be tested
    // when the pattern matches.
    substring_match_triggers: BTreeMap<usize, BTreeSet<usize>>,
    // `None` until the first update, as the C++ null pointer is.
    full_url_matcher: Option<SubstringSetMatcher>,
    url_component_matcher: Option<SubstringSetMatcher>,
    regex_set_matcher: RegexSetMatcher<F>,
    origin_and_path_regex_set_matcher: RegexSetMatcher<F>,
}

impl<F: FilteredRe2> URLMatcher<F> {
    /// `URLMatcher()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds condition sets. Each set must have a unique ID. This is expensive,
    /// since it recalculates everything, so add many sets at once.
    ///
    /// # Panics
    ///
    /// Panics if a substring matcher cannot be built, which is the CHECK in the
    /// C++ code.
    pub fn add_condition_sets(&mut self, condition_sets: &[Rc<URLMatcherConditionSet>]) {
        if condition_sets.is_empty() {
            return;
        }
        for condition_set in condition_sets {
            debug_assert!(!self
                .url_matcher_condition_sets
                .contains_key(&condition_set.id()));
            self.url_matcher_condition_sets
                .insert(condition_set.id(), Rc::clone(condition_set));
        }
        self.update_internal_datastructures();
    }

    /// Removes the condition sets with these IDs. All of them must be
    /// registered. Call it with large batches.
    ///
    /// # Panics
    ///
    /// Panics if a substring matcher cannot be built.
    pub fn remove_condition_sets(&mut self, condition_set_ids: &[usize]) {
        if condition_set_ids.is_empty() {
            return;
        }
        for id in condition_set_ids {
            debug_assert!(self.url_matcher_condition_sets.contains_key(id));
            self.url_matcher_condition_sets.remove(id);
        }
        self.update_internal_datastructures();
    }

    /// Removes all unused patterns from the condition factory.
    pub fn clear_unused_condition_sets(&mut self) {
        self.update_condition_factory();
    }

    /// Returns the IDs of all condition sets that match `url`.
    ///
    /// # Panics
    ///
    /// Panics if a substring matcher cannot be used. This does not happen.
    pub fn match_url<D: UrlFunctions>(&self, deps: &D, url: &GURL) -> BTreeSet<usize> {
        // Find all IDs of patterns that match `url`. See the factory for the
        // canonical forms, and for the full and component searches.
        let mut matches = BTreeSet::new();
        if let Some(matcher) = non_empty(&self.full_url_matcher) {
            let text = self
                .condition_factory
                .canonicalize_url_for_full_searches(deps, url);
            matches.extend(matcher.find_matches(&text));
        }
        let mut url_for_component_searches = Vec::new();
        if let Some(matcher) = non_empty(&self.url_component_matcher) {
            url_for_component_searches = self
                .condition_factory
                .canonicalize_url_for_component_searches(deps, url);
            matches.extend(matcher.find_matches(&url_for_component_searches));
        }
        if !self.regex_set_matcher.is_empty() {
            let text = self
                .condition_factory
                .canonicalize_url_for_regex_searches(deps, url);
            self.regex_set_matcher.match_text(&text, &mut matches);
        }
        if !self.origin_and_path_regex_set_matcher.is_empty() {
            let text = self
                .condition_factory
                .canonicalize_url_for_origin_and_path_regex_searches(deps, url);
            self.origin_and_path_regex_set_matcher
                .match_text(&text, &mut matches);
        }

        // A condition set matches if all its conditions are fulfilled. Each
        // set has one trigger pattern, so each set is tested once.
        let mut result = BTreeSet::new();
        for pattern_id in &matches {
            let Some(condition_set_ids) = self.substring_match_triggers.get(pattern_id) else {
                // Not every substring match is a trigger.
                continue;
            };
            for condition_set_id in condition_set_ids {
                let Some(condition_set) = self.url_matcher_condition_sets.get(condition_set_id)
                else {
                    continue;
                };
                if condition_set.is_match_with_component_searches(
                    deps,
                    &matches,
                    url,
                    &url_for_component_searches,
                ) {
                    result.insert(*condition_set_id);
                }
            }
        }
        result
    }

    /// Returns the condition factory that creates the conditions of this
    /// matcher.
    pub fn condition_factory(&mut self) -> &mut URLMatcherConditionFactory {
        &mut self.condition_factory
    }

    /// Returns whether this object retains no allocated data. Only for
    /// debugging.
    pub fn is_empty(&self) -> bool {
        self.condition_factory.is_empty()
            && self.url_matcher_condition_sets.is_empty()
            && self.substring_match_triggers.is_empty()
            && non_empty(&self.full_url_matcher).is_none()
            && non_empty(&self.url_component_matcher).is_none()
            && self.regex_set_matcher.is_empty()
            && self.origin_and_path_regex_set_matcher.is_empty()
    }

    // Rebuilds the substring matcher for the full URL conditions, or for the
    // URL component conditions.
    //
    // # Panics
    //
    // Panics if the matcher cannot be built, which is the CHECK in C++.
    fn update_substring_set_matcher(&mut self, full_url_conditions: bool) {
        // Each pattern is kept once, by its ID. Each pattern is a singleton.
        let mut new_patterns: BTreeMap<usize, Rc<MatcherStringPattern>> = BTreeMap::new();
        for condition_set in self.url_matcher_condition_sets.values() {
            for condition in condition_set.conditions() {
                // Regex conditions are updated in the regex matcher.
                if !condition.is_regex_condition()
                    && !condition.is_origin_and_path_regex_condition()
                    && full_url_conditions == condition.is_full_url_condition()
                {
                    if let Some(pattern) = condition.string_pattern() {
                        new_patterns.insert(pattern.id(), Rc::clone(pattern));
                    }
                }
            }
            if full_url_conditions {
                continue;
            }
            for query_condition in condition_set.query_conditions() {
                let pattern = query_condition.string_pattern();
                new_patterns.insert(pattern.id(), Rc::clone(pattern));
            }
        }
        let patterns: Vec<MatcherStringPattern> = new_patterns
            .values()
            .map(|pattern| MatcherStringPattern::clone(pattern))
            .collect();
        let matcher = match SubstringSetMatcher::build(&patterns) {
            Ok(matcher) => matcher,
            Err(error) => panic!("CHECK failed: building the URL matcher: {error}"),
        };
        if full_url_conditions {
            self.full_url_matcher = Some(matcher);
        } else {
            self.url_component_matcher = Some(matcher);
        }
    }

    // Starts over with all regex patterns. The filter cannot be updated
    // incrementally.
    fn update_regex_set_matcher(&mut self) {
        let mut new_patterns = Vec::new();
        let mut new_origin_and_path_patterns = Vec::new();
        for condition_set in self.url_matcher_condition_sets.values() {
            for condition in condition_set.conditions() {
                if let Some(pattern) = condition.string_pattern() {
                    if condition.is_regex_condition() {
                        new_patterns.push(Rc::clone(pattern));
                    } else if condition.is_origin_and_path_regex_condition() {
                        new_origin_and_path_patterns.push(Rc::clone(pattern));
                    }
                }
            }
        }
        self.regex_set_matcher.clear_patterns();
        self.regex_set_matcher.add_patterns(&new_patterns);
        self.origin_and_path_regex_set_matcher.clear_patterns();
        self.origin_and_path_regex_set_matcher
            .add_patterns(&new_origin_and_path_patterns);
    }

    // Chooses, for each condition set, the trigger: the pattern that occurs
    // least often among its conditions. A match of the trigger means that the
    // other conditions of the set are tested.
    fn update_triggers(&mut self) {
        // Count how often each pattern occurs in all sets.
        let mut substring_pattern_frequencies: BTreeMap<usize, usize> = BTreeMap::new();
        for condition_set in self.url_matcher_condition_sets.values() {
            for condition in condition_set.conditions() {
                if let Some(pattern) = condition.string_pattern() {
                    *substring_pattern_frequencies
                        .entry(pattern.id())
                        .or_default() += 1;
                }
            }
            for query_condition in condition_set.query_conditions() {
                let pattern = query_condition.string_pattern();
                *substring_pattern_frequencies
                    .entry(pattern.id())
                    .or_default() += 1;
            }
        }
        let frequency = |id: usize| substring_pattern_frequencies.get(&id).copied().unwrap_or(0);

        self.substring_match_triggers.clear();
        for condition_set in self.url_matcher_condition_sets.values() {
            // A set without conditions has no trigger, so it never matches. This
            // is as in C++, even when it has query conditions.
            let mut conditions = condition_set.conditions().iter();
            let Some(first) = conditions.next() else {
                continue;
            };
            let mut trigger = first.string_pattern().map_or(0, |pattern| pattern.id());
            for condition in conditions {
                let current = condition.string_pattern().map_or(0, |pattern| pattern.id());
                if frequency(trigger) > frequency(current) {
                    trigger = current;
                }
            }
            for query_condition in condition_set.query_conditions() {
                let current = query_condition.string_pattern().id();
                if frequency(trigger) > frequency(current) {
                    trigger = current;
                }
            }
            self.substring_match_triggers
                .entry(trigger)
                .or_default()
                .insert(condition_set.id());
        }
    }

    // Forgets the patterns that no condition set uses.
    fn update_condition_factory(&mut self) {
        let mut used_patterns = BTreeSet::new();
        for condition_set in self.url_matcher_condition_sets.values() {
            for condition in condition_set.conditions() {
                if let Some(pattern) = condition.string_pattern() {
                    used_patterns.insert(pattern.id());
                }
            }
            for query_condition in condition_set.query_conditions() {
                used_patterns.insert(query_condition.string_pattern().id());
            }
        }
        self.condition_factory
            .forget_unused_patterns(&used_patterns);
    }

    fn update_internal_datastructures(&mut self) {
        self.update_substring_set_matcher(false);
        self.update_substring_set_matcher(true);
        self.update_regex_set_matcher();
        self.update_triggers();
        self.update_condition_factory();
    }
}

// Whether `criterion` is a regular expression for the regex matcher.
fn is_regex_criterion(criterion: Criterion) -> bool {
    criterion == Criterion::UrlMatches
}

// Whether `criterion` is a regular expression for the origin and path.
fn is_origin_and_path_regex_criterion(criterion: Criterion) -> bool {
    criterion == Criterion::OriginAndPathMatches
}

// Returns the matcher if it holds patterns. The negation of `IsMatcherEmpty`
// in C++.
fn non_empty(matcher: &Option<SubstringSetMatcher>) -> Option<&SubstringSetMatcher> {
    matcher.as_ref().filter(|matcher| !matcher.is_empty())
}

// Concatenates byte strings.
fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

// The marker that starts a query component, as `kQuerySeparator` is
// replaced in the query.
fn starts_with_question(text: &[u8]) -> bool {
    text.first() == Some(&b'?')
}

// Removes one leading `?`, if there is one.
fn strip_question(text: &[u8]) -> &[u8] {
    text.strip_prefix(b"?").unwrap_or(text)
}

// `std::string::find(needle, start)`. An empty needle is found at `start`, if
// `start` is inside the haystack or at its end.
fn find(haystack: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if start > haystack.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(start);
    }
    let tail = haystack.get(start..)?;
    tail.windows(needle.len())
        .position(|window| window == needle)
        .map(|position| position + start)
}

// `std::string::rfind(needle)`.
fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(haystack.len());
    }
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

// Whether `haystack.substr(pos, len)` equals `value`. A position past the end
// is not equal here. C++ throws `std::out_of_range` in that case, which the
// callers do not reach.
fn compare_at(haystack: &[u8], pos: usize, len: usize, value: &[u8]) -> bool {
    let Some(tail) = haystack.get(pos..) else {
        return false;
    };
    tail.get(..len.min(tail.len()))
        .is_some_and(|substring| substring == value)
}

// `CanonicalizeHostSuffix`: removes trailing dots, then adds exactly one. The
// forms "host", "host." and "host.." are the same.
fn canonicalize_host_suffix(suffix: &[u8]) -> Vec<u8> {
    match suffix.iter().rposition(|&byte| byte != b'.') {
        None => b".".to_vec(),
        Some(last) => {
            let mut out = suffix.get(..=last).unwrap_or_default().to_vec();
            out.push(b'.');
            out
        }
    }
}

// `CanonicalizeHostPrefix`: adds a leading dot unless there is one.
fn canonicalize_host_prefix(prefix: &[u8]) -> Vec<u8> {
    match prefix.first() {
        None => b".".to_vec(),
        Some(b'.') => prefix.to_vec(),
        Some(_) => cat(&[b".", prefix]),
    }
}

// `CanonicalizeHostname`: a leading and a trailing dot.
fn canonicalize_hostname(hostname: &[u8]) -> Vec<u8> {
    canonicalize_host_prefix(&canonicalize_host_suffix(hostname))
}

// `CanonicalizeQuery`: replaces each `&` with the delimiter, and adds the
// delimiter at the beginning and/or the end when asked to.
fn canonicalize_query(query: &[u8], prepend: bool, append: bool) -> Vec<u8> {
    let mut out: Vec<u8> = query
        .iter()
        .map(|&byte| {
            if byte == QUERY_SEPARATOR {
                QUERY_COMPONENT_DELIMITER
            } else {
                byte
            }
        })
        .collect();
    if prepend {
        out.insert(0, QUERY_COMPONENT_DELIMITER);
    }
    if append {
        out.push(QUERY_COMPONENT_DELIMITER);
    }
    out
}

// Clears the port of `url` if it is the default port of its scheme. The C++
// compares the port with the default of the scheme, which is what is done here.
fn clear_implicit_port<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    replacements: &mut Replacements<'_, u8>,
) {
    if url.has_port() {
        let scheme = url.get_scheme();
        if deps.default_port_for_scheme(scheme.as_slice()) == url.effective_int_port(deps) {
            replacements.clear_port();
        }
    }
}

// `CanonicalizeURLForRegexSearchesHelper`.
fn canonicalize_for_regex_searches_helper<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    clear_query: bool,
) -> Vec<u8> {
    let mut replacements = Replacements::default();
    replacements.clear_password();
    replacements.clear_username();
    replacements.clear_ref();
    if clear_query {
        replacements.clear_query();
    }
    clear_implicit_port(deps, url, &mut replacements);
    url.replace_components(deps, &replacements).spec().to_vec()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use url_parse_s1::Url;

    use super::*;

    // The regex engine for tests that have no regex. A regex pattern is never
    // added to it, so `add` must not be reached.
    #[derive(Default)]
    struct NoRegexEngine;

    impl FilteredRe2 for NoRegexEngine {
        fn add(&mut self, _pattern: &[u8]) -> Option<usize> {
            panic!("the test engine has no regex support");
        }

        fn compile(&mut self) -> Vec<Vec<u8>> {
            Vec::new()
        }

        fn all_matches(&self, _text: &[u8], _atoms: &[usize]) -> Vec<usize> {
            Vec::new()
        }
    }

    // A regex engine for patterns that have no regex operator. Each pattern is
    // a literal string that matches case-sensitively, and the atoms are the
    // lowercase literals, as the prefilter needs. A pattern with an operator is
    // rejected, as an unparseable regex is.
    #[derive(Default)]
    struct LiteralEngine {
        literals: Vec<Vec<u8>>,
        atoms: Vec<Vec<u8>>,
    }

    impl FilteredRe2 for LiteralEngine {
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
                    atom_found
                        && (literal.is_empty()
                            || text.windows(literal.len()).any(|w| w == &literal[..]))
                })
                .map(|(id, _)| id)
                .collect()
        }
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn pattern(text: &str, id: usize) -> Rc<MatcherStringPattern> {
        Rc::new(MatcherStringPattern::new(text, id))
    }

    fn condition(criterion: Criterion, pattern: &Rc<MatcherStringPattern>) -> URLMatcherCondition {
        URLMatcherCondition::new(criterion, Some(Rc::clone(pattern)))
    }

    // `text.find(pattern) != npos` for a pattern of a condition.
    fn matches(condition: &URLMatcherCondition, text: &[u8]) -> bool {
        let Some(pattern) = condition.string_pattern() else {
            return false;
        };
        let needle = pattern.pattern();
        needle.is_empty() || text.windows(needle.len()).any(|window| window == needle)
    }

    //
    // URLMatcherCondition
    //

    #[test]
    fn url_matcher_condition_constructors() {
        let pattern = pattern("example.com", 1);
        let m1 = condition(Criterion::HostSuffix, &pattern);
        assert_eq!(m1.criterion(), Criterion::HostSuffix);
        assert!(Rc::ptr_eq(m1.string_pattern().unwrap(), &pattern));

        let m2 = m1.clone();
        assert_eq!(m2.criterion(), Criterion::HostSuffix);
        assert!(Rc::ptr_eq(m2.string_pattern().unwrap(), &pattern));

        let m3 = URLMatcherCondition::default();
        assert_eq!(m3.criterion(), Criterion::HostPrefix);
        assert!(m3.string_pattern().is_none());
    }

    #[test]
    fn url_matcher_scheme_filter_test_matching() {
        let filter1 = URLMatcherSchemeFilter::new(b"https");
        let filter2 =
            URLMatcherSchemeFilter::with_filters(vec![b"http".to_vec(), b"https".to_vec()]);
        let matching_url = url("https://www.foobar.com");
        let non_matching_url = url("http://www.foobar.com");

        assert!(filter1.is_match(&matching_url));
        assert!(!filter1.is_match(&non_matching_url));
        assert!(filter2.is_match(&matching_url));
        assert!(filter2.is_match(&non_matching_url));
    }

    #[test]
    fn url_matcher_port_filter_test_matching() {
        let deps = Url::default();
        let filter = URLMatcherPortFilter::new(vec![
            URLMatcherPortFilter::create_range(80, 90),
            URLMatcherPortFilter::create_port_range(8080),
        ]);

        assert!(filter.is_match(&deps, &url("http://www.example.com")));
        assert!(filter.is_match(&deps, &url("http://www.example.com:80")));
        assert!(filter.is_match(&deps, &url("http://www.example.com:81")));
        assert!(filter.is_match(&deps, &url("http://www.example.com:90")));
        assert!(filter.is_match(&deps, &url("http://www.example.com:8080")));
        assert!(!filter.is_match(&deps, &url("http://www.example.com:79")));
        assert!(!filter.is_match(&deps, &url("http://www.example.com:91")));
        assert!(!filter.is_match(&deps, &url("https://www.example.com")));
    }

    fn create_and_add_cidr_block(cidr_block: &str, blocks: &mut Vec<CidrBlock>) {
        let block = URLMatcherCidrBlockFilter::create_cidr_block(cidr_block);
        assert!(block.is_ok());
        blocks.push(block.expect("the CIDR block parses"));
    }

    #[test]
    fn url_matcher_cidr_blocks_filter_test_matching_ipv4() {
        let deps = Url::default();
        let mut blocks = Vec::new();
        // 127.0.0.1/10 is equal to 127.0.0.1-127.63.255.255.
        create_and_add_cidr_block("127.0.0.1/10", &mut blocks);
        // 129.0.0.1/32 is equal to 129.0.0.1.
        create_and_add_cidr_block("129.0.0.1/32", &mut blocks);
        assert_eq!(blocks.len(), 2);
        let filter = URLMatcherCidrBlockFilter::new(blocks);

        assert!(filter.is_match(&deps, &url("http://129.0.0.1/test.html")));
        assert!(filter.is_match(&deps, &url("http://129.0.0.1:80/test.html")));
        assert!(filter.is_match(&deps, &url("http://127.0.0.1:81/test.html")));
        assert!(filter.is_match(&deps, &url("http://127.63.255.255:90/test.html")));
        assert!(filter.is_match(&deps, &url("http://127.63.0.255/test.html")));
        assert!(!filter.is_match(&deps, &url("http://129.0.0.2:79/test.html")));
        assert!(!filter.is_match(&deps, &url("http://127.64.255.255:91/test.html")));
        assert!(!filter.is_match(&deps, &url("http://127.64.255.255/test.html")));
        // An IPv4 mapped IPv6 literal matches an IPv4 CIDR rule.
        assert!(filter.is_match(&deps, &url("http://[::ffff:127.63.0.255]/test.html")));
    }

    #[test]
    fn url_matcher_cidr_blocks_filter_test_matching_ipv6() {
        let deps = Url::default();
        let mut blocks = Vec::new();
        create_and_add_cidr_block("a:b:c:d::/48", &mut blocks);
        // This is the IPv4 mapped equivalent to 192.168.1.1/16.
        create_and_add_cidr_block("::ffff:192.168.1.1/112", &mut blocks);
        assert_eq!(blocks.len(), 2);
        let filter = URLMatcherCidrBlockFilter::new(blocks);

        assert!(filter.is_match(&deps, &url("http://[A:b:C:9::]/test.html")));
        assert!(!filter.is_match(&deps, &url("http://foobar.com/test.html")));
        assert!(!filter.is_match(&deps, &url("http://192.169.1.1/test.html")));
        // An IPv4 literal matches an IPv4 mapped IPv6 CIDR rule.
        assert!(filter.is_match(&deps, &url("http://[::ffff:192.168.1.3]/test.html")));
        assert!(filter.is_match(&deps, &url("http://192.168.11.11/test.html")));
        assert!(!filter.is_match(&deps, &url("http://10.10.1.1/test.html")));

        // An IP range close to IPv4 mapped does not match.
        let mut blocks = Vec::new();
        create_and_add_cidr_block("::fffe:192.168.1.1/112", &mut blocks);
        assert_eq!(blocks.len(), 1);
        let close_filter = URLMatcherCidrBlockFilter::new(blocks);
        assert!(close_filter.is_match(&deps, &url("http://[::fffe:192.168.1.3]/test.html")));
        assert!(!close_filter.is_match(&deps, &url("http://[::ffff:192.168.1.3]/test.html")));
        assert!(!close_filter.is_match(&deps, &url("http://192.168.11.11/test.html")));
        assert!(!close_filter.is_match(&deps, &url("http://10.10.1.1/test.html")));
    }

    #[test]
    fn url_matcher_condition_is_full_url_condition() {
        let pattern = pattern("example.com", 1);
        assert!(!condition(Criterion::HostSuffix, &pattern).is_full_url_condition());
        assert!(condition(Criterion::HostContains, &pattern).is_full_url_condition());
        assert!(condition(Criterion::PathContains, &pattern).is_full_url_condition());
        assert!(condition(Criterion::QueryContains, &pattern).is_full_url_condition());
        assert!(condition(Criterion::UrlPrefix, &pattern).is_full_url_condition());
        assert!(condition(Criterion::UrlSuffix, &pattern).is_full_url_condition());
        assert!(condition(Criterion::UrlContains, &pattern).is_full_url_condition());
        assert!(condition(Criterion::UrlEquals, &pattern).is_full_url_condition());
    }

    #[test]
    fn url_matcher_condition_is_match() {
        let url1 = url("http://www.example.com/www.foobar.com/index.html");
        let url2 = url("http://www.foobar.com/example.com/index.html");
        let pattern = pattern("example.com", 1);
        let m1 = condition(Criterion::HostSuffix, &pattern);

        let mut matching_patterns = BTreeSet::new();
        // The matcher did not report m1 as a match.
        matching_patterns.insert(0);
        assert!(!m1.is_match(&matching_patterns, &url1));
        // The matcher reported m1 as a match.
        matching_patterns.insert(1);
        assert!(m1.is_match(&matching_patterns, &url1));

        // HOST_CONTAINS needs a check that the match is in the host.
        let m2 = condition(Criterion::HostContains, &pattern);
        assert!(m2.is_match(&matching_patterns, &url1));
        assert!(!m2.is_match(&matching_patterns, &url2));
    }

    #[test]
    fn url_matcher_condition_comparison() {
        let p1 = pattern("foobar.com", 1);
        let p2 = pattern("foobar.com", 2);
        let none = URLMatcherCondition::new(Criterion::HostPrefix, None);

        let smaller = [
            (
                condition(Criterion::HostPrefix, &p1),
                condition(Criterion::HostSuffix, &p1),
            ),
            (
                condition(Criterion::HostPrefix, &p1),
                condition(Criterion::HostPrefix, &p2),
            ),
            (none.clone(), condition(Criterion::HostPrefix, &p2)),
            (
                condition(Criterion::HostPrefix, &p1),
                URLMatcherCondition::new(Criterion::HostSuffix, None),
            ),
        ];
        for (i, (lhs, rhs)) in smaller.iter().enumerate() {
            assert!(lhs < rhs, "test {i} of smaller failed");
            assert!(!(rhs < lhs), "test {i} of smaller failed");
        }

        let equal = [
            (
                condition(Criterion::HostPrefix, &p1),
                condition(Criterion::HostPrefix, &p1),
            ),
            (none.clone(), none),
        ];
        for (i, (lhs, rhs)) in equal.iter().enumerate() {
            assert!(!(lhs < rhs), "test {i} of equal failed");
            assert!(!(rhs < lhs), "test {i} of equal failed");
        }
    }

    //
    // URLMatcherConditionFactory
    //

    #[test]
    fn factory_gurl_character_set() {
        // GURL guarantees that the host, path, query and ref are ASCII-7.
        let gurl = url("http://www.föö.com/föö?föö#föö");
        assert!(gurl.get_host().is_ascii());
        assert!(gurl.get_path().is_ascii());
        assert!(gurl.get_query().is_ascii());
        assert!(gurl.get_ref().is_ascii());
    }

    #[test]
    fn factory_criteria() {
        let mut factory = URLMatcherConditionFactory::new();
        assert_eq!(
            factory.create_host_prefix_condition(b"foo").criterion(),
            Criterion::HostPrefix
        );
        assert_eq!(
            factory.create_host_suffix_condition(b"foo").criterion(),
            Criterion::HostSuffix
        );
        assert_eq!(
            factory.create_host_contains_condition(b"foo").criterion(),
            Criterion::HostContains
        );
        assert_eq!(
            factory.create_host_equals_condition(b"foo").criterion(),
            Criterion::HostEquals
        );
        assert_eq!(
            factory.create_path_prefix_condition(b"foo").criterion(),
            Criterion::PathPrefix
        );
        assert_eq!(
            factory.create_path_suffix_condition(b"foo").criterion(),
            Criterion::PathSuffix
        );
        assert_eq!(
            factory.create_path_contains_condition(b"foo").criterion(),
            Criterion::PathContains
        );
        assert_eq!(
            factory.create_path_equals_condition(b"foo").criterion(),
            Criterion::PathEquals
        );
        assert_eq!(
            factory.create_query_prefix_condition(b"foo").criterion(),
            Criterion::QueryPrefix
        );
        assert_eq!(
            factory.create_query_suffix_condition(b"foo").criterion(),
            Criterion::QuerySuffix
        );
        assert_eq!(
            factory.create_query_contains_condition(b"foo").criterion(),
            Criterion::QueryContains
        );
        assert_eq!(
            factory.create_query_equals_condition(b"foo").criterion(),
            Criterion::QueryEquals
        );
        assert_eq!(
            factory
                .create_host_suffix_path_prefix_condition(b"foo", b"bar")
                .criterion(),
            Criterion::HostSuffixPathPrefix
        );
        assert_eq!(
            factory
                .create_host_equals_path_prefix_condition(b"foo", b"bar")
                .criterion(),
            Criterion::HostEqualsPathPrefix
        );
        assert_eq!(
            factory.create_url_prefix_condition(b"foo").criterion(),
            Criterion::UrlPrefix
        );
        assert_eq!(
            factory.create_url_suffix_condition(b"foo").criterion(),
            Criterion::UrlSuffix
        );
        assert_eq!(
            factory.create_url_contains_condition(b"foo").criterion(),
            Criterion::UrlContains
        );
        assert_eq!(
            factory.create_url_equals_condition(b"foo").criterion(),
            Criterion::UrlEquals
        );
        assert_eq!(
            factory.create_url_matches_condition(b"foo").criterion(),
            Criterion::UrlMatches
        );
    }

    #[test]
    fn factory_singleton_property() {
        let mut factory = URLMatcherConditionFactory::new();
        let c1 = factory.create_host_equals_condition(b"www.google.com");
        let c2 = factory.create_host_equals_condition(b"www.google.com");
        assert_eq!(c1.criterion(), c2.criterion());
        assert!(Rc::ptr_eq(
            c1.string_pattern().unwrap(),
            c2.string_pattern().unwrap()
        ));

        let c3 = factory.create_host_equals_condition(b"www.google.de");
        assert_eq!(c2.criterion(), c3.criterion());
        assert!(!Rc::ptr_eq(
            c2.string_pattern().unwrap(),
            c3.string_pattern().unwrap()
        ));
        assert_ne!(
            c2.string_pattern().unwrap().id(),
            c3.string_pattern().unwrap().id()
        );
        assert_ne!(
            c2.string_pattern().unwrap().pattern(),
            c3.string_pattern().unwrap().pattern()
        );

        let c4 = factory.create_url_matches_condition(b"www.google.com");
        let c5 = factory.create_url_contains_condition(b"www.google.com");
        // Regex patterns and substring patterns do not share IDs.
        assert_eq!(
            c5.string_pattern().unwrap().pattern(),
            c4.string_pattern().unwrap().pattern()
        );
        assert!(!Rc::ptr_eq(
            c5.string_pattern().unwrap(),
            c4.string_pattern().unwrap()
        ));
        assert_ne!(
            c5.string_pattern().unwrap().id(),
            c4.string_pattern().unwrap().id()
        );

        // All singletons are freed by ForgetUnusedPatterns.
        let old_id_1 = c1.string_pattern().unwrap().id();
        let old_id_4 = c4.string_pattern().unwrap().id();
        factory.forget_unused_patterns(&BTreeSet::new());
        assert!(factory.is_empty());

        let c6 = factory.create_host_equals_condition(b"www.google.com");
        assert_ne!(old_id_1, c6.string_pattern().unwrap().id());
        let c7 = factory.create_url_matches_condition(b"www.google.com");
        assert_ne!(old_id_4, c7.string_pattern().unwrap().id());
    }

    #[test]
    fn factory_component_searches() {
        let deps = Url::default();
        let mut factory = URLMatcherConditionFactory::new();
        let gurl1 = url(
            "https://www.google.com:1234/webhp?sourceid=chrome-instant&ie=UTF-8\
             &ion=1#hl=en&output=search&sclient=psy-ab&q=chrome%20is%20awesome",
        );
        let text = factory.canonicalize_url_for_component_searches(&deps, &gurl1);
        let gurl2 = url("https://www.google.com.:1234/webhp?sourceid=chrome-instant\
             &ie=UTF-8&ion=1#hl=en&output=search&sclient=psy-ab\
             &q=chrome%20is%20awesome");
        let text2 = factory.canonicalize_url_for_component_searches(&deps, &gurl2);
        let gurl3 = url(
            "https://www.google.com..:1234/webhp?sourceid=chrome-instant\
             &ie=UTF-8&ion=1#hl=en&output=search&sclient=psy-ab\
             &q=chrome%20is%20awesome",
        );
        let text3 = factory.canonicalize_url_for_component_searches(&deps, &gurl3);

        // Host component.
        assert!(matches(&factory.create_host_prefix_condition(b""), &text));
        assert!(matches(
            &factory.create_host_prefix_condition(b"www.goog"),
            &text
        ));
        assert!(matches(
            &factory.create_host_prefix_condition(b"www.google.com"),
            &text
        ));
        assert!(matches(
            &factory.create_host_prefix_condition(b".www.google.com"),
            &text
        ));
        assert!(!matches(
            &factory.create_host_prefix_condition(b"google.com"),
            &text
        ));
        assert!(!matches(
            &factory.create_host_prefix_condition(b"www.google.com/"),
            &text
        ));
        assert!(!matches(
            &factory.create_host_prefix_condition(b"webhp"),
            &text
        ));

        assert!(matches(&factory.create_host_suffix_condition(b""), &text));
        assert!(matches(&factory.create_host_suffix_condition(b""), &text2));
        assert!(matches(&factory.create_host_suffix_condition(b""), &text3));
        assert!(matches(
            &factory.create_host_suffix_condition(b"com"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b"com"),
            &text2
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b"com"),
            &text3
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".com"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".com"),
            &text3
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b"www.google.com"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b"www.google.com"),
            &text3
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com"),
            &text2
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com"),
            &text3
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com."),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com."),
            &text3
        ));
        // Suffix patterns with several trailing dots are canonicalized to one.
        assert!(matches(
            &factory.create_host_suffix_condition(b"www.google.com.."),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b"www.google.com.."),
            &text2
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b"www.google.com.."),
            &text3
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com.."),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com.."),
            &text2
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com.."),
            &text3
        ));
        assert!(matches(
            &factory.create_host_suffix_condition(b".www.google.com..."),
            &text
        ));
        assert!(!matches(
            &factory.create_host_suffix_condition(b"www"),
            &text
        ));
        assert!(!matches(
            &factory.create_host_suffix_condition(b"www.google.com/"),
            &text
        ));
        assert!(!matches(
            &factory.create_host_suffix_condition(b"webhp"),
            &text
        ));

        assert!(!matches(&factory.create_host_equals_condition(b""), &text));
        assert!(!matches(&factory.create_host_equals_condition(b""), &text3));
        assert!(!matches(
            &factory.create_host_equals_condition(b"www"),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b"www.google.com"),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b"www.google.com"),
            &text2
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b"www.google.com"),
            &text3
        ));
        assert!(!matches(
            &factory.create_host_equals_condition(b"www.google.com/"),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b".www.google.com."),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b".www.google.com."),
            &text2
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b".www.google.com."),
            &text3
        ));
        // Equals patterns with several trailing dots are canonicalized to one.
        assert!(matches(
            &factory.create_host_equals_condition(b"www.google.com.."),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b"www.google.com.."),
            &text2
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b"www.google.com.."),
            &text3
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b".www.google.com.."),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b".www.google.com.."),
            &text2
        ));
        assert!(matches(
            &factory.create_host_equals_condition(b".www.google.com.."),
            &text3
        ));

        // Path component.
        assert!(matches(&factory.create_path_prefix_condition(b""), &text));
        assert!(matches(
            &factory.create_path_prefix_condition(b"/web"),
            &text
        ));
        assert!(matches(
            &factory.create_path_prefix_condition(b"/webhp"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_prefix_condition(b"webhp"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_prefix_condition(b"/webhp?"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_prefix_condition(b"?sourceid"),
            &text
        ));

        assert!(matches(&factory.create_path_suffix_condition(b""), &text));
        assert!(matches(
            &factory.create_path_suffix_condition(b"webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_path_suffix_condition(b"/webhp"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_suffix_condition(b"/web"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_suffix_condition(b"/webhp?"),
            &text
        ));

        assert!(matches(
            &factory.create_path_equals_condition(b"/webhp"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_equals_condition(b"webhp"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_equals_condition(b"/webhp?"),
            &text
        ));
        assert!(!matches(
            &factory.create_path_equals_condition(b"www.google.com"),
            &text
        ));

        // Query component.
        assert!(matches(&factory.create_query_prefix_condition(b""), &text));
        assert!(matches(
            &factory.create_query_prefix_condition(b"sourceid"),
            &text
        ));
        // The '?' at the beginning is ignored.
        assert!(matches(
            &factory.create_query_prefix_condition(b"?sourceid"),
            &text
        ));

        assert!(matches(&factory.create_query_suffix_condition(b""), &text));
        assert!(matches(
            &factory.create_query_suffix_condition(b"ion=1"),
            &text
        ));
        assert!(!matches(
            &factory.create_query_suffix_condition(b"www"),
            &text
        ));
        // A suffix that starts with '?' is an equals condition.
        assert!(!matches(
            &factory.create_query_suffix_condition(b"?sourceid=chrome-instant&ie=UTF-8&ion="),
            &text
        ));
        assert!(matches(
            &factory.create_query_suffix_condition(b"?sourceid=chrome-instant&ie=UTF-8&ion=1"),
            &text
        ));
        assert!(!matches(
            &factory.create_query_equals_condition(b"?sourceid=chrome-instant&ie=UTF-8&ion="),
            &text
        ));
        assert!(!matches(
            &factory.create_query_equals_condition(b"sourceid=chrome-instant&ie=UTF-8&ion="),
            &text
        ));
        assert!(matches(
            &factory.create_query_equals_condition(b"sourceid=chrome-instant&ie=UTF-8&ion=1"),
            &text
        ));
        // The '?' at the beginning is ignored.
        assert!(matches(
            &factory.create_query_equals_condition(b"?sourceid=chrome-instant&ie=UTF-8&ion=1"),
            &text
        ));
        assert!(!matches(
            &factory.create_query_equals_condition(b"www.google.com"),
            &text
        ));

        // Adjacent components.
        assert!(matches(
            &factory.create_host_suffix_path_prefix_condition(b"google.com", b"/webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_path_prefix_condition(b"google.com", b"/webhp"),
            &text2
        ));
        assert!(matches(
            &factory.create_host_suffix_path_prefix_condition(b"google.com.", b"/webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_path_prefix_condition(b"google.com.", b"/webhp"),
            &text2
        ));
        assert!(matches(
            &factory.create_host_suffix_path_prefix_condition(b"", b"/webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_host_suffix_path_prefix_condition(b"google.com", b""),
            &text
        ));
        assert!(!matches(
            &factory.create_host_suffix_path_prefix_condition(b"www", b""),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_path_prefix_condition(b"www.google.com", b"/webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_path_prefix_condition(b"www.google.com", b"/webhp"),
            &text2
        ));
        assert!(matches(
            &factory.create_host_equals_path_prefix_condition(b".www.google.com.", b"/webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_path_prefix_condition(b".www.google.com.", b"/webhp"),
            &text2
        ));
        assert!(!matches(
            &factory.create_host_equals_path_prefix_condition(b"", b"/webhp"),
            &text
        ));
        assert!(matches(
            &factory.create_host_equals_path_prefix_condition(b"www.google.com", b""),
            &text
        ));
        assert!(!matches(
            &factory.create_host_equals_path_prefix_condition(b"google.com", b""),
            &text
        ));
    }

    #[test]
    fn factory_full_searches() {
        let deps = Url::default();
        // The port 443 is removed, since it is the default port of https.
        let gurl1 = url(
            "https://www.google.com:443/webhp?sourceid=chrome-instant&ie=UTF-8\
             &ion=1#hl=en&output=search&sclient=psy-ab&q=chrome%20is%20awesome",
        );
        let mut factory = URLMatcherConditionFactory::new();
        let text = factory.canonicalize_url_for_full_searches(&deps, &gurl1);

        assert!(matches(&factory.create_url_prefix_condition(b""), &text));
        assert!(matches(
            &factory.create_url_prefix_condition(b"https://www.goog"),
            &text
        ));
        assert!(matches(
            &factory.create_url_prefix_condition(b"https://www.google.com"),
            &text
        ));
        assert!(matches(
            &factory.create_url_prefix_condition(b"https://www.google.com/webhp?"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_prefix_condition(b"http://www.google.com"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_prefix_condition(b"webhp"),
            &text
        ));

        assert!(matches(&factory.create_url_suffix_condition(b""), &text));
        assert!(matches(
            &factory.create_url_suffix_condition(b"ion=1"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_suffix_condition(b"www"),
            &text
        ));

        assert!(matches(&factory.create_url_contains_condition(b""), &text));
        assert!(matches(
            &factory.create_url_contains_condition(b"www.goog"),
            &text
        ));
        assert!(matches(
            &factory.create_url_contains_condition(b"webhp"),
            &text
        ));
        assert!(matches(&factory.create_url_contains_condition(b"?"), &text));
        assert!(matches(
            &factory.create_url_contains_condition(b"sourceid"),
            &text
        ));
        assert!(matches(
            &factory.create_url_contains_condition(b"ion=1"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_contains_condition(b".www.goog"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_contains_condition(b"foobar"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_contains_condition(b"search"),
            &text
        ));
        assert!(!matches(
            &factory.create_url_contains_condition(b":443"),
            &text
        ));

        assert!(matches(
            &factory.create_url_equals_condition(
                b"https://www.google.com/webhp?sourceid=chrome-instant&ie=UTF-8&ion=1"
            ),
            &text
        ));
        assert!(!matches(
            &factory.create_url_equals_condition(b"https://www.google.com"),
            &text
        ));

        // The same with a port that is not the default.
        let gurl2 = url("https://www.google.com:1234/webhp?sourceid=chrome-instant&\
             ie=UTF-8&ion=1#hl=en&output=search&sclient=psy-ab&q=chrome%20is%20\
             awesome");
        let text2 = factory.canonicalize_url_for_full_searches(&deps, &gurl2);
        assert!(matches(
            &factory.create_url_prefix_condition(b"https://www.google.com:1234/webhp?"),
            &text2
        ));
        assert!(matches(
            &factory.create_url_contains_condition(b":1234"),
            &text2
        ));
    }

    //
    // URLMatcherConditionSet
    //

    #[test]
    fn condition_set_constructor() {
        let mut factory = URLMatcherConditionFactory::new();
        let m1 = factory.create_host_suffix_condition(b"example.com");
        let m2 = factory.create_path_contains_condition(b"foo");
        let conditions: Conditions = [m1, m2].into_iter().collect();
        let condition_set = URLMatcherConditionSet::new(1, conditions);
        assert_eq!(condition_set.id(), 1);
        assert_eq!(condition_set.conditions().len(), 2);
    }

    #[test]
    fn condition_set_matching_without_regex() {
        let deps = Url::default();
        let url1 = url("http://www.example.com/foo?bar=1");
        let url2 = url("http://foo.example.com/index.html");
        let url3 = url("http://www.example.com:80/foo?bar=1");
        let url4 = url("http://www.example.com:8080/foo?bar=1");

        let mut factory = URLMatcherConditionFactory::new();
        let m1 = factory.create_host_suffix_condition(b"example.com");
        let m2 = factory.create_path_contains_condition(b"foo");
        let conditions: Conditions = [m1.clone(), m2.clone()].into_iter().collect();
        let condition_set = URLMatcherConditionSet::new(1, conditions.clone());
        assert_eq!(condition_set.id(), 1);
        assert_eq!(condition_set.conditions().len(), 2);

        let mut matching_patterns = BTreeSet::new();
        matching_patterns.insert(m1.string_pattern().unwrap().id());
        assert!(!condition_set.is_match(&deps, &matching_patterns, &url1));
        matching_patterns.insert(m2.string_pattern().unwrap().id());
        assert!(condition_set.is_match(&deps, &matching_patterns, &url1));
        assert!(!condition_set.is_match(&deps, &matching_patterns, &url2));

        // Scheme filters.
        let https_only = URLMatcherConditionSet::with_filters(
            1,
            conditions.clone(),
            Some(URLMatcherSchemeFilter::new(b"https")),
            None,
            None,
        );
        assert!(!https_only.is_match(&deps, &matching_patterns, &url1));
        let http_only = URLMatcherConditionSet::with_filters(
            1,
            conditions.clone(),
            Some(URLMatcherSchemeFilter::new(b"http")),
            None,
            None,
        );
        assert!(http_only.is_match(&deps, &matching_patterns, &url1));

        // Port filters.
        let port_80 = URLMatcherConditionSet::with_filters(
            1,
            conditions,
            None,
            Some(URLMatcherPortFilter::new(vec![
                URLMatcherPortFilter::create_port_range(80),
            ])),
            None,
        );
        assert!(port_80.is_match(&deps, &matching_patterns, &url1));
        assert!(port_80.is_match(&deps, &matching_patterns, &url3));
        assert!(!port_80.is_match(&deps, &matching_patterns, &url4));
    }

    // Regex conditions in this test (condition_set5 to condition_set7 of the
    // C++ test) are not ported, since they need RE2. See the crate documentation.

    fn is_query_match(
        url_query: &str,
        key: &[u8],
        query_element_type: QueryElementType,
        value: &[u8],
        query_value_match_type: QueryValueMatchType,
        match_type: QueryMatchType,
    ) -> bool {
        let deps = Url::default();
        let mut factory = URLMatcherConditionFactory::new();
        let m1 = factory.create_host_suffix_condition(b"example.com");
        let m2 = factory.create_path_contains_condition(b"foo");
        let conditions: Conditions = [m1, m2].into_iter().collect();
        let q1 = URLQueryElementMatcherCondition::new(
            key,
            value,
            query_value_match_type,
            query_element_type,
            match_type,
            &mut factory,
        );
        let query_conditions: QueryConditions = [q1].into_iter().collect();
        let condition_set = URLMatcherConditionSet::with_query_conditions(
            1,
            conditions,
            query_conditions,
            None,
            None,
        );
        let url = url(&format!("http://www.example.com/foo?{url_query}"));
        let mut matcher: URLMatcher<NoRegexEngine> = URLMatcher::new();
        matcher.add_condition_sets(&[Rc::new(condition_set)]);
        matcher.match_url(&deps, &url).len() == 1
    }

    #[test]
    fn condition_set_query_matching() {
        use QueryElementType::{Key, KeyValue};
        use QueryMatchType::{MatchAll, MatchAny, MatchFirst, MatchLast};
        use QueryValueMatchType::{Exact, Prefix};

        // (query, key, element type, value, value match type, match type, expected)
        type Case = (
            &'static str,
            &'static [u8],
            QueryElementType,
            &'static [u8],
            QueryValueMatchType,
            QueryMatchType,
            bool,
        );
        let cases: [Case; 32] = [
            (
                "a=foo&b=foo&a=barr",
                b"a",
                KeyValue,
                b"bar",
                Prefix,
                MatchAny,
                true,
            ),
            (
                "a=foo&b=foo&a=barr",
                b"a",
                KeyValue,
                b"bar",
                Exact,
                MatchAny,
                false,
            ),
            (
                "a=foo&b=foo&a=barr",
                b"a",
                Key,
                b"bar",
                Prefix,
                MatchAny,
                true,
            ),
            (
                "a=foo&b=foo&a=barr",
                b"a",
                Key,
                b"bar",
                Exact,
                MatchAny,
                false,
            ),
            ("a&b=foo&a=barr", b"a", Key, b"bar", Exact, MatchAny, true),
            (
                "a=foo&b=foo&a=barr",
                b"a",
                Key,
                b"bar",
                Exact,
                MatchAny,
                false,
            ),
            (
                "a=foo&b=foo&a=bar",
                b"a",
                KeyValue,
                b"bar",
                Exact,
                MatchAll,
                false,
            ),
            (
                "a=bar&b=foo&a=bar",
                b"a",
                KeyValue,
                b"bar",
                Exact,
                MatchAll,
                true,
            ),
            (
                "a=bar&b=foo&a=bar",
                b"b",
                KeyValue,
                b"foo",
                Exact,
                MatchAll,
                true,
            ),
            (
                "a=bar&b=foo&a=bar",
                b"b",
                KeyValue,
                b"goo",
                Exact,
                MatchAll,
                false,
            ),
            (
                "a=bar&b=foo&a=bar",
                b"c",
                KeyValue,
                b"goo",
                Exact,
                MatchAll,
                false,
            ),
            (
                "a=foo1&b=foo&a=foo2",
                b"a",
                KeyValue,
                b"foo",
                Prefix,
                MatchAll,
                true,
            ),
            (
                "a=foo1&b=foo&a=fo02",
                b"a",
                KeyValue,
                b"foo",
                Prefix,
                MatchAll,
                false,
            ),
            ("a&b=foo&a", b"a", Key, b"foo", Prefix, MatchAll, true),
            ("alt&b=foo", b"a", Key, b"foo", Prefix, MatchAll, true),
            ("b=foo&a", b"a", Key, b"foo", Prefix, MatchAll, true),
            ("b=foo", b"a", Key, b"foo", Prefix, MatchAll, false),
            ("b=foo&a", b"a", Key, b"foo", Exact, MatchAll, true),
            (
                "a=foo&b=foo&a=bar",
                b"a",
                KeyValue,
                b"foo",
                Exact,
                MatchFirst,
                true,
            ),
            (
                "a=foo&b=foo&a=bar",
                b"a",
                KeyValue,
                b"bar",
                Exact,
                MatchFirst,
                false,
            ),
            (
                "a=foo1&b=foo&a=bar",
                b"a",
                KeyValue,
                b"foo",
                Prefix,
                MatchFirst,
                true,
            ),
            (
                "a=foo1&b=foo&a=bar",
                b"a",
                KeyValue,
                b"foo",
                Exact,
                MatchFirst,
                false,
            ),
            ("a&b=foo&a=bar", b"a", Key, b"foo", Exact, MatchFirst, true),
            (
                "alt&b=foo&a=bar",
                b"a",
                Key,
                b"foo",
                Prefix,
                MatchFirst,
                true,
            ),
            (
                "alt&b=foo&a=bar",
                b"a",
                Key,
                b"foo",
                Exact,
                MatchFirst,
                false,
            ),
            (
                "a=foo&b=foo&a=bar",
                b"a",
                KeyValue,
                b"foo",
                Exact,
                MatchLast,
                false,
            ),
            (
                "a=foo&b=foo&a=bar",
                b"a",
                KeyValue,
                b"bar",
                Exact,
                MatchLast,
                true,
            ),
            (
                "a=foo1&b=foo&a=bar",
                b"a",
                KeyValue,
                b"foo",
                Prefix,
                MatchLast,
                false,
            ),
            (
                "a=foo1&b=foo&a=bar1",
                b"a",
                KeyValue,
                b"bar",
                Prefix,
                MatchLast,
                true,
            ),
            ("a&b=foo&a=bar", b"a", Key, b"foo", Exact, MatchLast, false),
            ("b=foo&alt", b"a", Key, b"foo", Prefix, MatchLast, true),
            ("b=foo&alt", b"a", Key, b"foo", Exact, MatchLast, false),
        ];
        for (i, (query, key, element, value, value_match, match_type, expected)) in
            cases.into_iter().enumerate()
        {
            assert_eq!(
                is_query_match(query, key, element, value, value_match, match_type),
                expected,
                "query case {i}"
            );
        }
    }

    //
    // URLMatcher
    //

    #[test]
    fn matcher_components_imply_contains() {
        // When a pattern matches a component as equal, prefix or suffix, it also
        // matches in the "contains" test.
        let deps = Url::default();
        let url = url("https://www.google.com:1234/webhp?test=val&a=b");
        let mut matcher: URLMatcher<NoRegexEngine> = URLMatcher::new();
        let mut conditions = Conditions::new();
        {
            let f = matcher.condition_factory();
            conditions.insert(f.create_host_equals_condition(b"www.google.com"));
            conditions.insert(f.create_host_contains_condition(b"www.google.com"));
            conditions.insert(f.create_host_prefix_condition(b"www."));
            conditions.insert(f.create_host_contains_condition(b"www."));
            conditions.insert(f.create_host_suffix_condition(b"com"));
            conditions.insert(f.create_host_contains_condition(b"com"));
            conditions.insert(f.create_path_equals_condition(b"/webhp"));
            conditions.insert(f.create_path_contains_condition(b"/webhp"));
            conditions.insert(f.create_path_prefix_condition(b"/we"));
            conditions.insert(f.create_path_contains_condition(b"/we"));
            conditions.insert(f.create_path_suffix_condition(b"hp"));
            conditions.insert(f.create_path_contains_condition(b"hp"));
            conditions.insert(f.create_query_equals_condition(b"test=val&a=b"));
            conditions.insert(f.create_query_contains_condition(b"test=val&a=b"));
            conditions.insert(f.create_query_prefix_condition(b"test=v"));
            conditions.insert(f.create_query_contains_condition(b"test=v"));
            conditions.insert(f.create_query_suffix_condition(b"l&a=b"));
            conditions.insert(f.create_query_contains_condition(b"l&a=b"));
            // The '?' for equality is ignored.
            conditions.insert(f.create_query_equals_condition(b"?test=val&a=b"));
            // With the '?', this is a prefix condition.
            conditions.insert(f.create_query_contains_condition(b"?test=val&a=b"));
        }
        matcher.add_condition_sets(&[Rc::new(URLMatcherConditionSet::new(1, conditions))]);
        assert_eq!(matcher.match_url(&deps, &url).len(), 1);
    }

    // URLMatcherTest.FullTest, without its third insert. That insert has the
    // URL_MATCHES condition "x.*[0-9]", which needs RE2. The steps that remain
    // have the same expected values as in C++.
    #[test]
    fn full_test_without_regex() {
        let deps = Url::default();
        let url1 = url("http://www.example.com/foo?bar=1");
        let url2 = url("http://foo.example.com/index.html");
        let mut matcher: URLMatcher<NoRegexEngine> = URLMatcher::new();
        let host_suffix = matcher
            .condition_factory()
            .create_host_suffix_condition(b"example.com");
        let path_contains = matcher
            .condition_factory()
            .create_path_contains_condition(b"foo");

        // First insert.
        let conditions1: Conditions = [host_suffix.clone(), path_contains].into_iter().collect();
        matcher.add_condition_sets(&[Rc::new(URLMatcherConditionSet::new(1, conditions1))]);
        assert_eq!(matcher.match_url(&deps, &url1).len(), 1);
        assert_eq!(matcher.match_url(&deps, &url2).len(), 0);

        // Second insert.
        let conditions2: Conditions = [host_suffix.clone()].into_iter().collect();
        matcher.add_condition_sets(&[Rc::new(URLMatcherConditionSet::new(2, conditions2))]);
        assert_eq!(matcher.match_url(&deps, &url1).len(), 2);
        assert_eq!(matcher.match_url(&deps, &url2).len(), 1);

        // This is the cached singleton.
        let pattern_id_1 = matcher
            .condition_factory()
            .create_host_suffix_condition(b"example.com")
            .string_pattern()
            .map(|pattern| pattern.id());

        // Removal of the second insert.
        matcher.remove_condition_sets(&[2]);
        assert_eq!(matcher.match_url(&deps, &url1).len(), 1);
        assert_eq!(matcher.match_url(&deps, &url2).len(), 0);

        // Removal of the first insert.
        matcher.remove_condition_sets(&[1]);
        assert_eq!(matcher.match_url(&deps, &url1).len(), 0);
        assert_eq!(matcher.match_url(&deps, &url2).len(), 0);
        assert!(matcher.is_empty());

        // The cached singleton was freed, so a new one has a new ID.
        let pattern_id_2 = matcher
            .condition_factory()
            .create_host_suffix_condition(b"example.com")
            .string_pattern()
            .map(|pattern| pattern.id());
        assert_ne!(pattern_id_1, pattern_id_2);
    }

    // URLMatcherTest.TestOriginAndPathRegExPositive is not ported here: its
    // regex "w..hp" needs RE2. The negative case uses the literal engine.
    #[test]
    fn origin_and_path_literal_matches_path_only() {
        let deps = Url::default();
        let url = url("https://www.google.com:1234/webhp?test=val&a=b");
        let mut matcher: URLMatcher<LiteralEngine> = URLMatcher::new();
        let mut conditions = Conditions::new();
        conditions.insert(
            matcher
                .condition_factory()
                .create_origin_and_path_matches_condition(b"webhp"),
        );
        matcher.add_condition_sets(&[Rc::new(URLMatcherConditionSet::new(1, conditions))]);
        assert_eq!(matcher.match_url(&deps, &url).len(), 1);
    }

    // URLMatcherTest.TestOriginAndPathRegExNegative: matches in the query are
    // ignored.
    #[test]
    fn origin_and_path_regex_negative() {
        let deps = Url::default();
        let url = url("https://www.google.com:1234/webhp?test=val&a=b");
        let mut matcher: URLMatcher<LiteralEngine> = URLMatcher::new();
        let mut conditions = Conditions::new();
        conditions.insert(
            matcher
                .condition_factory()
                .create_origin_and_path_matches_condition(b"val"),
        );
        matcher.add_condition_sets(&[Rc::new(URLMatcherConditionSet::new(1, conditions))]);
        assert_eq!(matcher.match_url(&deps, &url).len(), 0);
    }
}
