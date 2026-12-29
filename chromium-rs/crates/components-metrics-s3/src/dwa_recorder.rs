// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/dwa/dwa_recorder.{h,cc}`: keeps the DWA entries until
//! they are turned into `DeidentifiedWebAnalyticsEvent`s.
//!
//! The C++ keeps one global recorder, read through `DwaRecorder::Get()`. Here
//! [`DwaRecorder::with_global`] gives access to the recorder of the calling
//! thread, and a recorder can also be made directly with [`DwaRecorder::new`].
//! The C++ sequence checks are not ported.
//!
//! `base::HashMetricName` and `base::HashFieldTrialName` are traits, supplied by
//! the caller, and `base::FieldTrialList` is the trait [`ActiveFieldTrials`].

use std::cell::RefCell;
use std::collections::BTreeMap;

use chromium_base::feature::{Feature, FeatureList};
use chromium_mojom::components::metrics::dwa::mojom::dwa_interface::DwaEntry;
use chromium_proto::third_party::metrics_proto::dwa::deidentified_web_analytics::{
    DeidentifiedWebAnalyticsEvent, DeidentifiedWebAnalyticsEvent_Metric,
};
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto_FieldTrial;

use crate::private_metrics_features::PRIVATE_METRICS_FEATURE;

/// Enables DWA recording. DWA is deprecated and scheduled for removal, so do not
/// enable it.
pub const DWA_FEATURE: Feature = Feature {
    name: "DwaFeature",
    enabled_by_default: false,
};

/// `base::HashFieldTrialName`: the first four bytes of the SHA-1 digest of the
/// name, read as a little-endian number. The caller supplies it.
pub trait FieldTrialNameHasher {
    /// Returns `base::HashFieldTrialName(name)`.
    fn hash_field_trial_name(&self, name: &str) -> u32;
}

/// `base::FieldTrialList::GetActiveFieldTrialGroups`, with runtime overrides
/// included.
pub trait ActiveFieldTrials {
    /// The `(trial name, group name)` pairs of the active field trials. A
    /// trial name can appear more than once. The first pair of each name is
    /// used, as the C++ `insert` keeps the first entry.
    fn active_groups(&self) -> Vec<(String, String)>;
}

/// Returns whether either the DWA feature or the private metrics feature is
/// enabled in `features`.
pub fn is_dwa_or_private_metrics_feature_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DWA_FEATURE) || features.is_enabled(&PRIVATE_METRICS_FEATURE)
}

/// Fills the field trials of `dwa_event` with the hashed names and groups of the
/// trials in `studies_of_interest` that are active. Trials are visited in key
/// order, as the C++ `flat_map` is.
fn populate_field_trials_for_dwa_event(
    studies_of_interest: &BTreeMap<String, bool>,
    active_field_trial_groups: &BTreeMap<String, String>,
    hasher: &dyn FieldTrialNameHasher,
    dwa_event: &mut DeidentifiedWebAnalyticsEvent,
) {
    for trial_name in studies_of_interest.keys() {
        if let Some(group_name) = active_field_trial_groups.get(trial_name) {
            dwa_event.field_trials.push(SystemProfileProto_FieldTrial {
                name_id: Some(hasher.hash_field_trial_name(trial_name)),
                group_id: Some(hasher.hash_field_trial_name(group_name)),
                ..Default::default()
            });
        }
    }
}

