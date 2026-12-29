// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/tracing/common/background_tracing_state_manager.{h,cc}`.
//!
//! The C++ singleton is a raw global pointer. Here the instance is an
//! `Rc<RefCell<_>>` that is registered in a thread-local `Weak`, and
//! [`BackgroundTracingStateManager::get_instance`] upgrades it. The instance is
//! bound to its thread, as the C++ sequence checker requires.
//!
//! The C++ `raw_ptr<PrefService>` does not own the service. Here it is a `Weak`,
//! so a dropped service is not saved to, where the C++ would use a dangling
//! pointer.
//!
//! The C++ `RegisterPrefs` is in `pref_names.cc`, which is in no slice, so it is
//! not ported. The preference name is copied from that file.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s2::pref_service::PrefService;

/// The preference of the session state. From `pref_names.cc`:
/// `kBackgroundTracingSessionState`.
pub const BACKGROUND_TRACING_SESSION_STATE: &str = "background_tracing.session_state";

/// The key of the enabled scenarios in the session state (`kTracingEnabledScenariosKey`).
const TRACING_ENABLED_SCENARIOS_KEY: &str = "enabled_scenarios";

/// The key of the privacy filter in the session state (`kTracingPrivacyFilterKey`).
const TRACING_PRIVACY_FILTER_KEY: &str = "privacy_filter";

thread_local! {
    /// `g_background_tracing_state_manager`: the instance of this thread.
    static INSTANCE: RefCell<Weak<RefCell<BackgroundTracingStateManager>>> =
        const { RefCell::new(Weak::new()) };
}

/// `tracing::BackgroundTracingStateManager`: saves the tracing preferences that
/// the user controls, and keeps them in memory.
#[derive(Debug)]
pub struct BackgroundTracingStateManager {
    /// `local_state_`. `None` in test environments or embedders without a
    /// `PrefService`: the state is then kept in memory only.
    local_state: Option<Weak<PrefService>>,
    enabled_scenarios: Vec<String>,
    privacy_filter_enabled: bool,
}

impl BackgroundTracingStateManager {
    /// The C++ private constructor: sets the state from `local_state` and
    /// does not register the instance.
    fn new(local_state: Option<&Rc<PrefService>>) -> Self {
        let mut manager = Self {
            local_state: local_state.map(Rc::downgrade),
            enabled_scenarios: Vec::new(),
            privacy_filter_enabled: false,
        };
        manager.initialize();
        manager
    }

    /// `CreateInstance`: creates the instance and makes it the one of this
    /// thread. `local_state` may be `None`. The C++ destructor clears the global
    /// pointer; here the `Weak` in the thread-local stops upgrading when the
    /// last `Rc` is dropped, which has the same effect.
    ///
    /// # Panics
    ///
    /// Debug builds panic if another instance of this thread is still alive,
    /// as the C++ `DCHECK_EQ(g_..., nullptr)` does.
    pub fn create_instance(local_state: Option<&Rc<PrefService>>) -> Rc<RefCell<Self>> {
        debug_assert!(
            INSTANCE.with(|instance| instance.borrow().upgrade().is_none()),
            "a BackgroundTracingStateManager already exists"
        );
        let manager = Rc::new(RefCell::new(Self::new(local_state)));
        INSTANCE.with(|instance| *instance.borrow_mut() = Rc::downgrade(&manager));
        manager
    }

    /// `GetInstance`: the instance of this thread.
    ///
    /// # Panics
    ///
    /// Panics if there is no instance on this thread, as the C++
    /// `CHECK_NE(nullptr, ...)` does.
    pub fn get_instance() -> Rc<RefCell<Self>> {
        INSTANCE
            .with(|instance| instance.borrow().upgrade())
            .expect("CHECK_NE(nullptr, g_background_tracing_state_manager) failed")
    }

    /// `UpdateEnabledScenarios`: saves the enabled scenarios. Each is the hash
    /// that identifies a scenario config.
    pub fn update_enabled_scenarios(&mut self, enabled_scenarios: Vec<String>) {
        self.enabled_scenarios = enabled_scenarios;
        self.save_state();
    }

    /// `UpdatePrivacyFilter`: saves whether the privacy filter is enabled.
    pub fn update_privacy_filter(&mut self, enabled: bool) {
        self.privacy_filter_enabled = enabled;
        self.save_state();
    }

    /// `enabled_scenarios()`.
    pub fn enabled_scenarios(&self) -> &[String] {
        &self.enabled_scenarios
    }

    /// `privacy_filter_enabled()`.
    pub fn privacy_filter_enabled(&self) -> bool {
        self.privacy_filter_enabled
    }

    /// `ResetForTesting`: clears the state, then loads it again from the
    /// preferences. It does not save.
    pub fn reset_for_testing(&mut self) {
        self.enabled_scenarios = Vec::new();
        self.privacy_filter_enabled = false;
        self.initialize();
    }

    /// `Initialize`: loads the state from the session state preference.
    fn initialize(&mut self) {
        let Some(local_state) = self.local_state.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let dict = local_state.get_dict(BACKGROUND_TRACING_SESSION_STATE);

        if let Some(Value::List(scenarios)) = dict.get(TRACING_ENABLED_SCENARIOS_KEY) {
            for item in scenarios {
                if let Value::String(scenario_hash) = item {
                    self.enabled_scenarios.push(scenario_hash.clone());
                }
            }
        }

        if let Some(Value::Bool(privacy_filter_enabled)) = dict.get(TRACING_PRIVACY_FILTER_KEY) {
            self.privacy_filter_enabled = *privacy_filter_enabled;
        }
    }

