// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/prefs/pref_service.h` and `pref_service.cc`.
//!
//! `PrefService` is shared with `Rc`. Its observers and its notifier keep a
//! `Weak` to it, which C++ does with raw pointers.
//!
//! Getters return the value by copy: the stores keep their values in
//! `RefCell`s, so no reference can outlive the borrow. `GetUserPrefValue` and
//! `GetMutableUserPref` pass the value to a closure instead of returning a
//! pointer. A failed `CHECK` is a panic, documented on each method.
//!
//! `DUMP_WILL_BE_NOTREACHED` and `base::debug::DumpWithoutCrashing` are not
//! ported: they only write crash reports.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_observer::PrefObserver;
use components_prefs_s1::pref_registry::{self, PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::pref_value_store::{PrefStoreType, PrefValueStore};
use components_prefs_s1::writeable_pref_store::{DEFAULT_PREF_WRITE_FLAGS, LOSSY_PREF_WRITE_FLAG};
use components_prefs_s1::{dotted_path, ValueType};

use crate::pref_notifier_impl::PrefNotifierImpl;
use crate::value_conv::{
    file_path_to_value, int64_to_value, string_to_uint64, time_delta_to_value, time_to_value,
    value_to_file_path, value_to_int64, value_to_time, value_to_time_delta,
};

/// `PrefService::PrefInitializationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefInitializationStatus {
    Waiting,
    Success,
    CreatedNewPrefStore,
    Error,
}

/// `PrefService::IncludeDefaults`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncludeDefaults {
    IncludeDefaults,
    ExcludeDefaults,
}

/// `PrefService::PreferenceValueAndStore`. `store` is `None` when no store
/// controls the preference, which the C++ calls `INVALID_STORE`.
#[derive(Clone, Debug, PartialEq)]
pub struct PreferenceValueAndStore {
    pub name: String,
    pub value: Value,
    pub store: Option<PrefStoreType>,
}

/// `PrefService::Preference`: a registered preference, and what controls it.
pub struct Preference {
    name: String,
    pref_type: ValueType,
    registration_flags: u32,
    pref_value_store: Rc<PrefValueStore>,
}

impl Preference {
    /// `PrefService::Preference::Preference`.
    pub(crate) fn new(
        registry: &PrefRegistry,
        pref_value_store: Rc<PrefValueStore>,
        name: &str,
        pref_type: ValueType,
    ) -> Self {
        Self {
            name: name.to_string(),
            pref_type,
            registration_flags: registry.get_registration_flags(name),
            pref_value_store,
        }
    }

    /// `PrefService::Preference::name`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `PrefService::Preference::GetType`.
    pub fn get_type(&self) -> ValueType {
        self.pref_type
    }

    /// `PrefService::Preference::registration_flags`.
    pub fn registration_flags(&self) -> u32 {
        self.registration_flags
    }

    /// `PrefService::Preference::GetValue`: the value that applies.
    ///
    /// # Panics
    ///
    /// Panics if the preference is not registered, or if the value does not
    /// have the registered type, as the C++ `CHECK`s say.
    pub fn get_value(&self) -> Value {
        let Some(found) = self.pref_value_store.get_value(&self.name, self.pref_type) else {
            panic!("Must register pref before getting its value: {}", self.name);
        };
        assert_eq!(
            ValueType::of(&found),
            self.pref_type,
            "wrong type for {}",
            self.name
        );
        found
    }

    /// `PrefService::Preference::GetRecommendedValue`: the recommended value,
    /// if there is one.
    pub fn get_recommended_value(&self) -> Option<Value> {
        let found = self
            .pref_value_store
            .get_recommended_value(&self.name, self.pref_type)?;
        debug_assert_eq!(ValueType::of(&found), self.pref_type);
        Some(found)
    }

    /// `PrefService::Preference::IsManaged`.
    pub fn is_managed(&self) -> bool {
        self.pref_value_store
            .pref_value_in_managed_store(&self.name)
    }

    /// `PrefService::Preference::IsManagedByCustodian`.
    pub fn is_managed_by_custodian(&self) -> bool {
        self.pref_value_store
            .pref_value_in_supervised_store(&self.name)
    }

