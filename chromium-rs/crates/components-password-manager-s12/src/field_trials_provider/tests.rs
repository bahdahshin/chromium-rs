// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/field_trials_provider_unittest.cc`.
//!
//! The C++ fixture uses the global `base::FieldTrialList`, and the runtime
//! overrides of `base::RuntimeFieldTrialOverrides`. Here a fake
//! [`FieldTrialList`] holds the active groups and the runtime overrides. The
//! fake keeps the rules that the tests check: a trial that a runtime override
//! applies to is left out, and the override group is reported only once it is
//! active. The C++ `WaitUntilTimeChanges` waits in real time. Here a
//! [`TestClock`] moves on by one millisecond instead.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::Feature;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_optimization_guide_s15::synthetic_trial_registry::{
    FieldTrialParams, FieldTrialParamsByFeature, SyntheticTrialRegistry,
};
use components_safe_browsing_s4::synthetic_trials::{
    SyntheticTrialAnnotationMode, SyntheticTrialGroup,
};
use components_segmentation_platform_s5::variations::active_field_trials::{
    make_active_group_id, ActiveGroup, ActiveGroupId, FieldTrialList, OverrideType,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use super::FieldTrialsProvider;

/// Real SHA-1 for the hashes of the names, from `crypto_s1::reference`.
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
        panic!("MD5 is not used by the field trials provider")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by the field trials provider")
    }
}

/// The params of the features. The tests use no params.
struct NoFieldTrialParams;

impl FieldTrialParamsByFeature for NoFieldTrialParams {
    fn get_field_trial_params_by_feature(&self, _feature: &Feature) -> FieldTrialParams {
        FieldTrialParams::new()
    }
}

/// A runtime override: `overridden_trial` is replaced by `group` once the
/// override is active.
struct RuntimeOverride {
    overridden_trial: String,
    group: ActiveGroup,
    active: Cell<bool>,
}

/// The active groups of the field trials, and the runtime overrides.
#[derive(Default)]
struct FakeFieldTrialList {
    /// The chosen group of each active trial, sorted by trial name, as the
    /// registry of `base::FieldTrialList` returns them.
    trials: RefCell<BTreeMap<String, ActiveGroup>>,
    overrides: RefCell<Vec<Rc<RuntimeOverride>>>,
}

impl FakeFieldTrialList {
    /// `FieldTrialList::CreateFieldTrial(...)->Activate()`.
    fn activate(&self, trial_name: &str, group_name: &str) {
        self.trials.borrow_mut().insert(
            trial_name.to_string(),
            ActiveGroup {
                trial_name: trial_name.to_string(),
                group_name: group_name.to_string(),
                override_type: OverrideType::None,
            },
        );
    }

    /// `RuntimeFieldTrialOverrides::ApplyRuntimeOverride`. The override is
    /// registered but not active. Its group is reported after
    /// [`RuntimeOverride::active`] is set.
    fn apply_runtime_override(
        &self,
        overridden_trial: &str,
        trial_name: &str,
        group_name: &str,
    ) -> Rc<RuntimeOverride> {
        let runtime_override = Rc::new(RuntimeOverride {
            overridden_trial: overridden_trial.to_string(),
            group: ActiveGroup {
                trial_name: trial_name.to_string(),
                group_name: group_name.to_string(),
                override_type: OverrideType::None,
            },
            active: Cell::new(false),
        });
        self.overrides
            .borrow_mut()
            .push(Rc::clone(&runtime_override));
        runtime_override
    }
}

impl FieldTrialList for FakeFieldTrialList {
    fn get_active_field_trial_groups(&self, include_runtime_overrides: bool) -> Vec<ActiveGroup> {
        let overrides = self.overrides.borrow();
        let mut groups: Vec<ActiveGroup> = self
            .trials
            .borrow()
            .values()
            .filter(|group| {
                !overrides
                    .iter()
                    .any(|o| o.overridden_trial == group.trial_name)
            })
            .cloned()
            .collect();
        if include_runtime_overrides {
            groups.extend(
                overrides
                    .iter()
                    .filter(|o| o.active.get())
                    .map(|o| o.group.clone()),
            );
        }
        groups
    }
}

/// The objects that a test uses together. The synthetic trials are registered
/// with `registry`, which uses `clock` for their start times.
struct Fixture {
    primitives: Rc<dyn ObsoletePrimitives>,
    clock: Rc<TestClock>,
    registry: SyntheticTrialRegistry,
    trials: FakeFieldTrialList,
}

/// The field trials of `SetUp()`.
const FIELD_TRIALS: [(&str, &str); 3] = [
    ("Trial1", "Group1"),
    ("Trial2", "Group2"),
    ("Trial3", "Group3"),
];

/// The synthetic trials that the tests register.
const SYNTHETIC_FIELD_TRIALS: [(&str, &str); 2] = [
    ("Synthetic1", "SyntheticGroup1"),
    ("Synthetic2", "SyntheticGroup2"),
];

