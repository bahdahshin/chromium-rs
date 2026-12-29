// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/limited_layer_entropy_cost_tracker.{h,cc}`.
//!
//! The C++ `DumpWithoutCrashing()` that runs when the tracker is invalidated
//! is the trait [`InvalidationReport`], which the caller implements.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use chromium_proto::components::variations::proto::layer::{
    Layer, Layer_EntropyMode, Layer_LayerMember,
};
use chromium_proto::components::variations::proto::study::Study;
use components_variations_s1::experiment_group_ids::{
    consumes_entropy, is_weighted_group_with_experiment_id,
};
use components_variations_s4::variations_layers::VariationsLayers;

const INVALID_LAYER_ID: u32 = 0;
const INVALID_LAYER_MEMBER_ID: u32 = 0;
const MIN_TIME_STAMP: i64 = 0;
const MAX_TIME_STAMP: i64 = i64::MAX;

/// Returns the given timestamp if it is positive, otherwise the default value.
fn get_timestamp(t: i64, default_if_not_valid: i64) -> i64 {
    if t <= MIN_TIME_STAMP {
        default_if_not_valid
    } else {
        t
    }
}

/// Returns the effective `[start, end)` visibility window (with `start < end`)
/// for `study`, or `None` if the study can never be visible at runtime.
fn get_web_visibility_window(study: &Study) -> Option<(i64, i64)> {
    let start_time = std::cmp::max(
        get_timestamp(study.filter().start_date(), MIN_TIME_STAMP),
        get_timestamp(study.google_web_visibility_start_date(), MIN_TIME_STAMP),
    );
    let end_time = std::cmp::min(
        get_timestamp(study.filter().end_date(), MAX_TIME_STAMP),
        get_timestamp(study.google_web_visibility_end_date(), MAX_TIME_STAMP),
    );
    // Matches `VariationsSeedProcessor::GetWebVisibilityTimeWindow()`: whenever
    // `start_time >= end_time`, the resulting window is empty so the study can
    // never transmit VariationIDs.
    if start_time >= end_time {
        return None;
    }
    Some((start_time, end_time))
}

/// Converts a probability value (numerator/denominator) to bits of entropy.
///
/// # Panics
///
/// Panics if `numerator` is 0 or greater than `denominator`.
fn convert_to_bits_of_entropy(numerator: u64, denominator: u64) -> f64 {
    assert!(numerator > 0, "CHECK_GT(numerator, 0u) failed");
    assert!(
        numerator <= denominator,
        "CHECK_LE(numerator, denominator) failed"
    );
    -((numerator as f64) / (denominator as f64)).log2()
}

/// Returns the amount of entropy (in bits) used by `study`.
///
/// # Panics
///
/// Panics if `study` does not consume entropy, or if the total weight
/// overflows.
fn get_entropy_used_by_study(study: &Study) -> f64 {
    assert!(
        consumes_entropy(study),
        "CHECK(ConsumesEntropy(study)) failed"
    );
    // `u32` to match the type of the `probability_weight` field.
    let mut min_weight = u32::MAX;
    let mut total_weight: u64 = 0;
    for experiment in &study.experiment {
        let next = total_weight.checked_add(u64::from(experiment.probability_weight()));
        assert!(next.is_some(), "CheckAdd of the total weight overflowed");
        total_weight = next.unwrap_or_default();
        // Only consider groups that can contribute to a study's entropy cost.
        if is_weighted_group_with_experiment_id(experiment) {
            min_weight = std::cmp::min(min_weight, experiment.probability_weight());
        }
    }
    // `convert_to_bits_of_entropy()` requires 0 < min_weight <= total_weight,
    // which is implied by `consumes_entropy()`, so check it again here.
    assert!(total_weight > 0, "CHECK(total_weight > 0) failed");
    assert!(
        u64::from(min_weight) <= total_weight,
        "CHECK(min_weight <= total_weight) failed"
    );
    // Mathematically, this is -log2(min_weight / total_weight). The entropy is
    // maximal for clients assigned to the smallest group in the study.
    convert_to_bits_of_entropy(u64::from(min_weight), total_weight)
}

/// Computes the entropy used by the limited layer member.
fn get_layer_member_entropy(member: &Layer_LayerMember, num_slots: u64) -> f64 {
    // `u32` arithmetic as in C++, which wraps on overflow.
    let mut num_slots_in_member: u32 = 0;
    for range in &member.slots {
        // Adding one since the range is inclusive.
        num_slots_in_member = num_slots_in_member
            .wrapping_add(range.end().wrapping_sub(range.start()).wrapping_add(1));
    }
    convert_to_bits_of_entropy(u64::from(num_slots_in_member), num_slots)
}

/// An entropy event is `(timestamp, entropy change)`. The timestamp is the
/// time in seconds since the Unix epoch, UTC. Events sort by time, then by
/// entropy change, so entropy is removed before it is added at the same time.
type EntropyEvent = (i64, f64);

fn compare_entropy_events(a: &EntropyEvent, b: &EntropyEvent) -> Ordering {
    a.0.cmp(&b.0)
        .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal))
}

