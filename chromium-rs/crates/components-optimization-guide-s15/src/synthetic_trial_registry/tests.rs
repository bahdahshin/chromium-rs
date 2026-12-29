// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `synthetic_trial_registry_unittest.cc`.
//!
//! The C++ fixture waits in real time until `TimeTicks::Now()` changes. Here a
//! `TestClock` is advanced by one millisecond instead, which gives the same
//! ordering without waiting. The C++ `ScopedFeatureList` of the allowlist is a
//! fixed `FieldTrialParams` map that the fixture returns. The observer mock
//! follows gmock: an expectation with `Times(n)` takes n calls, and a call that
//! no expectation takes is a failure.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::Feature;
use chromium_base::metrics::Histograms;
use chromium_base::metrics_hashes::hash_field_trial_name;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use components_safe_browsing_s4::synthetic_trials::{
    SyntheticTrialAnnotationMode, SyntheticTrialGroup, SyntheticTrialObserver,
};
use components_segmentation_platform_s5::variations::active_field_trials::{
    get_synthetic_trial_group_ids_as_string, ActiveGroupId,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use super::{FieldTrialParams, FieldTrialParamsByFeature, OverrideMode, SyntheticTrialRegistry};
use crate::synthetic_trials_active_group_id_provider::SyntheticTrialsActiveGroupIdProvider;

use OverrideMode::{DoNotOverrideExistingIds, OverrideExistingIds};
use SyntheticTrialAnnotationMode::{CurrentLog, NextLog};

/// Real SHA-1 for the hashes of the names, from `crypto_s1::reference`. The
/// registry uses only SHA-1, so MD5 and HMAC are not provided.
#[derive(Debug, Default)]
struct ReferencePrimitives;

/// A buffered SHA-1 state, digested with the reference implementation when it
/// finishes.
#[derive(Clone, Debug, Default)]
struct BufferedSha1 {
    data: Vec<u8>,
}

impl HashState for BufferedSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        Alg::Sha1.digest_len()
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::<BufferedSha1>::default()
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by the synthetic trial registry")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by the synthetic trial registry")
    }
}

/// The params of the allowlist feature. A disabled feature has none.
struct FakeFieldTrialParams {
    params: FieldTrialParams,
}

impl FieldTrialParamsByFeature for FakeFieldTrialParams {
    fn get_field_trial_params_by_feature(&self, _feature: &Feature) -> FieldTrialParams {
        self.params.clone()
    }
}

/// `ScopedFeatureList::InitAndEnableFeatureWithParameters` of the allowlist.
fn allowlist(entries: &[(&str, &str)]) -> Rc<dyn FieldTrialParamsByFeature> {
    Rc::new(FakeFieldTrialParams {
        params: entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
    })
}

/// `ScopedFeatureList::InitAndDisableFeature` of the allowlist.
fn disabled_allowlist() -> Rc<dyn FieldTrialParamsByFeature> {
    allowlist(&[])
}

/// One call of `OnSyntheticTrialsChanged`.
#[derive(Clone, Debug)]
struct Call {
    updated: Vec<SyntheticTrialGroup>,
    removed: Vec<SyntheticTrialGroup>,
    groups: Vec<SyntheticTrialGroup>,
}

/// The `operator==` of the C++ test: same group name, trial name and mode.
fn same_group(a: &SyntheticTrialGroup, b: &SyntheticTrialGroup) -> bool {
    a.group_name() == b.group_name()
        && a.trial_name() == b.trial_name()
        && a.annotation_mode() == b.annotation_mode()
}

fn same_groups(a: &[SyntheticTrialGroup], b: &[SyntheticTrialGroup]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_group(x, y))
}

fn call(
    updated: &[SyntheticTrialGroup],
    removed: &[SyntheticTrialGroup],
    groups: &[SyntheticTrialGroup],
) -> Call {
    Call {
        updated: updated.to_vec(),
        removed: removed.to_vec(),
        groups: groups.to_vec(),
    }
}

/// One `EXPECT_CALL`. `call` is `None` for the `_` matcher.
struct Expectation {
    call: Option<Call>,
    times: usize,
    hits: Cell<usize>,
}

