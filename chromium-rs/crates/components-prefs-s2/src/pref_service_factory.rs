// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/prefs/pref_service_factory.h` and `.cc`.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_prefs_s1::json_pref_store::JsonPrefStore;
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::PrefStore;
use components_prefs_s1::pref_value_store::{PrefNotifier, PrefStores, PrefValueStore};

use crate::pref_notifier_impl::PrefNotifierImpl;
use crate::pref_service::PrefService;

/// `PrefServiceFactory`: builds a `PrefService` from the stores that are set.
///
/// Stores that are not set are `None`. The read error callback does nothing
/// unless it is set. `Create` gives an `Rc`, since the service must be shared
/// with its notifier and its observers.
pub struct PrefServiceFactory {
    managed_prefs: Option<Rc<dyn PrefStore>>,
    supervised_user_prefs: Option<Rc<dyn PrefStore>>,
    extension_prefs: Option<Rc<dyn PrefStore>>,
    command_line_prefs: Option<Rc<dyn PrefStore>>,
    user_prefs: Option<Rc<dyn PersistentPrefStore>>,
    recommended_prefs: Option<Rc<dyn PrefStore>>,
    read_error_callback: Rc<dyn Fn(PrefReadError)>,
    /// Defaults to false.
    async_: bool,
}

impl Default for PrefServiceFactory {
    /// `PrefServiceFactory::PrefServiceFactory()`.
    fn default() -> Self {
        Self {
            managed_prefs: None,
            supervised_user_prefs: None,
            extension_prefs: None,
            command_line_prefs: None,
            user_prefs: None,
            recommended_prefs: None,
            read_error_callback: Rc::new(|_| {}),
            async_: false,
        }
    }
}

impl PrefServiceFactory {
    /// `PrefServiceFactory::set_managed_prefs`.
    pub fn set_managed_prefs(&mut self, prefs: Option<Rc<dyn PrefStore>>) {
        self.managed_prefs = prefs;
    }

    /// `PrefServiceFactory::set_supervised_user_prefs`.
    pub fn set_supervised_user_prefs(&mut self, prefs: Option<Rc<dyn PrefStore>>) {
        self.supervised_user_prefs = prefs;
    }

    /// `PrefServiceFactory::set_extension_prefs`.
    pub fn set_extension_prefs(&mut self, prefs: Option<Rc<dyn PrefStore>>) {
        self.extension_prefs = prefs;
    }

    /// `PrefServiceFactory::set_command_line_prefs`.
    pub fn set_command_line_prefs(&mut self, prefs: Option<Rc<dyn PrefStore>>) {
        self.command_line_prefs = prefs;
    }

    /// `PrefServiceFactory::set_user_prefs`.
    pub fn set_user_prefs(&mut self, prefs: Option<Rc<dyn PersistentPrefStore>>) {
        self.user_prefs = prefs;
    }

    /// `PrefServiceFactory::set_recommended_prefs`.
    pub fn set_recommended_prefs(&mut self, prefs: Option<Rc<dyn PrefStore>>) {
        self.recommended_prefs = prefs;
    }

    /// `PrefServiceFactory::set_read_error_callback`. The callback is called in
    /// the sequence in which `create` is called.
    pub fn set_read_error_callback(&mut self, read_error_callback: Rc<dyn Fn(PrefReadError)>) {
        self.read_error_callback = read_error_callback;
    }

    /// `PrefServiceFactory::SetUserPrefsFile`: the user prefs are a JSON file
    /// at `prefs_file`, with `task_queue` for its work.
    pub fn set_user_prefs_file(&mut self, prefs_file: PathBuf, task_queue: TaskQueue) {
        let store: Rc<dyn PersistentPrefStore> =
            JsonPrefStore::new(prefs_file, None, task_queue, false);
        self.user_prefs = Some(store);
    }

    /// `PrefServiceFactory::set_async`.
    pub fn set_async(&mut self, async_: bool) {
        self.async_ = async_;
    }

    /// `PrefServiceFactory::Create`: builds the service with `pref_registry`.
    ///
    /// # Panics
    ///
    /// Panics if no user pref store is set, since `PrefService` reads it.
    pub fn create(&self, pref_registry: Rc<PrefRegistry>) -> Rc<PrefService> {
        let pref_notifier = Rc::new(PrefNotifierImpl::new());
        let user_prefs = self
            .user_prefs
            .clone()
            .unwrap_or_else(|| panic!("PrefServiceFactory::create needs user prefs"));
        let user_store: Option<Rc<dyn PrefStore>> = Some(user_prefs.clone());
        let stores = PrefStores {
            managed: self.managed_prefs.clone(),
            supervised_user: self.supervised_user_prefs.clone(),
            extension: self.extension_prefs.clone(),
            command_line: self.command_line_prefs.clone(),
            user: user_store,
            recommended: self.recommended_prefs.clone(),
            default: Some(pref_registry.defaults()),
        };
        let notifier: Rc<dyn PrefNotifier> = pref_notifier.clone();
        let pref_value_store: Rc<PrefValueStore> = PrefValueStore::new(stores, notifier);
        PrefService::new(
            pref_notifier,
            pref_value_store,
            user_prefs,
            pref_registry,
            self.read_error_callback.clone(),
            self.async_,
        )
    }
}