    /// `PrefService::Preference::IsRecommended`.
    pub fn is_recommended(&self) -> bool {
        self.pref_value_store
            .pref_value_from_recommended_store(&self.name)
    }

    /// `PrefService::Preference::HasExtensionSetting`.
    pub fn has_extension_setting(&self) -> bool {
        self.pref_value_store
            .pref_value_in_extension_store(&self.name)
    }

    /// `PrefService::Preference::HasUserSetting`.
    pub fn has_user_setting(&self) -> bool {
        self.pref_value_store.pref_value_in_user_store(&self.name)
    }

    /// `PrefService::Preference::IsExtensionControlled`.
    pub fn is_extension_controlled(&self) -> bool {
        self.pref_value_store
            .pref_value_from_extension_store(&self.name)
    }

    /// `PrefService::Preference::IsUserControlled`.
    pub fn is_user_controlled(&self) -> bool {
        self.pref_value_store.pref_value_from_user_store(&self.name)
    }

    /// `PrefService::Preference::IsDefaultValue`.
    pub fn is_default_value(&self) -> bool {
        self.pref_value_store
            .pref_value_from_default_store(&self.name)
    }

    /// `PrefService::Preference::IsUserModifiable`.
    pub fn is_user_modifiable(&self) -> bool {
        self.pref_value_store.pref_value_user_modifiable(&self.name)
    }

    /// `PrefService::Preference::IsExtensionModifiable`.
    pub fn is_extension_modifiable(&self) -> bool {
        self.pref_value_store
            .pref_value_extension_modifiable(&self.name)
    }
}

/// `PrefService::PersistentPrefStoreLoadingObserver`: calls
/// `CheckPrefsLoaded` when the user pref store has loaded.
struct PersistentPrefStoreLoadingObserver {
    pref_service: Weak<PrefService>,
}

impl PrefStoreObserver for PersistentPrefStoreLoadingObserver {
    /// `PersistentPrefStoreLoadingObserver::OnInitializationCompleted`.
    fn on_initialization_completed(&self, _succeeded: bool) {
        if let Some(pref_service) = self.pref_service.upgrade() {
            pref_service.check_prefs_loaded();
        }
    }
}

/// `PrefService`: the registered preferences, and their values from the stores.
pub struct PrefService {
    pref_notifier: Rc<PrefNotifierImpl>,
    pref_value_store: Rc<PrefValueStore>,
    user_pref_store: Rc<dyn PersistentPrefStore>,
    read_error_callback: Rc<dyn Fn(PrefReadError)>,
    pref_registry: Rc<PrefRegistry>,
    pref_store_observer: Rc<dyn PrefStoreObserver>,
    prefs_map: RefCell<BTreeMap<String, Rc<Preference>>>,
}

impl PrefService {
    /// `PrefService::PrefService`.
    ///
    /// The service is created with `Rc::new_cyclic`, so the notifier and the
    /// loading observer can keep a `Weak` to it. If `async_` is false, the user
    /// pref store is read now.
    ///
    /// `read_error_callback` is called once the user pref store has loaded,
    /// and in the same sequence as the store.
    ///
    /// # Panics
    ///
    /// Panics if a synchronous read of the user pref store reports that its
    /// asynchronous read is incomplete, as the C++ `CHECK_NE` says.
    pub fn new(
        pref_notifier: Rc<PrefNotifierImpl>,
        pref_value_store: Rc<PrefValueStore>,
        user_prefs: Rc<dyn PersistentPrefStore>,
        pref_registry: Rc<PrefRegistry>,
        read_error_callback: Rc<dyn Fn(PrefReadError)>,
        async_: bool,
    ) -> Rc<Self> {
        let service = Rc::new_cyclic(|weak: &Weak<PrefService>| {
            pref_notifier.set_pref_service(weak.clone());
            let observer: Rc<dyn PrefStoreObserver> = Rc::new(PersistentPrefStoreLoadingObserver {
                pref_service: weak.clone(),
            });
            PrefService {
                pref_notifier,
                pref_value_store,
                user_pref_store: user_prefs,
                read_error_callback,
                pref_registry,
                pref_store_observer: observer,
                prefs_map: RefCell::new(BTreeMap::new()),
            }
        });
        service.init_from_storage(async_);
        service
    }

