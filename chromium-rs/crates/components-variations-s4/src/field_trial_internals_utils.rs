// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/field_trial_internals_utils.{h,cc}`.
//!
//! The field trial overrides of the internals page are kept in the local state
//! and expire after three restarts or three days. The C++ reads the time with
//! `base::Time::Now()` and the trials of the process with the `FieldTrialList`
//! global. Here the caller passes a [`Clock`] and the [`FieldTrialList`], and
//! the histograms, as the other ports of this slice do.

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::variations::proto::study::Study;
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_update_client_s1::version::Version;
use components_variations_s1::client_filterable_state::ClientFilterableState;
use components_variations_s1::entropy_provider::EntropyProviders;
use components_variations_s1::hashing::hash_name_as_hex_string;
use components_variations_s1::pref_names::{
    VARIATIONS_FORCED_FIELD_TRIALS, VARIATIONS_FORCED_TRIAL_EXPIRATION,
    VARIATIONS_FORCED_TRIAL_STARTS,
};
use components_variations_s3::study_filtering::filter_and_validate_studies;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::field_trial::{
    build_field_trial_state_string, parse_field_trials_string, FieldTrialList, OverrideType, State,
};
use crate::variations_layers::VariationsLayers;

/// `kManualForceFieldTrialDuration`: three days.
pub const MANUAL_FORCE_FIELD_TRIAL_DURATION: TimeDelta = TimeDelta::from_days(3);

/// `kChromeStartCountBeforeResetForcedFieldTrials`.
pub const CHROME_START_COUNT_BEFORE_RESET_FORCED_FIELD_TRIALS: i32 = 3;

/// `variations::StudyGroupNames`: the name of a study and of its groups.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudyGroupNames {
    /// Name of the study.
    pub name: String,
    /// Name of the groups in the study.
    pub groups: Vec<String>,
}

impl StudyGroupNames {
    /// `StudyGroupNames(const Study& study)`: the name of the study and of each
    /// of its experiments.
    pub fn from_study(study: &Study) -> Self {
        Self {
            name: study.name().to_owned(),
            groups: study
                .experiment
                .iter()
                .map(|group| group.name().to_owned())
                .collect(),
        }
    }
}

/// `ContainsExperiment`: whether a study with `study_name` has a group named
/// `experiment_name`.
fn contains_experiment(
    studies: &[StudyGroupNames],
    study_name: &str,
    experiment_name: &str,
) -> bool {
    studies
        .iter()
        .any(|study| study.name == study_name && study.groups.iter().any(|g| g == experiment_name))
}

/// `ExpirationInfo`: whether the forced trials are expired, and how many
/// Chrome starts they have seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExpirationInfo {
    /// Are the field trial overrides expired, by the number of restarts or by
    /// the elapsed time.
    expired: bool,
    /// The number of Chrome restarts.
    chrome_start_count: i32,
}

/// `GetExpirationInfo(local_state)`. An expired expiration time is cleared, so
/// that the next call reads one pref only.
fn get_expiration_info(local_state: &PrefService, clock: &dyn Clock) -> ExpirationInfo {
    let mut result = ExpirationInfo {
        expired: true,
        chrome_start_count: 0,
    };
    let expiration = local_state.get_time(VARIATIONS_FORCED_TRIAL_EXPIRATION);
    if expiration.is_null() {
        return result;
    }
    result.chrome_start_count = local_state.get_integer(VARIATIONS_FORCED_TRIAL_STARTS);
    let remaining_time = expiration - clock.now();
    // Is it expired by time? If the expiry time is too far in the future, treat
    // it as expired as well.
    if remaining_time < TimeDelta::default()
        || remaining_time > MANUAL_FORCE_FIELD_TRIAL_DURATION
        || result.chrome_start_count >= CHROME_START_COUNT_BEFORE_RESET_FORCED_FIELD_TRIALS
    {
        // Clear the time pref, so that the next call reads only one pref.
        local_state.clear_pref(VARIATIONS_FORCED_TRIAL_EXPIRATION);
        return result;
    }
    // Not expired by time or by restart count.
    result.expired = false;
    result
}

