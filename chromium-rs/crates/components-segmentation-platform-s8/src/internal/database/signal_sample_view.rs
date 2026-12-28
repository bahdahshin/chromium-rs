// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_sample_view.h`
//! and `.cc`.
//!
//! The C++ view is an iterator over the samples that match a query. The Rust
//! view gives the same samples in the same order, as the indexes of the
//! samples ([`SignalSampleView::indices`]) or as the samples themselves
//! ([`SignalSampleView::iter`]).

use chromium_base::time::Time;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s2::internal::database::signal_database::DbEntry;

/// `SignalSampleView::Query`: the filter of the samples of a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    /// `type`: the signal type of the samples.
    pub r#type: SignalType,
    /// `metric_hash`: the hash of the histogram or user action name.
    pub metric_hash: u64,
    /// `start`: the start of the period, included.
    pub start: Time,
    /// `end`: the end of the period, included.
    pub end: Time,
    /// `enum_ids`: the accepted enum values. When it is empty, every value is
    /// accepted.
    pub enum_ids: Vec<i32>,
}

impl Query {
    /// `SignalSampleView::Query::Query`.
    ///
    /// The C++ DCHECKs that `enum_ids` is set only for enum histograms. This
    /// is a `debug_assert!` here.
    pub fn new(
        r#type: SignalType,
        metric_hash: u64,
        start: Time,
        end: Time,
        enum_ids: Vec<i32>,
    ) -> Self {
        debug_assert!(enum_ids.is_empty() || r#type == SignalType::HISTOGRAM_ENUM);
        Query {
            r#type,
            metric_hash,
            start,
            end,
            enum_ids,
        }
    }

    /// `Query::IsFeatureMatching`: whether `sample` has the type and the hash
    /// of the query, is in the period, and has an accepted enum value when
    /// the query has accepted values.
    pub fn is_feature_matching(&self, sample: &DbEntry) -> bool {
        sample.r#type == self.r#type
            && sample.name_hash == self.metric_hash
            && self.start <= sample.time
            && self.end >= sample.time
            && (self.enum_ids.is_empty() || self.enum_ids.contains(&sample.value))
    }
}

/// `SignalSampleView`: a view of `samples` that keeps the samples that match
/// `query`. Without a query, every sample is in the view. The view borrows the
/// samples, as the C++ view does.
#[derive(Debug)]
pub struct SignalSampleView<'a> {
    samples: &'a [DbEntry],
    query: Option<Query>,
}

impl<'a> SignalSampleView<'a> {
    /// `SignalSampleView::SignalSampleView`.
    pub fn new(samples: &'a [DbEntry], query: Option<Query>) -> Self {
        SignalSampleView { samples, query }
    }

    /// The index of the first matching sample after `index`, or `samples.len()`
    /// when there is none. `index` is an index of the samples, or `None` for
    /// the start of the samples.
    fn find_next(&self, index: Option<usize>) -> usize {
        let mut next = match index {
            Some(index) => index + 1,
            None => 0,
        };
        while next < self.samples.len() {
            let matches = match &self.query {
                None => true,
                Some(query) => query.is_feature_matching(&self.samples[next]),
            };
            if matches {
                return next;
            }
            next += 1;
        }
        self.samples.len()
    }

    /// The index of the last matching sample before `index`, or
    /// `samples.len()` when there is none.
    fn find_prev(&self, index: usize) -> usize {
        let mut prev = index.min(self.samples.len());
        while prev > 0 {
            prev -= 1;
            let matches = match &self.query {
                None => true,
                Some(query) => query.is_feature_matching(&self.samples[prev]),
            };
            if matches {
                return prev;
            }
        }
        self.samples.len()
    }

    /// `size()`: the number of matching samples.
    pub fn size(&self) -> usize {
        self.indices().count()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }

