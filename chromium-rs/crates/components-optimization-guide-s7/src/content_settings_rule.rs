// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/browser/content_settings_rule.h`
//! and `content_settings_rule.cc`.
//!
//! `content_settings::Rule` is the generic rule of `content-settings-core-browser-2`,
//! instantiated with the patterns and the metadata of this slice.

use chromium_base::value::Value;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use content_settings_core_browser_2::provider::Rule as GenericRule;

/// `content_settings::Rule`.
pub type Rule = GenericRule<ContentSettingsPattern, RuleMetaData>;

/// `Rule::Rule(primary_pattern, secondary_pattern, value, metadata)`.
pub fn new_rule(
    primary_pattern: ContentSettingsPattern,
    secondary_pattern: ContentSettingsPattern,
    value: Value,
    metadata: RuleMetaData,
) -> Rule {
    Rule {
        primary_pattern,
        secondary_pattern,
        value,
        metadata,
    }
}

/// `content_settings::RuleIterator`: a sequence of rules. `has_next` is true
/// while `next` can return a rule.
pub trait RuleIterator {
    /// `HasNext()`.
    fn has_next(&self) -> bool;

    /// `Next()`: the next rule. Only call it when `has_next` is true.
    ///
    /// # Panics
    ///
    /// Panics when there is no rule left, which the C++ does not allow either.
    fn next(&mut self) -> Box<Rule>;
}

/// `content_settings::ConcatenationIterator`: the rules of several iterators,
/// one after the other. An iterator with no rules is dropped on construction,
/// and an iterator is dropped once it has no more rules.
pub struct ConcatenationIterator {
    iterators: Vec<Box<dyn RuleIterator>>,
}

impl ConcatenationIterator {
    /// `ConcatenationIterator(iterators)`.
    pub fn new(mut iterators: Vec<Box<dyn RuleIterator>>) -> Self {
        iterators.retain(|iterator| iterator.has_next());
        Self { iterators }
    }
}

impl RuleIterator for ConcatenationIterator {
    fn has_next(&self) -> bool {
        !self.iterators.is_empty()
    }

    /// # Panics
    ///
    /// Panics when no iterator has a rule left, as the C++ `CHECK` does.
    fn next(&mut self) -> Box<Rule> {
        assert!(
            !self.iterators.is_empty(),
            "ConcatenationIterator::next with no rules"
        );
        let current = &mut self.iterators[0];
        debug_assert!(current.has_next());
        let next_rule = current.next();
        if !current.has_next() {
            self.iterators.remove(0);
        }
        next_rule
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Time, TimeDelta};
    use chromium_mojom::components::content_settings::core::common::content_settings_enums::SessionModel;
    use std::collections::VecDeque;

    /// A list of rules, as the C++ test's `ListIterator`.
    struct ListIterator(VecDeque<Box<Rule>>);

    impl RuleIterator for ListIterator {
        fn has_next(&self) -> bool {
            !self.0.is_empty()
        }

        fn next(&mut self) -> Box<Rule> {
            self.0
                .pop_front()
                .expect("ListIterator::next with no rules")
        }
    }

    fn rule(pattern: &str, metadata: RuleMetaData) -> Box<Rule> {
        Box::new(new_rule(
            ContentSettingsPattern::from_string(pattern),
            ContentSettingsPattern::wildcard(),
            Value::Int(0),
            metadata,
        ))
    }

    #[test]
    fn concatenation_iterator() {
        let expired_time = Time::from_time_t(1_700_000_000) - TimeDelta::from_secs(101);
        let valid_time = Time::from_time_t(1_700_000_000) - TimeDelta::from_secs(101);

        let mut metadata = RuleMetaData::default();
        let rules1: VecDeque<Box<Rule>> = VecDeque::from([rule("a", RuleMetaData::default()), {
            metadata.set_expiration_and_lifetime(expired_time, TimeDelta::from_secs(60));
            metadata.set_session_model(SessionModel::USER_SESSION);
            rule("b", metadata.clone())
        }]);
        let mut rules2 = VecDeque::new();
        metadata.set_expiration_and_lifetime(valid_time, TimeDelta::from_secs(60));
        metadata.set_session_model(SessionModel::DURABLE);
        rules2.push_back(rule("c", metadata.clone()));
        metadata.set_expiration_and_lifetime(Time::default(), TimeDelta::default());
        metadata.set_session_model(SessionModel::USER_SESSION);
        rules2.push_back(rule("d", metadata.clone()));

        let iterators: Vec<Box<dyn RuleIterator>> = vec![
            Box::new(ListIterator(rules1)),
            Box::new(ListIterator(rules2)),
        ];
        let mut concatenation = ConcatenationIterator::new(iterators);
        assert!(concatenation.has_next());

        let rule = concatenation.next();
        assert_eq!(
            rule.primary_pattern,
            ContentSettingsPattern::from_string("a")
        );
        assert_eq!(rule.metadata.expiration(), Time::default());
        assert_eq!(rule.metadata.session_model(), SessionModel::DURABLE);

        assert!(concatenation.has_next());
        let rule = concatenation.next();
        assert_eq!(
            rule.primary_pattern,
            ContentSettingsPattern::from_string("b")
        );
        assert_eq!(rule.metadata.expiration(), expired_time);
        assert_eq!(rule.metadata.session_model(), SessionModel::USER_SESSION);

        assert!(concatenation.has_next());
        let rule = concatenation.next();
        assert_eq!(
            rule.primary_pattern,
            ContentSettingsPattern::from_string("c")
        );
        assert_eq!(rule.metadata.expiration(), valid_time);
        assert_eq!(rule.metadata.session_model(), SessionModel::DURABLE);

        assert!(concatenation.has_next());
        let rule = concatenation.next();
        assert_eq!(
            rule.primary_pattern,
            ContentSettingsPattern::from_string("d")
        );
        assert_eq!(rule.metadata.expiration(), Time::default());
        assert_eq!(rule.metadata.session_model(), SessionModel::USER_SESSION);

        assert!(!concatenation.has_next());
    }
}
