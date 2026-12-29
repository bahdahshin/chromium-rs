// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/filters/optimization_filter.h`
//! and `optimization_filter.cc`.
//!
//! The regular expressions are `re2::RE2`, which is a third-party library. The
//! caller compiles them and supplies them as [`CompiledRegex`]. SHA-256 is
//! taken from `crypto-s1`, and the caller supplies its [`Primitives`].

use std::rc::Rc;

use chromium_base::strings::hex_encode;
use chromium_proto::components::optimization_guide::proto::hints::BloomFilterFormat;
use components_policy_s3::schema::CompiledRegex;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

use crate::bloom_filter::BloomFilter;

/// `RegexpList`: the compiled regular expressions of a filter. The C++ skips
/// an `RE2` that is not `ok()`. A caller that has such a pattern leaves it out
/// of the list, so the same matches result.
pub type RegexpList = Vec<Box<dyn CompiledRegex>>;

/// Maximum number of suffixes to check per URL.
const MAX_SUFFIX_COUNT: usize = 5;

/// Realistic minimum length of a host suffix, for example "abc.tv".
const MIN_HOST_SUFFIX: usize = 6;

/// `std::string::npos`.
const NPOS: usize = usize::MAX;

/// `OptimizationFilter` holds a filter with two implementations: a Bloom
/// filter and sets of regular expressions. It maps 1:1 to the
/// `OptimizationFilter` protobuf message.
pub struct OptimizationFilter {
    /// `None` is the C++ null `unique_ptr`.
    bloom_filter: Option<BloomFilter>,
    regexps: Option<RegexpList>,
    exclusion_regexps: Option<RegexpList>,
    skip_host_suffix_checking: bool,
    bloom_filter_format: BloomFilterFormat,
    primitives: Option<Rc<dyn Primitives>>,
}

/// Clears the username and password of `url`, and returns its spec as ASCII
/// lower case. Returns `None` if `url` is not valid.
fn clean_spec(url: &GURL) -> Option<String> {
    if !url.is_valid() {
        return None;
    }
    let deps = Url::default();
    let mut replace_url_auth = Replacements::<u8>::default();
    replace_url_auth.clear_username();
    replace_url_auth.clear_password();
    let cleaned = url.replace_components(&deps, &replace_url_auth);
    // A canonical spec is ASCII, so the conversion to text does not lose data.
    let lower = cleaned.spec().to_ascii_lowercase();
    String::from_utf8(lower).ok()
}

/// `MatchesRegexp`: whether any regular expression matches the cleaned spec of
/// `url`.
fn matches_regexp(url: &GURL, regexps: &RegexpList) -> bool {
    let Some(clean_url) = clean_spec(url) else {
        return false;
    };
    regexps
        .iter()
        .any(|regexp| regexp.partial_match(&clean_url))
}

/// `find_last_of(c, pos)` on a `std::string`: the last index at or before
/// `pos` that holds `c`, or `NPOS`. A `pos` past the end is treated as the last
/// index.
fn find_last_of(text: &[u8], c: u8, pos: usize) -> usize {
    if text.is_empty() {
        return NPOS;
    }
    let last = pos.min(text.len() - 1);
    text.iter()
        .take(last + 1)
        .rposition(|&b| b == c)
        .unwrap_or(NPOS)
}

impl OptimizationFilter {
    /// Creates a filter. `None` for the Bloom filter or a list of regular
    /// expressions stands for the C++ null pointer.
    ///
    /// `primitives` computes the SHA-256 digest for the SHA-256 Bloom filter
    /// format. Without it, a SHA-256 filter matches no host.
    pub fn new(
        bloom_filter: Option<BloomFilter>,
        regexps: Option<RegexpList>,
        exclusion_regexps: Option<RegexpList>,
        skip_host_suffix_checking: bool,
        bloom_filter_format: BloomFilterFormat,
        primitives: Option<Rc<dyn Primitives>>,
    ) -> Self {
        Self {
            bloom_filter,
            regexps,
            exclusion_regexps,
            skip_host_suffix_checking,
            bloom_filter_format,
            primitives,
        }
    }