/// `GetStudiesAvailableToForce(seed, entropy_providers, client_filterable_state)`:
/// the studies of the seed that have a group that can be forced. Groups that a
/// flag or a feature forces are not included, and a study without any other
/// group is left out. `version` is the version of this build. Without a valid
/// version, there are no studies.
pub fn get_studies_available_to_force(
    seed: &VariationsSeed,
    entropy_providers: &EntropyProviders<'_>,
    client_filterable_state: &ClientFilterableState,
    version: &Version,
    histograms: &Histograms,
) -> Vec<StudyGroupNames> {
    let mut result = Vec::new();
    if !version.is_valid() {
        return result;
    }
    let layers = VariationsLayers::new(seed, entropy_providers, histograms);
    let filtered_studies =
        filter_and_validate_studies(seed, client_filterable_state, &layers, histograms);
    for processed_study in &filtered_studies {
        // A processed study that has no study is skipped. That is not
        // expected to happen.
        let Some(source) = processed_study.study() else {
            continue;
        };
        // Remove the groups that are forced by flags or features.
        let mut study: Study = source.clone();
        study.experiment.retain(|experiment| {
            let association = experiment.feature_association();
            !(experiment.has_forcing_flag()
                || association.has_forcing_feature_off()
                || association.has_forcing_feature_on())
        });
        if !study.experiment.is_empty() {
            result.push(StudyGroupNames::from_study(&study));
        }
    }
    result
}

/// `RegisterFieldTrialInternalsPrefs(registry)`: the three prefs of the
/// forced trials.
pub fn register_field_trial_internals_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(VARIATIONS_FORCED_FIELD_TRIALS, "", 0);
    registry.register_time_pref(VARIATIONS_FORCED_TRIAL_EXPIRATION, Time::default(), 0);
    registry.register_integer_pref(VARIATIONS_FORCED_TRIAL_STARTS, 0, 0);
}

/// `ForceTrialsAtStartup(local_state)`: creates the trials of the forced
/// string when they have not expired, and counts this start. The result is
/// recorded in `Variations.ForcedFieldTrialsAtStartupForInternalsPage`. The
/// trials are created in `trials`, which is the field trial list of the
/// process.
pub fn force_trials_at_startup(
    local_state: &PrefService,
    clock: &dyn Clock,
    task_queue: &TaskQueue,
    histograms: &Histograms,
    trials: &mut FieldTrialList,
) {
    let expiration = get_expiration_info(local_state, clock);
    histograms.record(
        "Variations.ForcedFieldTrialsAtStartupForInternalsPage",
        i64::from(!expiration.expired),
    );
    if expiration.expired {
        return;
    }
    local_state.set_integer(
        VARIATIONS_FORCED_TRIAL_STARTS,
        expiration.chrome_start_count + 1,
    );
    // Write eagerly to avoid a crash loop.
    local_state.commit_pending_write(None, None, task_queue);
    let forced_field_trials = local_state.get_string(VARIATIONS_FORCED_FIELD_TRIALS);
    // The C++ logs a warning when the trials cannot be created, and does not
    // retry.
    let _created =
        trials.create_trials_from_string(&forced_field_trials, OverrideType::MetricsInternals);
}

