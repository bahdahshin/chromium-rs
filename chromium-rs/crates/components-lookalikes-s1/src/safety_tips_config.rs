// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lookalikes/core/safety_tips_config.{h,cc}`.
//!
//! The installed safety tips config is kept per thread. The C++ keeps it in a
//! process-wide singleton, and the tests of this crate run on several threads.
//!
//! The C++ compiles the allowed target regexes once and keeps them with the
//! installed config. Here they are compiled on each call, which gives the same
//! results. The regex engine is not in the tree, so it is the caller's
//! [`HostRegex`].

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_safe_browsing_s4::sb_protocol_manager_util::SbProtocolManagerUtil;
use net_base_s1::registry_controlled_domain::RuleList;
use url_parse_s1::GURL;

use crate::flat_safety_tips_allowlist::FlatSafetyTipsAllowlist;
use crate::safety_tips_proto::SafetyTipsConfig;

/// A regular expression with `re2::RE2` semantics: it must match the whole
/// text.
pub trait HostRegex: Sized {
    /// `RE2(pattern)`, where `ok()` is true. Returns `None` if the pattern is
    /// invalid.
    fn compile(pattern: &str) -> Option<Self>;

    /// `RE2::FullMatch(text, *this)`.
    fn full_match(&self, text: &str) -> bool;
}

#[derive(Default)]
struct Installed {
    proto: Option<Rc<SafetyTipsConfig>>,
    /// The URL allowlist moved out of `proto`. `None` if and only if `proto` is
    /// `None`.
    allowlist: Option<Rc<FlatSafetyTipsAllowlist>>,
}

thread_local! {
    static INSTALLED: RefCell<Installed> = RefCell::new(Installed::default());
}

/// `SetSafetyTipsRemoteConfigProto`: installs `proto`, and moves its URL
/// allowlist out of it. `None` removes the config.
pub fn set_safety_tips_remote_config_proto(proto: Option<Box<SafetyTipsConfig>>) {
    let mut proto = proto;
    let allowlist = proto
        .as_deref_mut()
        .map(FlatSafetyTipsAllowlist::extract_from);
    set_safety_tips_remote_config(proto, allowlist);
}

/// `SetSafetyTipsRemoteConfig`: installs `proto` and its `allowlist`, which
/// must both be set or both be unset.
///
/// # Panics
///
/// Panics if only one of `proto` and `allowlist` is set, or if `proto` still
/// has URL allowlist entries, as the C++ `CHECK`s do.
pub fn set_safety_tips_remote_config(
    proto: Option<Box<SafetyTipsConfig>>,
    allowlist: Option<Box<FlatSafetyTipsAllowlist>>,
) {
    assert_eq!(proto.is_none(), allowlist.is_none());
    if let Some(proto) = &proto {
        assert!(proto.allowed_pattern.is_empty());
        assert!(proto.canonical_pattern.is_empty());
        assert!(proto.cohort.is_empty());
    }
    let installed = Installed {
        proto: proto.map(|proto| Rc::new(*proto)),
        allowlist: allowlist.map(Rc::from),
    };
    // The old config is dropped after the borrow ends.
    let _old = INSTALLED.with(|cell| cell.replace(installed));
}

/// `GetSafetyTipsRemoteConfigProto`: the installed config, if any.
pub fn get_safety_tips_remote_config_proto() -> Option<Rc<SafetyTipsConfig>> {
    INSTALLED.with(|cell| cell.borrow().proto.clone())
}

/// `GetSafetyTipsRemoteAllowlistForTesting`: the URL allowlist that was moved
/// out of the installed config, if any.
pub fn get_safety_tips_remote_allowlist_for_testing() -> Option<Rc<FlatSafetyTipsAllowlist>> {
    INSTALLED.with(|cell| cell.borrow().allowlist.clone())
}

/// Whether `proto` is the installed config, by identity as in the C++
/// pointer comparison.
fn is_installed(proto: &SafetyTipsConfig) -> Option<Rc<FlatSafetyTipsAllowlist>> {
    INSTALLED.with(|cell| {
        let installed = cell.borrow();
        let same = installed
            .proto
            .as_ref()
            .is_some_and(|installed| std::ptr::eq(Rc::as_ptr(installed), proto));
        if same {
            installed.allowlist.clone()
        } else {
            None
        }
    })
}

/// `UrlToSafetyTipPatterns`: the host and path patterns that `url` matches.
///
/// The canonical form of a URL is ASCII, so each pattern is valid UTF-8. A
/// pattern that is not would match no allowlist entry, so it is skipped.
fn url_to_safety_tip_patterns(url: &GURL) -> Vec<String> {
    let mut canon_host = Vec::new();
    let mut canon_path = Vec::new();
    let mut canon_query = Vec::new();
    SbProtocolManagerUtil::canonicalize_url(
        url,
        Some(&mut canon_host),
        Some(&mut canon_path),
        Some(&mut canon_query),
    );

    let mut hosts: Vec<Vec<u8>> = Vec::new();
    if url.host_is_ip_address(&url_parse_s1::Url::default()) {
        hosts.push(url.get_host());
    } else {
        let registry = RuleList::new(&[], &[]);
        SbProtocolManagerUtil::generate_host_variants_to_check(
            &FeatureList::default(),
            &canon_host,
            &mut hosts,
            &registry,
        );
    }

    let mut paths: Vec<Vec<u8>> = Vec::new();
    SbProtocolManagerUtil::generate_path_variants_to_check(&canon_path, &canon_query, &mut paths);

    let mut patterns = Vec::new();
    for host in &hosts {
        for path in &paths {
            let mut joined = host.clone();
            joined.extend_from_slice(path);
            if let Ok(pattern) = String::from_utf8(joined) {
                patterns.push(pattern);
            }
        }
    }
    patterns
}