impl Fixture {
    fn new() -> Self {
        let primitives: Rc<dyn ObsoletePrimitives> = Rc::new(ReferencePrimitives);
        let clock = Rc::new(TestClock::default());
        let clock_for_registry: Rc<dyn Clock> = clock.clone();
        let registry = SyntheticTrialRegistry::new(
            primitives.clone(),
            Rc::new(NoFieldTrialParams),
            Histograms::default(),
            clock_for_registry,
        );
        let trials = FakeFieldTrialList::default();
        for (trial, group) in FIELD_TRIALS {
            trials.activate(trial, group);
        }
        Self {
            primitives,
            clock,
            registry,
            trials,
        }
    }

    /// `RegisterExpectedSyntheticTrials`.
    fn register_expected_synthetic_trials(&self) {
        for (trial, group) in SYNTHETIC_FIELD_TRIALS {
            self.register_synthetic(trial, group);
        }
    }

    /// `RegisterExtraSyntheticTrial`. This trial must not be recorded.
    fn register_extra_synthetic_trial(&self) {
        self.register_synthetic("ExtraSynthetic", "ExtraGroup");
    }

    fn register_synthetic(&self, trial: &str, group: &str) {
        let synthetic = SyntheticTrialGroup::new(
            &*self.primitives,
            trial,
            group,
            SyntheticTrialAnnotationMode::NextLog,
        );
        self.registry.register_synthetic_field_trial(&synthetic);
    }

    /// `WaitUntilTimeChanges`: the clock moves on by one millisecond.
    fn wait_until_time_changes(&self) {
        self.clock.advance(TimeDelta::from_micros(1000));
    }

    fn now(&self) -> TimeTicks {
        self.clock.now_ticks()
    }
}

/// `ToActiveGroupId`: the ID of the trial and group, with `suffix` added to
/// both names before they are hashed.
fn to_active_group_id(
    primitives: &dyn ObsoletePrimitives,
    trial_name: &str,
    group_name: &str,
    suffix: &str,
) -> ActiveGroupId {
    make_active_group_id(
        primitives,
        &format!("{trial_name}{suffix}"),
        &format!("{group_name}{suffix}"),
        false,
    )
}

/// The IDs of the field trials of `SetUp()`, with `suffix`.
fn field_trial_ids(primitives: &dyn ObsoletePrimitives, suffix: &str) -> Vec<ActiveGroupId> {
    FIELD_TRIALS
        .iter()
        .map(|(trial, group)| to_active_group_id(primitives, trial, group, suffix))
        .collect()
}

/// The IDs of the field trials and the synthetic trials, with `suffix`.
fn all_trial_ids(primitives: &dyn ObsoletePrimitives, suffix: &str) -> Vec<ActiveGroupId> {
    let mut ids = field_trial_ids(primitives, suffix);
    ids.extend(
        SYNTHETIC_FIELD_TRIALS
            .iter()
            .map(|(trial, group)| to_active_group_id(primitives, trial, group, suffix)),
    );
    ids
}

/// `CheckFieldTrialsInSystemProfile`: the field trials of `system_profile`
/// are `expected`, in the same order.
fn check_field_trials_in_system_profile(
    system_profile: &SystemProfileProto,
    expected: &[ActiveGroupId],
) {
    assert_eq!(expected.len(), system_profile.field_trial.len());
    for (field_trial, expected) in system_profile.field_trial.iter().zip(expected) {
        assert_eq!(expected.name, field_trial.name_id());
        assert_eq!(expected.group, field_trial.group_id());
    }
}

/// The field trials of `system_profile` as a set of (name, group) pairs.
fn field_trial_pairs(
    system_profile: &SystemProfileProto,
) -> std::collections::BTreeSet<(u32, u32)> {
    system_profile
        .field_trial
        .iter()
        .map(|field_trial| (field_trial.name_id(), field_trial.group_id()))
        .collect()
}

#[test]
fn provide_synthetic_trials() {
    let fx = Fixture::new();
    let mut provider =
        FieldTrialsProvider::new(Some(&fx.registry), "", &*fx.primitives, &fx.trials);

    fx.register_expected_synthetic_trials();
    // Make sure these trials are older than the log.
    fx.wait_until_time_changes();

    // Get the current time and wait for it to change.
    let log_creation_time = fx.now();

    // Make sure that the log is older than the trials that should be excluded.
    fx.wait_until_time_changes();

    fx.register_extra_synthetic_trial();

    let mut proto = SystemProfileProto::default();
    provider.provide_system_profile_metrics_with_log_creation_time(log_creation_time, &mut proto);

    assert_eq!(
        all_trial_ids(&*fx.primitives, "").len(),
        proto.field_trial.len()
    );
    check_field_trials_in_system_profile(&proto, &all_trial_ids(&*fx.primitives, ""));
}