    /// The indexes of the matching samples, in order. This is what the C++
    /// iterator `current()` gives.
    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        let mut current = self.find_next(None);
        let end = self.samples.len();
        std::iter::from_fn(move || {
            if current >= end {
                return None;
            }
            let found = current;
            current = self.find_next(Some(found));
            Some(found)
        })
    }

    /// The matching samples, in order.
    pub fn iter(&self) -> impl Iterator<Item = &'a DbEntry> + '_ {
        let samples = self.samples;
        self.indices().map(move |index| &samples[index])
    }

    /// `Last()`: the index of the last matching sample, or `None` when there is
    /// none (the C++ `end()` iterator).
    pub fn last(&self) -> Option<usize> {
        let last = self.find_prev(self.samples.len());
        if last >= self.samples.len() {
            None
        } else {
            Some(last)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::time::{Clock, TestClock, TimeDelta};

    const USER_ACTION: &str = "UserAction1";
    const VALUE_HISTOGRAM: &str = "Value.Histogram";
    const ENUM_HISTOGRAM: &str = "Enum.Histogram";

    fn hours(n: i64) -> TimeDelta {
        TimeDelta::from_hours(n)
    }

    /// `GetDatabaseSamples`, with the times relative to `now`.
    fn database_samples(now: Time) -> Vec<DbEntry> {
        let action = hash_metric_name(USER_ACTION);
        let value = hash_metric_name(VALUE_HISTOGRAM);
        let enum_hash = hash_metric_name(ENUM_HISTOGRAM);
        let entry = |r#type: SignalType, name_hash: u64, time: Time, value: i32| DbEntry {
            r#type,
            name_hash,
            time,
            value,
        };
        vec![
            entry(SignalType::USER_ACTION, action, now - hours(100), 0),
            entry(SignalType::USER_ACTION, action, now - hours(89), 0),
            entry(SignalType::USER_ACTION, action, now - hours(64), 0),
            entry(SignalType::USER_ACTION, action, now - hours(55), 1),
            entry(SignalType::USER_ACTION, action, now - hours(40), 2),
            entry(SignalType::USER_ACTION, action, now - hours(20), 3),
            entry(SignalType::USER_ACTION, action, now - hours(10), 1),
            entry(SignalType::USER_ACTION, action, now, 2),
            entry(SignalType::USER_ACTION, action, now + hours(2), 3),
            entry(SignalType::USER_ACTION, action, now + hours(25), 4),
            entry(SignalType::HISTOGRAM_VALUE, value, now - hours(50), 1),
            entry(SignalType::HISTOGRAM_VALUE, value, now - hours(30), 2),
            entry(SignalType::HISTOGRAM_VALUE, value, now - hours(15), 3),
            entry(SignalType::HISTOGRAM_VALUE, value, now, 4),
            entry(SignalType::HISTOGRAM_VALUE, value, now + hours(20), 5),
            // Enum histogram can be used as value as well.
            entry(SignalType::HISTOGRAM_VALUE, enum_hash, now - hours(3), 1),
            entry(SignalType::HISTOGRAM_VALUE, enum_hash, now - hours(3), 2),
            entry(SignalType::HISTOGRAM_VALUE, enum_hash, now - hours(3), 3),
            entry(SignalType::HISTOGRAM_VALUE, enum_hash, now - hours(1), 4),
            entry(SignalType::HISTOGRAM_VALUE, enum_hash, now, 5),
            entry(SignalType::HISTOGRAM_ENUM, enum_hash, now - hours(3), 1),
            entry(SignalType::HISTOGRAM_ENUM, enum_hash, now - hours(3), 2),
            entry(SignalType::HISTOGRAM_ENUM, enum_hash, now - hours(3), 3),
            entry(SignalType::HISTOGRAM_ENUM, enum_hash, now - hours(1), 4),
            entry(SignalType::HISTOGRAM_ENUM, enum_hash, now, 5),
        ]
    }

    /// `VerifySignalSampleViewQuery`.
    fn verify_query(samples: &[DbEntry], query: Query, expected: &[usize]) {
        let view = SignalSampleView::new(samples, Some(query.clone()));
        assert_eq!(view.size(), expected.len());
        assert!(!view.is_empty());
        let indices: Vec<usize> = view.indices().collect();
        assert_eq!(indices, expected);
        for sample in view.iter() {
            assert_eq!(sample.r#type, query.r#type);
            assert_eq!(sample.name_hash, query.metric_hash);
        }
        assert_eq!(view.last(), expected.last().copied());
    }

    #[test]
    fn signal_sample_view_empty() {
        let samples: Vec<DbEntry> = Vec::new();
        let clock = TestClock::default();
        let view1 = SignalSampleView::new(&samples, None);
        assert_eq!(view1.size(), 0);
        assert!(view1.is_empty());
        assert_eq!(view1.indices().next(), None);
        assert_eq!(view1.last(), None);

        let view2 = SignalSampleView::new(
            &samples,
            Some(Query::new(
                SignalType::USER_ACTION,
                hash_metric_name(USER_ACTION),
                clock.now() - hours(50),
                clock.now(),
                Vec::new(),
            )),
        );
        assert_eq!(view2.size(), 0);
        assert!(view2.is_empty());
        assert_eq!(view2.last(), None);
    }

    #[test]
    fn signal_sample_view_query_missing_action() {
        let clock = TestClock::default();
        let samples = database_samples(clock.now());
        let view = SignalSampleView::new(
            &samples,
            Some(Query::new(
                SignalType::USER_ACTION,
                hash_metric_name("MissingAction"),
                clock.now() - hours(50),
                clock.now(),
                Vec::new(),
            )),
        );
        assert_eq!(view.size(), 0);
        assert!(view.is_empty());
        assert_eq!(view.indices().next(), None);
        assert_eq!(view.last(), None);
    }

    #[test]
    fn signal_sample_view_without_query() {
        let clock = TestClock::default();
        let samples = database_samples(clock.now());
        let view = SignalSampleView::new(&samples, None);
        assert_eq!(view.size(), samples.len());
        assert!(!view.is_empty());
        let mut count = 0;
        for (index, sample) in view.iter().enumerate() {
            assert_eq!(view.indices().nth(index), Some(index));
            assert_ne!(sample.r#type, SignalType::UNKNOWN_SIGNAL_TYPE);
            assert!(sample.name_hash > 0);
            count += 1;
        }
        assert_eq!(count, samples.len());
        assert_eq!(view.last(), Some(samples.len() - 1));
    }

    #[test]
    fn signal_sample_view_query_actions() {
        let clock = TestClock::default();
        let samples = database_samples(clock.now());
        verify_query(
            &samples,
            Query::new(
                SignalType::USER_ACTION,
                hash_metric_name(USER_ACTION),
                clock.now() - hours(50),
                clock.now(),
                Vec::new(),
            ),
            &[4, 5, 6, 7],
        );
    }

    #[test]
    fn signal_sample_view_histogram() {
        let clock = TestClock::default();
        let samples = database_samples(clock.now());
        // Use enum hash as value.
        verify_query(
            &samples,
            Query::new(
                SignalType::HISTOGRAM_VALUE,
                hash_metric_name(ENUM_HISTOGRAM),
                clock.now() - hours(50),
                clock.now(),
                Vec::new(),
            ),
            &[15, 16, 17, 18, 19],
        );
    }

    #[test]
    fn signal_sample_view_enum_filtering() {
        let clock = TestClock::default();
        let samples = database_samples(clock.now());
        let enum_hash = hash_metric_name(ENUM_HISTOGRAM);
        verify_query(
            &samples,
            Query::new(
                SignalType::HISTOGRAM_ENUM,
                enum_hash,
                clock.now() - hours(3),
                clock.now(),
                Vec::new(),
            ),
            &[20, 21, 22, 23, 24],
        );
        verify_query(
            &samples,
            Query::new(
                SignalType::HISTOGRAM_ENUM,
                enum_hash,
                clock.now() - hours(3),
                clock.now(),
                vec![1, 3, 5],
            ),
            &[20, 22, 24],
        );
        verify_query(
            &samples,
            Query::new(
                SignalType::HISTOGRAM_ENUM,
                enum_hash,
                clock.now() - hours(2),
                clock.now(),
                vec![1, 4],
            ),
            &[23],
        );
    }
}
