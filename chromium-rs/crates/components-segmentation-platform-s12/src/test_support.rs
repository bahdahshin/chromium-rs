// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the tests of the home modules. They stand in for the C++
//! `TestingPrefServiceSimple` and for `test_utils.cc`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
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
use components_segmentation_platform_s2::embedder::home_modules::card_selection_info::CardSelectionInfo;
use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::{
    AllCardSignals, CardSignalMap,
};

/// A user pref store that keeps its values in memory. It is always loaded.
#[derive(Default)]
pub struct MemoryPrefStore {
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

/// A profile pref service with the preferences that `register` adds, and an
/// in-memory user store.
pub fn make_profile_prefs(register: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// `CreateAllCardSignals` of `test_utils.cc`, with the keys in `removed` taken
/// out of the signal map of `card` afterwards. The C++ tests erase entries of
/// `signal_map_` to make a signal missing, and clear it to drop all of them.
pub fn create_all_card_signals_without(
    card: &mut dyn CardSelectionInfo,
    values: &[f32],
    removed: &[&str],
) -> AllCardSignals {
    let card_name = card.card_name().to_owned();
    let mut card_signals = BTreeMap::new();
    for (input_counter, key) in card.get_inputs().into_keys().enumerate() {
        card_signals.insert(key, input_counter);
    }
    for key in removed {
        card_signals.remove(*key);
    }
    let mut card_signal_map: CardSignalMap = BTreeMap::new();
    card_signal_map.insert(card_name, card_signals);
    AllCardSignals::new(card_signal_map, values.to_vec())
}