/// `MockSyntheticTrialObserver`. As in gmock, the newest expectation that
/// matches and has calls left takes the call. Expectations are checked when the
/// mock is dropped.
#[derive(Default)]
struct MockObserver {
    expectations: RefCell<Vec<Expectation>>,
}

impl MockObserver {
    /// `EXPECT_CALL(observer, OnSyntheticTrialsChanged(...)).Times(times)`.
    fn expect_call(&self, call: Option<Call>, times: usize) {
        self.expectations.borrow_mut().push(Expectation {
            call,
            times,
            hits: Cell::new(0),
        });
    }

    /// `EXPECT_CALL(observer, OnSyntheticTrialsChanged(_, _, _)).Times(0)`.
    fn expect_no_call(&self) {
        self.expect_call(None, 0);
    }
}

impl SyntheticTrialObserver for MockObserver {
    fn on_synthetic_trials_changed(
        &self,
        trials_updated: &[SyntheticTrialGroup],
        trials_removed: &[SyntheticTrialGroup],
        groups: &[SyntheticTrialGroup],
    ) {
        let expectations = self.expectations.borrow();
        let taker = expectations.iter().rev().find(|expectation| {
            expectation.hits.get() < expectation.times
                && match &expectation.call {
                    None => true,
                    Some(expected) => {
                        same_groups(&expected.updated, trials_updated)
                            && same_groups(&expected.removed, trials_removed)
                            && same_groups(&expected.groups, groups)
                    }
                }
        });
        match taker {
            Some(expectation) => expectation.hits.set(expectation.hits.get() + 1),
            None => panic!(
                "unexpected OnSyntheticTrialsChanged: updated {}, removed {}, groups {}",
                trials_updated.len(),
                trials_removed.len(),
                groups.len()
            ),
        }
    }
}

impl Drop for MockObserver {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        for expectation in self.expectations.borrow().iter() {
            assert_eq!(
                expectation.hits.get(),
                expectation.times,
                "an expected OnSyntheticTrialsChanged call was not made or was made the wrong number of times"
            );
        }
    }
}

/// The objects that a test uses together.
struct Fixture {
    primitives: Rc<dyn ObsoletePrimitives>,
    clock: Rc<TestClock>,
    registry: SyntheticTrialRegistry,
}

impl Fixture {
    fn new(field_trial_params: Rc<dyn FieldTrialParamsByFeature>) -> Self {
        let primitives: Rc<dyn ObsoletePrimitives> = Rc::new(ReferencePrimitives);
        let clock = Rc::new(TestClock::default());
        let clock_for_registry: Rc<dyn Clock> = clock.clone();
        let registry = SyntheticTrialRegistry::new(
            primitives.clone(),
            field_trial_params,
            Histograms::default(),
            clock_for_registry,
        );
        Fixture {
            primitives,
            clock,
            registry,
        }
    }

    /// `SyntheticTrialGroup(trial, group, mode)`.
    fn group(
        &self,
        trial: &str,
        group: &str,
        mode: SyntheticTrialAnnotationMode,
    ) -> SyntheticTrialGroup {
        SyntheticTrialGroup::new(&*self.primitives, trial, group, mode)
    }

    /// `WaitUntilTimeChanges`: time moves on by one millisecond.
    fn wait_until_time_changes(&self) {
        self.clock.advance(TimeDelta::from_micros(1000));
    }

    /// `GetSyntheticTrials`: the trials of the next log.
    fn get_synthetic_trials(&self) -> Vec<ActiveGroupId> {
        self.wait_until_time_changes();
        let now = self.clock.now_ticks();
        self.registry.get_synthetic_field_trials_older_than(now, "")
    }

    /// `GetSyntheticTrialsOlderThan`.
    fn get_synthetic_trials_older_than(
        &self,
        time: chromium_base::time::TimeTicks,
    ) -> Vec<ActiveGroupId> {
        self.registry
            .get_synthetic_field_trials_older_than(time, "")
    }
}