    /// `SaveState`: writes the state to the session state preference.
    fn save_state(&self) {
        let Some(local_state) = self.local_state.as_ref().and_then(Weak::upgrade) else {
            return;
        };

        let mut dict = Dict::new();
        if !self.enabled_scenarios.is_empty() {
            let scenarios: List = self
                .enabled_scenarios
                .iter()
                .map(|scenario_name| Value::String(scenario_name.clone()))
                .collect();
            dict.insert(
                TRACING_ENABLED_SCENARIOS_KEY.to_string(),
                Value::List(scenarios),
            );
        }
        dict.insert(
            TRACING_PRIVACY_FILTER_KEY.to_string(),
            Value::Bool(self.privacy_filter_enabled),
        );
        local_state.set_dict(BACKGROUND_TRACING_SESSION_STATE, dict);
        // `CommitPendingWrite()` with no callbacks posts nothing to the queue.
        local_state.commit_pending_write(None, None, &TaskQueue::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    use chromium_base::observers::ObserverList;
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

    /// A user pref store that keeps its values in memory, and is always loaded.
    /// It is the store of `components-prefs-s2`'s test support, which is
    /// compiled only for that crate's own tests.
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

    /// `SetUp`: a service with the session state preference, and an empty
    /// state. The instance is created with the service as its local state.
    fn setup() -> (Rc<PrefService>, Rc<RefCell<BackgroundTracingStateManager>>) {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            BACKGROUND_TRACING_SESSION_STATE,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let store = Rc::new(MemoryPrefStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store as Rc<dyn PersistentPrefStore>));
        let service = factory.create(registry);
        let manager = BackgroundTracingStateManager::create_instance(Some(&service));
        (service, manager)
    }

    fn session_state(service: &PrefService) -> Dict {
        service.get_dict(BACKGROUND_TRACING_SESSION_STATE)
    }

    fn list_of(items: &[&str]) -> Value {
        Value::List(
            items
                .iter()
                .map(|item| Value::String(item.to_string()))
                .collect(),
        )
    }

    #[test]
    fn initialize_empty_prefs() {
        let (service, _manager) = setup();
        assert_eq!(session_state(&service), Dict::new());
    }

    #[test]
    fn enable_privacy_filter() {
        let (service, _manager) = setup();
        assert!(!BackgroundTracingStateManager::get_instance()
            .borrow()
            .privacy_filter_enabled());
        BackgroundTracingStateManager::get_instance()
            .borrow_mut()
            .update_privacy_filter(true);
        let expected = Dict::from([("privacy_filter".to_string(), Value::Bool(true))]);
        assert_eq!(session_state(&service), expected);
        assert!(BackgroundTracingStateManager::get_instance()
            .borrow()
            .privacy_filter_enabled());
    }

    #[test]
    fn privacy_filter_enabled() {
        let (service, manager) = setup();
        let stored = Dict::from([("privacy_filter".to_string(), Value::Bool(true))]);
        service.set_dict(BACKGROUND_TRACING_SESSION_STATE, stored);
        // ResetStateManager: destroy the instance, then create it again.
        drop(manager);
        let _manager = BackgroundTracingStateManager::create_instance(Some(&service));
        let expected = Dict::from([("privacy_filter".to_string(), Value::Bool(true))]);
        assert_eq!(session_state(&service), expected);
        assert!(BackgroundTracingStateManager::get_instance()
            .borrow()
            .privacy_filter_enabled());
    }

    #[test]
    fn load_enabled_scenarios() {
        let (service, manager) = setup();
        let stored = Dict::from([("enabled_scenarios".to_string(), list_of(&["1", "3"]))]);
        service.set_dict(BACKGROUND_TRACING_SESSION_STATE, stored);
        drop(manager);
        let _manager = BackgroundTracingStateManager::create_instance(Some(&service));
        let expected = Dict::from([("enabled_scenarios".to_string(), list_of(&["1", "3"]))]);
        assert_eq!(session_state(&service), expected);
        assert_eq!(
            BackgroundTracingStateManager::get_instance()
                .borrow()
                .enabled_scenarios(),
            &["1".to_string(), "3".to_string()]
        );
    }

    #[test]
    fn update_enabled_scenarios() {
        let (service, _manager) = setup();
        BackgroundTracingStateManager::get_instance()
            .borrow_mut()
            .update_enabled_scenarios(vec!["1".to_string(), "3".to_string()]);
        let expected = Dict::from([
            ("enabled_scenarios".to_string(), list_of(&["1", "3"])),
            ("privacy_filter".to_string(), Value::Bool(false)),
        ]);
        assert_eq!(session_state(&service), expected);
        assert_eq!(
            BackgroundTracingStateManager::get_instance()
                .borrow()
                .enabled_scenarios(),
            &["1".to_string(), "3".to_string()]
        );
    }

    #[test]
    fn without_local_state_the_state_is_kept_in_memory() {
        let manager = BackgroundTracingStateManager::create_instance(None);
        manager.borrow_mut().update_privacy_filter(true);
        assert!(manager.borrow().privacy_filter_enabled());
        manager.borrow_mut().reset_for_testing();
        assert!(!manager.borrow().privacy_filter_enabled());
    }
}