    /// `Matches`: whether the filter matches `url`.
    pub fn matches(&self, url: &GURL) -> bool {
        if let Some(exclusion_regexps) = &self.exclusion_regexps {
            if matches_regexp(url, exclusion_regexps) {
                return false;
            }
        }
        self.contains_host_suffix(url)
            || self
                .regexps
                .as_ref()
                .is_some_and(|regexps| matches_regexp(url, regexps))
    }

    /// `ContainsHostSuffix`: whether the Bloom filter has the host of `url`, or
    /// one of its host suffixes. It checks at most 5 host suffixes, and it
    /// ignores the root domain, such as "com" or "co.in".
    ///
    /// For "server1.www.company.co.in" the checked suffixes are
    /// "server1.www.company.co.in", "www.company.co.in" and "company.co.in".
    fn contains_host_suffix(&self, url: &GURL) -> bool {
        let Some(bloom_filter) = &self.bloom_filter else {
            return false;
        };
        let full_host = url.get_host();

        // First check the full host name.
        if self.bloom_filter_contains(bloom_filter, &full_host) {
            return true;
        }

        // Do not check host suffixes if told to skip them.
        if self.skip_host_suffix_checking {
            return false;
        }

        // Check the host suffixes from shortest to longest, skipping the root
        // domain. The C++ size_t arithmetic is kept, with `NPOS` as the
        // sentinel.
        let mut suffix_count: usize = 1;
        // Root domain position.
        let mut left_pos = find_last_of(&full_host, b'.', NPOS);
        while left_pos.wrapping_sub(1) != NPOS
            && {
                left_pos = find_last_of(&full_host, b'.', left_pos.wrapping_sub(1));
                left_pos != NPOS
            }
            && suffix_count < MAX_SUFFIX_COUNT
        {
            if full_host.len() - left_pos > MIN_HOST_SUFFIX {
                let Some(suffix) = full_host.get(left_pos + 1..) else {
                    continue;
                };
                suffix_count += 1;
                if self.bloom_filter_contains(bloom_filter, suffix) {
                    return true;
                }
            }
        }
        false
    }

