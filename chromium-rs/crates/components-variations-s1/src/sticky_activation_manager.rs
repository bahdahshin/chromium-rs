// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/sticky_activation_manager.{h,cc}`.
//!
//! The field trial observer of the C++ is [`FieldTrialObserver`]. Registering it
//! with the field trial list is the caller's job, since no field trial list is in
//! the crates. `base::FieldTrial::ParseFieldTrialsString` is ported in part, in
//! [`parse_field_trials_string`], for the trial and group names. The UMA
//! histograms take the hashes from [`crate::hashing::hash_name`].
//!
//! The C++ `base::PassKey` and sequence checker are not here: the manager is
//! used on one thread, and the methods that the observer calls are public.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Weak;

use chromium_base::metrics::Histograms;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::hashing::hash_name;
use crate::pref_names::VARIATIONS_STICKY_STUDIES;

/// Used as the group name for studies that have STICKY_AFTER_QUERY activation,
/// but are not active yet. It is the separator of the pref, so it cannot appear
/// in a saved value.
pub const INACTIVE_STICKY_TRIAL_SENTINEL: &str = "/";

/// Map from trial name to group name. The sorted order gives a deterministic
/// serialization to string.
pub type TrialNameToGroupNameMap = BTreeMap<String, String>;

/// The marker that starts the name of an activated trial in the field trials
/// string.
const ACTIVATION_MARKER: char = '*';

/// The separator of the trial and group names in the field trials string.
const PERSISTENT_STRING_SEPARATOR: char = '/';

/// A trial name and group name read from a field trials string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrialState {
    pub trial_name: String,
    pub group_name: String,
    /// Whether the name had the activation marker.
    pub activated: bool,
}

/// `base::FieldTrial::ParseFieldTrialsString`, for the names of the entries.
/// Returns `None` if the string is malformed. An empty string has no entries.
pub fn parse_field_trials_string(trials_string: &str) -> Option<Vec<TrialState>> {
    let mut entries = Vec::new();
    let length = trials_string.len();
    let mut next_item = 0usize;
    while next_item < length {
        let rest = trials_string.get(next_item..)?;
        let trial_name_end = next_item + rest.find(PERSISTENT_STRING_SEPARATOR)?;
        if next_item == trial_name_end {
            return None;
        }
        let group_name_end = match trials_string
            .get(trial_name_end + 1..)?
            .find(PERSISTENT_STRING_SEPARATOR)
        {
            Some(offset) => trial_name_end + 1 + offset,
            None => length,
        };
        if trial_name_end + 1 == group_name_end {
            return None;
        }
        let mut name_start = next_item;
        let mut activated = false;
        if trials_string
            .get(next_item..)
            .and_then(|s| s.chars().next())
            == Some(ACTIVATION_MARKER)
        {
            if trial_name_end - next_item == 1 {
                return None;
            }
            name_start += 1;
            activated = true;
        }
        let trial_name = trials_string.get(name_start..trial_name_end)?;
        let group_name = trials_string.get(trial_name_end + 1..group_name_end)?;
        entries.push(TrialState {
            trial_name: trial_name.to_owned(),
            group_name: group_name.to_owned(),
            activated,
        });
        next_item = group_name_end + 1;
    }
    Some(entries)
}

/// `ParsePref`: parses the sticky studies pref, of the format
/// "Study1/Group1/Study2/Group2", into a map from trial names to group names.
fn parse_pref(
    primitives: &dyn ObsoletePrimitives,
    histograms: &Histograms,
    pref_value: &str,
) -> TrialNameToGroupNameMap {
    let mut result = TrialNameToGroupNameMap::new();
    // The C++ dumps a crash report for an invalid pref, to monitor it. That is
    // not ported. The result is empty, as in C++.
    let Some(entries) = parse_field_trials_string(pref_value) else {
        return result;
    };
    for entry in entries {
        let hash = hash_name(primitives, &entry.trial_name);
        histograms.record(
            "Variations.StickyAfterQuery.PrefParse",
            i64::from(hash as i32),
        );
        result.insert(entry.trial_name, entry.group_name);
    }
    result
}

/// `EncodePref`: encodes `trials` as "Study1/Group1/Study2/Group2". Inactive
/// entries are left out.
fn encode_pref(trials: &TrialNameToGroupNameMap) -> String {
    let mut pref_value = String::new();
    for (key, value) in trials {
        if value == INACTIVE_STICKY_TRIAL_SENTINEL {
            continue;
        }
        if !pref_value.is_empty() {
            pref_value.push('/');
        }
        pref_value.push_str(key);
        pref_value.push('/');
        pref_value.push_str(value);
    }
    pref_value
}

