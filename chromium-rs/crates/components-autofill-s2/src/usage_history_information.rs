// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/usage_history_information.h`
//! and `.cc`.

use chromium_base::time::Time;
use components_autofill_s1::autofill_clock::AutofillClock;

/// Information about how an Autofill object has been used. The last
/// `usage_history_size` use dates are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageHistoryInformation {
    // The number of times this model has been used.
    use_count: usize,
    // The last `usage_history_size_` many use dates of the model are tracked in
    // `use_dates`, which has `usage_history_size_` elements. `use_dates[0]` is
    // the last use date, `use_dates[1]` the second to last, and so on. `None`
    // means that the model has not been used this often.
    usage_history_size: usize,
    use_dates: Vec<Option<Time>>,
    // The last time data in the model was modified. Any change should use
    // `set_modification_date()`.
    modification_date: Time,
}

impl Default for UsageHistoryInformation {
    /// `UsageHistoryInformation()`: the default history size is 1.
    fn default() -> Self {
        Self::new(1)
    }
}

impl UsageHistoryInformation {
    /// `UsageHistoryInformation(size_t usage_history_size)`. Creation counts as a
    /// use, so the last use date is the current time.
    ///
    /// # Panics
    ///
    /// Panics if `usage_history_size` is 0, as the C++ `CHECK_NE` does.
    pub fn new(usage_history_size: usize) -> Self {
        assert_ne!(usage_history_size, 0, "usage_history_size must not be 0");
        let mut info = Self {
            use_count: 1,
            usage_history_size,
            use_dates: vec![None; usage_history_size],
            modification_date: Time::default(),
        };
        info.set_use_date(Some(AutofillClock::now()), 1);
        info.set_modification_date(AutofillClock::now());
        info
    }

    /// `GetDaysSinceLastUse()`: the number of days since the last use, which is
    /// 0 when `current_time` is not after the last use.
    pub fn get_days_since_last_use(&self, current_time: Time) -> i64 {
        if current_time <= self.use_date() {
            0
        } else {
            (current_time - self.use_date()).in_days()
        }
    }

    /// `use_count()`.
    pub fn use_count(&self) -> usize {
        self.use_count
    }

    /// `set_use_count()`.
    pub fn set_use_count(&mut self, count: usize) {
        self.use_count = count;
    }

    /// `usage_history_size()`.
    pub fn usage_history_size(&self) -> usize {
        self.usage_history_size
    }

    /// `use_date(i)` for `1 <= i <= usage_history_size()`. If the model has not
    /// been used at least `i` times, `Time::default()` is not returned: `None`
    /// is returned instead, as in C++.
    ///
    /// # Panics
    ///
    /// Panics if `i` is out of range, as the C++ `CHECK` does.
    pub fn use_date_at(&self, i: usize) -> Option<Time> {
        assert!(
            1 <= i && i <= self.usage_history_size(),
            "use_date index out of range"
        );
        self.use_dates.get(i - 1).copied().flatten()
    }

    /// `use_date()`: the last use date. Creation counts as a use, so it is
    /// never missing.
    pub fn use_date(&self) -> Time {
        self.use_date_at(1).unwrap_or_default()
    }

    /// `set_use_date(time, i)`: changes only the `i`-th use date.
    ///
    /// # Panics
    ///
    /// Panics if `i` is out of range, or if `time` is `None` for `i == 1`, as
    /// the C++ `CHECK`s do.
    pub fn set_use_date(&mut self, time: Option<Time>, i: usize) {
        assert!(
            1 <= i && i <= self.usage_history_size(),
            "use_date index out of range"
        );
        assert!(time.is_some() || i > 1, "the last use date must be set");
        if let Some(slot) = self.use_dates.get_mut(i - 1) {
            *slot = time;
        }
    }

    /// `RecordUseDate(time)`: shifts the use dates back and sets the last use
    /// date to `time`.
    pub fn record_use_date(&mut self, time: Time) {
        self.use_dates.rotate_right(1);
        self.set_use_date(Some(time), 1);
    }

    /// `UseDateEqualsInSeconds()`: whether the last use dates are equal when
    /// rounded to whole seconds.
    pub fn use_date_equals_in_seconds(&self, other: &Self) -> bool {
        (other.use_date() - self.use_date()).in_secs() == 0
    }

    /// `modification_date()`.
    pub fn modification_date(&self) -> Time {
        self.modification_date
    }

    /// `set_modification_date()`.
    pub fn set_modification_date(&mut self, time: Time) {
        self.modification_date = time;
    }

    /// `HasGreaterRankingThan()`: compares the ranking scores, and then the last
    /// use dates. `comparison_time` is used for all scores.
    pub fn has_greater_ranking_than(&self, other: &Self, comparison_time: Time) -> bool {
        let score = self.get_ranking_score(comparison_time);
        let other_score = other.get_ranking_score(comparison_time);
        (score, self.use_date()) > (other_score, other.use_date())
    }

    /// `MergeUsageHistories()`: keeps the higher use count, and the most recent
    /// `usage_history_size()` use dates of both.
    pub fn merge_usage_histories(&mut self, other: &Self) {
        // The higher of the two use counts is kept. Summing them would skew the
        // ranking score on merge and count a use twice.
        self.set_use_count(self.use_count().max(other.use_count()));
        // Take the latest use dates. `None` sorts last.
        self.use_dates.extend(other.use_dates.iter().copied());
        self.use_dates.sort_by(|a, b| b.cmp(a));
        self.use_dates.truncate(self.usage_history_size());
    }

    /// `GetRankingScore()`: a score from the use count and the days since the
    /// last use.
    pub fn get_ranking_score(&self, current_time: Time) -> f64 {
        // The use count is at least 1, because a corrupted value may be 0 and
        // the score would divide by zero.
        let use_count = if self.use_count > 0 {
            self.use_count
        } else {
            1
        };
        -(self.get_days_since_last_use(current_time) as f64 + 2.0).ln()
            / (use_count as f64 + 1.0).ln()
    }
}

#[cfg(test)]
mod tests;