/// Turns `entries` into `DeidentifiedWebAnalyticsEvent`s, in order.
fn build_dwa_events(
    entries: &[DwaEntry],
    field_trial_hasher: &dyn FieldTrialNameHasher,
    active_fields: &dyn ActiveFieldTrials,
) -> Vec<DeidentifiedWebAnalyticsEvent> {
    let mut active_field_trial_groups = BTreeMap::new();
    for (trial_name, group_name) in active_fields.active_groups() {
        active_field_trial_groups
            .entry(trial_name)
            .or_insert(group_name);
    }

    entries
        .iter()
        .map(|entry| {
            let mut event = DeidentifiedWebAnalyticsEvent {
                event_hash: Some(entry.event_hash),
                content_hash: Some(entry.content_hash),
                ..Default::default()
            };
            for (metric_hash, metric_value) in &entry.metrics {
                event.metric.push(DeidentifiedWebAnalyticsEvent_Metric {
                    name_hash: Some(*metric_hash),
                    value: Some(*metric_value),
                    ..Default::default()
                });
            }
            populate_field_trials_for_dwa_event(
                &entry.studies_of_interest,
                &active_field_trial_groups,
                field_trial_hasher,
                &mut event,
            );
            event
        })
        .collect()
}

thread_local! {
    static GLOBAL_RECORDER: RefCell<DwaRecorder> = RefCell::new(DwaRecorder::new());
}

/// Holds the DWA entries of the process until they are taken.
#[derive(Debug, Default)]
pub struct DwaRecorder {
    /// Local storage for the list of entries.
    entries: Vec<DwaEntry>,
    recorder_enabled: bool,
}

impl DwaRecorder {
    /// Creates a recorder that is not enabled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `f` with the recorder of the calling thread. This replaces
    /// `DwaRecorder::Get()`. The C++ recorder is shared by the process.
    pub fn with_global<R>(f: impl FnOnce(&mut DwaRecorder) -> R) -> R {
        GLOBAL_RECORDER.with(|recorder| f(&mut recorder.borrow_mut()))
    }

    /// Enables recording if the DWA or the private metrics feature is enabled in
    /// `features`.
    pub fn enable_recording(&mut self, features: &FeatureList) {
        self.recorder_enabled = is_dwa_or_private_metrics_feature_enabled(features);
    }

    pub fn disable_recording(&mut self) {
        self.recorder_enabled = false;
    }

    /// Deletes all unsent entries.
    pub fn purge(&mut self) {
        self.entries.clear();
    }

    /// Returns whether this recorder is enabled.
    pub fn is_enabled(&self) -> bool {
        self.recorder_enabled
    }

    /// Adds an entry, if recording is enabled. Otherwise the entry is dropped.
    pub fn add_entry(&mut self, entry: DwaEntry) {
        if !self.recorder_enabled {
            return;
        }
        self.entries.push(entry);
    }

    /// Returns true if there are entries.
    pub fn has_entries(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Takes all the entries out of the recorder and builds the events from them.
    pub fn take_dwa_events(
        &mut self,
        field_trial_hasher: &dyn FieldTrialNameHasher,
        active_fields: &dyn ActiveFieldTrials,
    ) -> Vec<DeidentifiedWebAnalyticsEvent> {
        // No entries, so there is nothing to do.
        if self.entries.is_empty() {
            return Vec::new();
        }
        let dwa_events = build_dwa_events(&self.entries, field_trial_hasher, active_fields);
        self.entries.clear();
        dwa_events
    }

    /// The entries, for tests.
    pub fn get_entries_for_testing(&self) -> &[DwaEntry] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dwa_entry_builder::DwaEntryBuilder;
    use crate::histogram_encoder::MetricNameHasher;
    use net_base_s1::registry_controlled_domain::RuleList;
    use std::collections::HashMap;

    /// Known answers from the definitions: `HashMetricName` is the MD5 digest
    /// (first 8 bytes, big-endian) and `HashFieldTrialName` is the SHA-1 digest
    /// (first 4 bytes, little-endian). The values were computed for the names
    /// the tests use.
    struct KnownHashes;

    impl MetricNameHasher for KnownHashes {
        fn hash_metric_name(&self, name: &str) -> u64 {
            match name {
                "Kangaroo.Jumped" => 0x21f5_3654_11b5_8238,
                "Frog.Leaped" => 0x87aa_9865_6d1a_2025,
                "adtech.com" => 0x4f5a_ed07_ccff_3ce7,
                "adtech2.com" => 0x81a9_c421_e76e_25f0,
                "Length" => 0xba2a_9c6c_8c77_e03f,
                "Width" => 0x3295_4654_ac8f_e66a,
                "Distance" => 0x0aa6_f421_0bf3_73c9,
                _ => 0,
            }
        }
    }

    impl FieldTrialNameHasher for KnownHashes {
        fn hash_field_trial_name(&self, name: &str) -> u32 {
            match name {
                "test_trial_1" => 0x963f_c309,
                "test_trial_2" => 0xaa7a_5b29,
                "test_trial_3" => 0x0597_1ce3,
                "test_group_1" => 0x1b1e_1b86,
                "test_group_2" => 0x5412_a1d9,
                "test_group_8" => 0x957b_049c,
                _ => 0,
            }
        }
    }

    /// The active trials of the C++ test.
    struct Trials(Vec<(String, String)>);

    impl ActiveFieldTrials for Trials {
        fn active_groups(&self) -> Vec<(String, String)> {
            self.0.clone()
        }
    }

    /// The public suffix list of the tests. The hosts of the tests all have the
    /// registry `com`, so this list gives the same domains as the C++ list.
    fn rules() -> RuleList {
        RuleList::new(&["com"], &[])
    }

    fn features(dwa_enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&DWA_FEATURE, dwa_enabled);
        features
    }