    /// `PrefService::InitFromStorage`.
    fn init_from_storage(&self, async_: bool) {
        if !async_ {
            if !self.user_pref_store.is_initialization_complete() {
                let error = self.user_pref_store.read_prefs();
                assert_ne!(
                    error,
                    PrefReadError::AsynchronousTaskIncomplete,
                    "a synchronous read must complete"
                );
            }
            self.check_prefs_loaded();
            return;
        }
        self.check_prefs_loaded();
        if !self.user_pref_store.is_initialization_complete() {
            self.user_pref_store.add_observer(&self.pref_store_observer);
            self.user_pref_store.read_prefs_async(None);
        }
    }

    /// `PrefService::CheckPrefsLoaded`.
    fn check_prefs_loaded(&self) {
        if !self.user_pref_store.is_initialization_complete() {
            return;
        }
        self.user_pref_store
            .remove_observer(&self.pref_store_observer);
        let user_store_error = self.user_pref_store.get_read_error();
        (self.read_error_callback)(user_store_error);
    }

    /// `PrefService::CommitPendingWrite`. The reply and the synchronous done
    /// callback are passed to the user pref store, with `task_queue` as its
    /// queue for the reply.
    pub fn commit_pending_write(
        &self,
        reply_callback: Option<Box<dyn FnOnce()>>,
        synchronous_done_callback: Option<Box<dyn FnOnce()>>,
        task_queue: &TaskQueue,
    ) {
        self.user_pref_store.commit_pending_write(
            reply_callback,
            synchronous_done_callback,
            task_queue,
        );
    }

    /// `PrefService::SchedulePendingLossyWrites`.
    pub fn schedule_pending_lossy_writes(&self) {
        self.user_pref_store.schedule_pending_lossy_writes();
    }

    /// `PrefService::IsManagedPreference`.
    pub fn is_managed_preference(&self, path: &str) -> bool {
        self.find_preference(path)
            .is_some_and(|pref| pref.is_managed())
    }

    /// `PrefService::IsPreferenceManagedByCustodian`.
    pub fn is_preference_managed_by_custodian(&self, path: &str) -> bool {
        self.find_preference(path)
            .is_some_and(|pref| pref.is_managed_by_custodian())
    }

    /// `PrefService::IsUserModifiablePreference`.
    pub fn is_user_modifiable_preference(&self, path: &str) -> bool {
        self.find_preference(path)
            .is_some_and(|pref| pref.is_user_modifiable())
    }

    /// `PrefService::FindPreference`: the registered preference at `path`.
    /// Gives `None` when `path` is not registered.
    pub fn find_preference(&self, path: &str) -> Option<Rc<Preference>> {
        if let Some(pref) = self.prefs_map.borrow().get(path) {
            return Some(pref.clone());
        }
        let default_value = self.pref_registry.default_store().get_value(path)?;
        let pref = Rc::new(Preference::new(
            &self.pref_registry,
            self.pref_value_store.clone(),
            path,
            ValueType::of(&default_value),
        ));
        self.prefs_map
            .borrow_mut()
            .insert(path.to_string(), pref.clone());
        Some(pref)
    }

    /// `PrefService::GetBoolean`.
    ///
    /// # Panics
    ///
    /// Panics if the value is not a bool.
    pub fn get_boolean(&self, path: &str) -> bool {
        match self.get_value(path) {
            Value::Bool(value) => value,
            _ => panic!("pref {path} is not a bool"),
        }
    }

    /// `PrefService::GetInteger`.
    ///
    /// # Panics
    ///
    /// Panics if the value is not an int.
    pub fn get_integer(&self, path: &str) -> i32 {
        match self.get_value(path) {
            Value::Int(value) => value,
            _ => panic!("pref {path} is not an int"),
        }
    }

    /// `PrefService::GetDouble`. An int is accepted, as `base::Value::GetDouble`
    /// accepts it.
    ///
    /// # Panics
    ///
    /// Panics if the value is neither a double nor an int.
    pub fn get_double(&self, path: &str) -> f64 {
        match self.get_value(path) {
            Value::Double(value) => value,
            Value::Int(value) => f64::from(value),
            _ => panic!("pref {path} is not a double"),
        }
    }

