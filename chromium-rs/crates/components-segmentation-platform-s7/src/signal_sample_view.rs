// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_sample_view.{h,cc}`.
//!
//! A view on the samples of the signal database that keeps the samples which
//! match a query. The C++ iterator is replaced by the iterators of the
//! standard library over the matching entries.

use chromium_base::time::Time;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s2::internal::database::signal_database::DbEntry;

/// `SignalSampleView::Query`: the filter that the view applies to the samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    /// The metric type to filter in.
    pub r#type: SignalType,
    /// The metric hash to filter in.
    pub metric_hash: u64,
    /// The start of the time period, inclusive.
    pub start: Time,
    /// The end of the time period, inclusive.
    pub end: Time,
    /// The enum values to include. When empty, all the signals are included.
    pub enum_ids: Vec<i32>,
}

impl Query {
    /// `Query(type, metric_hash, start, end, enum_ids)`.
    ///
    /// The C++ has a DCHECK that `enum_ids` is only set for enum histograms.
    /// It is only checked in debug builds here.
    pub fn new(
        r#type: SignalType,
        metric_hash: u64,
        start: Time,
        end: Time,
        enum_ids: Vec<i32>,
    ) -> Self {
        debug_assert!(enum_ids.is_empty() || r#type == SignalType::HISTOGRAM_ENUM);
        Self {
            r#type,
            metric_hash,
            start,
            end,
            enum_ids,
        }
    }

    /// `IsFeatureMatching(sample)`: true if the sample is of the type and hash,
    /// is in the time period, and has an accepted enum value when there are
    /// enum values in the query.
    pub fn is_feature_matching(&self, sample: &DbEntry) -> bool {
        sample.r#type == self.r#type
            && sample.name_hash == self.metric_hash
            && self.start <= sample.time
            && self.end >= sample.time
            && (self.enum_ids.is_empty() || self.enum_ids.contains(&sample.value))
    }
}

/// `SignalSampleView`: the samples of a slice, filtered by an optional query.
/// Without a query, all the samples are in the view.
#[derive(Clone, Copy, Debug)]
pub struct SignalSampleView<'a> {
    samples: &'a [DbEntry],
    query: Option<&'a Query>,
}

impl<'a> SignalSampleView<'a> {
    /// `SignalSampleView(samples, query)`.
    pub fn new(samples: &'a [DbEntry], query: Option<&'a Query>) -> Self {
        Self { samples, query }
    }

    /// The matching samples, in order. This is `begin()` to `end()`.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &'a DbEntry> + '_ {
        let query = self.query;
        self.samples
            .iter()
            .filter(move |sample| query.is_none_or(|q| q.is_feature_matching(sample)))
    }

    /// `Last()`: the last matching sample, or `None` when the view is empty.
    pub fn last(&self) -> Option<&'a DbEntry> {
        self.iter().next_back()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }

    /// `size()`. It takes time proportional to the number of samples when there
    /// is a query.
    pub fn size(&self) -> usize {
        match self.query {
            None => self.samples.len(),
            Some(_) => self.iter().count(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn entry(signal_type: SignalType, name_hash: u64, time: Time, value: i32) -> DbEntry {
        DbEntry {
            r#type: signal_type,
            name_hash,
            time,
            value,
        }
    }

    #[test]
    fn query_matches_type_hash_time_and_enum() {
        let t0 = Time::UNIX_EPOCH + TimeDelta::from_secs(100);
        let query = Query::new(
            SignalType::HISTOGRAM_ENUM,
            7,
            t0,
            t0 + TimeDelta::from_secs(10),
            vec![1],
        );
        let ok = entry(SignalType::HISTOGRAM_ENUM, 7, t0, 1);
        assert!(query.is_feature_matching(&ok));
        // Both ends of the period are included.
        assert!(query.is_feature_matching(&entry(
            SignalType::HISTOGRAM_ENUM,
            7,
            t0 + TimeDelta::from_secs(10),
            1
        )));
        assert!(!query.is_feature_matching(&entry(SignalType::HISTOGRAM_ENUM, 7, t0, 2)));
        assert!(!query.is_feature_matching(&entry(SignalType::HISTOGRAM_VALUE, 7, t0, 1)));
        assert!(!query.is_feature_matching(&entry(SignalType::HISTOGRAM_ENUM, 8, t0, 1)));
        assert!(!query.is_feature_matching(&entry(
            SignalType::HISTOGRAM_ENUM,
            7,
            t0 + TimeDelta::from_secs(11),
            1
        )));
    }

    #[test]
    fn view_without_query_is_the_whole_slice() {
        let t0 = Time::UNIX_EPOCH;
        let samples = vec![
            entry(SignalType::USER_ACTION, 1, t0, 0),
            entry(SignalType::USER_ACTION, 2, t0, 0),
        ];
        let view = SignalSampleView::new(&samples, None);
        assert_eq!(view.size(), 2);
        assert!(!view.is_empty());
        assert_eq!(view.last().map(|e| e.name_hash), Some(2));
    }

    #[test]
    fn view_with_query_keeps_matching_samples_only() {
        let t0 = Time::UNIX_EPOCH;
        let samples = vec![
            entry(SignalType::USER_ACTION, 1, t0, 0),
            entry(SignalType::USER_ACTION, 2, t0, 0),
            entry(SignalType::USER_ACTION, 1, t0, 0),
        ];
        let query = Query::new(
            SignalType::USER_ACTION,
            1,
            t0 - TimeDelta::from_secs(1),
            t0 + TimeDelta::from_secs(1),
            Vec::new(),
        );
        let view = SignalSampleView::new(&samples, Some(&query));
        assert_eq!(view.size(), 2);
        assert_eq!(view.iter().count(), 2);
        let empty = Query::new(SignalType::USER_ACTION, 9, t0, t0, Vec::new());
        let view = SignalSampleView::new(&samples, Some(&empty));
        assert!(view.is_empty());
        assert!(view.last().is_none());
    }
}
