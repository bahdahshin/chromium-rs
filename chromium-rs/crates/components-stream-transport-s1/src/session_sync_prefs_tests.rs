// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `session_sync_prefs.rs`, from
//! `components/sync_sessions/session_sync_prefs_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_sync_s1::base::features::DEVICE_TAB_VISIBILITY_SETTINGS;

use crate::session_sync_prefs::{SessionSyncPrefs, SessionVisibility};

const SESSION_TAG_1: &str = "foreign1";
const SESSION_TAG_2: &str = "foreign2";

/// An in-memory user store, as the C++ `TestingPrefServiceSimple` has. The
/// helpers of `components-prefs-s2` are not public, so it is copied here.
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
        _task_queue: &TaskQueue,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A profile pref service with the session sync preferences registered, as
/// `RegisterProfilePrefs` does, and an in-memory user store.
fn make_pref_service() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        "sync.local_data_out_of_sync",
        Value::Bool(false),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        "sync.device_tab_visibility_hidden_sessions",
        Value::Dict(Dict::new()),
        0,
        RegisteredPrefType::Other,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// A counter that the subscriptions of the tests increment.
fn counter() -> (Rc<Cell<usize>>, impl Fn() + 'static) {
    let count = Rc::new(Cell::new(0usize));
    let for_callback = Rc::clone(&count);
    (count, move || for_callback.set(for_callback.get() + 1))
}

#[test]
fn register_profile_prefs_registers_both_prefs() {
    let registry = PrefRegistrySimple::new();
    SessionSyncPrefs::register_profile_prefs(&registry);
    assert_eq!(
        registry
            .registry()
            .get_registered_pref_type("sync.local_data_out_of_sync"),
        Some(RegisteredPrefType::Other)
    );
    assert_eq!(
        registry
            .registry()
            .get_registered_pref_type("sync.device_tab_visibility_hidden_sessions"),
        Some(RegisteredPrefType::Other)
    );
}

#[test]
fn local_data_out_of_sync_round_trips() {
    let prefs = SessionSyncPrefs::new(make_pref_service());
    assert!(!prefs.get_local_data_out_of_sync());
    prefs.set_local_data_out_of_sync(true);
    assert!(prefs.get_local_data_out_of_sync());
    prefs.set_local_data_out_of_sync(false);
    assert!(!prefs.get_local_data_out_of_sync());
}

// Verifies that `SetSessionVisibility()` updates the session's visibility in
// `SessionSyncPrefs` and notifies subscribers only when the visibility state
// changes.
#[test]
fn should_set_session_visibility_and_notify_subscribers() {
    let prefs = SessionSyncPrefs::new(make_pref_service());
    let (notifications, cb) = counter();
    let _subscription = prefs.subscribe_to_session_visibility_changed(cb);

    assert_eq!(
        prefs.get_session_visibility(SESSION_TAG_1),
        SessionVisibility::Visible
    );

    // Hiding a visible session updates the preference and notifies subscribers.
    prefs.set_session_visibility(SESSION_TAG_1, SessionVisibility::Hidden);
    assert_eq!(
        prefs.get_session_visibility(SESSION_TAG_1),
        SessionVisibility::Hidden
    );
    assert_eq!(notifications.get(), 1);

    // Setting the same visibility state is a no-op and does not fire a
    // redundant notification.
    prefs.set_session_visibility(SESSION_TAG_1, SessionVisibility::Hidden);
    assert_eq!(notifications.get(), 1);

    // Unhiding a hidden session restores default visibility and notifies
    // subscribers.
    prefs.set_session_visibility(SESSION_TAG_1, SessionVisibility::Visible);
    assert_eq!(
        prefs.get_session_visibility(SESSION_TAG_1),
        SessionVisibility::Visible
    );
    assert_eq!(notifications.get(), 2);
}

#[test]
fn stateless_get_session_visibility_reads_the_service() {
    let pref_service = make_pref_service();
    let prefs = SessionSyncPrefs::new(Rc::clone(&pref_service));
    prefs.set_session_visibility(SESSION_TAG_1, SessionVisibility::Hidden);
    assert_eq!(
        SessionSyncPrefs::get_session_visibility_from_service(&pref_service, SESSION_TAG_1),
        SessionVisibility::Hidden
    );
    assert_eq!(
        SessionSyncPrefs::get_session_visibility_from_service(&pref_service, SESSION_TAG_2),
        SessionVisibility::Visible
    );
}

#[test]
fn dropped_subscription_is_not_notified() {
    let prefs = SessionSyncPrefs::new(make_pref_service());
    let (notifications, cb) = counter();
    let subscription = prefs.subscribe_to_session_visibility_changed(cb);
    drop(subscription);

    prefs.set_session_visibility(SESSION_TAG_1, SessionVisibility::Hidden);
    assert_eq!(notifications.get(), 0);
}

// Verifies that `GarbageCollectUnknownHiddenSessions()` prunes hidden session
// tags that are not in the tracked set while preserving tracked hidden
// sessions, without firing `SubscribeToSessionVisibilityChanged()`
// notifications.
#[test]
fn garbage_collect_unknown_hidden_sessions_should_not_notify_subscribers() {
    let prefs = SessionSyncPrefs::new(make_pref_service());
    prefs.set_session_visibility(SESSION_TAG_1, SessionVisibility::Hidden);
    prefs.set_session_visibility(SESSION_TAG_2, SessionVisibility::Hidden);

    let (notifications, cb) = counter();
    let _subscription = prefs.subscribe_to_session_visibility_changed(cb);
    // The subscription records the notifications of the two sets above too, so
    // count from here.
    let before = notifications.get();

    prefs.garbage_collect_unknown_hidden_sessions(&BTreeSet::from([SESSION_TAG_1.to_owned()]));

    assert_eq!(notifications.get(), before);
    assert_eq!(
        prefs.get_session_visibility(SESSION_TAG_1),
        SessionVisibility::Hidden
    );
    assert_eq!(
        prefs.get_session_visibility(SESSION_TAG_2),
        SessionVisibility::Visible
    );
}

#[test]
fn is_device_tab_visibility_enabled_reflects_feature_flag() {
    let mut features = FeatureList::default();
    features.set_enabled(&DEVICE_TAB_VISIBILITY_SETTINGS, false);
    assert!(!SessionSyncPrefs::is_device_tab_visibility_enabled(
        &features
    ));

    features.set_enabled(&DEVICE_TAB_VISIBILITY_SETTINGS, true);
    assert_eq!(
        SessionSyncPrefs::is_device_tab_visibility_enabled(&features),
        !cfg!(any(target_os = "android", target_os = "ios"))
    );
}