/// Manages the set of field trials with the activation type
/// STICKY_AFTER_QUERY. It persists the activated trials to Local State, and uses
/// that to decide whether a trial is activated on the next startup.
///
/// A sticky trial is activated on startup if it was active in the previous
/// session (including from stickiness on startup) and its group selection did not
/// change.
pub struct StickyActivationManager<'a> {
    primitives: &'a dyn ObsoletePrimitives,
    histograms: Histograms,
    /// Not owned. `None` in tests, where no prior stickiness is loaded or saved.
    local_state: Option<&'a PrefService>,
    /// Whether `start_monitoring` has been called.
    monitoring_started: bool,
    /// The trials loaded at startup from prefs. Cleared by `start_monitoring`.
    loaded_sticky_trials: TrialNameToGroupNameMap,
    /// The currently active trials, for persistence to prefs.
    active_sticky_trials: TrialNameToGroupNameMap,
}

impl<'a> StickyActivationManager<'a> {
    /// Creates the manager. `local_state` may be `None`, in which case no prior
    /// stickiness is loaded and none is saved.
    pub fn new(
        primitives: &'a dyn ObsoletePrimitives,
        histograms: Histograms,
        local_state: Option<&'a PrefService>,
    ) -> Self {
        let loaded_sticky_trials = match local_state {
            Some(state) => parse_pref(
                primitives,
                &histograms,
                &state.get_string(VARIATIONS_STICKY_STUDIES),
            ),
            None => TrialNameToGroupNameMap::new(),
        };
        StickyActivationManager {
            primitives,
            histograms,
            local_state,
            monitoring_started: false,
            loaded_sticky_trials,
            active_sticky_trials: TrialNameToGroupNameMap::new(),
        }
    }

    /// Registers the prefs used by this class.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(VARIATIONS_STICKY_STUDIES, "", NO_REGISTRATION_FLAGS);
    }

    /// Checks whether the trial should be activated on startup, from the saved
    /// stickiness. Call it before `start_monitoring`, and only for sticky trials.
    /// The trial is marked as sticky for the monitoring of its activation.
    ///
    /// # Panics
    ///
    /// Panics if monitoring has started, as the C++ `CHECK` does.
    pub fn should_activate(&mut self, trial_name: &str, group_name: &str) -> bool {
        assert!(
            !self.monitoring_started,
            "should_activate after start_monitoring"
        );
        if let Some(loaded) = self.loaded_sticky_trials.get(trial_name) {
            if loaded == group_name {
                self.active_sticky_trials
                    .insert(trial_name.to_owned(), group_name.to_owned());
                return true;
            }
        }
        // The trial is sticky but not active yet. Reserve a slot, so that its
        // activation is recognized when it is observed.
        self.active_sticky_trials.insert(
            trial_name.to_owned(),
            INACTIVE_STICKY_TRIAL_SENTINEL.to_owned(),
        );
        false
    }

    /// Starts monitoring the field trial activations. It may be called only once.
    ///
    /// # Panics
    ///
    /// Panics if monitoring has already started, as the C++ `CHECK` does.
    pub fn start_monitoring(&mut self) {
        assert!(!self.monitoring_started, "start_monitoring called twice");
        self.monitoring_started = true;
        // The loaded trials are no longer needed: the activated ones were copied
        // to `active_sticky_trials`.
        self.loaded_sticky_trials.clear();
        self.update_pref();
    }

    /// Called when a field trial group is finalized, to update the active sticky
    /// trials. The field trial observer calls it.
    ///
    /// # Panics
    ///
    /// Panics if monitoring has not started, as the C++ `CHECK` does.
    pub fn on_field_trial_group_finalized(&mut self, trial_name: &str, group_name: &str) {
        assert!(
            self.monitoring_started,
            "a group was finalized before start_monitoring"
        );
        // Only trials with STICKY_AFTER_QUERY activation are in the map.
        let Some(entry) = self.active_sticky_trials.get_mut(trial_name) else {
            return;
        };
        // A trial is not expected to be finalized twice, so the entry is the
        // sentinel. This is a DCHECK in C++.
        debug_assert_eq!(entry, INACTIVE_STICKY_TRIAL_SENTINEL);
        *entry = group_name.to_owned();
        // Recorded only on the first activation. A sticky activation on a later
        // startup does not record it, since `start_monitoring` runs after those.
        let hash = hash_name(self.primitives, trial_name);
        self.histograms.record(
            "Variations.StickyAfterQuery.Activation",
            i64::from(hash as i32),
        );
        self.update_pref();
    }

    fn update_pref(&self) {
        assert!(
            self.monitoring_started,
            "update_pref before start_monitoring"
        );
        // The C++ plans to batch these updates (crbug.com/435630455).
        let Some(state) = self.local_state else {
            return;
        };
        state.set_string(
            VARIATIONS_STICKY_STUDIES,
            &encode_pref(&self.active_sticky_trials),
        );
    }
}