#[test]
fn no_synthetic_trials() {
    let fx = Fixture::new();
    let mut provider = FieldTrialsProvider::new(None, "", &*fx.primitives, &fx.trials);

    let mut proto = SystemProfileProto::default();
    provider
        .provide_system_profile_metrics_with_log_creation_time(TimeTicks::default(), &mut proto);

    let expected = field_trial_ids(&*fx.primitives, "");
    assert_eq!(expected.len(), proto.field_trial.len());
    check_field_trials_in_system_profile(&proto, &expected);
}

#[test]
fn provide_current_session_data() {
    let fx = Fixture::new();
    let mut uma_log = ChromeUserMetricsExtension::default();
    uma_log.system_profile.get_or_insert_with(Default::default);

    // {1, 1} should not be in the resulting proto as ProvideCurrentSessionData()
    // clears existing trials and sets the trials to be those determined by
    // GetSyntheticFieldTrialsOlderThan() and GetFieldTrialIds().
    let system_profile = uma_log.system_profile.get_or_insert_with(Default::default);
    system_profile.field_trial.push(
        chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto_FieldTrial {
            name_id: Some(1),
            group_id: Some(1),
            ..Default::default()
        },
    );

    let mut provider =
        FieldTrialsProvider::new(Some(&fx.registry), "", &*fx.primitives, &fx.trials);
    fx.register_expected_synthetic_trials();
    fx.wait_until_time_changes();
    provider.set_log_creation_time_for_testing(fx.now());

    provider.provide_current_session_data(&mut uma_log);

    let system_profile = uma_log.system_profile.get_or_insert_with(Default::default);
    let expected = all_trial_ids(&*fx.primitives, "");
    assert_eq!(expected.len(), system_profile.field_trial.len());
    check_field_trials_in_system_profile(system_profile, &expected);
}

#[test]
fn get_and_write_field_trials_with_suffixes() {
    let fx = Fixture::new();
    let suffix = "UKM";
    let mut uma_log = ChromeUserMetricsExtension::default();
    uma_log.system_profile.get_or_insert_with(Default::default);

    let mut provider =
        FieldTrialsProvider::new(Some(&fx.registry), suffix, &*fx.primitives, &fx.trials);
    fx.register_expected_synthetic_trials();
    fx.wait_until_time_changes();
    provider.set_log_creation_time_for_testing(fx.now());

    provider.provide_current_session_data(&mut uma_log);

    let system_profile = uma_log.system_profile.get_or_insert_with(Default::default);
    let expected = all_trial_ids(&*fx.primitives, suffix);
    assert_eq!(expected.len(), system_profile.field_trial.len());
    check_field_trials_in_system_profile(system_profile, &expected);
}

#[test]
fn active_field_trials_with_runtime_overrides() {
    let fx = Fixture::new();
    // Create an active trial that will be overridden.
    fx.trials.activate("OverriddenTrial", "GroupA");
    // Create another active trial that will NOT be overridden.
    fx.trials.activate("ActiveTrial", "GroupB");

    // Apply a runtime override. Here "OverrideTrial" overrides
    // "OverriddenTrial". Initially, "OverrideTrial" is not yet active.
    let info =
        fx.trials
            .apply_runtime_override("OverriddenTrial", "OverrideTrial", "OverrideGroup");
    assert!(!info.active.get());

    let mut provider = FieldTrialsProvider::new(None, "", &*fx.primitives, &fx.trials);
    let active_trial_id = make_active_group_id(&*fx.primitives, "ActiveTrial", "GroupB", false);
    let overridden_trial_id =
        make_active_group_id(&*fx.primitives, "OverriddenTrial", "GroupA", false);
    let override_trial_id =
        make_active_group_id(&*fx.primitives, "OverrideTrial", "OverrideGroup", false);

    {
        let mut proto = SystemProfileProto::default();
        provider.provide_system_profile_metrics_with_log_creation_time(
            TimeTicks::default(),
            &mut proto,
        );
        let ids = field_trial_pairs(&proto);

        // ActiveTrial should be included as it was not overridden.
        assert!(ids.contains(&(active_trial_id.name, active_trial_id.group)));
        // OverriddenTrial should not be included as it was overridden by
        // OverrideTrial.
        assert!(!ids.contains(&(overridden_trial_id.name, overridden_trial_id.group)));
        // OverrideTrial should not be included yet as it is not active.
        assert!(!ids.contains(&(override_trial_id.name, override_trial_id.group)));
    }

    // Now activate the runtime override and verify it is included.
    info.active.set(true);
    assert!(info.active.get());

    {
        let mut proto = SystemProfileProto::default();
        provider.provide_system_profile_metrics_with_log_creation_time(
            TimeTicks::default(),
            &mut proto,
        );
        let ids = field_trial_pairs(&proto);

        // ActiveTrial should still be included.
        assert!(ids.contains(&(active_trial_id.name, active_trial_id.group)));
        // OverriddenTrial should still not be included.
        assert!(!ids.contains(&(overridden_trial_id.name, overridden_trial_id.group)));
        // OverrideTrial should now be included as it is active.
        assert!(ids.contains(&(override_trial_id.name, override_trial_id.group)));
    }
}