    /// `PrefService::GetString`. The C++ returns a reference, here it is a copy.
    ///
    /// # Panics
    ///
    /// Panics if the value is not a string.
    pub fn get_string(&self, path: &str) -> String {
        match self.get_value(path) {
            Value::String(value) => value,
            _ => panic!("pref {path} is not a string"),
        }
    }

    /// `PrefService::GetFilePath`.
    ///
    /// # Panics
    ///
    /// Panics if the value is not a file path.
    pub fn get_file_path(&self, path: &str) -> PathBuf {
        let value = self.get_value(path);
        match value_to_file_path(&value) {
            Some(file_path) => file_path,
            None => panic!("pref {path} is not a file path"),
        }
    }

    /// `PrefService::GetLanguageTag`. The C++ returns a `base::i18n::LanguageTag`,
    /// which is not in the crates. Here it is the tag string. A value that is
    /// not a string gives "und", the undetermined language, as the C++
    /// `value_or(GetKnownLanguageTag("und"))` does.
    pub fn get_language_tag(&self, path: &str) -> String {
        match self.get_value(path) {
            Value::String(tag) => tag,
            _ => "und".to_string(),
        }
    }

    /// `PrefService::HasPrefPath`.
    pub fn has_pref_path(&self, path: &str) -> bool {
        self.find_preference(path)
            .is_some_and(|pref| !pref.is_default_value())
    }

    /// `PrefService::IteratePreferenceValues`: calls `callback` for each
    /// registered preference, with its value. The order is by name.
    pub fn iterate_preference_values(&self, mut callback: impl FnMut(&str, &Value)) {
        for (name, _) in self.pref_registry.default_values().iter() {
            let value = self.get_preference_value(name);
            callback(name, &value);
        }
    }

    /// `PrefService::GetPreferenceValues`: the values of all registered
    /// preferences, in a dictionary. With `ExcludeDefaults`, the preferences
    /// that have their default value are left out.
    pub fn get_preference_values(&self, include_defaults: IncludeDefaults) -> Dict {
        let mut out = Dict::new();
        for (name, _) in self.pref_registry.default_values().iter() {
            if include_defaults == IncludeDefaults::IncludeDefaults {
                let value = self.get_preference_value(name);
                dotted_path::set_by_dotted_path(&mut out, name, value);
            } else {
                let Some(pref) = self.find_preference(name) else {
                    continue;
                };
                if pref.is_default_value() {
                    continue;
                }
                dotted_path::set_by_dotted_path(&mut out, name, pref.get_value());
            }
        }
        out
    }

    /// `PrefService::GetPreferencesValueAndStore`.
    ///
    /// # Panics
    ///
    /// Panics if a registered preference has no `Preference`, as the C++
    /// `CHECK` says.
    pub fn get_preferences_value_and_store(&self) -> Vec<PreferenceValueAndStore> {
        let mut result = Vec::new();
        for (name, _) in self.pref_registry.default_values().iter() {
            let Some(preference) = self.find_preference(name) else {
                panic!("registered pref {name} has no Preference");
            };
            result.push(PreferenceValueAndStore {
                name: name.clone(),
                value: preference.get_value(),
                store: self.pref_value_store.controlling_pref_store_for_pref(name),
            });
        }
        result
    }

    /// `PrefService::ReadOnly`.
    pub fn read_only(&self) -> bool {
        self.user_pref_store.read_only()
    }

    /// `PrefService::GetInitializationStatus`: the status of the user pref store.
    pub fn get_initialization_status(&self) -> PrefInitializationStatus {
        if !self.user_pref_store.is_initialization_complete() {
            return PrefInitializationStatus::Waiting;
        }
        match self.user_pref_store.get_read_error() {
            PrefReadError::None => PrefInitializationStatus::Success,
            PrefReadError::NoFile => PrefInitializationStatus::CreatedNewPrefStore,
            _ => PrefInitializationStatus::Error,
        }
    }

