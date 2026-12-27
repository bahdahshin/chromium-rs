// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/ukm_entry_builder.{h,cc}`.
//!
//! It also stands in for the classes in `ukm::builders`, which C++ generates
//! from `ukm.xml`: `ukm::builders::Foo_Bar(id).SetBaz(1).Record(r)` becomes a
//! builder for the event `Foo.Bar` with the metric `Baz`. The generated classes
//! hash the same names.

use chromium_base::metrics_hashes::hash_metric_name;
use services_metrics_s1::ukm_source_id::{SourceId, SourceIdObj};

use super::ukm_entry_builder_base::UkmEntryBuilderBase;
use super::ukm_recorder::UkmRecorder;

/// `ukm::UkmEntryBuilder`. C++ inherits `Record`, `GetEntryForTesting` and
/// `TakeEntry`; here they are reached through [`Self::base`], and `record` also
/// directly.
#[derive(Debug)]
pub struct UkmEntryBuilder {
    /// The base class.
    pub base: UkmEntryBuilderBase,
}

impl UkmEntryBuilder {
    /// `UkmEntryBuilder(source_id, event_name)`.
    pub fn new(source_id: SourceId, event_name: &str) -> Self {
        Self {
            base: UkmEntryBuilderBase::new(source_id, hash_metric_name(event_name)),
        }
    }

    /// The same for a `SourceIdObj`, which the generated classes also take.
    pub fn from_source_id_obj(source_id: SourceIdObj, event_name: &str) -> Self {
        Self::new(source_id.to_int64(), event_name)
    }

    /// `SetMetric`. Returns the builder, as the generated setters do.
    pub fn set_metric(&mut self, metric_name: &str, value: i64) -> &mut Self {
        self.base
            .set_metric_internal(hash_metric_name(metric_name), value);
        self
    }

    /// `Record`.
    pub fn record(&mut self, recorder: Option<&dyn UkmRecorder>) {
        self.base.record(recorder);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_metrics_s1::ukm_source_id::INVALID_SOURCE_ID;
    use services_tracing_s4::ukm_source::NavigationData;
    use url_s2::gurl::GURL;

    use super::super::ukm_recorder::{AppType, Observer};
    use super::*;

    /// `UkmEntryBuilderTest.BuilderAllowsUpdatingMetrics`.
    #[test]
    fn builder_allows_updating_metrics() {
        let mut builder = UkmEntryBuilder::new(INVALID_SOURCE_ID, "Kangaroo.Jumped");
        let values = |builder: &UkmEntryBuilder| {
            let entry = builder.base.get_entry_for_testing().unwrap();
            entry.metrics.values().copied().collect::<Vec<_>>()
        };
        builder.set_metric("Length", 4);
        assert_eq!(vec![4], values(&builder));
        builder.set_metric("Length", 5);
        assert_eq!(vec![5], values(&builder));
    }

    #[derive(Default)]
    struct FakeRecorder {
        observers: ObserverList<dyn Observer>,
        entries: RefCell<Vec<UkmEntry>>,
    }

    impl UkmRecorder for FakeRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }
        fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
        fn update_source_url(&self, _: SourceId, _: &GURL) {}
        fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
        fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
        fn mark_source_for_deletion(&self, _: SourceId) {}
    }

    #[test]
    fn an_entry_is_recorded_once() {
        let recorder = FakeRecorder::default();
        let mut builder = UkmEntryBuilder::new(7, "Kangaroo.Jumped");
        builder.set_metric("Length", 4).record(Some(&recorder));
        // The entry is used up.
        builder.set_metric("Length", 5).record(Some(&recorder));
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(7, entries[0].source_id);
        assert_eq!(hash_metric_name("Kangaroo.Jumped"), entries[0].event_hash);
        assert_eq!(
            Some(&4),
            entries[0].metrics.get(&hash_metric_name("Length"))
        );
    }

    #[test]
    fn an_entry_without_a_recorder_is_discarded() {
        let mut builder = UkmEntryBuilder::new(7, "Kangaroo.Jumped");
        builder.record(None);
        assert_eq!(None, builder.base.take_entry());
    }
}
