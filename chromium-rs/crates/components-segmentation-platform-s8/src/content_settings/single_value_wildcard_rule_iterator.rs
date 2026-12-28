// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/browser/single_value_wildcard_rule_iterator.h`
//! and `.cc`.

use chromium_base::value::Value;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use components_optimization_guide_s7::content_settings_rule::{Rule, RuleIterator};

/// `content_settings::SingleValueWildcardRuleIterator`: a rule iterator that
/// gives one rule, with the wildcard pattern for both the primary and the
/// secondary pattern. A `None` value gives no rule.
#[derive(Debug)]
pub struct SingleValueWildcardRuleIterator {
    is_done: bool,
    value: Value,
}

impl SingleValueWildcardRuleIterator {
    /// `SingleValueWildcardRuleIterator(base::Value value)`.
    pub fn new(value: Value) -> Self {
        if matches!(value, Value::Null) {
            SingleValueWildcardRuleIterator {
                is_done: true,
                value: Value::Null,
            }
        } else {
            SingleValueWildcardRuleIterator {
                is_done: false,
                value,
            }
        }
    }
}

impl RuleIterator for SingleValueWildcardRuleIterator {
    /// `HasNext()`.
    fn has_next(&self) -> bool {
        !self.is_done
    }

    /// `Next()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no next rule, as the C++ `CHECK(HasNext())` does.
    fn next(&mut self) -> Box<Rule> {
        assert!(self.has_next(), "next() is called without a next rule");
        self.is_done = true;
        Box::new(Rule {
            primary_pattern: ContentSettingsPattern::wildcard(),
            secondary_pattern: ContentSettingsPattern::wildcard(),
            value: std::mem::replace(&mut self.value, Value::Null),
            metadata: RuleMetaData::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_value_gives_no_rule() {
        let iterator = SingleValueWildcardRuleIterator::new(Value::Null);
        assert!(!iterator.has_next());
    }

    #[test]
    fn value_gives_one_wildcard_rule() {
        let mut iterator = SingleValueWildcardRuleIterator::new(Value::from(5));
        assert!(iterator.has_next());
        let rule = iterator.next();
        assert_eq!(rule.primary_pattern, ContentSettingsPattern::wildcard());
        assert_eq!(rule.secondary_pattern, ContentSettingsPattern::wildcard());
        assert_eq!(rule.value, Value::from(5));
        assert!(!iterator.has_next());
    }

    #[test]
    #[should_panic(expected = "next() is called without a next rule")]
    fn next_without_a_rule_panics() {
        let mut iterator = SingleValueWildcardRuleIterator::new(Value::Null);
        iterator.next();
    }
}