    /// `PrefService::GetAllPrefStoresInitializationStatus`.
    pub fn get_all_pref_stores_initialization_status(&self) -> PrefInitializationStatus {
        if !self.pref_value_store.is_initialization_complete() {
            return PrefInitializationStatus::Waiting;
        }
        self.get_initialization_status()
    }

    /// `PrefService::GetValue`. The C++ returns a reference, here it is a copy.
    ///
    /// # Panics
    ///
    /// Panics if `path` is not registered.
    pub fn get_value(&self, path: &str) -> Value {
        self.get_preference_value(path)
    }

    /// `PrefService::GetDict`.
    ///
    /// # Panics
    ///
    /// Panics if the value is not a dictionary.
    pub fn get_dict(&self, path: &str) -> Dict {
        match self.get_value(path) {
            Value::Dict(dict) => dict,
            _ => panic!("pref {path} is not a dictionary"),
        }
    }

    /// `PrefService::GetList`.
    ///
    /// # Panics
    ///
    /// Panics if the value is not a list.
    pub fn get_list(&self, path: &str) -> List {
        match self.get_value(path) {
            Value::List(list) => list,
            _ => panic!("pref {path} is not a list"),
        }
    }

    /// `PrefService::GetUserPrefValue`: the value in the user pref store, if it
    /// is there and has the registered type. `visit` is not called otherwise,
    /// and this gives `None`. The C++ returns a pointer, here it is a copy.
    ///
    /// # Panics
    ///
    /// Panics if `path` is not registered, as the C++ `NOTREACHED` says.
    pub fn get_user_pref_value(&self, path: &str) -> Option<Value> {
        let Some(pref) = self.find_preference(path) else {
            panic!("Trying to get an unregistered pref: {path}");
        };
        let mut found = None;
        let in_store = self
            .user_pref_store
            .get_mutable_value(path, &mut |value| found = Some(value.clone()));
        if !in_store {
            return None;
        }
        let value = found?;
        if ValueType::of(&value) != pref.get_type() {
            return None;
        }
        Some(value)
    }

    /// `PrefService::SetDefaultPrefValue`.
    pub fn set_default_pref_value(&self, path: &str, value: Value) {
        self.pref_registry.set_default_pref_value(path, value);
    }

    /// `PrefService::GetDefaultPrefValue`: the default value, if `path` has one.
    pub fn get_default_pref_value(&self, path: &str) -> Option<Value> {
        self.pref_registry.default_store().get_value(path)
    }

    /// `PrefService::AddPrefObserver`.
    pub(crate) fn add_pref_observer(&self, path: &str, observer: Rc<dyn PrefObserver>) {
        self.pref_notifier.add_pref_observer(path, observer);
    }

    /// `PrefService::RemovePrefObserver`.
    pub(crate) fn remove_pref_observer(&self, path: &str, observer: &Rc<dyn PrefObserver>) {
        self.pref_notifier.remove_pref_observer(path, observer);
    }

    /// `PrefService::AddPrefInitObserver`: `observer` runs once, with whether
    /// the initialization succeeded.
    pub fn add_pref_init_observer(&self, observer: Box<dyn FnOnce(bool)>) {
        self.pref_notifier.add_init_observer(observer);
    }

    /// `PrefService::DeprecatedGetPrefRegistry`.
    pub fn deprecated_get_pref_registry(&self) -> Rc<PrefRegistry> {
        self.pref_registry.clone()
    }

    /// `PrefService::ClearPref`.
    ///
    /// # Panics
    ///
    /// Panics if `path` is not registered, as the C++ `NOTREACHED` says.
    pub fn clear_pref(&self, path: &str) {
        let pref = self.find_preference(path);
        if pref.is_none() {
            panic!("Trying to clear an unregistered pref: {path}");
        }
        self.user_pref_store
            .remove_value(path, Self::get_write_flags(pref.as_deref()));
    }

    /// `PrefService::ClearPrefsWithPrefixSilently`.
    pub fn clear_prefs_with_prefix_silently(&self, prefix: &str) {
        self.user_pref_store
            .remove_values_by_prefix_silently(prefix);
    }

