// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/usage_tracker.{h,cc}`.
//!
//! The tracker records when each use case of an on-device model was last used,
//! in the local state, and tells its observers when a use case's priority goes
//! up. The C++ reads `Time::Now()` and the feature parameters from globals; here
//! the clock is passed in, and the parameters are read from the feature list of
//! the thread. The sequence check of the C++ is not ported: the tracker is used
//! on one thread.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_optimization_guide_s1::on_device_prefs::localstate::{
    LAST_USAGE_BY_FEATURE, ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};

use crate::features;

/// `kOnDeviceModelUsageTracking`. A two-argument `BASE_FEATURE` takes its name
/// from the constant without the leading `k`.
pub const ON_DEVICE_MODEL_USAGE_TRACKING: Feature = Feature {
    name: "OnDeviceModelUsageTracking",
    enabled_by_default: true,
};

/// `kRecentUsePeriod`: a use case used within this period has the best
/// priority.
pub const RECENT_USE_PERIOD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ON_DEVICE_MODEL_USAGE_TRACKING,
    name: "recent_use_period",
    default: TimeDelta::from_days(1),
};

/// `kRetentionPeriod`: a use case used within this period is retained.
pub const RETENTION_PERIOD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ON_DEVICE_MODEL_USAGE_TRACKING,
    name: "retention_period",
    default: TimeDelta::from_days(45),
};

/// `kTrackingPeriod`: usages older than this are pruned from the prefs.
pub const TRACKING_PERIOD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ON_DEVICE_MODEL_USAGE_TRACKING,
    name: "tracking_period",
    default: TimeDelta::from_days(180),
};

/// The value that marks a use case whose uninstall was requested.
const UNINSTALL_REQUESTED_PREF_VALUE: &str = "uninstall_requested";

/// `UsageTracker::Priority`. The order is the order of the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// The use case has not been used within `RETENTION_PERIOD`.
    Evictable = 0,
    /// The use case was used within `RETENTION_PERIOD`, but not within
    /// `RECENT_USE_PERIOD`. It cannot be passed to `raise_priority` or
    /// `set_priority`.
    Retain = 1,
    BestEffort = 2,
    UserBlocking = 3,
}

/// `UsageTracker::Observer`. The default methods do nothing.
pub trait Observer {
    /// Called when the priority for `use_case_name` increases.
    /// `previous_priority` is the priority before the increase.
    fn on_priority_increase(&self, _use_case_name: &str, _previous_priority: Priority) {}

    /// Called every time `raise_priority` is called with
    /// `Priority::UserBlocking`, after `on_priority_increase` if the priority
    /// rose.
    fn on_user_blocking_usage_requested(&self, _use_case_name: &str) {}
}

/// `WasUsedWithin`: whether `last_use` is within `period` of `now`. A last use
/// in the future counts as well, since the clock can change.
fn was_used_within(now: Time, last_use: Option<Time>, period: TimeDelta) -> bool {
    let Some(last_use) = last_use else {
        return false;
    };
    let time_since_use = now - last_use;
    time_since_use < period && time_since_use > -period
}

/// `optimization_guide::UsageTracker`.
pub struct UsageTracker<'a> {
    local_state: &'a PrefService,
    clock: Rc<dyn Clock>,
    user_blocking_use_cases: RefCell<BTreeSet<String>>,
    observers: ObserverList<dyn Observer>,
}

impl<'a> UsageTracker<'a> {
    /// `UsageTracker(PrefService* local_state)`. Prunes the usages that are
    /// older than the tracking period, when the automatic removal is enabled.
    pub fn new(local_state: &'a PrefService, clock: Rc<dyn Clock>) -> Self {
        let tracker = Self {
            local_state,
            clock,
            user_blocking_use_cases: RefCell::new(BTreeSet::new()),
            observers: ObserverList::default(),
        };
        tracker.prune_old_usage_prefs();
        tracker
    }

    /// `RaisePriority`: records a use of `use_case_name` with `priority`, and
    /// raises the tracked priority if it was lower.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `priority` is below `BestEffort` (the
    /// `DCHECK_GE`).
    pub fn raise_priority(&self, use_case_name: &str, priority: Priority) {
        debug_assert!(priority >= Priority::BestEffort);

        let previous_priority = self.get_priority(use_case_name);
        {
            let mut user_blocking = self.user_blocking_use_cases.borrow_mut();
            if priority == Priority::UserBlocking {
                user_blocking.insert(use_case_name.to_owned());
            } else if previous_priority != Priority::UserBlocking {
                user_blocking.remove(use_case_name);
            }
        }
        self.record_use_case_usage(use_case_name);

        if priority > previous_priority {
            self.observers
                .notify(|observer| observer.on_priority_increase(use_case_name, previous_priority));
        }
        if priority == Priority::UserBlocking {
            self.observers
                .notify(|observer| observer.on_user_blocking_usage_requested(use_case_name));
        }
    }