/// `HasSyntheticTrial`: whether a trial with the name and the group is listed.
fn has_synthetic_trial(trials: &[ActiveGroupId], trial_name: &str, trial_group: &str) -> bool {
    let trial_name_hash = hash_field_trial_name(trial_name);
    let trial_group_hash = hash_field_trial_name(trial_group);
    trials
        .iter()
        .any(|trial| trial.name == trial_name_hash && trial.group == trial_group_hash)
}

#[test]
fn register_synthetic_trial() {
    let fixture = Fixture::new(disabled_allowlist());
    let registry = &fixture.registry;

    // Add two synthetic trials and confirm that they show up in the list.
    let trial1_group1 = fixture.group("TestTrial1", "Group1", NextLog);
    registry.register_synthetic_field_trial(&trial1_group1);
    let trial2_group2 = fixture.group("TestTrial2", "Group2", NextLog);
    registry.register_synthetic_field_trial(&trial2_group2);

    // Ensure that time has advanced by at least a tick before proceeding.
    fixture.wait_until_time_changes();

    // Save the time when the log was started (it's okay for this to be greater
    // than the time recorded by the above call since it's used to ensure the
    // value changes).
    let begin_log_time = fixture.clock.now_ticks();

    let synthetic_trials = fixture.get_synthetic_trials_older_than(fixture.clock.now_ticks());
    assert_eq!(2, synthetic_trials.len());
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial1",
        "Group1"
    ));
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial2",
        "Group2"
    ));

    // Ensure that time has advanced by at least a tick before proceeding.
    fixture.wait_until_time_changes();

    // Change the group for the first trial after the log started.
    let trial1_group2 = fixture.group("TestTrial1", "Group2", NextLog);
    registry.register_synthetic_field_trial(&trial1_group2);
    let synthetic_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial2",
        "Group2"
    ));

    // Add a new trial after the log started and confirm that it doesn't show up.
    let trial3_group3 = fixture.group("TestTrial3", "Group3", NextLog);
    registry.register_synthetic_field_trial(&trial3_group3);
    let synthetic_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial2",
        "Group2"
    ));

    // Change TestTrial3 to be active immediately, add a new trial that also is
    // active immediately, and confirm they both show up despite being added
    // after the log started.
    let trial3_group3_current_log = fixture.group("TestTrial3", "Group3", CurrentLog);
    let trial4_group4_current_log = fixture.group("TestTrial4", "Group4", CurrentLog);
    registry.register_synthetic_field_trial(&trial3_group3_current_log);
    registry.register_synthetic_field_trial(&trial4_group4_current_log);
    let synthetic_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
    assert_eq!(3, synthetic_trials.len());
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial2",
        "Group2"
    ));
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial3",
        "Group3"
    ));
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial4",
        "Group4"
    ));

    // Start a new log and ensure all four trials appear in it.
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(4, synthetic_trials.len());
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial1",
        "Group2"
    ));
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial2",
        "Group2"
    ));
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial3",
        "Group3"
    ));
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrial4",
        "Group4"
    ));
}

#[test]
fn get_synthetic_field_trials_older_than_suffix() {
    let fixture = Fixture::new(disabled_allowlist());
    let registry = &fixture.registry;

    let trial = fixture.group("TestTrial", "Group", CurrentLog);
    registry.register_synthetic_field_trial(&trial);

    // Get list of synthetic trials, but with no added suffixes to the trial and
    // group names.
    let synthetic_trials = fixture.get_synthetic_trials_older_than(fixture.clock.now_ticks());
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "TestTrial", "Group"));

    // Get list of synthetic trials, but with "UKM" suffixed to the trial and
    // group names.
    let synthetic_trials =
        registry.get_synthetic_field_trials_older_than(fixture.clock.now_ticks(), "UKM");
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(
        &synthetic_trials,
        "TestTrialUKM",
        "GroupUKM"
    ));
}