/// `IsUrlAllowedByCohort`: whether the cohort at `cohort_index` lets the
/// canonical URL be spoofed.
fn is_url_allowed_by_cohort(
    proto: &SafetyTipsConfig,
    canonical_url: &GURL,
    cohort_index: u32,
) -> bool {
    debug_assert!(canonical_url.is_valid());

    // An invalid cohort index is ignored: the cohort is treated as not
    // including the canonical URL.
    let Some(cohort) = proto.cohort.get(cohort_index as usize) else {
        return false;
    };

    // For each possible URL pattern, see if any of the indicated allowed_index
    // or canonical_index entries correspond to a matching pattern since both
    // sets of indices are considered valid spoof targets.
    for search_pattern in url_to_safety_tip_patterns(canonical_url) {
        for &allowed_index in &cohort.allowed_index {
            // Skip over invalid indices.
            let Some(entry) = proto.allowed_pattern.get(allowed_index as usize) else {
                continue;
            };
            if entry.pattern() == search_pattern {
                return true;
            }
        }
        for &canonical_index in &cohort.canonical_index {
            // Skip over invalid indices.
            let Some(entry) = proto.canonical_pattern.get(canonical_index as usize) else {
                continue;
            };
            if entry.pattern() == search_pattern {
                return true;
            }
        }
    }
    false
}

/// `IsUrlAllowlistedBySafetyTipsComponent`: whether `visited_url` may spoof
/// `canonical_url` according to `proto`.
///
/// # Panics
///
/// Debug builds panic if `visited_url` is not valid, as the C++ `DCHECK` does.
pub fn is_url_allowlisted_by_safety_tips_component(
    proto: &SafetyTipsConfig,
    visited_url: &GURL,
    canonical_url: &GURL,
) -> bool {
    debug_assert!(visited_url.is_valid());
    let patterns = url_to_safety_tip_patterns(visited_url);

    // The allowlist of the installed config was moved out of it. Other configs
    // (e.g. in tests) still hold theirs.
    if let Some(allowlist) = is_installed(proto) {
        return allowlist.is_url_allowlisted(&patterns, &|| {
            debug_assert!(canonical_url.is_valid());
            url_to_safety_tip_patterns(canonical_url)
        });
    }

    let allowed_patterns = &proto.allowed_pattern;
    for pattern in &patterns {
        let position = allowed_patterns.partition_point(|entry| entry.pattern() < pattern.as_str());
        let Some(entry) = allowed_patterns.get(position) else {
            continue;
        };
        if pattern.as_str() == entry.pattern() {
            // If no cohorts are given, it's a universal allowlist entry.
            if entry.cohort_index.is_empty() {
                return true;
            }
            for &cohort_index in &entry.cohort_index {
                if is_url_allowed_by_cohort(proto, canonical_url, cohort_index) {
                    return true;
                }
            }
        }
    }
    false
}

/// `CompileAllowedTargetRegexes`: the regexes of the allowed target patterns of
/// `proto`. Patterns without a regex, and patterns that are not valid, are
/// skipped.
fn compile_allowed_target_regexes<R: HostRegex>(proto: &SafetyTipsConfig) -> Vec<R> {
    proto
        .allowed_target_pattern
        .iter()
        .filter_map(|host_pattern| host_pattern.regex.as_deref())
        .filter_map(R::compile)
        .collect()
}

/// `MatchesAnyRegex`: whether `hostname` fully matches one of `regexes`.
fn matches_any_regex<R: HostRegex>(regexes: &[R], hostname: &str) -> bool {
    regexes.iter().any(|regex| regex.full_match(hostname))
}

/// `IsTargetHostAllowlistedBySafetyTipsComponent`: whether `hostname` fully
/// matches one of the allowed target regexes of `proto`.
pub fn is_target_host_allowlisted_by_safety_tips_component<R: HostRegex>(
    proto: Option<&SafetyTipsConfig>,
    hostname: &str,
) -> bool {
    debug_assert!(!hostname.is_empty());
    let Some(proto) = proto else {
        return false;
    };
    matches_any_regex(&compile_allowed_target_regexes::<R>(proto), hostname)
}

/// `IsCommonWordInConfigProto`: whether `word` is one of the sorted common
/// words of `proto`.
pub fn is_common_word_in_config_proto(proto: Option<&SafetyTipsConfig>, word: &str) -> bool {
    // proto is nullptr when running in non-Lookalike tests.
    let Some(proto) = proto else {
        return false;
    };
    let common_words = &proto.common_word;
    debug_assert!(common_words.windows(2).all(|pair| pair[0] <= pair[1]));
    let position = common_words.partition_point(|entry| entry.as_str() < word);
    common_words
        .get(position)
        .is_some_and(|entry| entry.as_str() == word)
}

#[cfg(test)]
mod tests;
