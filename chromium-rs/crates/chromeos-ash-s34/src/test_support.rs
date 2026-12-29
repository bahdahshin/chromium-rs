// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes that several test modules of this crate use. Compiled only for tests.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use chromeos_ash_s16::multidevice_setup_client::{
    generate_default_feature_states_map, generate_default_host_status_with_device,
    FeatureStatesMap, HostStatusWithDevice, MultiDeviceSetupClient, MultiDeviceSetupClientBase,
};
use chromeos_ash_s21::feature_status_provider::{FeatureStatusProvider, FeatureStatusProviderBase};
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRefList;
use chromeos_ash_s8::phonehub::feature_status::FeatureStatus;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    EventTypeForDebugging, Feature, FeatureState,
};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

type BoolCallback = Box<dyn FnOnce(bool)>;

/// A call to `SetFeatureEnabledState` that has not been answered yet.
struct PendingSetFeatureEnabledState {
    feature: Feature,
    enabled: bool,
    auth_token: Option<String>,
    callback: Box<dyn FnOnce(bool)>,
}

/// `FakeMultiDeviceSetupClient`. The trait returns the feature states by reference,
/// which a `RefCell` cannot lend, so each change stores a new map, which is leaked.
/// The tests change the state only a few times.
pub(crate) struct FakeMultiDeviceSetupClient {
    base: MultiDeviceSetupClientBase,
    feature_states: Cell<&'static FeatureStatesMap>,
    host_status: HostStatusWithDevice,
    set_feature_enabled_state_calls: RefCell<VecDeque<PendingSetFeatureEnabledState>>,
    pending_callbacks: RefCell<Vec<BoolCallback>>,
}

impl FakeMultiDeviceSetupClient {
    /// Every feature starts in `kUnavailableNoVerifiedHost_ClientNotReady`, as the
    /// C++ fake does.
    pub(crate) fn new() -> Self {
        let states: &'static FeatureStatesMap =
            Box::leak(Box::new(generate_default_feature_states_map(
                FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
            )));
        Self {
            base: MultiDeviceSetupClientBase::default(),
            feature_states: Cell::new(states),
            host_status: generate_default_host_status_with_device(),
            set_feature_enabled_state_calls: RefCell::new(VecDeque::new()),
            pending_callbacks: RefCell::new(Vec::new()),
        }
    }

    /// `SetFeatureState`: notifies the observers only when the state changes.
    pub(crate) fn set_feature_state(&self, feature: Feature, feature_state: FeatureState) {
        let current = self.feature_states.get();
        if current.get(&feature) == Some(&feature_state) {
            return;
        }
        let mut updated = current.clone();
        updated.insert(feature, feature_state);
        let updated: &'static FeatureStatesMap = Box::leak(Box::new(updated));
        self.feature_states.set(updated);
        self.notify_feature_state_changed(updated);
    }

    /// `InvokePendingSetFeatureEnabledStateCallback`: answers the oldest call of
    /// `SetFeatureEnabledState`, which must have these arguments.
    ///
    /// # Panics
    ///
    /// Panics when there is no such call, or when the arguments differ.
    pub(crate) fn invoke_pending_set_feature_enabled_state_callback(
        &self,
        expected_feature: Feature,
        expected_enabled: bool,
        expected_auth_token: Option<&str>,
        success: bool,
    ) {
        let pending = self
            .set_feature_enabled_state_calls
            .borrow_mut()
            .pop_front()
            .expect("a pending SetFeatureEnabledState call");
        assert_eq!(expected_feature, pending.feature);
        assert_eq!(expected_enabled, pending.enabled);
        assert_eq!(expected_auth_token, pending.auth_token.as_deref());
        (pending.callback)(success);
    }
}

impl MultiDeviceSetupClient for FakeMultiDeviceSetupClient {
    fn base(&self) -> &MultiDeviceSetupClientBase {
        &self.base
    }

    fn get_eligible_host_devices(&self, callback: Box<dyn FnOnce(&RemoteDeviceRefList)>) {
        callback(&RemoteDeviceRefList::new());
    }

    fn set_host_device(&self, _: &str, _: &str, callback: Box<dyn FnOnce(bool)>) {
        self.pending_callbacks.borrow_mut().push(callback);
    }

    fn remove_host_device(&self) {}

    fn get_host_status(&self) -> &HostStatusWithDevice {
        &self.host_status
    }

    fn set_feature_enabled_state(
        &self,
        feature: Feature,
        enabled: bool,
        auth_token: Option<&str>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.set_feature_enabled_state_calls.borrow_mut().push_back(
            PendingSetFeatureEnabledState {
                feature,
                enabled,
                auth_token: auth_token.map(str::to_owned),
                callback,
            },
        );
    }

    fn get_feature_states(&self) -> &FeatureStatesMap {
        self.feature_states.get()
    }

    fn retry_set_host_now(&self, callback: Box<dyn FnOnce(bool)>) {
        self.pending_callbacks.borrow_mut().push(callback);
    }

    fn trigger_event_for_debugging(
        &self,
        _: EventTypeForDebugging,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.pending_callbacks.borrow_mut().push(callback);
    }

    fn set_quick_start_phone_instance_id(&self, _: &str) {}
}

/// `FakeFeatureStatusProvider`. Notifies the observers when the status changes.
pub(crate) struct FakeFeatureStatusProvider {
    base: FeatureStatusProviderBase,
    status: Cell<FeatureStatus>,
}

impl FakeFeatureStatusProvider {
    pub(crate) fn new(status: FeatureStatus) -> Self {
        Self {
            base: FeatureStatusProviderBase::default(),
            status: Cell::new(status),
        }
    }

    pub(crate) fn set_status(&self, status: FeatureStatus) {
        if self.status.get() == status {
            return;
        }
        self.status.set(status);
        self.notify_status_changed();
    }
}

impl FeatureStatusProvider for FakeFeatureStatusProvider {
    fn base(&self) -> &FeatureStatusProviderBase {
        &self.base
    }

    fn get_status(&self) -> FeatureStatus {
        self.status.get()
    }
}

/// An in-memory user pref store.
#[derive(Default)]
pub(crate) struct MemoryPrefStore {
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

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A service with the registry `registry` and an in-memory user store.
pub(crate) fn make_pref_service(registry: Rc<PrefRegistry>) -> Rc<PrefService> {
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}