#[test]
fn register_external_experiments_no_allowlist() {
    let fixture = Fixture::new(disabled_allowlist());
    let registry = &fixture.registry;

    let mode = OverrideExistingIds;
    registry.register_external_experiments_for_testing(&[100, 200], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(0, synthetic_trials.len());

    registry.register_external_experiments_for_testing(&[500], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(0, synthetic_trials.len());
}

#[test]
fn register_external_experiments_with_allowlist() {
    let fixture = Fixture::new(allowlist(&[("100", "A"), ("101", "A"), ("300", "C,xyz")]));
    let registry = &fixture.registry;

    let override_mode = OverrideExistingIds;

    // Register the external experiments 100, 200 and 300. 200 is not listed.
    registry.register_external_experiments_for_testing(&[100, 200, 300], override_mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(2, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "A", "100"));
    assert!(has_synthetic_trial(&synthetic_trials, "C", "xyz"));

    // A new call that only contains 101 will clear the other ones.
    registry.register_external_experiments_for_testing(&[101], override_mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "A", "101"));

    let dont_override = DoNotOverrideExistingIds;

    // Now, register another id that doesn't exist with kDoNotOverrideExistingIds.
    registry.register_external_experiments_for_testing(&[300], dont_override, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(2, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "A", "101"));
    assert!(has_synthetic_trial(&synthetic_trials, "C", "xyz"));

    // Registering 100, which already has a trial A registered, shouldn't work.
    registry.register_external_experiments_for_testing(&[100], dont_override, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(2, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "A", "101"));
    assert!(has_synthetic_trial(&synthetic_trials, "C", "xyz"));

    // Registering an empty set should also do nothing.
    registry.register_external_experiments_for_testing(&[], dont_override, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(2, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "A", "101"));
    assert!(has_synthetic_trial(&synthetic_trials, "C", "xyz"));

    // Registering with an override should reset existing ones.
    registry.register_external_experiments_for_testing(&[100], override_mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "A", "100"));
}

#[test]
fn get_synthetic_field_trial_active_groups() {
    let fixture = Fixture::new(disabled_allowlist());
    let registry = &fixture.registry;

    // The singleton observer tracks the creation of all synthetic trial groups.
    let provider = SyntheticTrialsActiveGroupIdProvider::get_instance();
    let provider_observer: Rc<dyn SyntheticTrialObserver> = provider.clone();
    registry.add_observer(&provider_observer);

    // Add two synthetic trials and confirm that they show up in the list.
    let trial1 = fixture.group("TestTrial1", "Group1", NextLog);
    registry.register_synthetic_field_trial(&trial1);
    let trial2 = fixture.group("TestTrial2", "Group2", NextLog);
    registry.register_synthetic_field_trial(&trial2);

    // Ensure that time has advanced by at least a tick before proceeding.
    fixture.wait_until_time_changes();

    // Now get the list of currently active groups.
    let output = get_synthetic_trial_group_ids_as_string(&*provider);
    assert_eq!(2, output.len());

    let trial1_id = trial1.id();
    let trial1_hash = format!("{:x}-{:x}", trial1_id.name, trial1_id.group);
    assert!(output.contains(&trial1_hash));

    let trial2_id = trial2.id();
    let trial2_hash = format!("{:x}-{:x}", trial2_id.name, trial2_id.group);
    assert!(output.contains(&trial2_hash));

    registry.remove_observer(&provider_observer);
}

#[test]
fn notify_observer() {
    let fixture = Fixture::new(disabled_allowlist());
    let registry = &fixture.registry;

    let observer = Rc::new(MockObserver::default());
    let observer_dyn: Rc<dyn SyntheticTrialObserver> = observer.clone();
    registry.add_observer(&observer_dyn);

    // A brand new synthetic trial is registered. Observers should be notified.
    let trial1 = fixture.group("TestTrial1", "Group1", NextLog);
    observer.expect_call(
        Some(call(
            std::slice::from_ref(&trial1),
            &[],
            std::slice::from_ref(&trial1),
        )),
        1,
    );
    registry.register_synthetic_field_trial(&trial1);

    // A brand new synthetic trial is registered. Observers should be notified.
    let trial2 = fixture.group("TestTrial2", "Group1", NextLog);
    observer.expect_call(
        Some(call(
            std::slice::from_ref(&trial2),
            &[],
            &[trial1.clone(), trial2.clone()],
        )),
        1,
    );
    registry.register_synthetic_field_trial(&trial2);

    // The group of a trial has changed. Observers should be notified.
    let trial3 = fixture.group("TestTrial1", "Group2", NextLog);
    observer.expect_call(
        Some(call(
            std::slice::from_ref(&trial3),
            &[],
            &[trial3.clone(), trial2.clone()],
        )),
        1,
    );
    registry.register_synthetic_field_trial(&trial3);

    // The annotation mode of a trial has changed. Observers should be notified.
    let trial4 = fixture.group("TestTrial1", "Group2", CurrentLog);
    observer.expect_call(
        Some(call(
            std::slice::from_ref(&trial4),
            &[],
            &[trial4.clone(), trial2.clone()],
        )),
        1,
    );
    registry.register_synthetic_field_trial(&trial4);

    // A synthetic trial is re-registered with no changes. Observers should NOT
    // be notified.
    observer.expect_no_call();
    registry.register_synthetic_field_trial(&trial4);

    registry.remove_observer(&observer_dyn);
}

