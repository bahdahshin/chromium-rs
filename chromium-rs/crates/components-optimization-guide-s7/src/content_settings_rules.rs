// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_rules.h`
//! and `content_settings_rules.cc`.
//!
//! The types of the header, `SortedPatternPair`, `ValueEntry` and `Rules`, are
//! those that the `services-network-s8` crate ports, for the same header. This
//! module re-exports them, so that there is one definition. The constructors of
//! the C++ are the `new` function of [`SortedPatternPair`] and the defaults of
//! [`ValueEntry`], and the `operator<` is the `Ord` implementation.

pub use services_network_s8::components::content_settings::core::common::content_settings_rules::{
    RuleRef, Rules, SortedPatternPair, ValueEntry,
};

#[cfg(test)]
mod tests {
    use super::*;
    use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;

    #[test]
    fn sorted_pattern_pair_puts_higher_precedence_first() {
        let wildcard = ContentSettingsPattern::wildcard();
        let specific = ContentSettingsPattern::from_string("https://a.com/");
        let first = SortedPatternPair::new(&specific, &wildcard);
        let second = SortedPatternPair::new(&wildcard, &wildcard);
        // `a < b` is `tie(a) > tie(b)`, so the pair with the more specific
        // primary pattern is the smaller one.
        assert!(first < second);
        assert!(!(second < first));
        assert!(!(first < first));
    }

    #[test]
    fn rules_are_ordered_by_precedence() {
        let wildcard = ContentSettingsPattern::wildcard();
        let specific = ContentSettingsPattern::from_string("https://a.com/");
        let mut rules = Rules::new();
        rules.insert(
            SortedPatternPair::new(&wildcard, &wildcard),
            ValueEntry::default(),
        );
        rules.insert(
            SortedPatternPair::new(&specific, &wildcard),
            ValueEntry::default(),
        );
        let first = rules.keys().next().cloned();
        assert_eq!(first, Some(SortedPatternPair::new(&specific, &wildcard)));
    }
}