/// The field trial observer of the C++, which forwards the finalized groups to
/// the manager. It holds a weak reference, so it does nothing once the manager is
/// dropped.
pub struct FieldTrialObserver<'a> {
    manager: Weak<RefCell<StickyActivationManager<'a>>>,
}

impl<'a> FieldTrialObserver<'a> {
    pub fn new(manager: Weak<RefCell<StickyActivationManager<'a>>>) -> Self {
        FieldTrialObserver { manager }
    }

    /// `OnFieldTrialGroupFinalized`: forwards the group to the manager, if it is
    /// still alive.
    pub fn on_field_trial_group_finalized(&self, trial_name: &str, group_name: &str) {
        if let Some(manager) = self.manager.upgrade() {
            manager
                .borrow_mut()
                .on_field_trial_group_finalized(trial_name, group_name);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;
    use crate::hashing::hash_name;
    use crate::test_support::KnownDigests;

    /// An in-memory user pref store, as the `TestingPrefServiceSimple` of the C++
    /// tests has. It is the same as the one in the tests of `birth_year_offset_state`
    /// in `components-metrics-s1`, which is not public.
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

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn commit_pending_write(
            &self,
            _reply_callback: Option<Box<dyn FnOnce()>>,
            _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
            _task_queue: &chromium_base::task::TaskQueue,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The local state of a test, with the sticky studies pref registered as
    /// [`StickyActivationManager::register_prefs`] does. The service needs a
    /// `PrefRegistry` it can share, which a `PrefRegistrySimple` does not give.
    fn local_state() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            VARIATIONS_STICKY_STUDIES,
            Value::String(String::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// The test state: the SHA-1 answers, the histograms and the local state.
    struct Fixture {
        primitives: KnownDigests,
        histograms: Histograms,
        local_state: Rc<PrefService>,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture {
                primitives: KnownDigests,
                histograms: Histograms::default(),
                local_state: local_state(),
            }
        }

        fn manager(&self) -> Rc<RefCell<StickyActivationManager<'_>>> {
            Rc::new(RefCell::new(StickyActivationManager::new(
                &self.primitives,
                self.histograms.clone(),
                Some(self.local_state.as_ref()),
            )))
        }

        fn pref(&self) -> String {
            self.local_state.get_string(VARIATIONS_STICKY_STUDIES)
        }

        fn set_pref(&self, value: &str) {
            self.local_state
                .set_string(VARIATIONS_STICKY_STUDIES, value);
        }

        fn hash(&self, name: &str) -> i64 {
            i64::from(hash_name(&self.primitives, name) as i32)
        }
    }

    /// A field trial, which is finalized once. `group_name()` in C++ finalizes the
    /// group and notifies the observers that are registered at that time.
    struct FakeTrial {
        name: &'static str,
        group: &'static str,
        finalized: Cell<bool>,
    }

    impl FakeTrial {
        fn new(name: &'static str, group: &'static str) -> Self {
            FakeTrial {
                name,
                group,
                finalized: Cell::new(false),
            }
        }

        /// `FieldTrial::group_name()`. `observer` is the observer that the
        /// caller registered, or `None` before monitoring starts.
        fn group_name(&self, observer: Option<&FieldTrialObserver<'_>>) {
            if self.finalized.replace(true) {
                return;
            }
            if let Some(observer) = observer {
                observer.on_field_trial_group_finalized(self.name, self.group);
            }
        }
    }

    #[test]
    fn should_activate() {
        let fixture = Fixture::new();
        fixture.set_pref("Foo/Bar/Foo2/Bar2");
        let manager = fixture.manager();
        let mut manager = manager.borrow_mut();

        assert!(manager.should_activate("Foo", "Bar"));
        assert!(manager.should_activate("Foo2", "Bar2"));
        assert!(!manager.should_activate("Foo3", "Bar3"));
    }

    #[test]
    fn save_prefs() {
        let fixture = Fixture::new();
        fixture.set_pref("Foo/Bar/Foo2/Bar2");
        let manager = fixture.manager();
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));

        let foo_far_trial = FakeTrial::new("Foo", "Far");
        let bla_bla_trial = FakeTrial::new("Bla", "Bla");

        // The should_activate calls mark the trials for monitoring.
        assert!(!manager.borrow_mut().should_activate("Foo", "Far"));
        assert!(manager.borrow_mut().should_activate("Foo2", "Bar2"));
        assert!(!manager.borrow_mut().should_activate("Foo3", "Bar3"));
        manager.borrow_mut().start_monitoring();
        // Only Foo2/Bar2 should be written, as the other ones did not match.
        assert_eq!("Foo2/Bar2", fixture.pref());

        // Activate both "Foo" and "Bla". Only "Foo" should be marked, since "Bla"
        // was not queried with should_activate and is not sticky.
        foo_far_trial.group_name(Some(&observer));
        bla_bla_trial.group_name(Some(&observer));
        // The pref should have been updated with Foo added and Foo2 still there.
        assert_eq!("Foo/Far/Foo2/Bar2", fixture.pref());
    }