    /// `GetPriority`: the priority at which `use_case_name` was last used.
    pub fn get_priority(&self, use_case_name: &str) -> Priority {
        let features = features::current();
        if self.was_use_case_used_within(use_case_name, RECENT_USE_PERIOD.get(&features)) {
            if self
                .user_blocking_use_cases
                .borrow()
                .contains(use_case_name)
            {
                return Priority::UserBlocking;
            }
            return Priority::BestEffort;
        }
        if self.was_use_case_used_within(use_case_name, RETENTION_PERIOD.get(&features)) {
            return Priority::Retain;
        }
        Priority::Evictable
    }

    /// `HasUseCaseUsage`: whether `use_case_name` has a usage time in the prefs.
    pub fn has_use_case_usage(&self, use_case_name: &str) -> bool {
        self.get_last_use_time(use_case_name).is_some()
    }

    /// `IsUninstallRequested`: whether `use_case_name` has an uninstall request
    /// that is not yet followed by a use.
    pub fn is_uninstall_requested(&self, use_case_name: &str) -> bool {
        let dict = self.local_state.get_dict(LAST_USAGE_BY_FEATURE);
        dict.get(use_case_name).and_then(Value::as_str) == Some(UNINSTALL_REQUESTED_PREF_VALUE)
    }

    /// `RequestUninstall`: clears the usage of `use_case_name`, and records an
    /// uninstall request.
    pub fn request_uninstall(&self, use_case_name: &str) {
        self.user_blocking_use_cases
            .borrow_mut()
            .remove(use_case_name);
        let mut update = ScopedDictPrefUpdate::new(self.local_state, LAST_USAGE_BY_FEATURE);
        update.get(|dict| {
            dict.insert(
                use_case_name.to_owned(),
                Value::String(UNINSTALL_REQUESTED_PREF_VALUE.to_owned()),
            );
        });
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `SetPriority`. Setting `Priority::Evictable` clears the priority and
    /// requests the uninstall. Only `BestEffort` and `UserBlocking` are set
    /// directly; a use case moves to `Retain` by itself.
    pub fn set_priority(&self, use_case_name: &str, priority: Priority) {
        if priority == Priority::Evictable {
            self.request_uninstall(use_case_name);
            return;
        }
        self.raise_priority(use_case_name, priority);
        if priority != Priority::UserBlocking {
            self.user_blocking_use_cases
                .borrow_mut()
                .remove(use_case_name);
        }
    }

    /// `ClearAllUseCaseUsages`: clears the usages in memory and in the prefs,
    /// and marks the use cases that had one for uninstall.
    pub fn clear_all_use_case_usages(&self) {
        self.user_blocking_use_cases.borrow_mut().clear();
        let mut update = ScopedDictPrefUpdate::new(self.local_state, LAST_USAGE_BY_FEATURE);
        update.get(|dict| {
            let keys: Vec<String> = dict.keys().cloned().collect();
            for key in keys {
                dict.insert(
                    key,
                    Value::String(UNINSTALL_REQUESTED_PREF_VALUE.to_owned()),
                );
            }
        });
    }

    /// `WasUseCaseUsedWithin`: whether `use_case_name` was last used within
    /// `period`.
    fn was_use_case_used_within(&self, use_case_name: &str, period: TimeDelta) -> bool {
        was_used_within(
            self.clock.now(),
            self.get_last_use_time(use_case_name),
            period,
        )
    }

    /// `PruneOldUsagePrefs`: removes the usages older than the tracking period.
    /// Uninstall requests are kept.
    fn prune_old_usage_prefs(&self) {
        if !self
            .local_state
            .get_boolean(ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED)
        {
            return;
        }
        let features = features::current();
        let tracking_period = TRACKING_PERIOD.get(&features);
        let now = self.clock.now();
        let mut update = ScopedDictPrefUpdate::new(self.local_state, LAST_USAGE_BY_FEATURE);
        update.get(|dict| {
            let keys_to_prune: Vec<String> = dict
                .iter()
                .filter(|(_, value)| value.as_str() != Some(UNINSTALL_REQUESTED_PREF_VALUE))
                .filter(|(_, value)| !was_used_within(now, value_to_time(value), tracking_period))
                .map(|(key, _)| key.clone())
                .collect();
            for key in keys_to_prune {
                dict.remove(&key);
            }
        });
    }

    /// `RecordUseCaseUsage`: stores the current time as the last use.
    fn record_use_case_usage(&self, use_case_name: &str) {
        let now = self.clock.now();
        let mut update = ScopedDictPrefUpdate::new(self.local_state, LAST_USAGE_BY_FEATURE);
        update.get(|dict| {
            dict.insert(use_case_name.to_owned(), time_to_value(now));
        });
    }

    /// `GetLastUseTime`: the last use of `use_case_name` in the prefs, if any.
    fn get_last_use_time(&self, use_case_name: &str) -> Option<Time> {
        let dict: Dict = self.local_state.get_dict(LAST_USAGE_BY_FEATURE);
        dict.get(use_case_name).and_then(value_to_time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::time::TestClock;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;

    use crate::features::ScopedFeatureList;

    /// An in-memory user pref store, always loaded. It is the store of the
    /// `TestingPrefServiceSimple` of the C++ tests.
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

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The local state with the two prefs that the tracker reads. The C++
    /// `RegisterLocalStatePrefs` registers them too, with these defaults.
    fn make_local_state() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            LAST_USAGE_BY_FEATURE,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED,
            Value::Bool(true),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// Records the calls of an observer.
    #[derive(Default)]
    struct RecordingObserver {
        increases: RefCell<Vec<(String, Priority)>>,
        user_blocking: RefCell<Vec<String>>,
    }

    impl Observer for RecordingObserver {
        fn on_priority_increase(&self, use_case_name: &str, previous_priority: Priority) {
            self.increases
                .borrow_mut()
                .push((use_case_name.to_owned(), previous_priority));
        }

        fn on_user_blocking_usage_requested(&self, use_case_name: &str) {
            self.user_blocking
                .borrow_mut()
                .push(use_case_name.to_owned());
        }
    }

    /// A tracker on `state` and `clock`. The tracker and the test share the
    /// same prefs and the same clock, so a new tracker models a restart.
    fn tracker_on<'a>(state: &'a PrefService, clock: &TestClock) -> UsageTracker<'a> {
        UsageTracker::new(state, Rc::new(clock.clone()))
    }

    #[test]
    fn get_priority_user_blocking() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        assert_eq!(tracker.get_priority("test_use_case"), Priority::Evictable);

        tracker.raise_priority("test_use_case", Priority::UserBlocking);

        assert_eq!(
            tracker.get_priority("test_use_case"),
            Priority::UserBlocking
        );
    }