#[test]
fn notify_observer_external_trials() {
    let fixture = Fixture::new(allowlist(&[("100", "A"), ("101", "B"), ("102", "C")]));
    let registry = &fixture.registry;

    let observer = Rc::new(MockObserver::default());
    let observer_dyn: Rc<dyn SyntheticTrialObserver> = observer.clone();
    registry.add_observer(&observer_dyn);

    let mode = OverrideExistingIds;

    let trial1 = fixture.group("A", "100", NextLog);
    let trial2 = fixture.group("B", "101", NextLog);
    let trial3 = fixture.group("C", "102", NextLog);
    // A trial that's not in the allowlist.
    let _trial4 = fixture.group("D", "103", NextLog);

    observer.expect_call(
        Some(call(
            &[trial1.clone(), trial2.clone()],
            &[],
            &[trial1.clone(), trial2.clone()],
        )),
        1,
    );
    registry.register_external_experiments_for_testing(&[100, 101], mode, NextLog);

    // Registering one trial with override should remove existing trials.
    observer.expect_call(
        Some(call(
            std::slice::from_ref(&trial3),
            &[trial1.clone(), trial2.clone()],
            std::slice::from_ref(&trial3),
        )),
        1,
    );
    registry.register_external_experiments_for_testing(&[102], mode, NextLog);

    registry.remove_observer(&observer_dyn);
}

#[test]
fn register_external_experiments_human_readable_group_name() {
    let fixture = Fixture::new(allowlist(&[
        ("100", "StudyA,GroupA"),
        ("101", "StudyB,GroupB,Param"),
        ("102", "StudyC,"),
        ("103", ",GroupD"),
        ("104", "StudyE,GroupE,Extra"),
    ]));
    let registry = &fixture.registry;

    let mode = OverrideExistingIds;

    // Case 1: Simple Study,Group
    registry.register_external_experiments_for_testing(&[100], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "StudyA", "GroupA"));

    // Case 2: Study,Group,Param (Param ignored)
    registry.register_external_experiments_for_testing(&[101], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "StudyB", "GroupB"));

    // Case 3: Empty group name (fallback to ID)
    registry.register_external_experiments_for_testing(&[102], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "StudyC", "102"));

    // Case 4: Empty study name (skipped)
    registry.register_external_experiments_for_testing(&[103], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(0, synthetic_trials.len());

    // Case 5: Multiple commas (everything after second comma ignored)
    registry.register_external_experiments_for_testing(&[104], mode, NextLog);
    let synthetic_trials = fixture.get_synthetic_trials();
    assert_eq!(1, synthetic_trials.len());
    assert!(has_synthetic_trial(&synthetic_trials, "StudyE", "GroupE"));
}