    fn enabled_recorder() -> DwaRecorder {
        let mut recorder = DwaRecorder::new();
        recorder.purge();
        recorder.enable_recording(&features(true));
        recorder
    }

    /// Converts the metrics of an event into a map, as the C++ test does.
    fn metric_map(event: &DeidentifiedWebAnalyticsEvent) -> HashMap<u64, i64> {
        event
            .metric
            .iter()
            .map(|m| (m.name_hash(), m.value()))
            .collect()
    }

    /// Converts the field trials of an event into `(name, group)` pairs.
    fn field_trial_pairs(event: &DeidentifiedWebAnalyticsEvent) -> Vec<(u32, u32)> {
        event
            .field_trials
            .iter()
            .map(|f| (f.name_id(), f.group_id()))
            .collect()
    }

    #[test]
    fn validate_has_entries_when_entry_is_added() {
        let mut recorder = enabled_recorder();
        let mut builder = DwaEntryBuilder::new("Kangaroo.Jumped", &KnownHashes);
        builder.set_content("https://adtech.com", &KnownHashes, &rules());
        builder.set_metric("Length", 5, &KnownHashes);
        builder.record(Some(&mut recorder));
        assert!(recorder.has_entries());
    }

    #[test]
    fn validate_entries_when_recording_is_disabled() {
        let mut recorder = enabled_recorder();
        recorder.disable_recording();
        let mut builder = DwaEntryBuilder::new("Kangaroo.Jumped", &KnownHashes);
        builder.set_content("https://adtech.com", &KnownHashes, &rules());
        builder.set_metric("Length", 5, &KnownHashes);
        builder.record(Some(&mut recorder));
        assert!(!recorder.has_entries());
    }