/// What the C++ does when the tracker is invalidated by bad input:
/// `base::debug::DumpWithoutCrashing()`, which reports the crash keys that are
/// in scope at that time.
pub trait InvalidationReport {
    /// Reports that the tracker has been invalidated.
    fn report_invalidation(&self);
}

/// Tracks the total entropy used by studies assigned to a limited layer.
pub struct LimitedLayerEntropyCostTracker<'a> {
    /// The maximum allowed entropy limit for any member of the limited layer.
    entropy_limit_in_bits: f64,
    /// Reports each invalidation of the tracker.
    report: &'a dyn InvalidationReport,
    /// ID of the active limited layer. Used to check that every study refers to it.
    limited_layer_id: u32,
    /// Entropy events by each layer member, keyed by member ID.
    entropy_events_by_member_id: BTreeMap<u32, Vec<EntropyEvent>>,
    /// IDs of the members referenced by at least one entropy-consuming study.
    /// Only these members have their base cost counted.
    members_with_entropy_consuming_studies: BTreeSet<u32>,
    /// Whether all input given to the tracker has been valid.
    is_valid: bool,
}

impl<'a> LimitedLayerEntropyCostTracker<'a> {
    /// Tracks the entropy consumed by studies that reference `layer`. Each
    /// invalidation is passed to `report`.
    ///
    /// The tracker validates `layer` again, and becomes invalid if a check
    /// fails.
    ///
    /// # Panics
    ///
    /// Panics where the C++ CHECKs (`convert_to_bits_of_entropy` on a member
    /// whose slot count is zero, or a duplicate member ID after a valid check).
    pub fn new(
        layer: &Layer,
        entropy_limit_in_bits: f64,
        report: &'a dyn InvalidationReport,
    ) -> Self {
        let mut tracker = Self {
            entropy_limit_in_bits,
            report,
            limited_layer_id: layer.id(),
            entropy_events_by_member_id: BTreeMap::new(),
            members_with_entropy_consuming_studies: BTreeSet::new(),
            is_valid: true,
        };
        tracker.build(layer);
        tracker
    }

    fn build(&mut self, layer: &Layer) {
        // Each condition is checked separately, as in C++.
        if self.limited_layer_id == INVALID_LAYER_ID {
            self.invalidate();
            return;
        }
        if self.entropy_limit_in_bits <= 0.0 {
            self.invalidate();
            return;
        }
        let num_slots = layer.num_slots();
        if num_slots == 0 {
            self.invalidate();
            return;
        }
        let layer_members = &layer.members;
        if layer_members.is_empty() {
            self.invalidate();
            return;
        }
        if layer.entropy_mode() != Layer_EntropyMode::LIMITED {
            self.invalidate();
            return;
        }
        if !VariationsLayers::are_slot_bounds_valid(layer) {
            self.invalidate();
            return;
        }

        // Compute the entropy used by each layer member keyed by its member ID.
        let mut seen_member_ids = BTreeSet::new();
        for member in layer_members {
            if member.id() == INVALID_LAYER_MEMBER_ID {
                self.invalidate();
                return;
            }
            if !seen_member_ids.insert(member.id()) {
                // A duplicated layer member ID.
                self.invalidate();
                return;
            }
            if member.slots.is_empty() {
                // Members with no slot ranges are skipped: no client can match
                // them. A study that references them is rejected in
                // `add_entropy_used_by_study()`.
                continue;
            }
            // The base entropy cost of the member, counted only when there is
            // at least one entropy-consuming study that references the member.
            let events = self
                .entropy_events_by_member_id
                .entry(member.id())
                .or_default();
            events.push((
                MIN_TIME_STAMP,
                get_layer_member_entropy(member, u64::from(num_slots)),
            ));
        }
    }