#[test]
fn register_external_experiments_annotation_mode() {
    const DEFAULT_ID: i32 = 100;
    const NEXT_OVERRIDE_ID: i32 = 101;
    const CURRENT_OVERRIDE_ID: i32 = 102;
    const NEXT_NO_OVERRIDE_ID: i32 = 103;
    const CURRENT_NO_OVERRIDE_ID: i32 = 104;
    const CONFLICTING_NEXT_NO_OVERRIDE_ID: i32 = 105;

    let entries = [
        (
            DEFAULT_ID.to_string(),
            "StudyDefault,GroupDefault".to_string(),
        ),
        (
            NEXT_OVERRIDE_ID.to_string(),
            "StudyNextOverride,GroupNextOverride".to_string(),
        ),
        (
            CURRENT_OVERRIDE_ID.to_string(),
            "StudyCurrentOverride,GroupCurrentOverride".to_string(),
        ),
        (
            NEXT_NO_OVERRIDE_ID.to_string(),
            "StudyNextNoOverride,GroupNextNoOverride".to_string(),
        ),
        (
            CURRENT_NO_OVERRIDE_ID.to_string(),
            "StudyCurrentNoOverride,GroupCurrentNoOverride".to_string(),
        ),
        (
            CONFLICTING_NEXT_NO_OVERRIDE_ID.to_string(),
            "StudyNextNoOverride,GroupIgnored".to_string(),
        ),
    ];
    let params: FieldTrialParams = entries.into_iter().collect();
    let field_trial_params: Rc<dyn FieldTrialParamsByFeature> =
        Rc::new(FakeFieldTrialParams { params });

    // 1. kOverrideExistingIds with default (kNextLog), explicit kNextLog, and
    // explicit kCurrentLog.
    {
        let fixture = Fixture::new(field_trial_params.clone());
        let registry = &fixture.registry;
        let observer = Rc::new(MockObserver::default());
        let observer_dyn: Rc<dyn SyntheticTrialObserver> = observer.clone();
        registry.add_observer(&observer_dyn);

        let begin_log_time = fixture.clock.now_ticks();
        fixture.wait_until_time_changes();

        let trial_default = fixture.group("StudyDefault", "GroupDefault", NextLog);
        let trial_next_override = fixture.group("StudyNextOverride", "GroupNextOverride", NextLog);
        let trial_current_override =
            fixture.group("StudyCurrentOverride", "GroupCurrentOverride", CurrentLog);

        observer.expect_call(
            Some(call(
                std::slice::from_ref(&trial_default),
                &[],
                std::slice::from_ref(&trial_default),
            )),
            1,
        );
        registry.register_external_experiments_for_testing(
            &[DEFAULT_ID],
            OverrideExistingIds,
            NextLog,
        );

        let open_log_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
        assert!(open_log_trials.is_empty());

        let next_log_trials = fixture.get_synthetic_trials();
        assert_eq!(1, next_log_trials.len());
        assert!(has_synthetic_trial(
            &next_log_trials,
            "StudyDefault",
            "GroupDefault"
        ));

        observer.expect_call(
            Some(call(
                std::slice::from_ref(&trial_next_override),
                std::slice::from_ref(&trial_default),
                std::slice::from_ref(&trial_next_override),
            )),
            1,
        );
        registry.register_external_experiments_for_testing(
            &[NEXT_OVERRIDE_ID],
            OverrideExistingIds,
            NextLog,
        );

        let open_log_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
        assert!(open_log_trials.is_empty());

        let next_log_trials = fixture.get_synthetic_trials();
        assert_eq!(1, next_log_trials.len());
        assert!(has_synthetic_trial(
            &next_log_trials,
            "StudyNextOverride",
            "GroupNextOverride"
        ));

        observer.expect_call(
            Some(call(
                std::slice::from_ref(&trial_current_override),
                std::slice::from_ref(&trial_next_override),
                std::slice::from_ref(&trial_current_override),
            )),
            1,
        );
        registry.register_external_experiments_for_testing(
            &[CURRENT_OVERRIDE_ID],
            OverrideExistingIds,
            CurrentLog,
        );

        let open_log_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
        assert_eq!(1, open_log_trials.len());
        assert!(has_synthetic_trial(
            &open_log_trials,
            "StudyCurrentOverride",
            "GroupCurrentOverride"
        ));

        let next_log_trials = fixture.get_synthetic_trials();
        assert_eq!(1, next_log_trials.len());
        assert!(has_synthetic_trial(
            &next_log_trials,
            "StudyCurrentOverride",
            "GroupCurrentOverride"
        ));

        registry.remove_observer(&observer_dyn);
    }

    // 2. kDoNotOverrideExistingIds preserves annotation_mode and does not
    // override existing study names.
    {
        let fixture = Fixture::new(field_trial_params);
        let registry = &fixture.registry;
        let observer = Rc::new(MockObserver::default());
        let observer_dyn: Rc<dyn SyntheticTrialObserver> = observer.clone();
        registry.add_observer(&observer_dyn);

        let begin_log_time = fixture.clock.now_ticks();
        fixture.wait_until_time_changes();

        let trial_next_no_override =
            fixture.group("StudyNextNoOverride", "GroupNextNoOverride", NextLog);
        let trial_current_no_override = fixture.group(
            "StudyCurrentNoOverride",
            "GroupCurrentNoOverride",
            CurrentLog,
        );

        observer.expect_call(
            Some(call(
                std::slice::from_ref(&trial_next_no_override),
                &[],
                std::slice::from_ref(&trial_next_no_override),
            )),
            1,
        );
        registry.register_external_experiments_for_testing(
            &[NEXT_NO_OVERRIDE_ID],
            DoNotOverrideExistingIds,
            NextLog,
        );

        observer.expect_call(
            Some(call(
                std::slice::from_ref(&trial_current_no_override),
                &[],
                &[
                    trial_next_no_override.clone(),
                    trial_current_no_override.clone(),
                ],
            )),
            1,
        );
        registry.register_external_experiments_for_testing(
            &[CURRENT_NO_OVERRIDE_ID],
            DoNotOverrideExistingIds,
            CurrentLog,
        );

        // Registering a conflicting arm for an existing study is ignored.
        observer.expect_no_call();
        registry.register_external_experiments_for_testing(
            &[CONFLICTING_NEXT_NO_OVERRIDE_ID],
            DoNotOverrideExistingIds,
            CurrentLog,
        );

        let open_log_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
        assert_eq!(1, open_log_trials.len());
        assert!(has_synthetic_trial(
            &open_log_trials,
            "StudyCurrentNoOverride",
            "GroupCurrentNoOverride"
        ));

        let next_log_trials = fixture.get_synthetic_trials();
        assert_eq!(2, next_log_trials.len());
        assert!(has_synthetic_trial(
            &next_log_trials,
            "StudyNextNoOverride",
            "GroupNextNoOverride"
        ));
        assert!(has_synthetic_trial(
            &next_log_trials,
            "StudyCurrentNoOverride",
            "GroupCurrentNoOverride"
        ));
        assert!(!has_synthetic_trial(
            &next_log_trials,
            "StudyNextNoOverride",
            "GroupIgnored"
        ));

        registry.remove_observer(&observer_dyn);
    }
}