    #[test]
    fn validate_recorder_records() {
        let mut recorder = enabled_recorder();

        let mut builder_1 = DwaEntryBuilder::new("Kangaroo.Jumped", &KnownHashes);
        builder_1.set_content("https://adtech.com", &KnownHashes, &rules());
        builder_1.add_to_studies_of_interest("test_trial_1");
        builder_1.add_to_studies_of_interest("test_trial_2");
        builder_1.set_metric("Length", 5, &KnownHashes);
        builder_1.set_metric("Width", 10, &KnownHashes);
        builder_1.record(Some(&mut recorder));

        let mut builder_2 = DwaEntryBuilder::new("Frog.Leaped", &KnownHashes);
        builder_2.set_content("https://adtech.com", &KnownHashes, &rules());
        builder_2.add_to_studies_of_interest("test_trial_1");
        builder_2.add_to_studies_of_interest("test_trial_2");
        builder_2.set_metric("Distance", 20, &KnownHashes);
        builder_2.record(Some(&mut recorder));

        let mut builder_3 = DwaEntryBuilder::new("Kangaroo.Jumped", &KnownHashes);
        builder_3.set_content("https://adtech2.com", &KnownHashes, &rules());
        builder_3.add_to_studies_of_interest("test_trial_3");
        builder_3.set_metric("Length", 3, &KnownHashes);
        builder_3.set_metric("Width", 12, &KnownHashes);
        builder_3.record(Some(&mut recorder));

        assert!(recorder.has_entries());
        let trials = Trials(vec![
            ("test_trial_1".into(), "test_group_2".into()),
            ("test_trial_2".into(), "test_group_1".into()),
            ("test_trial_3".into(), "test_group_8".into()),
        ]);
        let events = recorder.take_dwa_events(&KnownHashes, &trials);
        assert!(!recorder.has_entries());
        assert_eq!(events.len(), 3);
        let (Some(first), Some(second), Some(third)) =
            (events.first(), events.get(1), events.get(2))
        else {
            panic!("three events are expected");
        };

        // Event and content hashes.
        assert_eq!(first.event_hash(), 0x21f5_3654_11b5_8238);
        assert_eq!(second.event_hash(), 0x87aa_9865_6d1a_2025);
        assert_eq!(third.event_hash(), 0x21f5_3654_11b5_8238);
        assert_eq!(first.content_hash(), 0x4f5a_ed07_ccff_3ce7);
        assert_eq!(second.content_hash(), 0x4f5a_ed07_ccff_3ce7);
        assert_eq!(third.content_hash(), 0x81a9_c421_e76e_25f0);

        // Metrics.
        assert_eq!(first.metric.len(), 2);
        assert_eq!(
            metric_map(first),
            HashMap::from([(0xba2a_9c6c_8c77_e03f, 5), (0x3295_4654_ac8f_e66a, 10)])
        );
        assert_eq!(second.metric.len(), 1);
        assert_eq!(
            metric_map(second),
            HashMap::from([(0x0aa6_f421_0bf3_73c9, 20)])
        );
        assert_eq!(third.metric.len(), 2);
        assert_eq!(
            metric_map(third),
            HashMap::from([(0xba2a_9c6c_8c77_e03f, 3), (0x3295_4654_ac8f_e66a, 12)])
        );

        // Field trials, in key order.
        let mut first_pairs = field_trial_pairs(first);
        first_pairs.sort_unstable();
        let mut expected_first = vec![(0x963f_c309, 0x5412_a1d9), (0xaa7a_5b29, 0x1b1e_1b86)];
        expected_first.sort_unstable();
        assert_eq!(first_pairs, expected_first);
        let mut second_pairs = field_trial_pairs(second);
        second_pairs.sort_unstable();
        assert_eq!(second_pairs, expected_first);
        assert_eq!(field_trial_pairs(third), vec![(0x0597_1ce3, 0x957b_049c)]);
    }

    #[test]
    fn feature_disabled() {
        let mut recorder = DwaRecorder::new();
        recorder.enable_recording(&features(false));
        let mut builder = DwaEntryBuilder::new("Kangaroo.Jumped", &KnownHashes);
        builder.set_content("https://adtech.com", &KnownHashes, &rules());
        builder.set_metric("Length", 5, &KnownHashes);
        builder.record(Some(&mut recorder));
        assert!(!recorder.has_entries());
    }

    #[test]
    fn private_metrics_feature_enables_recording() {
        let mut features = FeatureList::default();
        features.set_enabled(&PRIVATE_METRICS_FEATURE, true);
        let mut recorder = DwaRecorder::new();
        recorder.enable_recording(&features);
        assert!(recorder.is_enabled());
    }

    #[test]
    fn take_dwa_events_with_no_entries_returns_nothing() {
        let mut recorder = enabled_recorder();
        let trials = Trials(Vec::new());
        assert!(recorder.take_dwa_events(&KnownHashes, &trials).is_empty());
    }
}
