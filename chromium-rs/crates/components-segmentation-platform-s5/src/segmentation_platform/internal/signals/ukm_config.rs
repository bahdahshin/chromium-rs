// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/signals/ukm_config.{h,cc}`.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use components_segmentation_platform_s1::internal::database::ukm_types::{
    UkmEventHash, UkmEventsToMetricsMap, UkmMetricHash,
};

/// `UkmConfig::MergeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeResult {
    /// A new event hash that was not observed was added to the config by the
    /// merge.
    NewEventAdded,
    /// No new event hash was added. `NoNewEvent` is returned even when new
    /// metrics were added to existing event hashes.
    NoNewEvent,
}

/// `UkmConfig`: the config for observation and storage of UKM.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UkmConfig {
    metrics_for_event: UkmEventsToMetricsMap,
}

impl UkmConfig {
    /// `UkmConfig::UkmConfig`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `UkmConfig::Merge`. Merges all the events of `config`. The result says
    /// whether new UKM events were added to this config.
    pub fn merge(&mut self, config: &UkmConfig) -> MergeResult {
        let mut result = MergeResult::NoNewEvent;
        for (event, metrics) in &config.metrics_for_event {
            let entry = match self.metrics_for_event.entry(*event) {
                Entry::Vacant(vacant) => {
                    result = MergeResult::NewEventAdded;
                    vacant.insert(BTreeSet::new())
                }
                Entry::Occupied(occupied) => occupied.into_mut(),
            };
            entry.extend(metrics.iter().copied());
        }
        result
    }

    /// `UkmConfig::GetRawObservedEvents`. Returns the event hashes that are
    /// observed, for sending them to `UkmRecorderImpl`.
    pub fn get_raw_observed_events(&self) -> BTreeSet<u64> {
        self.metrics_for_event
            .keys()
            .map(|event| event.get_unsafe_value())
            .collect()
    }

    /// `UkmConfig::GetObservedMetrics`. Returns the metrics observed for
    /// `event`, or `None` if the event is not observed.
    pub fn get_observed_metrics(&self, event: UkmEventHash) -> Option<&BTreeSet<UkmMetricHash>> {
        self.metrics_for_event.get(&event)
    }

    /// `UkmConfig::AddEvent`. Adds the event and its metrics for observation.
    pub fn add_event(&mut self, event_hash: UkmEventHash, metrics: &BTreeSet<UkmMetricHash>) {
        self.metrics_for_event
            .entry(event_hash)
            .or_default()
            .extend(metrics.iter().copied());
    }

    /// `UkmConfig::metrics_for_event_for_testing`.
    pub fn metrics_for_event_for_testing(
        &self,
    ) -> &BTreeMap<UkmEventHash, BTreeSet<UkmMetricHash>> {
        &self.metrics_for_event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_metric(value: u64) -> UkmMetricHash {
        UkmMetricHash::from_unsafe_value(value)
    }

    fn metrics(values: &[u64]) -> BTreeSet<UkmMetricHash> {
        values.iter().map(|&value| test_metric(value)).collect()
    }

    // The event hashes that `UkmEventHash::Generator` gives in C++, in order.
    fn generated_events() -> [UkmEventHash; 3] {
        [
            UkmEventHash::from_unsafe_value(1),
            UkmEventHash::from_unsafe_value(2),
            UkmEventHash::from_unsafe_value(3),
        ]
    }

    #[test]
    fn add_events() {
        let [event1, event2, event3] = generated_events();
        let mut config = UkmConfig::new();
        assert_eq!(
            config.metrics_for_event_for_testing(),
            &UkmEventsToMetricsMap::new()
        );
        assert!(config.get_observed_metrics(event1).is_none());
        assert_eq!(config.get_raw_observed_events(), BTreeSet::new());

        config.add_event(event1, &metrics(&[100, 101, 102]));
        let mut expected = UkmEventsToMetricsMap::new();
        expected.insert(event1, metrics(&[100, 101, 102]));
        assert_eq!(config.metrics_for_event_for_testing(), &expected);
        assert_eq!(
            config.get_observed_metrics(event1),
            Some(&metrics(&[100, 101, 102]))
        );
        assert!(config.get_observed_metrics(event3).is_none());
        assert_eq!(config.get_raw_observed_events(), BTreeSet::from([1]));

        config.add_event(event2, &metrics(&[100]));
        expected.insert(event2, metrics(&[100]));
        assert_eq!(config.metrics_for_event_for_testing(), &expected);

        config.add_event(event2, &metrics(&[100, 102, 103]));
        assert_eq!(
            config.get_observed_metrics(event1),
            Some(&metrics(&[100, 101, 102]))
        );
        assert_eq!(
            config.get_observed_metrics(event2),
            Some(&metrics(&[100, 102, 103]))
        );
        assert_eq!(config.get_raw_observed_events(), BTreeSet::from([1, 2]));
    }

    #[test]
    fn merge_config() {
        let [event1, event2, event3] = generated_events();
        let mut config1 = UkmConfig::new();
        config1.add_event(event1, &metrics(&[100, 101, 102]));
        config1.add_event(event2, &metrics(&[100]));

        let mut config2 = UkmConfig::new();
        config2.add_event(event1, &metrics(&[102]));
        config2.add_event(event2, &metrics(&[100, 102]));
        config2.add_event(event3, &metrics(&[120, 121]));

        assert_eq!(config1.merge(&config2), MergeResult::NewEventAdded);
        let mut expected = UkmEventsToMetricsMap::new();
        expected.insert(event1, metrics(&[100, 101, 102]));
        expected.insert(event2, metrics(&[100, 102]));
        expected.insert(event3, metrics(&[120, 121]));
        assert_eq!(config1.metrics_for_event_for_testing(), &expected);

        // As in C++, the test adds to `config2` after the merge, and merges an
        // empty `config3`.
        config2.add_event(event1, &metrics(&[150, 151]));
        let config3 = UkmConfig::new();
        assert_eq!(config1.merge(&config3), MergeResult::NoNewEvent);
    }
}