#[test]
fn unregister_external_experiments() {
    const STUDY_A_GROUP1_ID: i32 = 100;
    const STUDY_A_GROUP2_ID: i32 = 101;
    const STUDY_B_ID: i32 = 102;
    const INTERNAL_STUDY_ID: i32 = 103;
    const STUDY_C_ID: i32 = 104;
    const STUDY_D_ID: i32 = 105;
    const UNKNOWN_ID: i32 = 999;

    let fixture = Fixture::new(allowlist(&[
        ("100", "StudyA,GroupA1"),
        ("101", "StudyA,GroupA2"),
        ("102", "StudyB,GroupB"),
        ("103", "StudyInternal,GroupInternal"),
        ("104", "StudyC,GroupC"),
        ("105", "StudyD,GroupD"),
    ]));
    let registry = &fixture.registry;

    let begin_log_time = fixture.clock.now_ticks();
    fixture.wait_until_time_changes();

    let trial_internal = fixture.group("StudyInternal", "GroupInternal", CurrentLog);
    let trial_a1 = fixture.group("StudyA", "GroupA1", NextLog);
    let trial_a2 = fixture.group("StudyA", "GroupA2", NextLog);
    let trial_b = fixture.group("StudyB", "GroupB", NextLog);
    let trial_c = fixture.group("StudyC", "GroupC", CurrentLog);
    let trial_d = fixture.group("StudyD", "GroupD", NextLog);

    registry.register_synthetic_field_trial(&trial_internal);
    registry.register_external_experiments_for_testing(
        &[STUDY_A_GROUP1_ID, STUDY_A_GROUP2_ID, STUDY_B_ID],
        OverrideExistingIds,
        NextLog,
    );
    registry.register_external_experiments_for_testing(
        &[STUDY_C_ID],
        DoNotOverrideExistingIds,
        CurrentLog,
    );
    registry.register_external_experiments_for_testing(
        &[STUDY_D_ID],
        DoNotOverrideExistingIds,
        NextLog,
    );

    let open_log_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
    assert_eq!(2, open_log_trials.len());
    assert!(has_synthetic_trial(
        &open_log_trials,
        "StudyInternal",
        "GroupInternal"
    ));
    assert!(has_synthetic_trial(&open_log_trials, "StudyC", "GroupC"));

    let observer = Rc::new(MockObserver::default());
    let observer_dyn: Rc<dyn SyntheticTrialObserver> = observer.clone();
    observer.expect_call(
        Some(call(
            &[
                trial_internal.clone(),
                trial_a1.clone(),
                trial_a2.clone(),
                trial_b.clone(),
                trial_c.clone(),
                trial_d.clone(),
            ],
            &[],
            &[
                trial_internal.clone(),
                trial_a1.clone(),
                trial_a2.clone(),
                trial_b.clone(),
                trial_c.clone(),
                trial_d.clone(),
            ],
        )),
        1,
    );
    registry.add_observer(&observer_dyn);

    // Empty list, unknown ID, and an ID matching a non-external trial must all
    // be no-ops with no observer notifications.
    observer.expect_no_call();
    registry.unregister_external_experiments_for_testing(&[]);
    registry.unregister_external_experiments_for_testing(&[UNKNOWN_ID]);
    registry.unregister_external_experiments_for_testing(&[INTERNAL_STUDY_ID]);

    // Unregistering one group removes only that entry, preserving other groups
    // and non-external trials.
    observer.expect_call(
        Some(call(
            &[],
            std::slice::from_ref(&trial_a1),
            &[
                trial_internal.clone(),
                trial_a2.clone(),
                trial_b.clone(),
                trial_c.clone(),
                trial_d.clone(),
            ],
        )),
        1,
    );
    registry.unregister_external_experiments_for_testing(&[STUDY_A_GROUP1_ID]);

    let trials = fixture.get_synthetic_trials();
    assert_eq!(5, trials.len());
    assert!(!has_synthetic_trial(&trials, "StudyA", "GroupA1"));
    assert!(has_synthetic_trial(&trials, "StudyA", "GroupA2"));
    assert!(has_synthetic_trial(&trials, "StudyB", "GroupB"));
    assert!(has_synthetic_trial(&trials, "StudyC", "GroupC"));
    assert!(has_synthetic_trial(&trials, "StudyD", "GroupD"));
    assert!(has_synthetic_trial(
        &trials,
        "StudyInternal",
        "GroupInternal"
    ));

    // Unregistering multiple IDs at once (including a kCurrentLog trial)
    // removes both and removes the kCurrentLog trial from open-log queries.
    observer.expect_call(
        Some(call(
            &[],
            &[trial_c.clone(), trial_d.clone()],
            &[trial_internal.clone(), trial_a2.clone(), trial_b.clone()],
        )),
        1,
    );
    registry.unregister_external_experiments_for_testing(&[STUDY_C_ID, STUDY_D_ID]);

    let open_log_trials = fixture.get_synthetic_trials_older_than(begin_log_time);
    assert_eq!(1, open_log_trials.len());
    assert!(has_synthetic_trial(
        &open_log_trials,
        "StudyInternal",
        "GroupInternal"
    ));
    assert!(!has_synthetic_trial(&open_log_trials, "StudyC", "GroupC"));

    let trials = fixture.get_synthetic_trials();
    assert_eq!(3, trials.len());
    assert!(!has_synthetic_trial(&trials, "StudyC", "GroupC"));
    assert!(!has_synthetic_trial(&trials, "StudyD", "GroupD"));
    assert!(has_synthetic_trial(&trials, "StudyA", "GroupA2"));
    assert!(has_synthetic_trial(&trials, "StudyB", "GroupB"));
    assert!(has_synthetic_trial(
        &trials,
        "StudyInternal",
        "GroupInternal"
    ));

    registry.remove_observer(&observer_dyn);
}