    /// `PrefService::ClearPrefsWithRegistrationFlag`.
    ///
    /// # Panics
    ///
    /// Panics if `flag` is not a single bit, as the C++ `CHECK` says.
    pub fn clear_prefs_with_registration_flag(&self, flag: u32) {
        assert!(flag.is_power_of_two(), "flag must have a single bit");
        let mut paths = Vec::new();
        for (pref_name, _) in self.pref_registry.default_values().iter() {
            if self.pref_registry.get_registration_flags(pref_name) & flag != 0 {
                paths.push(pref_name.clone());
            }
        }
        for path in &paths {
            self.clear_pref(path);
        }
    }

    /// `PrefService::OnStoreDeletionFromDisk`.
    pub fn on_store_deletion_from_disk(&self) {
        self.user_pref_store.on_store_deletion_from_disk();
    }

    /// `PrefService::AddPrefObserverAllPrefs`.
    pub fn add_pref_observer_all_prefs(&self, observer: Rc<dyn PrefObserver>) {
        self.pref_notifier.add_pref_observer_all_prefs(observer);
    }

    /// `PrefService::RemovePrefObserverAllPrefs`.
    pub fn remove_pref_observer_all_prefs(&self, observer: &Rc<dyn PrefObserver>) {
        self.pref_notifier.remove_pref_observer_all_prefs(observer);
    }

    /// `PrefService::Set` with a value.
    pub fn set(&self, path: &str, value: Value) {
        self.set_user_pref_value(path, value);
    }

    /// `PrefService::SetBoolean`.
    pub fn set_boolean(&self, path: &str, value: bool) {
        self.set_user_pref_value(path, Value::Bool(value));
    }

    /// `PrefService::SetInteger`.
    pub fn set_integer(&self, path: &str, value: i32) {
        self.set_user_pref_value(path, Value::Int(value));
    }

    /// `PrefService::SetDouble`.
    pub fn set_double(&self, path: &str, value: f64) {
        self.set_user_pref_value(path, Value::Double(value));
    }

    /// `PrefService::SetString`. The C++ overloads for `string_view`, `char*`
    /// and `std::string&&` all become this one.
    pub fn set_string(&self, path: &str, value: &str) {
        self.set_user_pref_value(path, Value::String(value.to_string()));
    }

    /// `PrefService::SetDict`.
    pub fn set_dict(&self, path: &str, dict: Dict) {
        self.set_user_pref_value(path, Value::Dict(dict));
    }

    /// `PrefService::SetList`.
    pub fn set_list(&self, path: &str, list: List) {
        self.set_user_pref_value(path, Value::List(list));
    }

    /// `PrefService::SetFilePath`.
    ///
    /// # Panics
    ///
    /// Panics if `value` is not UTF-8. The stored value must be a string.
    pub fn set_file_path(&self, path: &str, value: &Path) {
        let Some(stored) = file_path_to_value(value) else {
            panic!("file path for pref {path} is not UTF-8");
        };
        self.set_user_pref_value(path, stored);
    }

    /// `PrefService::SetLanguageTag`: stores the tag string, as
    /// `base::i18n::LanguageTagToValue` does.
    pub fn set_language_tag(
        &self,
        path: &str,
        value: &dyn components_prefs_s1::pref_registry_simple::LanguageTag,
    ) {
        self.set_user_pref_value(
            path,
            components_prefs_s1::pref_registry_simple::language_tag_to_value(value),
        );
    }

    /// `PrefService::SetInt64`.
    ///
    /// # Panics
    ///
    /// Panics if the preference is registered with another type.
    pub fn set_int64(&self, path: &str, value: i64) {
        self.check_registered_type(path, RegisteredPrefType::Int64);
        self.set_user_pref_value(path, int64_to_value(value));
    }

    /// `PrefService::GetInt64`. A value that is not a number gives 0.
    ///
    /// # Panics
    ///
    /// Panics if the preference is registered with another type.
    pub fn get_int64(&self, path: &str) -> i64 {
        self.check_registered_type(path, RegisteredPrefType::Int64);
        value_to_int64(&self.get_value(path)).unwrap_or(0)
    }

    /// `PrefService::SetUint64`: stored as a decimal string.
    pub fn set_uint64(&self, path: &str, value: u64) {
        self.set_user_pref_value(path, Value::String(value.to_string()));
    }