    #[test]
    fn no_crash_after_manager_destroyed() {
        let fixture = Fixture::new();
        let foo_trial = FakeTrial::new("Foo", "Bar");
        let foo2_trial = FakeTrial::new("Foo2", "Bar2");
        let observer;

        {
            let manager = fixture.manager();
            observer = FieldTrialObserver::new(Rc::downgrade(&manager));
            // The should_activate calls mark the trials for monitoring.
            assert!(!manager.borrow_mut().should_activate("Foo", "Far"));
            assert!(!manager.borrow_mut().should_activate("Foo2", "Bar2"));
            manager.borrow_mut().start_monitoring();

            // Activate the first trial. It should be saved to prefs.
            foo_trial.group_name(Some(&observer));
            assert_eq!("Foo/Bar", fixture.pref());
        }

        // Activate the second trial after the manager is destroyed. This must not
        // crash. The observer does nothing, since the manager is gone.
        foo2_trial.group_name(Some(&observer));

        // The pref should not have changed.
        assert_eq!("Foo/Bar", fixture.pref());
    }

    #[test]
    fn parse_invalid_pref() {
        let fixture = Fixture::new();
        fixture.set_pref("Foo/Bar/Baz");
        let manager = fixture.manager();

        assert!(!manager.borrow_mut().should_activate("Foo", "Bar"));
        assert!(!manager.borrow_mut().should_activate("Baz", ""));
    }

