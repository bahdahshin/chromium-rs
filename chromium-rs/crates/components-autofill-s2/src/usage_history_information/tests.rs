// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Ports of usage_history_information_unittest.cc. The C++ MOCK_TIME task
// environment is a test clock of `AutofillClock`.

use super::*;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use std::rc::Rc;

// Installs a test clock for the rest of the test, and restores the previous
// clock on drop.
struct TestClockGuard {
    clock: TestClock,
    previous: Option<Rc<dyn Clock>>,
}

impl TestClockGuard {
    fn new() -> Self {
        let clock = TestClock::default();
        let previous = AutofillClock::set_test_clock_for_test(Some(Rc::new(clock.clone())));
        Self { clock, previous }
    }
}

impl Drop for TestClockGuard {
    fn drop(&mut self) {
        AutofillClock::set_test_clock_for_test(self.previous.take());
    }
}

fn days(n: i64) -> TimeDelta {
    TimeDelta::from_days(n)
}

fn secs(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

// Tests that when recording a use, the last, second to last, etc. use dates are
// updated correctly.
#[test]
fn record_use_date() {
    let guard = TestClockGuard::new();
    // Data model creation counts as a use.
    let mut model = UsageHistoryInformation::new(3);
    assert_eq!(model.use_date_at(1), Some(AutofillClock::now()));
    assert_eq!(model.use_date_at(2), None);
    assert_eq!(model.use_date_at(3), None);

    // Recording a use should propagate the change.
    guard.clock.advance(secs(123));
    let mut old_last_use_date = model.use_date();
    model.record_use_date(AutofillClock::now());
    assert_eq!(model.use_date_at(1), Some(AutofillClock::now()));
    assert_eq!(model.use_date_at(2), Some(old_last_use_date));
    assert_eq!(model.use_date_at(3), None);

    // Record a second use.
    guard.clock.advance(secs(234));
    old_last_use_date = model.use_date();
    let old_second_last_use_date = model.use_date_at(2).unwrap_or_default();
    model.record_use_date(AutofillClock::now());
    assert_eq!(model.use_date_at(1), Some(AutofillClock::now()));
    assert_eq!(model.use_date_at(2), Some(old_last_use_date));
    assert_eq!(model.use_date_at(3), Some(old_second_last_use_date));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expectation {
    Greater,
    Less,
}

struct RankingTestCase {
    use_count_a: usize,
    use_date_a: Time,
    use_count_b: usize,
    use_date_b: Time,
    expectation: Expectation,
}

#[test]
fn has_greater_frecency_than() {
    let guard = TestClockGuard::new();
    let now = AutofillClock::now();
    let _ = &guard;
    let cases = [
        // Same days since last use, model_a has a bigger use count.
        RankingTestCase {
            use_count_a: 10,
            use_date_a: now,
            use_count_b: 8,
            use_date_b: now,
            expectation: Expectation::Greater,
        },
        // Same days since last use, model_a has a smaller use count.
        RankingTestCase {
            use_count_a: 8,
            use_date_a: now,
            use_count_b: 10,
            use_date_b: now,
            expectation: Expectation::Less,
        },
        // Same days since last use, model_a has larger use count.
        RankingTestCase {
            use_count_a: 8,
            use_date_a: now,
            use_count_b: 8,
            use_date_b: now - days(1),
            expectation: Expectation::Greater,
        },
        // Same use count, model_a has smaller days since last use.
        RankingTestCase {
            use_count_a: 8,
            use_date_a: now - days(1),
            use_count_b: 8,
            use_date_b: now,
            expectation: Expectation::Less,
        },
        // Special case: occasional profiles.
        RankingTestCase {
            use_count_a: 300,
            use_date_a: now - days(5),
            use_count_b: 10,
            use_date_b: now - days(1),
            expectation: Expectation::Greater,
        },
        // Special case: moving.
        RankingTestCase {
            use_count_a: 300,
            use_date_a: now - days(15),
            use_count_b: 10,
            use_date_b: now - days(1),
            expectation: Expectation::Less,
        },
    ];
    for test_case in cases {
        let mut model_a = UsageHistoryInformation::default();
        model_a.set_use_count(test_case.use_count_a);
        model_a.set_use_date(Some(test_case.use_date_a), 1);
        let mut model_b = UsageHistoryInformation::default();
        model_b.set_use_count(test_case.use_count_b);
        model_b.set_use_date(Some(test_case.use_date_b), 1);
        assert_eq!(
            test_case.expectation == Expectation::Greater,
            model_a.has_greater_ranking_than(&model_b, now),
            "a: {}, b: {}",
            test_case.use_count_a,
            test_case.use_count_b
        );
        assert_ne!(
            test_case.expectation == Expectation::Greater,
            model_b.has_greater_ranking_than(&model_a, now)
        );
    }
}

// The usage history of a model: how long ago the last, second last and third
// last uses occurred. `None` means that the model has not been used this often.
type UsageHistory = [Option<TimeDelta>; 3];

fn model_from_usage_history(usage_history: &UsageHistory) -> UsageHistoryInformation {
    let mut model = UsageHistoryInformation::new(3);
    for (i, ago) in usage_history.iter().enumerate() {
        if let Some(ago) = ago {
            model.set_use_date(Some(AutofillClock::now() - *ago), i + 1);
        }
    }
    model
}

struct MergeTestCase {
    usage_history_a: UsageHistory,
    usage_history_b: UsageHistory,
    expected_merged_use_history: UsageHistory,
    use_count_a: usize,
    use_count_b: usize,
    expected_use_count: usize,
}

#[test]
fn merge_usage_histories() {
    let _guard = TestClockGuard::new();
    let cases = [
        // No second/third use date set: the more recent use date becomes the
        // use date and the other use date the second use date.
        MergeTestCase {
            usage_history_a: [Some(days(1)), None, None],
            usage_history_b: [Some(days(2)), None, None],
            expected_merged_use_history: [Some(days(1)), Some(days(2)), None],
            use_count_a: 1,
            use_count_b: 1,
            expected_use_count: 1,
        },
        MergeTestCase {
            usage_history_a: [Some(days(2)), None, None],
            usage_history_b: [Some(days(1)), None, None],
            expected_merged_use_history: [Some(days(1)), Some(days(2)), None],
            use_count_a: 1,
            use_count_b: 5,
            expected_use_count: 5,
        },
        // At least three use dates are set: the second and third use date of
        // the merged profile are populated.
        MergeTestCase {
            usage_history_a: [Some(days(1)), Some(days(3)), Some(days(5))],
            usage_history_b: [Some(days(2)), Some(days(4)), Some(days(6))],
            expected_merged_use_history: [Some(days(1)), Some(days(2)), Some(days(3))],
            use_count_a: 3,
            use_count_b: 1,
            expected_use_count: 3,
        },
    ];
    for test in cases {
        let mut a = model_from_usage_history(&test.usage_history_a);
        let mut b = model_from_usage_history(&test.usage_history_b);
        a.set_use_count(test.use_count_a);
        b.set_use_count(test.use_count_b);
        let expected = model_from_usage_history(&test.expected_merged_use_history);
        assert_eq!(a.usage_history_size(), 3);
        a.merge_usage_histories(&b);
        assert_eq!(a.use_date_at(1), expected.use_date_at(1));
        assert_eq!(a.use_date_at(2), expected.use_date_at(2));
        assert_eq!(a.use_date_at(3), expected.use_date_at(3));
        assert_eq!(a.use_count(), test.expected_use_count);
    }
}

#[test]
fn days_since_last_use_is_zero_for_a_time_not_after_the_last_use() {
    let _guard = TestClockGuard::new();
    let now = AutofillClock::now();
    let model = UsageHistoryInformation::new(1);
    assert_eq!(model.get_days_since_last_use(now), 0);
    assert_eq!(model.get_days_since_last_use(now - days(1)), 0);
    assert_eq!(model.get_days_since_last_use(now + days(3)), 3);
}

#[test]
#[should_panic]
fn zero_history_size_panics() {
    let _ = UsageHistoryInformation::new(0);
}