    /// Returns true if the tracker is valid.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// Calculates the entropy used by the study and adds it to the total
    /// entropy of each referenced layer member.
    ///
    /// Returns false if the tracker is or becomes invalid, because the input is
    /// bad. Returns true if the study's entropy was added. It does not mean
    /// that the entropy limit has not been exceeded: check
    /// [`Self::is_entropy_limit_exceeded`] for that.
    ///
    /// The study must be assigned to the layer that was given to [`Self::new`].
    ///
    /// # Panics
    ///
    /// Panics where the C++ CHECKs (see `get_entropy_used_by_study`).
    pub fn add_entropy_used_by_study(&mut self, study: &Study) -> bool {
        if !self.is_valid() {
            return false;
        }
        // The study data comes from an external source, so each condition is
        // checked separately.
        if !study.has_layer() {
            self.invalidate();
            return false;
        }
        let layer_ref = study.layer();
        if layer_ref.layer_id() != self.limited_layer_id {
            self.invalidate();
            return false;
        }
        let layer_member_ids = &layer_ref.layer_member_ids;
        if layer_member_ids.is_empty() {
            self.invalidate();
            return false;
        }
        for &member_id in layer_member_ids {
            if member_id == INVALID_LAYER_MEMBER_ID {
                self.invalidate();
                return false;
            }
            if !self.entropy_events_by_member_id.contains_key(&member_id) {
                self.invalidate();
                return false;
            }
        }
        if !consumes_entropy(study) {
            return true;
        }
        let Some((start_time, end_time)) = get_web_visibility_window(study) else {
            return true;
        };
        assert!(
            start_time < end_time,
            "CHECK_LT(start_time, end_time) failed"
        );
        self.members_with_entropy_consuming_studies
            .extend(layer_member_ids.iter().copied());

        let study_entropy = get_entropy_used_by_study(study);
        if study_entropy <= 0.0 {
            // A study that consumes entropy may consume none at the study level,
            // for example one with a single weighted group that sets an
            // experiment ID. Its entropy comes from the members' base costs.
            return true;
        }

        // Add the start and end events for each referenced member. An event
        // that frees entropy at the end of time is skipped, because it cannot
        // change the maximum entropy used.
        for &member_id in layer_member_ids {
            let events = self
                .entropy_events_by_member_id
                .entry(member_id)
                .or_default();
            events.push((start_time, study_entropy));
            if end_time != MAX_TIME_STAMP {
                events.push((end_time, -study_entropy));
            }
        }
        true
    }

    /// Returns true if the total entropy used by the limited layer is over the
    /// allowed entropy limit.
    pub fn is_entropy_limit_exceeded(&self) -> bool {
        self.get_max_entropy_used() > self.entropy_limit_in_bits
    }

    /// Exposed for testing only.
    pub fn get_max_entropy_used_for_testing(&self) -> f64 {
        self.get_max_entropy_used()
    }

    /// Returns the largest entropy used by any member that is referenced by an
    /// entropy-consuming study.
    fn get_max_entropy_used(&self) -> f64 {
        let mut max_entropy_used = 0.0_f64;
        for member_id in &self.members_with_entropy_consuming_studies {
            let Some(events) = self.entropy_events_by_member_id.get(member_id) else {
                continue;
            };
            // Sort by increasing time, then by increasing entropy change, so that
            // entropy is removed before it is added at the same timestamp. The
            // sort is done on a copy, which gives the same result as C++.
            let mut sorted = events.clone();
            sorted.sort_by(compare_entropy_events);
            let mut entropy_used = 0.0_f64;
            for &(_, entropy_change) in &sorted {
                entropy_used += entropy_change;
                max_entropy_used = max_entropy_used.max(entropy_used);
            }
        }
        max_entropy_used
    }