    #[test]
    fn group_changed() {
        let fixture = Fixture::new();
        fixture.set_pref("Foo/Bar");
        let manager = fixture.manager();
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));

        let foo_baz_trial = FakeTrial::new("Foo", "Baz");

        // "Foo" is sticky, but for group "Bar". "Baz" should not be sticky.
        assert!(!manager.borrow_mut().should_activate("Foo", "Baz"));
        manager.borrow_mut().start_monitoring();

        // The pref should be empty now, as nothing was activated.
        assert_eq!("", fixture.pref());

        // Finalize the "Foo" trial with the "Baz" group.
        foo_baz_trial.group_name(Some(&observer));

        // The pref should now contain the new sticky group.
        assert_eq!("Foo/Baz", fixture.pref());
    }

    #[test]
    fn null_local_state() {
        // The manager works with no local state.
        let primitives = KnownDigests;
        let histograms = Histograms::default();
        let manager = Rc::new(RefCell::new(StickyActivationManager::new(
            &primitives,
            histograms,
            None,
        )));
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));
        assert!(!manager.borrow_mut().should_activate("Foo", "Bar"));
        manager.borrow_mut().start_monitoring();

        let foo_bar_trial = FakeTrial::new("Foo", "Bar");
        // Must not panic.
        foo_bar_trial.group_name(Some(&observer));
    }

    #[test]
    fn record_activation() {
        let fixture = Fixture::new();
        let manager = fixture.manager();
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));

        let trial = FakeTrial::new("Foo", "Bar");

        // Mark "Foo" as a sticky trial.
        assert!(!manager.borrow_mut().should_activate("Foo", "Bar"));
        manager.borrow_mut().start_monitoring();

        // Activate the trial.
        trial.group_name(Some(&observer));

        assert_eq!(
            vec![fixture.hash("Foo")],
            fixture
                .histograms
                .samples("Variations.StickyAfterQuery.Activation")
        );
    }

    #[test]
    fn no_activation_recording_before_monitoring() {
        let fixture = Fixture::new();
        // Set "Foo" as a sticky trial with group "Bar".
        fixture.set_pref("Foo/Bar");
        let manager = fixture.manager();

        let trial = FakeTrial::new("Foo", "Bar");

        // should_activate returns true.
        assert!(manager.borrow_mut().should_activate("Foo", "Bar"));

        // The trial is finalized before monitoring starts. The observer is not
        // registered yet, so nothing is notified.
        trial.group_name(None);

        manager.borrow_mut().start_monitoring();

        // No activation is recorded, since the finalization happened before the
        // manager started observing.
        assert_eq!(
            0,
            fixture
                .histograms
                .total("Variations.StickyAfterQuery.Activation")
        );
    }

    /// The C++ test also runs the flow before the FeatureList exists, with
    /// `FailOnFeatureAccessWithoutFeatureList`. The crates have no feature list
    /// early-access check, so only the flow of the trials is checked here.
    #[test]
    fn handles_null_feature_list() {
        let fixture = Fixture::new();
        // Set "Trial1/Foo" and "Trial2/Bar" as sticky trials.
        fixture.set_pref("Trial1/Foo/Trial2/Bar");
        let manager = fixture.manager();
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));

        // Matches the pref, so it activates.
        let trial1 = FakeTrial::new("Trial1", "Foo");
        assert!(manager.borrow_mut().should_activate("Trial1", "Foo"));
        trial1.group_name(None);

        // Does not match the pref, so it does not activate.
        let trial2 = FakeTrial::new("Trial2", "Foo");
        assert!(!manager.borrow_mut().should_activate("Trial2", "Foo"));

        // Not in the pref, so it does not activate.
        let trial3 = FakeTrial::new("Trial3", "Baz");
        assert!(!manager.borrow_mut().should_activate("Trial3", "Baz"));

        // Monitoring starts, and trials are activated after it, without a crash.
        manager.borrow_mut().start_monitoring();
        trial2.group_name(Some(&observer));
        assert_eq!("Trial1/Foo/Trial2/Foo", fixture.pref());
        trial3.group_name(Some(&observer));
        assert_eq!("Trial1/Foo/Trial2/Foo/Trial3/Baz", fixture.pref());
    }

    #[test]
    fn sequential_managers_do_not_double_notify() {
        let fixture = Fixture::new();
        {
            let manager1 = fixture.manager();
            assert!(!manager1
                .borrow_mut()
                .should_activate("FirstTrial", "GroupA"));
            manager1.borrow_mut().start_monitoring();
        }

        let trial = FakeTrial::new("SecondTrial", "GroupB");
        let manager2 = fixture.manager();
        let observer2 = FieldTrialObserver::new(Rc::downgrade(&manager2));
        assert!(!manager2
            .borrow_mut()
            .should_activate("SecondTrial", "GroupB"));
        manager2.borrow_mut().start_monitoring();

        trial.group_name(Some(&observer2));

        assert_eq!("SecondTrial/GroupB", fixture.pref());
        assert_eq!(
            vec![fixture.hash("SecondTrial")],
            fixture
                .histograms
                .samples("Variations.StickyAfterQuery.Activation")
        );
    }

    /// `TrialActivationOnDifferentThread`. The C++ finalizes the trial on a thread
    /// pool thread. The manager is not `Send`, so the calls are made on this
    /// thread. The observer path is the same.
    #[test]
    fn trial_activation_on_different_thread() {
        let fixture = Fixture::new();
        let manager = fixture.manager();
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));

        let trial = FakeTrial::new("Foo", "Bar");

        // Mark "Foo" as a sticky trial.
        assert!(!manager.borrow_mut().should_activate("Foo", "Bar"));
        manager.borrow_mut().start_monitoring();

        // Activate the trial.
        trial.group_name(Some(&observer));

        // The pref should have been updated with Foo added.
        assert_eq!("Foo/Bar", fixture.pref());
    }

    /// `DestroyConcurrentlyWithTrialActivationOnDifferentThread`. The C++ destroys
    /// the manager on the test thread while another thread is in the notification,
    /// before the manager's observer runs. That order is kept here: the manager is
    /// dropped first, and then the notification runs on this thread. The observer
    /// must do nothing, and must not crash.
    #[test]
    fn destroy_concurrently_with_trial_activation_on_different_thread() {
        let fixture = Fixture::new();
        let trial = FakeTrial::new("Foo", "Bar");
        let manager = fixture.manager();
        let observer = FieldTrialObserver::new(Rc::downgrade(&manager));

        assert!(!manager.borrow_mut().should_activate("Foo", "Bar"));
        manager.borrow_mut().start_monitoring();
        let pref_before = fixture.pref();

        drop(manager);
        trial.group_name(Some(&observer));

        assert_eq!(pref_before, fixture.pref());
    }
}