    /// `PrefService::GetUint64`. A value that is not a string gives 0. A
    /// string that is not a number gives 0, and one too large saturates.
    pub fn get_uint64(&self, path: &str) -> u64 {
        match self.get_value(path) {
            Value::String(text) => string_to_uint64(&text),
            _ => 0,
        }
    }

    /// `PrefService::SetTime`.
    ///
    /// # Panics
    ///
    /// Panics if the preference is registered with another type.
    pub fn set_time(&self, path: &str, value: Time) {
        self.check_registered_type(path, RegisteredPrefType::Time);
        self.set_user_pref_value(path, time_to_value(value));
    }

    /// `PrefService::GetTime`. A value that is not a time gives the null time.
    ///
    /// # Panics
    ///
    /// Panics if the preference is registered with another type.
    pub fn get_time(&self, path: &str) -> Time {
        self.check_registered_type(path, RegisteredPrefType::Time);
        value_to_time(&self.get_value(path))
            .unwrap_or_else(|| Time::from_origin(TimeDelta::from_micros(0)))
    }

    /// `PrefService::SetTimeDelta`.
    pub fn set_time_delta(&self, path: &str, value: TimeDelta) {
        self.set_user_pref_value(path, time_delta_to_value(value));
    }

    /// `PrefService::GetTimeDelta`. A value that is not a delta gives zero.
    pub fn get_time_delta(&self, path: &str) -> TimeDelta {
        value_to_time_delta(&self.get_value(path)).unwrap_or(TimeDelta::from_micros(0))
    }

    /// `PrefService::GetMutableUserPref`: lets `visit` change the user value of
    /// `path`, which must be a dictionary or a list. A missing user value is
    /// first set to a copy of the default. Returns whether `visit` ran.
    ///
    /// # Panics
    ///
    /// Panics if `pref_type` is not a dictionary or a list, or if the
    /// preference is registered with another type, as the C++ `CHECK` and
    /// `NOTREACHED` say.
    pub(crate) fn get_mutable_user_pref(
        &self,
        path: &str,
        pref_type: ValueType,
        visit: &mut dyn FnMut(&mut Value),
    ) -> bool {
        assert!(
            pref_type == ValueType::Dict || pref_type == ValueType::List,
            "GetMutableUserPref needs a dictionary or a list"
        );
        let Some(pref) = self.find_preference(path) else {
            return false;
        };
        if pref.get_type() != pref_type {
            panic!("Wrong type for GetMutableValue: {path}");
        }
        if self.user_value_has_type(path, pref_type) {
            return self.user_pref_store.get_mutable_value(path, visit);
        }
        let default_value = self.pref_registry.default_store().get_value(path);
        let Some(default_value) = default_value else {
            return false;
        };
        self.user_pref_store.set_value_silently(
            path,
            default_value.clone(),
            Self::get_write_flags(Some(&pref)),
        );
        if !self.user_pref_store.get_mutable_value(path, &mut |_| {}) {
            // The value is not there, so a dictionary above it may be a
            // non-dictionary. Replace that with the default.
            let mut prefix_length = path.find('.');
            while let Some(length) = prefix_length {
                let prefix = path.get(..length).unwrap_or("");
                let mut prefix_is_not_dict = false;
                let prefix_found = self
                    .user_pref_store
                    .get_mutable_value(prefix, &mut |value| {
                        prefix_is_not_dict = !matches!(value, Value::Dict(_));
                    });
                if prefix_found && prefix_is_not_dict {
                    self.user_pref_store
                        .remove_value(prefix, DEFAULT_PREF_WRITE_FLAGS);
                    self.user_pref_store.set_value_silently(
                        path,
                        default_value.clone(),
                        Self::get_write_flags(Some(&pref)),
                    );
                    break;
                }
                prefix_length = path
                    .get(length + 1..)
                    .and_then(|rest| rest.find('.'))
                    .map(|index| index + length + 1);
            }
        }
        self.user_pref_store.get_mutable_value(path, visit)
    }

    /// Whether the user pref store has a value at `path` of type `pref_type`.
    fn user_value_has_type(&self, path: &str, pref_type: ValueType) -> bool {
        let mut has_type = false;
        let found = self.user_pref_store.get_mutable_value(path, &mut |value| {
            has_type = ValueType::of(value) == pref_type;
        });
        found && has_type
    }