    /// Marks the tracker as invalid, and reports it. This is a terminal state.
    fn invalidate(&mut self) {
        self.is_valid = false;
        self.report.report_invalidation();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::{Time, TimeDelta};
    use chromium_proto::components::variations::proto::layer::{
        LayerMemberReference, Layer_EntropyMode, Layer_LayerMember, Layer_LayerMember_SlotRange,
    };
    use chromium_proto::components::variations::proto::study::{
        Study_Consistency, Study_Experiment, Study_Filter,
    };
    use components_variations_s4::variations_layers::VariationsLayers;

    use super::*;

    const TEST_LAYER_ID: u32 = 1001;
    const TEST_LAYER_MEMBER_ID: u32 = 2001;

    /// Ignores the invalidations, as the tests that are not about them do.
    struct NoReport;

    impl InvalidationReport for NoReport {
        fn report_invalidation(&self) {}
    }

    /// Counts the invalidations.
    #[derive(Default)]
    struct CountingReport {
        count: Cell<u32>,
    }

    impl InvalidationReport for CountingReport {
        fn report_invalidation(&self) {
            self.count.set(self.count.get() + 1);
        }
    }

    /// `base::Time::FromString("2026-02-27 12:34:56")`, in UTC.
    const TEST_NOW_SECS: i64 = 1_772_195_696;

    /// The timestamp that the C++ test calls `Timestamp()`.
    fn timestamp(seconds: i64) -> i64 {
        seconds
    }

    fn experiment(weight: u32) -> Study_Experiment {
        Study_Experiment {
            probability_weight: Some(weight),
            ..Default::default()
        }
    }

    fn google_web_experiment(weight: u32, id: u64) -> Study_Experiment {
        Study_Experiment {
            google_web_experiment_id: Some(id),
            ..experiment(weight)
        }
    }

    fn google_web_trigger_experiment(weight: u32, id: u64) -> Study_Experiment {
        Study_Experiment {
            google_web_trigger_experiment_id: Some(id),
            ..experiment(weight)
        }
    }

    fn google_app_experiment(weight: u32, id: u64) -> Study_Experiment {
        Study_Experiment {
            google_app_experiment_id: Some(id),
            ..experiment(weight)
        }
    }

    /// Three experiments with a total weight of 100. Only the 25% group has an
    /// experiment ID, so the entropy used is -log2(1/4) = 2.
    fn experiments_with_two_bits_of_entropy() -> Vec<Study_Experiment> {
        vec![
            experiment(10),
            google_web_experiment(25, 100001),
            experiment(65),
        ]
    }

    fn layer_member_reference(layer_id: u32, layer_member_ids: &[u32]) -> LayerMemberReference {
        LayerMemberReference {
            layer_id: Some(layer_id),
            layer_member_ids: layer_member_ids.to_vec(),
            ..Default::default()
        }
    }

    fn test_study(
        experiments: Vec<Study_Experiment>,
        layer: Option<LayerMemberReference>,
    ) -> Study {
        let experiments = experiments
            .into_iter()
            .enumerate()
            .map(|(i, mut experiment)| {
                experiment.name = Some(format!("test_experiment_{i}"));
                experiment
            })
            .collect();
        Study {
            name: Some("test_study".to_string()),
            consistency: Some(Study_Consistency::PERMANENT),
            experiment: experiments,
            layer,
            ..Default::default()
        }
    }

    fn layer_member(id: u32, slot_ranges: &[(u32, u32)]) -> Layer_LayerMember {
        Layer_LayerMember {
            id: Some(id),
            slots: slot_ranges
                .iter()
                .map(|&(start, end)| Layer_LayerMember_SlotRange {
                    start: Some(start),
                    end: Some(end),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn layer(
        layer_id: u32,
        num_slots: u32,
        entropy_mode: Layer_EntropyMode,
        members: Vec<Layer_LayerMember>,
    ) -> Layer {
        Layer {
            id: Some(layer_id),
            num_slots: Some(num_slots),
            entropy_mode: Some(entropy_mode),
            members,
            ..Default::default()
        }
    }

    /// The start and end of the study visibility, when set.
    #[derive(Default)]
    struct StudyTimestamps {
        filter_start: Option<i64>,
        filter_end: Option<i64>,
        gws_start: Option<i64>,
        gws_end: Option<i64>,
    }

    fn windowed_study(experiments: Vec<Study_Experiment>, ts: &StudyTimestamps) -> Study {
        let mut study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        if ts.filter_start.is_some() || ts.filter_end.is_some() {
            let filter: &mut Study_Filter = study.filter.get_or_insert_with(Study_Filter::default);
            filter.start_date = ts.filter_start;
            filter.end_date = ts.filter_end;
        }
        study.google_web_visibility_start_date = ts.gws_start;
        study.google_web_visibility_end_date = ts.gws_end;
        study
    }

    /// Compares the entropy events as unordered lists, as the C++ tests do.
    fn assert_events_unordered(actual: &[EntropyEvent], expected: &[EntropyEvent]) {
        let mut actual = actual.to_vec();
        let mut expected = expected.to_vec();
        actual.sort_by(compare_entropy_events);
        expected.sort_by(compare_entropy_events);
        assert_eq!(actual, expected);
    }

    fn events(tracker: &LimitedLayerEntropyCostTracker<'_>, member_id: u32) -> Vec<EntropyEvent> {
        tracker.entropy_events_by_member_id[&member_id].clone()
    }

    fn ev(timestamp: i64, change: f64) -> EntropyEvent {
        (timestamp, change)
    }

    fn one_day() -> TimeDelta {
        TimeDelta::from_days(1)
    }

    #[test]
    fn test_invalid_layer_reports_one_invalidation() {
        let test_layer = layer(
            INVALID_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)])],
        );
        let report = CountingReport::default();
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 15.0, &report);
        assert!(!tracker.is_valid());
        assert_eq!(1, report.count.get());
    }

