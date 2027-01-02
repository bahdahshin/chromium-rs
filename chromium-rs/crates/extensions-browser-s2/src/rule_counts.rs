// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/declarative_net_request/rule_counts.h` and
//! `rule_counts.cc`: the rule counts of a ruleset.

use std::ops::{Add, AddAssign};

/// `RuleCounts`: the counts of rules of a ruleset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleCounts {
    /// Tracks the total rule count of a ruleset.
    pub rule_count: usize,
    /// Tracks the "unsafe" rule count of a ruleset (see `IsRuleSafe` in
    /// utils.cc for what constitutes an "unsafe" rule). This is only counted
    /// for dynamic or session rulesets and is `None` for static rulesets.
    pub unsafe_rule_count: Option<usize>,
    /// Tracks the total regex rule count of a ruleset.
    pub regex_rule_count: usize,
}

impl RuleCounts {
    /// `RuleCounts(size_t, std::optional<size_t>, size_t)`.
    pub fn new(
        rule_count: usize,
        unsafe_rule_count: Option<usize>,
        regex_rule_count: usize,
    ) -> Self {
        Self {
            rule_count,
            unsafe_rule_count,
            regex_rule_count,
        }
    }
}

impl AddAssign for RuleCounts {
    /// `RuleCounts::operator+=`. The sums wrap, as the C++ `size_t` sums do.
    /// The unsafe count is added only when this side has one, and a missing
    /// count of the other side adds zero.
    fn add_assign(&mut self, that: Self) {
        self.rule_count = self.rule_count.wrapping_add(that.rule_count);
        if let Some(unsafe_count) = self.unsafe_rule_count.as_mut() {
            *unsafe_count = unsafe_count.wrapping_add(that.unsafe_rule_count.unwrap_or(0));
        }
        self.regex_rule_count = self.regex_rule_count.wrapping_add(that.regex_rule_count);
    }
}

impl Add for RuleCounts {
    type Output = RuleCounts;

    /// `operator+(const RuleCounts&, const RuleCounts&)`.
    fn add(self, that: RuleCounts) -> RuleCounts {
        let mut result = self;
        result += that;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_zero_and_no_unsafe_count() {
        let counts = RuleCounts::default();
        assert_eq!(counts.rule_count, 0);
        assert_eq!(counts.unsafe_rule_count, None);
        assert_eq!(counts.regex_rule_count, 0);
    }

    #[test]
    fn add_sums_all_counts() {
        let a = RuleCounts::new(3, Some(2), 1);
        let b = RuleCounts::new(4, Some(5), 6);
        assert_eq!(a + b, RuleCounts::new(7, Some(7), 7));
    }

    #[test]
    fn add_keeps_unsafe_count_null_on_left() {
        let a = RuleCounts::new(1, None, 0);
        let b = RuleCounts::new(2, Some(9), 3);
        assert_eq!(a + b, RuleCounts::new(3, None, 3));
    }

    #[test]
    fn add_assign_treats_missing_right_unsafe_count_as_zero() {
        let mut a = RuleCounts::new(1, Some(4), 0);
        a += RuleCounts::new(1, None, 0);
        assert_eq!(a, RuleCounts::new(2, Some(4), 0));
    }

    #[test]
    fn add_wraps_like_size_t() {
        let mut a = RuleCounts::new(usize::MAX, None, 0);
        a += RuleCounts::new(2, None, 0);
        assert_eq!(a.rule_count, 1);
    }
}