/// `SetTemporaryTrialOverrides(local_state, override_groups)`: stores the
/// groups to force after the next restart. Returns whether a restart is needed
/// for them to take effect.
pub fn set_temporary_trial_overrides(
    local_state: &PrefService,
    clock: &dyn Clock,
    override_groups: &[(String, String)],
) -> bool {
    let states: Vec<State> = override_groups
        .iter()
        .map(|(trial_name, group_name)| State {
            trial_name: trial_name.clone(),
            group_name: group_name.clone(),
            ..State::default()
        })
        .collect();
    let force_string = build_field_trial_state_string(&states);
    let prior_force_string = local_state.get_string(VARIATIONS_FORCED_FIELD_TRIALS);
    let expiration_info = get_expiration_info(local_state, clock);
    let mut needs_restart = prior_force_string != force_string;

    // Update the cached forced trials with the new state.
    local_state.set_string(VARIATIONS_FORCED_FIELD_TRIALS, &force_string);
    if force_string.is_empty() {
        local_state.set_time(VARIATIONS_FORCED_TRIAL_EXPIRATION, Time::default());
        return needs_restart;
    }

    needs_restart =
        needs_restart || expiration_info.expired || expiration_info.chrome_start_count == 0;
    let mut expiration = Time::default();
    if !override_groups.is_empty() {
        expiration = clock.now() + MANUAL_FORCE_FIELD_TRIAL_DURATION;
    }
    local_state.set_time(VARIATIONS_FORCED_TRIAL_EXPIRATION, expiration);
    // If a restart is not required, set the number of starts to 1 instead of
    // 0. That remembers that a restart is required, since the start count is
    // incremented after the restart.
    local_state.set_integer(
        VARIATIONS_FORCED_TRIAL_STARTS,
        if needs_restart { 0 } else { 1 },
    );
    needs_restart
}