    /// `PrefService::ReportUserPrefChanged`.
    pub(crate) fn report_user_pref_changed(&self, key: &str) {
        let pref = self.find_preference(key);
        self.user_pref_store
            .report_value_changed(key, Self::get_write_flags(pref.as_deref()));
    }

    /// `PrefService::ReportUserPrefChanged` for the parts of a value.
    pub fn report_user_pref_changed_sub_values(
        &self,
        key: &str,
        path_components: &BTreeSet<Vec<String>>,
    ) {
        let pref = self.find_preference(key);
        self.user_pref_store.report_sub_values_changed(
            key,
            path_components,
            Self::get_write_flags(pref.as_deref()),
        );
    }

    /// `PrefService::SetUserPrefValue`.
    ///
    /// # Panics
    ///
    /// Panics if `new_value` does not have the registered type, as the C++
    /// `NOTREACHED` says. A preference that is not registered is ignored.
    fn set_user_pref_value(&self, path: &str, new_value: Value) {
        let Some(pref) = self.find_preference(path) else {
            return;
        };
        assert_eq!(
            pref.get_type(),
            ValueType::of(&new_value),
            "Trying to set pref {path} to a value of another type"
        );
        self.user_pref_store
            .set_value(path, new_value, Self::get_write_flags(Some(&pref)));
    }

    /// `PrefService::UpdateCommandLinePrefStore`.
    pub fn update_command_line_pref_store(&self, command_line_store: Option<Rc<dyn PrefStore>>) {
        self.pref_value_store
            .update_command_line_pref_store(command_line_store);
    }

    /// `PrefService::UpdateExtensionPrefStore`.
    pub fn update_extension_pref_store(&self, extension_store: Option<Rc<dyn PrefStore>>) {
        self.pref_value_store
            .update_extension_pref_store(extension_store);
    }

    /// `PrefService::GetPreferenceValue`: the value that applies to `path`.
    ///
    /// # Panics
    ///
    /// Panics if `path` is not registered, as the C++ `CHECK` says.
    fn get_preference_value(&self, path: &str) -> Value {
        let Some(default_value) = self.pref_registry.default_store().get_value(path) else {
            panic!("Trying to access an unregistered pref: {path}");
        };
        let default_type = ValueType::of(&default_value);
        if let Some(found) = self
            .pref_value_store
            .get_value_from_non_default_stores(path, default_type)
        {
            assert_eq!(ValueType::of(&found), default_type);
            return found;
        }
        default_value
    }

    /// `PrefService::GetWriteFlags`: the flags for writing `pref`. A lossy
    /// preference gets the lossy flag.
    pub fn get_write_flags(pref: Option<&Preference>) -> u32 {
        let mut write_flags = DEFAULT_PREF_WRITE_FLAGS;
        let Some(pref) = pref else {
            return write_flags;
        };
        if pref.registration_flags() & pref_registry::LOSSY_PREF != 0 {
            write_flags |= LOSSY_PREF_WRITE_FLAG;
        }
        write_flags
    }

    /// `CHECK_EQ(GetRegisteredPrefType(path).value_or(expected), expected)`.
    ///
    /// # Panics
    ///
    /// Panics if `path` is registered with another type.
    fn check_registered_type(&self, path: &str, expected: RegisteredPrefType) {
        let actual = self
            .pref_registry
            .get_registered_pref_type(path)
            .unwrap_or(expected);
        assert_eq!(actual, expected, "pref {path} has another registered type");
    }
}

impl Drop for PrefService {
    /// `PrefService::~PrefService`: stops observing the user pref store, and
    /// tells the notifier that the service is gone.
    fn drop(&mut self) {
        self.user_pref_store
            .remove_observer(&self.pref_store_observer);
        let service: &dyn Any = &*self;
        self.pref_notifier.on_service_destroyed(service);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_flags_are_lossy_only_for_lossy_prefs() {
        assert_eq!(DEFAULT_PREF_WRITE_FLAGS, PrefService::get_write_flags(None));
    }
}