    /// `BloomFilterContains`: whether the Bloom filter contains `s`. For the
    /// SHA-256 format the hex digest of `s` is looked up.
    fn bloom_filter_contains(&self, bloom_filter: &BloomFilter, s: &[u8]) -> bool {
        if self.bloom_filter_format == BloomFilterFormat::BLOOM_FILTER_FORMAT_SHA256 {
            let Some(primitives) = &self.primitives else {
                return false;
            };
            let digest = sha256(&**primitives, s);
            bloom_filter.contains(hex_encode(&digest).as_bytes())
        } else {
            bloom_filter.contains(s)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A literal-text stand-in for `re2::RE2`. Every pattern in these tests is
    /// literal text, where `PartialMatch` is a substring search.
    #[derive(Debug)]
    struct LiteralRegex(String);

    impl CompiledRegex for LiteralRegex {
        fn partial_match(&self, text: &str) -> bool {
            text.contains(&self.0)
        }
    }

    fn create_bloom_filter() -> BloomFilter {
        BloomFilter::new(7, 8191)
    }

    fn create_regexps(regexps: &[&str]) -> RegexpList {
        regexps
            .iter()
            .map(|regexp| Box::new(LiteralRegex((*regexp).to_owned())) as Box<dyn CompiledRegex>)
            .collect()
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn test_matches_bloom_filter() {
        let mut bloom_filter = create_bloom_filter();
        bloom_filter.add(b"fooco.co.uk");
        let opt_filter = OptimizationFilter::new(
            Some(bloom_filter),
            None,
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(opt_filter.matches(&url("http://shopping.fooco.co.uk")));
        assert!(opt_filter.matches(&url("https://shopping.fooco.co.uk/somepath")));
        assert!(opt_filter.matches(&url("https://fooco.co.uk")));
        assert!(!opt_filter.matches(&url("https://nonfooco.co.uk")));
    }

    #[test]
    fn test_matches_bloom_filter_unknown_format() {
        let mut bloom_filter = create_bloom_filter();
        bloom_filter.add(b"fooco.co.uk");
        let opt_filter = OptimizationFilter::new(
            Some(bloom_filter),
            None,
            None,
            false,
            BloomFilterFormat(0),
            None,
        );
        assert!(opt_filter.matches(&url("http://shopping.fooco.co.uk")));
        assert!(opt_filter.matches(&url("https://shopping.fooco.co.uk/somepath")));
        assert!(opt_filter.matches(&url("https://fooco.co.uk")));
        assert!(!opt_filter.matches(&url("https://nonfooco.co.uk")));
    }

    #[test]
    fn test_matches_bloom_filter_checks_regexp_first() {
        let exclusion_regexps = create_regexps(&["shopping"]);
        let mut bloom_filter = create_bloom_filter();
        bloom_filter.add(b"google.com");
        let opt_filter = OptimizationFilter::new(
            Some(bloom_filter),
            None,
            Some(exclusion_regexps),
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(!opt_filter.matches(&url("http://shopping.google.com")));
        assert!(opt_filter.matches(&url("http://www.google.com")));
    }

    #[test]
    fn test_matches_bloom_filter_skip_host_suffix_checking() {
        let mut bloom_filter = create_bloom_filter();
        bloom_filter.add(b"fooco.co.uk");
        let opt_filter = OptimizationFilter::new(
            Some(bloom_filter),
            None,
            None,
            true,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(opt_filter.matches(&url("https://fooco.co.uk/somepath")));
        assert!(opt_filter.matches(&url("https://fooco.co.uk")));
        assert!(!opt_filter.matches(&url("http://shopping.fooco.co.uk")));
        assert!(!opt_filter.matches(&url("https://nonfooco.co.uk")));
    }

    #[test]
    fn test_matches_regexp() {
        let opt_filter = OptimizationFilter::new(
            None,
            Some(create_regexps(&["test"])),
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(opt_filter.matches(&url("http://test.com")));
        assert!(opt_filter.matches(&url("https://shopping.com/test")));
        assert!(opt_filter.matches(&url("https://shopping.com/?query=test")));
        assert!(!opt_filter.matches(&url("https://shopping.com/")));
    }

    #[test]
    fn test_matches_regexp_fragment() {
        let opt_filter = OptimizationFilter::new(
            None,
            Some(create_regexps(&["test"])),
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(opt_filter.matches(&url("https://shopping.com/#test")));
    }

    #[test]
    fn test_matches_regexp_clears_auth() {
        let opt_filter = OptimizationFilter::new(
            None,
            Some(create_regexps(&["test"])),
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(!opt_filter.matches(&url("https://test:pwd@shopping.com/")));
    }

    #[test]
    fn test_matches_regexp_invalid_gurl() {
        let opt_filter = OptimizationFilter::new(
            None,
            Some(create_regexps(&["test"])),
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        // Invalid URLs are not matched.
        assert!(!opt_filter.matches(&url("test")));
    }

    #[test]
    fn test_matches_max_suffix() {
        let mut bloom_filter = create_bloom_filter();
        bloom_filter.add(b"one.two.three.four.co.uk");
        bloom_filter.add(b"one.two.three.four.five.co.uk");
        let opt_filter = OptimizationFilter::new(
            Some(bloom_filter),
            None,
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(opt_filter.matches(&url("http://host.one.two.three.four.co.uk")));
        assert!(!opt_filter.matches(&url("http://host.one.two.three.four.five.co.uk")));
        // The full host matches even with more than 5 elements.
        assert!(opt_filter.matches(&url("http://one.two.three.four.five.co.uk")));
    }

    #[test]
    fn test_matches_min_suffix() {
        let mut bloom_filter = create_bloom_filter();
        bloom_filter.add(b"abc.tv");
        bloom_filter.add(b"xy.tv");
        let opt_filter = OptimizationFilter::new(
            Some(bloom_filter),
            None,
            None,
            false,
            BloomFilterFormat::BLOOM_FILTER_FORMAT_PLAINTEXT,
            None,
        );
        assert!(opt_filter.matches(&url("https://abc.tv")));
        assert!(opt_filter.matches(&url("https://host.abc.tv")));
        assert!(!opt_filter.matches(&url("https://host.xy.tv")));
        // The full host matches even when shorter than the minimum size.
        assert!(opt_filter.matches(&url("https://xy.tv")));
        assert!(!opt_filter.matches(&url("http://.../foo")));
    }
}