    #[test]
    fn get_priority_best_effort() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        assert_eq!(tracker.get_priority("test_use_case"), Priority::Evictable);

        tracker.raise_priority("test_use_case", Priority::BestEffort);

        assert_eq!(tracker.get_priority("test_use_case"), Priority::BestEffort);
    }

    #[test]
    fn raise_priority_does_not_lower_priority() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("test_use_case", Priority::UserBlocking);
        assert_eq!(
            tracker.get_priority("test_use_case"),
            Priority::UserBlocking
        );

        tracker.raise_priority("test_use_case", Priority::BestEffort);
        assert_eq!(
            tracker.get_priority("test_use_case"),
            Priority::UserBlocking
        );
    }

    #[test]
    fn persistence_across_restart() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("user_blocking_use_case", Priority::UserBlocking);
        tracker.raise_priority("best_effort_use_case", Priority::BestEffort);

        assert_eq!(
            tracker.get_priority("user_blocking_use_case"),
            Priority::UserBlocking
        );
        assert_eq!(
            tracker.get_priority("best_effort_use_case"),
            Priority::BestEffort
        );

        // A browser restart: a new tracker on the same prefs. The in-memory
        // user blocking state is gone; only the best effort priority persists.
        let tracker = tracker_on(&state, &clock);
        assert_eq!(
            tracker.get_priority("user_blocking_use_case"),
            Priority::BestEffort
        );
        assert_eq!(
            tracker.get_priority("best_effort_use_case"),
            Priority::BestEffort
        );

        // Raising the priority back to user blocking upgrades it.
        tracker.raise_priority("user_blocking_use_case", Priority::UserBlocking);
        assert_eq!(
            tracker.get_priority("user_blocking_use_case"),
            Priority::UserBlocking
        );
    }

    #[test]
    fn set_priority() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.set_priority("test_use_case", Priority::UserBlocking);
        assert_eq!(
            tracker.get_priority("test_use_case"),
            Priority::UserBlocking
        );

        tracker.set_priority("test_use_case", Priority::Evictable);
        assert_eq!(tracker.get_priority("test_use_case"), Priority::Evictable);
        assert!(tracker.is_uninstall_requested("test_use_case"));
    }

    #[test]
    fn set_priority_best_effort() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.set_priority("test_use_case", Priority::BestEffort);
        assert_eq!(tracker.get_priority("test_use_case"), Priority::BestEffort);
    }

    #[test]
    fn observer_notified() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        let observer = Rc::new(RecordingObserver::default());
        let dyn_observer: Rc<dyn Observer> = observer.clone();
        tracker.add_observer(&dyn_observer);

        tracker.raise_priority("test_use_case", Priority::BestEffort);
        assert_eq!(
            *observer.increases.borrow(),
            vec![("test_use_case".to_owned(), Priority::Evictable)]
        );
        assert!(observer.user_blocking.borrow().is_empty());

        tracker.raise_priority("test_use_case", Priority::UserBlocking);
        assert_eq!(observer.increases.borrow().len(), 2);
        assert_eq!(
            observer.increases.borrow()[1],
            ("test_use_case".to_owned(), Priority::BestEffort)
        );
        assert_eq!(
            *observer.user_blocking.borrow(),
            vec!["test_use_case".to_owned()]
        );

        // A second `UserBlocking` does not raise the priority, but still
        // notifies the user blocking request.
        tracker.raise_priority("test_use_case", Priority::UserBlocking);
        assert_eq!(observer.increases.borrow().len(), 2);
        assert_eq!(observer.user_blocking.borrow().len(), 2);

        // A lower priority notifies neither.
        tracker.raise_priority("test_use_case", Priority::BestEffort);
        assert_eq!(observer.increases.borrow().len(), 2);
        assert_eq!(observer.user_blocking.borrow().len(), 2);

        tracker.remove_observer(&dyn_observer);
    }

    #[test]
    fn clear_all_use_case_usages() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("use_case_1", Priority::UserBlocking);
        tracker.raise_priority("use_case_2", Priority::BestEffort);

        assert_eq!(tracker.get_priority("use_case_1"), Priority::UserBlocking);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::BestEffort);
        assert!(tracker.has_use_case_usage("use_case_1"));
        assert!(!tracker.is_uninstall_requested("use_case_1"));

        tracker.clear_all_use_case_usages();

        assert_eq!(tracker.get_priority("use_case_1"), Priority::Evictable);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::Evictable);
        assert!(!tracker.has_use_case_usage("use_case_1"));
        assert!(!tracker.has_use_case_usage("use_case_2"));
        assert!(tracker.is_uninstall_requested("use_case_1"));
        assert!(tracker.is_uninstall_requested("use_case_2"));
        assert!(!tracker.is_uninstall_requested("never_used"));
    }

    #[test]
    fn request_uninstall_and_re_use() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        assert!(!tracker.has_use_case_usage("test_use_case"));
        assert!(!tracker.is_uninstall_requested("test_use_case"));

        tracker.raise_priority("test_use_case", Priority::UserBlocking);
        assert!(tracker.has_use_case_usage("test_use_case"));
        assert!(!tracker.is_uninstall_requested("test_use_case"));

        tracker.request_uninstall("test_use_case");
        assert_eq!(tracker.get_priority("test_use_case"), Priority::Evictable);
        assert!(!tracker.has_use_case_usage("test_use_case"));
        assert!(tracker.is_uninstall_requested("test_use_case"));

        // The uninstall request persists across restarts and is not pruned
        // after 180 days.
        clock.advance(TimeDelta::from_days(181));
        let tracker = tracker_on(&state, &clock);
        assert!(!tracker.has_use_case_usage("test_use_case"));
        assert!(tracker.is_uninstall_requested("test_use_case"));

        // Raising the priority again clears the request and records a use.
        tracker.raise_priority("test_use_case", Priority::BestEffort);
        assert_eq!(tracker.get_priority("test_use_case"), Priority::BestEffort);
        assert!(tracker.has_use_case_usage("test_use_case"));
        assert!(!tracker.is_uninstall_requested("test_use_case"));
    }

    #[test]
    fn retention_period_priority_retain() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("use_case_1", Priority::UserBlocking);
        tracker.raise_priority("use_case_2", Priority::BestEffort);

        clock.advance(TimeDelta::from_hours(23));
        assert_eq!(tracker.get_priority("use_case_1"), Priority::UserBlocking);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::BestEffort);

        // After 25 hours, which is past the one day of recent use and within
        // the 45 days of retention, the priorities become `Retain`.
        clock.advance(TimeDelta::from_hours(2));
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Retain);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::Retain);

        // Across a restart, the prefs keep the priority at `Retain`.
        let tracker = tracker_on(&state, &clock);
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Retain);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::Retain);

        // Raising from `Retain` to `BestEffort` notifies the observer with the
        // previous priority `Retain`, and does not bring back the stale user
        // blocking priority.
        let observer = Rc::new(RecordingObserver::default());
        let dyn_observer: Rc<dyn Observer> = observer.clone();
        tracker.add_observer(&dyn_observer);
        tracker.raise_priority("use_case_1", Priority::BestEffort);
        assert_eq!(
            *observer.increases.borrow(),
            vec![("use_case_1".to_owned(), Priority::Retain)]
        );
        assert_eq!(tracker.get_priority("use_case_1"), Priority::BestEffort);
        tracker.remove_observer(&dyn_observer);
    }

    #[test]
    fn pref_pruning_after_tracking_period() {
        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("use_case_1", Priority::BestEffort);
        clock.advance(TimeDelta::from_days(15));
        tracker.raise_priority("use_case_2", Priority::BestEffort);

        // use_case_1 is 46 days old (past the 45 days of retention, within the
        // 180 days of tracking); use_case_2 is 31 days old.
        clock.advance(TimeDelta::from_days(31));
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Evictable);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::Retain);

        // A restart at 46 days keeps the prefs, which are within the tracking
        // period.
        let tracker = tracker_on(&state, &clock);
        {
            let dict = state.get_dict(LAST_USAGE_BY_FEATURE);
            assert!(dict.contains_key("use_case_1"));
            assert!(dict.contains_key("use_case_2"));
        }
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Evictable);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::Retain);

        // At 181 days, use_case_1 is past the tracking period. use_case_2 is
        // 166 days old and is kept.
        clock.advance(TimeDelta::from_days(135));
        let tracker = tracker_on(&state, &clock);
        {
            let dict = state.get_dict(LAST_USAGE_BY_FEATURE);
            assert!(!dict.contains_key("use_case_1"));
            assert!(dict.contains_key("use_case_2"));
        }
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Evictable);
        assert_eq!(tracker.get_priority("use_case_2"), Priority::Evictable);
    }

    #[test]
    fn pref_pruning_skipped_when_auto_remove_disabled() {
        let state = make_local_state();
        state.set_boolean(ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED, false);
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("use_case_1", Priority::BestEffort);

        clock.advance(TimeDelta::from_days(181));
        let tracker = tracker_on(&state, &clock);

        assert!(tracker.has_use_case_usage("use_case_1"));
    }

    #[test]
    fn custom_feature_params() {
        let features = ScopedFeatureList::new();
        features.init_with_features_and_parameters(
            &[(
                &ON_DEVICE_MODEL_USAGE_TRACKING,
                &[
                    ("recent_use_period", "10d"),
                    ("retention_period", "20d"),
                    ("tracking_period", "30d"),
                ],
            )],
            &[],
        );

        let state = make_local_state();
        let clock = TestClock::default();
        let tracker = tracker_on(&state, &clock);
        tracker.raise_priority("use_case_1", Priority::BestEffort);
        assert_eq!(tracker.get_priority("use_case_1"), Priority::BestEffort);

        clock.advance(TimeDelta::from_days(11));
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Retain);

        clock.advance(TimeDelta::from_days(10));
        assert_eq!(tracker.get_priority("use_case_1"), Priority::Evictable);

        let _tracker = tracker_on(&state, &clock);
        assert!(state
            .get_dict(LAST_USAGE_BY_FEATURE)
            .contains_key("use_case_1"));

        clock.advance(TimeDelta::from_days(10));
        let _tracker = tracker_on(&state, &clock);
        assert!(!state
            .get_dict(LAST_USAGE_BY_FEATURE)
            .contains_key("use_case_1"));
    }
}