/// `RefreshAndGetFieldTrialOverrides(available_studies, local_state,
/// requires_restart)`. Returns the overrides that still apply, by the hex hash
/// of the study name and of the group name, and whether a restart is needed.
/// `primitives` is the SHA-1 of the hash names, as the C++ `HashNameAsHexString`
/// uses.
pub fn refresh_and_get_field_trial_overrides(
    available_studies: &[StudyGroupNames],
    local_state: &PrefService,
    clock: &dyn Clock,
    primitives: &dyn ObsoletePrimitives,
) -> (BTreeMap<String, String>, bool) {
    let expiration = get_expiration_info(local_state, clock);
    if expiration.expired {
        return (BTreeMap::new(), false);
    }
    let mut overrides = BTreeMap::new();
    let mut entries = Vec::new();
    // The C++ ignores the result of the parse, and uses the entries it read.
    let _parsed = parse_field_trials_string(
        &local_state.get_string(VARIATIONS_FORCED_FIELD_TRIALS),
        OverrideType::MetricsInternals,
        &mut entries,
    );
    let mut active_groups = Vec::new();
    for state in &entries {
        if contains_experiment(available_studies, &state.trial_name, &state.group_name) {
            overrides.insert(
                hash_name_as_hex_string(primitives, &state.trial_name),
                hash_name_as_hex_string(primitives, &state.group_name),
            );
            active_groups.push((state.trial_name.clone(), state.group_name.clone()));
        }
    }
    let requires_restart = set_temporary_trial_overrides(local_state, clock, &active_groups);
    (overrides, requires_restart)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::time::TestClock;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_variations_s1::hashing::hash_name_as_hex_string;
    use components_variations_s1::pref_names::{
        VARIATIONS_FORCED_FIELD_TRIALS, VARIATIONS_FORCED_TRIAL_EXPIRATION,
        VARIATIONS_FORCED_TRIAL_STARTS,
    };
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    use super::*;

    /// An in-memory user pref store, as the `TestingPrefServiceSimple` of the C++
    /// tests has. It is always loaded and never writes to a file.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn commit_pending_write(
            &self,
            _reply_callback: Option<Box<dyn FnOnce()>>,
            _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
            _task_queue: &TaskQueue,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A SHA-1 in progress, which collects its input. The digest is computed by
    /// the reference implementation of the crypto crate.
    #[derive(Clone)]
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// The SHA-1 of the hash names. Only SHA-1 is used by these functions.
    struct TestPrimitives;

    impl ObsoletePrimitives for TestPrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by the field trial internals tests");
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by the field trial internals tests");
        }
    }

    static TEST_PRIMITIVES: TestPrimitives = TestPrimitives;

    /// `MakeStudy`: a study with the groups "On" and "Off".
    fn make_study(name: &str) -> StudyGroupNames {
        StudyGroupNames {
            name: name.to_owned(),
            groups: vec!["On".to_owned(), "Off".to_owned()],
        }
    }

    /// The fixture of `FieldTrialInternalsUtilsTest`: the local state with the
    /// three forced trial prefs registered, a mock clock, and the field trial
    /// list of the process.
    struct Fixture {
        clock: TestClock,
        task_queue: TaskQueue,
        histograms: Histograms,
        local_state: Rc<PrefService>,
        trials: FieldTrialList,
    }

    impl Fixture {
        fn new() -> Self {
            // `RegisterFieldTrialInternalsPrefs` registers these three prefs on a
            // `PrefRegistrySimple`, which cannot be shared with the service. The
            // same registrations are made here on the registry of the service:
            // string "", time 0 (stored as microseconds) and integer 0.
            let registry = Rc::new(PrefRegistry::new());
            registry.register_preference(
                VARIATIONS_FORCED_FIELD_TRIALS,
                Value::String(String::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            registry.register_preference(
                VARIATIONS_FORCED_TRIAL_EXPIRATION,
                Value::String("0".to_owned()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Time,
            );
            registry.register_preference(
                VARIATIONS_FORCED_TRIAL_STARTS,
                Value::Int(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            let mut factory = PrefServiceFactory::default();
            factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
            Fixture {
                clock: TestClock::default(),
                task_queue: TaskQueue::default(),
                histograms: Histograms::default(),
                local_state: factory.create(registry),
                trials: FieldTrialList::default(),
            }
        }

        fn prefs(&self) -> &PrefService {
            &self.local_state
        }

        fn trial_state(&self) -> String {
            self.trials.all_states_to_string()
        }

        /// `ClearFieldTrials`: the process has no trials, as after a restart.
        fn clear_field_trials(&mut self) {
            self.trials = FieldTrialList::default();
        }

        fn force_trials_at_startup(&mut self) {
            force_trials_at_startup(
                &self.local_state,
                &self.clock,
                &self.task_queue,
                &self.histograms,
                &mut self.trials,
            );
        }

        /// `SimulateRestart`: the trials are cleared, and the forced trials of
        /// the prefs are created again.
        fn simulate_restart(&mut self) {
            self.clear_field_trials();
            self.force_trials_at_startup();
        }

        fn set_temporary(&self, groups: &[(&str, &str)]) -> bool {
            let groups: Vec<(String, String)> = groups
                .iter()
                .map(|(trial, group)| ((*trial).to_owned(), (*group).to_owned()))
                .collect();
            set_temporary_trial_overrides(&self.local_state, &self.clock, &groups)
        }

        fn refresh(&self, studies: &[StudyGroupNames]) -> (BTreeMap<String, String>, bool) {
            refresh_and_get_field_trial_overrides(
                studies,
                &self.local_state,
                &self.clock,
                &TEST_PRIMITIVES,
            )
        }
    }

    #[test]
    fn force_trials_at_startup_has_trial_override() {
        let mut fixture = Fixture::new();
        let now = fixture.clock.now();
        fixture
            .local_state
            .set_string(VARIATIONS_FORCED_FIELD_TRIALS, "Blue/On");
        fixture.local_state.set_time(
            VARIATIONS_FORCED_TRIAL_EXPIRATION,
            now + TimeDelta::from_minutes(1),
        );
        fixture
            .local_state
            .set_integer(VARIATIONS_FORCED_TRIAL_STARTS, 0);
        fixture.force_trials_at_startup();

        assert_eq!(fixture.trial_state(), "Blue/On");
        let trial = fixture.trials.find("Blue");
        let Some(trial) = trial else {
            panic!("the trial Blue is not created");
        };
        assert_eq!(trial.override_type(), OverrideType::MetricsInternals);
        assert!(trial.is_overridden());
    }

    #[test]
    fn force_trials_at_startup_expired_by_time() {
        let mut fixture = Fixture::new();
        let now = fixture.clock.now();
        fixture
            .local_state
            .set_string(VARIATIONS_FORCED_FIELD_TRIALS, "Blue/On");
        fixture.local_state.set_time(
            VARIATIONS_FORCED_TRIAL_EXPIRATION,
            now - TimeDelta::from_minutes(1),
        );
        fixture
            .local_state
            .set_integer(VARIATIONS_FORCED_TRIAL_STARTS, 0);
        fixture.force_trials_at_startup();

        assert_eq!(fixture.trial_state(), "");
    }

    #[test]
    fn force_trials_at_startup_expired_by_invalid_expiry_time() {
        let mut fixture = Fixture::new();
        let now = fixture.clock.now();
        fixture
            .local_state
            .set_string(VARIATIONS_FORCED_FIELD_TRIALS, "Blue/On");
        fixture.local_state.set_time(
            VARIATIONS_FORCED_TRIAL_EXPIRATION,
            now + TimeDelta::from_minutes(1) + MANUAL_FORCE_FIELD_TRIAL_DURATION,
        );
        fixture
            .local_state
            .set_integer(VARIATIONS_FORCED_TRIAL_STARTS, 0);
        fixture.force_trials_at_startup();

        assert_eq!(fixture.trial_state(), "");
    }

    #[test]
    fn force_trials_at_startup_expired_by_restart_count() {
        let mut fixture = Fixture::new();
        let now = fixture.clock.now();
        fixture
            .local_state
            .set_string(VARIATIONS_FORCED_FIELD_TRIALS, "Blue/On");
        fixture.local_state.set_time(
            VARIATIONS_FORCED_TRIAL_EXPIRATION,
            now + TimeDelta::from_minutes(1),
        );
        fixture
            .local_state
            .set_integer(VARIATIONS_FORCED_TRIAL_STARTS, 4);
        fixture.force_trials_at_startup();

        assert_eq!(fixture.trial_state(), "");
        assert_eq!(
            fixture.prefs().get_time(VARIATIONS_FORCED_TRIAL_EXPIRATION),
            Time::default()
        );
    }

    #[test]
    fn force_trials_at_startup_no_prefs_stored() {
        let mut fixture = Fixture::new();
        fixture.force_trials_at_startup();

        assert_eq!(fixture.trial_state(), "");
    }

    #[test]
    fn set_temporary_trial_overrides_one_group() {
        let fixture = Fixture::new();
        let now = fixture.clock.now();
        fixture.set_temporary(&[("Blue", "On")]);

        assert_eq!(
            fixture.prefs().get_string(VARIATIONS_FORCED_FIELD_TRIALS),
            "Blue/On"
        );
        assert_eq!(
            fixture.prefs().get_time(VARIATIONS_FORCED_TRIAL_EXPIRATION),
            now + MANUAL_FORCE_FIELD_TRIAL_DURATION
        );
        assert_eq!(
            fixture.prefs().get_integer(VARIATIONS_FORCED_TRIAL_STARTS),
            0
        );
        // Trials aren't updated until after restart.
        assert_eq!(fixture.trial_state(), "");
    }

    #[test]
    fn set_temporary_trial_overrides_two_groups() {
        let fixture = Fixture::new();
        fixture.set_temporary(&[("Blue", "On"), ("Red", "Off")]);

        assert_eq!(
            fixture.prefs().get_string(VARIATIONS_FORCED_FIELD_TRIALS),
            "Blue/On/Red/Off"
        );
    }

    #[test]
    fn set_temporary_trial_overrides_then_force_trials_at_startup() {
        let mut fixture = Fixture::new();
        fixture.set_temporary(&[("Blue", "On")]);
        fixture.force_trials_at_startup();

        assert_eq!(fixture.trial_state(), "Blue/On");
    }

    #[test]
    fn emulate_multiple_starts() {
        let mut fixture = Fixture::new();
        fixture.set_temporary(&[("Blue", "On")]);

        fixture.simulate_restart();
        assert_eq!(fixture.trial_state(), "Blue/On");
        assert_eq!(
            fixture.prefs().get_string(VARIATIONS_FORCED_FIELD_TRIALS),
            "Blue/On"
        );
        assert_eq!(
            fixture.prefs().get_integer(VARIATIONS_FORCED_TRIAL_STARTS),
            1
        );

        fixture.simulate_restart();
        assert_eq!(fixture.trial_state(), "Blue/On");
        assert_eq!(
            fixture.prefs().get_integer(VARIATIONS_FORCED_TRIAL_STARTS),
            2
        );

        fixture.simulate_restart();
        assert_eq!(fixture.trial_state(), "Blue/On");
        assert_eq!(
            fixture.prefs().get_integer(VARIATIONS_FORCED_TRIAL_STARTS),
            3
        );

        // The C++ resets the forced trials after three starts.
        fixture.simulate_restart();
        assert_eq!(fixture.trial_state(), "");
        assert_eq!(
            fixture.prefs().get_time(VARIATIONS_FORCED_TRIAL_EXPIRATION),
            Time::default()
        );
    }

    #[test]
    fn refresh_and_get_field_trial_overrides_with_empty_state() {
        let fixture = Fixture::new();
        let (overrides, requires_restart) = fixture.refresh(&[make_study("Blue")]);

        assert!(overrides.is_empty());
        assert!(!requires_restart);
    }

    #[test]
    fn refresh_and_get_field_trial_overrides_with_active_override() {
        let mut fixture = Fixture::new();
        // Set an override, and simulate a couple restarts.
        fixture.set_temporary(&[("Blue", "On")]);
        fixture.simulate_restart();
        fixture.simulate_restart();

        let (overrides, requires_restart) = fixture.refresh(&[make_study("Blue")]);

        let expected: BTreeMap<String, String> = BTreeMap::from([(
            hash_name_as_hex_string(&TEST_PRIMITIVES, "Blue"),
            hash_name_as_hex_string(&TEST_PRIMITIVES, "On"),
        )]);
        assert_eq!(overrides, expected);
        assert!(!requires_restart);
        assert_eq!(
            fixture.prefs().get_integer(VARIATIONS_FORCED_TRIAL_STARTS),
            1
        );
    }

    #[test]
    fn refresh_and_get_field_trial_overrides_before_restart() {
        let fixture = Fixture::new();
        assert!(fixture.set_temporary(&[("Blue", "On")]));
        let (_overrides, requires_restart) = fixture.refresh(&[make_study("Blue")]);

        assert!(requires_restart);
    }

    #[test]
    fn refresh_and_get_field_trial_overrides_study_no_longer_exists() {
        let mut fixture = Fixture::new();
        fixture.set_temporary(&[("Blue", "On")]);
        fixture.simulate_restart();

        let (overrides, requires_restart) = fixture.refresh(&[make_study("Red")]);

        assert!(overrides.is_empty());
        assert!(requires_restart);
        assert_eq!(
            fixture.prefs().get_string(VARIATIONS_FORCED_FIELD_TRIALS),
            ""
        );
    }

    #[test]
    fn refresh_and_get_field_trial_overrides_does_not_restore_expired_overrides() {
        let mut fixture = Fixture::new();
        fixture.set_temporary(&[("Blue", "On")]);
        fixture.simulate_restart();
        fixture.simulate_restart();
        fixture.simulate_restart();
        fixture.clear_field_trials();

        let (overrides, requires_restart) = fixture.refresh(&[make_study("Blue")]);

        assert!(overrides.is_empty());
        assert!(!requires_restart);
    }
}