    #[test]
    fn test_constructor_with_limited_layer() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 15.0, &NoReport);
        assert_eq!(15.0, tracker.entropy_limit_in_bits);
        assert_eq!(TEST_LAYER_ID, tracker.limited_layer_id);
        assert_eq!(2, tracker.entropy_events_by_member_id.len());
        assert_eq!(vec![ev(0, 1.0)], events(&tracker, 1));
        assert_eq!(vec![ev(0, 1.0)], events(&tracker, 2));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.is_valid());
    }

    #[test]
    fn test_constructor_layer_members_using_entropy_above_limit() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(1, &[(0, 24)]),
                layer_member(2, &[(25, 49)]),
                layer_member(3, &[(50, 99)]),
            ],
        );
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 1.0, &NoReport);
        assert_eq!(1.0, tracker.entropy_limit_in_bits);
        assert_eq!(TEST_LAYER_ID, tracker.limited_layer_id);
        assert_eq!(3, tracker.entropy_events_by_member_id.len());
        assert_eq!(vec![ev(0, 2.0)], events(&tracker, 1));
        assert_eq!(vec![ev(0, 2.0)], events(&tracker, 2));
        assert_eq!(vec![ev(0, 1.0)], events(&tracker, 3));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
    }

    #[test]
    fn test_add_entropy_used_by_study_study_referencing_no_layer_member() {
        let experiments = vec![
            google_web_experiment(25, 100001),
            google_web_experiment(25, 200002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let study = test_study(
            experiments,
            Some(layer_member_reference(TEST_LAYER_ID, &[])),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.add_entropy_used_by_study(&study));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
    }

    #[test]
    fn test_add_entropy_used_by_study_study_referencing_limited_layer() {
        let experiments = vec![
            google_web_experiment(25, 100001),
            google_web_experiment(25, 200002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 2.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&study));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
    }

    #[test]
    fn test_add_entropy_used_by_study_multiple_studies() {
        let experiments = vec![
            google_web_experiment(25, 100001),
            google_web_experiment(25, 200002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)]),
                layer_member(TEST_LAYER_MEMBER_ID + 1, &[(50, 99)]),
            ],
        );
        let study_1 = test_study(
            experiments.clone(),
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let study_2 = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID, TEST_LAYER_MEMBER_ID + 1],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 5.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&study_1));
        assert_eq!(3.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.add_entropy_used_by_study(&study_2));
        assert_eq!(5.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[ev(0, 1.0), ev(0, 2.0), ev(0, 2.0)],
        );
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID + 1),
            &[ev(0, 1.0), ev(0, 2.0)],
        );
    }

    #[test]
    fn test_add_entropy_used_by_study_entropy_limit_reached_by_layer_member() {
        let experiments = vec![
            google_web_experiment(25, 100001),
            google_web_experiment(25, 200002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(TEST_LAYER_MEMBER_ID, &[(0, 24)]),
                layer_member(TEST_LAYER_MEMBER_ID + 1, &[(25, 49)]),
                layer_member(TEST_LAYER_MEMBER_ID + 2, &[(50, 99)]),
            ],
        );
        let study_1 = test_study(
            experiments.clone(),
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let study_2 = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 1.0, &NoReport);
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert!(tracker.add_entropy_used_by_study(&study_1));
        assert_eq!(4.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.is_entropy_limit_exceeded());
        assert!(tracker.add_entropy_used_by_study(&study_2));
        assert_eq!(6.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.is_entropy_limit_exceeded());
    }

    #[test]
    fn test_add_entropy_used_by_study_entropy_limit_reached_after_adding_study() {
        let experiments = vec![
            google_web_experiment(25, 100001),
            google_web_experiment(25, 200002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let study_1 = test_study(
            experiments.clone(),
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let study_2 = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 3.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&study_1));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert!(tracker.add_entropy_used_by_study(&study_2));
        assert_eq!(4.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.is_entropy_limit_exceeded());
    }

    #[test]
    fn test_add_entropy_used_by_study_is_time_aware() {
        let experiments = vec![
            google_web_experiment(1, 100001),
            google_web_experiment(1, 200002),
        ];
        let now = Time::from_time_t(TEST_NOW_SECS);
        let test_layer = layer(
            TEST_LAYER_ID,
            2,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 0)])],
        );
        let member_reference = || {
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            ))
        };

        // Ended a day ago: the study has no start date.
        let mut past_study = test_study(experiments.clone(), member_reference());
        past_study
            .filter
            .get_or_insert_with(Study_Filter::default)
            .end_date = Some(timestamp((now - one_day()).to_time_t()));

        // Starts in a day.
        let mut future_study = test_study(experiments.clone(), member_reference());
        future_study.google_web_visibility_start_date =
            Some(timestamp((now + one_day()).to_time_t()));

        // Visible from two days ago until two days from now, within a filter
        // that runs from three days ago until three days from now.
        let mut current_study = test_study(experiments.clone(), member_reference());
        let filter = current_study
            .filter
            .get_or_insert_with(Study_Filter::default);
        filter.start_date = Some(timestamp((now - TimeDelta::from_days(3)).to_time_t()));
        filter.end_date = Some(timestamp((now + TimeDelta::from_days(3)).to_time_t()));
        current_study.google_web_visibility_start_date =
            Some(timestamp((now - TimeDelta::from_days(2)).to_time_t()));
        current_study.google_web_visibility_end_date =
            Some(timestamp((now + TimeDelta::from_days(2)).to_time_t()));

        let past_end = past_study.filter().end_date();
        let future_start = future_study.google_web_visibility_start_date();
        let current_start = current_study.google_web_visibility_start_date();
        let current_end = current_study.google_web_visibility_end_date();

        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&past_study));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[ev(0, 1.0), ev(0, 1.0), ev(past_end, -1.0)],
        );

        assert!(tracker.add_entropy_used_by_study(&future_study));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[
                ev(0, 1.0),
                ev(0, 1.0),
                ev(past_end, -1.0),
                ev(future_start, 1.0),
            ],
        );

        assert!(tracker.add_entropy_used_by_study(&current_study));
        assert_eq!(3.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[
                ev(0, 1.0),
                ev(0, 1.0),
                ev(current_start, 1.0),
                ev(past_end, -1.0),
                ev(future_start, 1.0),
                ev(current_end, -1.0),
            ],
        );

        assert!(tracker.add_entropy_used_by_study(&past_study));
        assert_eq!(4.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[
                ev(0, 1.0),
                ev(0, 1.0),
                ev(0, 1.0),
                ev(current_start, 1.0),
                ev(past_end, -1.0),
                ev(past_end, -1.0),
                ev(future_start, 1.0),
                ev(current_end, -1.0),
            ],
        );

        assert!(tracker.add_entropy_used_by_study(&future_study));
        assert_eq!(4.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[
                ev(0, 1.0),
                ev(0, 1.0),
                ev(0, 1.0),
                ev(current_start, 1.0),
                ev(past_end, -1.0),
                ev(past_end, -1.0),
                ev(future_start, 1.0),
                ev(future_start, 1.0),
                ev(current_end, -1.0),
            ],
        );

        // Ends where the current study starts, so the two cancel at that time.
        let mut past_study_3 = past_study.clone();
        past_study_3
            .filter
            .get_or_insert_with(Study_Filter::default)
            .end_date = Some(current_start);
        assert!(tracker.add_entropy_used_by_study(&past_study_3));
        assert_eq!(4.0, tracker.get_max_entropy_used_for_testing());
        assert!(!tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[
                ev(0, 1.0),
                ev(0, 1.0),
                ev(0, 1.0),
                ev(0, 1.0),
                ev(current_start, -1.0),
                ev(current_start, 1.0),
                ev(past_end, -1.0),
                ev(past_end, -1.0),
                ev(future_start, 1.0),
                ev(future_start, 1.0),
                ev(current_end, -1.0),
            ],
        );

        assert!(tracker.add_entropy_used_by_study(&current_study));
        assert_eq!(5.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.is_entropy_limit_exceeded());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[
                ev(0, 1.0),
                ev(0, 1.0),
                ev(0, 1.0),
                ev(0, 1.0),
                ev(current_start, -1.0),
                ev(current_start, 1.0),
                ev(current_start, 1.0),
                ev(past_end, -1.0),
                ev(past_end, -1.0),
                ev(future_start, 1.0),
                ev(future_start, 1.0),
                ev(current_end, -1.0),
                ev(current_end, -1.0),
            ],
        );
    }

    #[test]
    fn test_add_entropy_used_by_study_no_google_web_experiment_id() {
        let experiments = vec![
            experiment(10),
            experiment(20),
            experiment(30),
            experiment(40),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&study));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_launched_study() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)]),
                layer_member(TEST_LAYER_MEMBER_ID + 1, &[(50, 99)]),
            ],
        );
        let launched_study = test_study(
            vec![google_web_experiment(100, 100001)],
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID, TEST_LAYER_MEMBER_ID + 1],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&launched_study));
        assert_eq!(1.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_study_with_one_weighted_group_with_experiment_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(TEST_LAYER_MEMBER_ID, &[(0, 24)]),
                layer_member(TEST_LAYER_MEMBER_ID + 1, &[(25, 34)]),
                layer_member(TEST_LAYER_MEMBER_ID + 2, &[(35, 99)]),
            ],
        );
        let test_study = test_study(
            vec![google_web_experiment(100, 100001)],
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_launched_and_active_studies() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                // 50% of the population.
                layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)]),
                // 50% of the population.
                layer_member(TEST_LAYER_MEMBER_ID + 1, &[(50, 99)]),
            ],
        );
        // 100% launched arm, for 100% of the population.
        let launched_study = test_study(
            vec![google_web_experiment(100, 100001)],
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID, TEST_LAYER_MEMBER_ID + 1],
            )),
        );
        // Two 50% arms, for 25% of the population.
        let active_study = test_study(
            vec![
                google_web_experiment(50, 100001),
                google_web_experiment(50, 200002),
            ],
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&launched_study));
        assert!(tracker.add_entropy_used_by_study(&active_study));
        // The member has 1 bit, the active study 1 bit, and the launched study 0 bits.
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
        assert_events_unordered(
            &events(&tracker, TEST_LAYER_MEMBER_ID),
            &[ev(0, 1.0), ev(0, 1.0)],
        );
        assert_eq!(vec![ev(0, 1.0)], events(&tracker, TEST_LAYER_MEMBER_ID + 1));
    }

    #[test]
    fn test_add_entropy_used_by_study_skip_zero_probability_weighted_studies() {
        let experiments = vec![google_web_experiment(0, 100001), experiment(100)];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let test_study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_no_experiments() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let test_study = test_study(
            Vec::new(),
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_with_google_web_trigger_exp_id() {
        let experiments = vec![
            google_web_trigger_experiment(25, 100001),
            google_web_trigger_experiment(25, 100002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let test_study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_with_google_app_exp_id() {
        let experiments = vec![
            google_app_experiment(25, 100001),
            google_app_experiment(25, 100002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let test_study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert_eq!(2.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_session_consistency() {
        let experiments = vec![
            google_web_trigger_experiment(25, 100001),
            google_web_trigger_experiment(25, 100002),
            experiment(50),
        ];
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 99)])],
        );
        let mut test_study = test_study(
            experiments,
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            )),
        );
        test_study.consistency = Some(Study_Consistency::SESSION);
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 13.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert_eq!(0.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_studies_of_different_entropy_in_layer_member() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let member_reference = || {
            Some(layer_member_reference(
                TEST_LAYER_ID,
                &[TEST_LAYER_MEMBER_ID],
            ))
        };
        let study_1 = test_study(experiments_with_two_bits_of_entropy(), member_reference());
        let study_2 = test_study(experiments_with_two_bits_of_entropy(), member_reference());
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 5.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&study_1));
        assert!(tracker.add_entropy_used_by_study(&study_2));
        assert_eq!(5.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_multiple_layer_members() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(1, &[(0, 49)]),
                layer_member(2, &[(50, 74)]),
                layer_member(3, &[(75, 99)]),
            ],
        );
        let studies = [
            test_study(
                experiments_with_two_bits_of_entropy(),
                Some(layer_member_reference(TEST_LAYER_ID, &[1])),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                Some(layer_member_reference(TEST_LAYER_ID, &[2])),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                Some(layer_member_reference(TEST_LAYER_ID, &[3])),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                Some(layer_member_reference(TEST_LAYER_ID, &[3])),
            ),
        ];
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 6.0, &NoReport);
        for study in &studies {
            assert!(tracker.add_entropy_used_by_study(study));
        }
        assert_eq!(6.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_referencing_multiple_layer_members() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(1, &[(0, 49)]),
                layer_member(2, &[(50, 74)]),
                layer_member(3, &[(75, 99)]),
            ],
        );
        let study_1 = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID, &[1, 2])),
        );
        let study_2 = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID, &[3])),
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&study_1));
        assert!(tracker.add_entropy_used_by_study(&study_2));
        assert_eq!(4.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_invalid_layer_id() {
        let test_layer = layer(
            0,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_no_entropy() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 0.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_no_slots() {
        let test_layer = layer(TEST_LAYER_ID, 0, Layer_EntropyMode::LIMITED, Vec::new());
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_wrong_entropy_mode() {
        let test_layer = layer(TEST_LAYER_ID, 100, Layer_EntropyMode::DEFAULT, Vec::new());
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_no_layer_members() {
        let test_layer = layer(TEST_LAYER_ID, 100, Layer_EntropyMode::LIMITED, Vec::new());
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_overlapping_layer_members() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(40, 99)])],
        );
        assert!(!VariationsLayers::are_slot_bounds_valid(&test_layer));
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_ignores_unused_layer_member_with_empty_slots() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[])],
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.is_valid());
        let test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID, &[1])),
        );
        assert!(tracker.add_entropy_used_by_study(&test_study));
        assert!(tracker.is_valid());
        assert_eq!(3.0, tracker.get_max_entropy_used_for_testing());
    }

    #[test]
    fn test_add_entropy_used_by_study_rejects_study_referencing_empty_slots_member() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[])],
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.is_valid());
        let test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID, &[2])),
        );
        assert!(!tracker.add_entropy_used_by_study(&test_study));
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_invalid_layer_member_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(0, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_duplicated_layer_member_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(1, 49)]), layer_member(1, &[(50, 99)])],
        );
        let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_duplicated_layer_member_id_with_empty_slots() {
        let cases = [
            vec![layer_member(1, &[]), layer_member(1, &[(0, 49)])],
            vec![layer_member(1, &[(0, 49)]), layer_member(1, &[])],
            vec![layer_member(1, &[]), layer_member(1, &[])],
        ];
        for members in cases {
            let test_layer = layer(TEST_LAYER_ID, 100, Layer_EntropyMode::LIMITED, members);
            let tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
            assert!(!tracker.is_valid());
        }
    }

    #[test]
    fn test_add_entropy_used_by_study_reference_invalid_layer_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.is_valid());
        // Invalid layer ID.
        let test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(0, &[1, 2])),
        );
        tracker.add_entropy_used_by_study(&test_study);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_reference_dangling_layer_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.is_valid());
        // Undefined layer ID.
        let test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID + 7, &[1, 2])),
        );
        tracker.add_entropy_used_by_study(&test_study);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_reference_invalid_layer_member_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.is_valid());
        // Invalid layer member ID.
        let test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID, &[0])),
        );
        tracker.add_entropy_used_by_study(&test_study);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_reference_dangling_layer_member_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(1, &[(0, 49)]), layer_member(2, &[(50, 99)])],
        );
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.is_valid());
        // Undefined layer member ID.
        let test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            Some(layer_member_reference(TEST_LAYER_ID, &[7])),
        );
        tracker.add_entropy_used_by_study(&test_study);
        assert!(!tracker.is_valid());
    }

    #[test]
    fn test_add_entropy_used_by_study_skips_never_visible_windows() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let max_timestamp = i64::MAX;
        let cases: [(&str, StudyTimestamps); 10] = [
            (
                "filter_inverted",
                StudyTimestamps {
                    filter_start: Some(400),
                    filter_end: Some(100),
                    ..Default::default()
                },
            ),
            (
                "filter_zero_duration",
                StudyTimestamps {
                    filter_start: Some(200),
                    filter_end: Some(200),
                    ..Default::default()
                },
            ),
            (
                "filter_start_at_int64_max",
                StudyTimestamps {
                    filter_start: Some(max_timestamp),
                    ..Default::default()
                },
            ),
            (
                "gws_inverted",
                StudyTimestamps {
                    gws_start: Some(400),
                    gws_end: Some(100),
                    ..Default::default()
                },
            ),
            (
                "gws_zero_duration",
                StudyTimestamps {
                    gws_start: Some(200),
                    gws_end: Some(200),
                    ..Default::default()
                },
            ),
            (
                "gws_start_at_int64_max",
                StudyTimestamps {
                    gws_start: Some(max_timestamp),
                    ..Default::default()
                },
            ),
            (
                "gws_both_at_int64_max",
                StudyTimestamps {
                    gws_start: Some(max_timestamp),
                    gws_end: Some(max_timestamp),
                    ..Default::default()
                },
            ),
            (
                "gws_start_after_filter_end",
                StudyTimestamps {
                    filter_end: Some(100),
                    gws_start: Some(300),
                    gws_end: Some(400),
                    ..Default::default()
                },
            ),
            (
                "filter_start_after_gws_end",
                StudyTimestamps {
                    filter_start: Some(400),
                    gws_end: Some(200),
                    ..Default::default()
                },
            ),
            (
                "gws_start_equals_filter_end",
                StudyTimestamps {
                    filter_end: Some(200),
                    gws_start: Some(200),
                    ..Default::default()
                },
            ),
        ];
        for (name, timestamps) in &cases {
            let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 2.0, &NoReport);
            let study = windowed_study(experiments_with_two_bits_of_entropy(), timestamps);
            assert!(tracker.add_entropy_used_by_study(&study), "{name}");
            assert!(tracker.is_valid(), "{name}");
            assert_eq!(0.0, tracker.get_max_entropy_used_for_testing(), "{name}");
            assert!(!tracker.is_entropy_limit_exceeded(), "{name}");
        }
    }

    #[test]
    fn test_add_entropy_used_by_study_inverted_windows_do_not_cancel_real_study() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let four_bit_experiments = vec![google_web_experiment(1, 100001), experiment(15)];
        let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
        assert!(tracker.add_entropy_used_by_study(&windowed_study(
            four_bit_experiments.clone(),
            &StudyTimestamps {
                gws_start: Some(200),
                gws_end: Some(300),
                ..Default::default()
            },
        )));
        assert!(tracker.add_entropy_used_by_study(&windowed_study(
            four_bit_experiments.clone(),
            &StudyTimestamps {
                filter_start: Some(400),
                filter_end: Some(100),
                ..Default::default()
            },
        )));
        assert!(tracker.add_entropy_used_by_study(&windowed_study(
            four_bit_experiments.clone(),
            &StudyTimestamps {
                gws_start: Some(400),
                gws_end: Some(100),
                ..Default::default()
            },
        )));
        assert!(tracker.add_entropy_used_by_study(&windowed_study(
            four_bit_experiments.clone(),
            &StudyTimestamps {
                filter_start: Some(400),
                gws_end: Some(100),
                ..Default::default()
            },
        )));
        assert!(tracker.add_entropy_used_by_study(&windowed_study(
            four_bit_experiments,
            &StudyTimestamps {
                filter_end: Some(100),
                gws_start: Some(400),
                ..Default::default()
            },
        )));
        assert!(tracker.is_valid());
        assert_eq!(5.0, tracker.get_max_entropy_used_for_testing());
        assert!(tracker.is_entropy_limit_exceeded());
    }

    #[test]
    fn test_add_entropy_used_by_study_non_positive_timestamps_treated_as_unbounded() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        for ts in [0_i64, -1, i64::MIN] {
            let cases: [(&str, StudyTimestamps); 4] = [
                (
                    "filter_both",
                    StudyTimestamps {
                        filter_start: Some(ts),
                        filter_end: Some(ts),
                        ..Default::default()
                    },
                ),
                (
                    "gws_both",
                    StudyTimestamps {
                        gws_start: Some(ts),
                        gws_end: Some(ts),
                        ..Default::default()
                    },
                ),
                (
                    "gws_positive_start_non_positive_end",
                    StudyTimestamps {
                        gws_start: Some(200),
                        gws_end: Some(ts),
                        ..Default::default()
                    },
                ),
                (
                    "filter_non_positive_start_positive_end",
                    StudyTimestamps {
                        filter_start: Some(ts),
                        filter_end: Some(200),
                        ..Default::default()
                    },
                ),
            ];
            for (name, timestamps) in &cases {
                let mut tracker = LimitedLayerEntropyCostTracker::new(&test_layer, 4.0, &NoReport);
                let study = windowed_study(experiments_with_two_bits_of_entropy(), timestamps);
                assert!(tracker.add_entropy_used_by_study(&study), "{name} ts={ts}");
                assert!(tracker.is_valid(), "{name} ts={ts}");
                assert_eq!(
                    3.0,
                    tracker.get_max_entropy_used_for_testing(),
                    "{name} ts={ts}"
                );
            }
        }
    }
}
