// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_rules.h`.
//!
//! The header is not in any crate, and its `.cc` is only the constructors of
//! the types, which are the defaults in Rust. The types are the ones that
//! `HostIndexedContentSettings` stores.

use std::cmp::Ordering;

use chromium_base::value::Value;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;

/// `content_settings::SortedPatternPair`: a primary and a secondary pattern.
/// The order is the reverse of the order of the pair, as in the C++
/// `operator<`, which compares with `>` on `std::tie`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortedPatternPair {
    /// The primary pattern.
    pub primary_pattern: ContentSettingsPattern,
    /// The secondary pattern.
    pub secondary_pattern: ContentSettingsPattern,
}

impl SortedPatternPair {
    /// Creates a pair from the two patterns.
    pub fn new(
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
    ) -> SortedPatternPair {
        SortedPatternPair {
            primary_pattern: primary_pattern.clone(),
            secondary_pattern: secondary_pattern.clone(),
        }
    }
}

impl Ord for SortedPatternPair {
    fn cmp(&self, other: &Self) -> Ordering {
        // `a < b` is `tie(a) > tie(b)`.
        (&other.primary_pattern, &other.secondary_pattern)
            .cmp(&(&self.primary_pattern, &self.secondary_pattern))
    }
}

impl PartialOrd for SortedPatternPair {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `content_settings::ValueEntry`: the value and the metadata of a rule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValueEntry {
    /// The value of the rule.
    pub value: Value,
    /// The metadata of the rule.
    pub metadata: RuleMetaData,
}

/// `content_settings::RuleEntry`, which is `std::pair<const SortedPatternPair,
/// ValueEntry>`. `first` is the key and `second` is the value. The C++ type is
/// a pair of references in Rust: see [`RuleRef`].
pub type RuleRef<'a> = (&'a SortedPatternPair, &'a ValueEntry);

/// `content_settings::Rules`: `std::map<SortedPatternPair, ValueEntry>`.
pub type Rules = std::collections::BTreeMap<SortedPatternPair, ValueEntry>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_pattern_pair_order_is_reversed() {
        let wildcard = ContentSettingsPattern::wildcard();
        let host = ContentSettingsPattern::from_string("example.com");
        let a = SortedPatternPair::new(&wildcard, &wildcard);
        let b = SortedPatternPair::new(&host, &wildcard);
        // The C++ `operator<` is `std::tie(a) > std::tie(b)`.
        assert_eq!(
            a < b,
            (&a.primary_pattern, &a.secondary_pattern) > (&b.primary_pattern, &b.secondary_pattern)
        );
    }
}
