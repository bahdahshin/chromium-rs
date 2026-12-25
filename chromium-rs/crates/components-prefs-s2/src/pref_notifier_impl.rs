// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/prefs/pref_notifier_impl.h` and `.cc`.
//!
//! This file is not in the slice, and no crate has it. It is ported here for
//! `PrefService`, and is not counted in `PORTED.tsv`.
//!
//! `base::ObserverList` keeps raw pointers. Here observers are `Rc<dyn
//! PrefObserver>`, and the lists compare them with `Rc::ptr_eq`. A notification
//! walks a copy of the list, and skips an observer that was removed meanwhile,
//! which is what the reentrancy-safe `ObserverList` does.
//!
//! The service is a `Weak<PrefService>`: C++ keeps a raw pointer, which
//! `PrefService` sets and clears.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use components_prefs_s1::pref_observer::PrefObserver;
use components_prefs_s1::pref_value_store::PrefNotifier;

use crate::pref_service::PrefService;

/// A callback run once when the pref stores finish loading.
type InitObserver = Box<dyn FnOnce(bool)>;

/// `PrefNotifierImpl`: sends preference changes and initialization results to
/// the observers.
#[derive(Default)]
pub struct PrefNotifierImpl {
    pref_service: RefCell<Weak<PrefService>>,
    pref_observers: RefCell<BTreeMap<String, Vec<Rc<dyn PrefObserver>>>>,
    init_observers: RefCell<Vec<InitObserver>>,
    all_prefs_pref_observers: RefCell<Vec<Rc<dyn PrefObserver>>>,
}

/// Calls `notify` for each observer in `snapshot` that `is_registered` still
/// reports as registered when its turn comes. `notify` may change the lists.
fn notify_each(
    snapshot: Vec<Rc<dyn PrefObserver>>,
    is_registered: impl Fn(&Rc<dyn PrefObserver>) -> bool,
    mut notify: impl FnMut(&Rc<dyn PrefObserver>),
) {
    for observer in &snapshot {
        if is_registered(observer) {
            notify(observer);
        }
    }
}

fn contains(list: &[Rc<dyn PrefObserver>], observer: &Rc<dyn PrefObserver>) -> bool {
    list.iter()
        .any(|registered| Rc::ptr_eq(registered, observer))
}

impl PrefNotifierImpl {
    /// `PrefNotifierImpl::PrefNotifierImpl()`: no service yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// `PrefNotifierImpl::PrefNotifierImpl(PrefService*)`.
    pub fn with_pref_service(pref_service: Weak<PrefService>) -> Self {
        Self {
            pref_service: RefCell::new(pref_service),
            pref_observers: RefCell::default(),
            init_observers: RefCell::default(),
            all_prefs_pref_observers: RefCell::default(),
        }
    }

    /// `PrefNotifierImpl::AddPrefObserver`.
    pub fn add_pref_observer(&self, path: &str, observer: Rc<dyn PrefObserver>) {
        self.pref_observers
            .borrow_mut()
            .entry(path.to_string())
            .or_default()
            .push(observer);
    }

    /// `PrefNotifierImpl::RemovePrefObserver`. Does nothing when the observer is
    /// not registered for `path`.
    pub fn remove_pref_observer(&self, path: &str, observer: &Rc<dyn PrefObserver>) {
        if let Some(list) = self.pref_observers.borrow_mut().get_mut(path) {
            list.retain(|registered| !Rc::ptr_eq(registered, observer));
        }
    }

    /// `PrefNotifierImpl::AddPrefObserverAllPrefs`.
    pub fn add_pref_observer_all_prefs(&self, observer: Rc<dyn PrefObserver>) {
        self.all_prefs_pref_observers.borrow_mut().push(observer);
    }

    /// `PrefNotifierImpl::RemovePrefObserverAllPrefs`.
    pub fn remove_pref_observer_all_prefs(&self, observer: &Rc<dyn PrefObserver>) {
        self.all_prefs_pref_observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }

    /// `PrefNotifierImpl::AddInitObserver`: `observer` runs once, when the
    /// initialization completes.
    pub fn add_init_observer(&self, observer: Box<dyn FnOnce(bool)>) {
        self.init_observers.borrow_mut().push(observer);
    }

    /// `PrefNotifierImpl::SetPrefService`.
    ///
    /// # Panics
    ///
    /// Panics if a service was already set, as the C++ `DCHECK` says.
    pub fn set_pref_service(&self, pref_service: Weak<PrefService>) {
        assert!(
            self.pref_service.borrow().upgrade().is_none(),
            "SetPrefService called with a service already set"
        );
        *self.pref_service.borrow_mut() = pref_service;
    }

    /// `PrefNotifierImpl::OnServiceDestroyed`. `service` is the service that is
    /// being destroyed. It is passed to each observer. Afterwards the lists are
    /// empty, and no service is set.
    pub fn on_service_destroyed(&self, service: &dyn Any) {
        let all_prefs = self.all_prefs_pref_observers.borrow().clone();
        for observer in &all_prefs {
            observer.on_service_destroyed(service);
        }
        self.all_prefs_pref_observers.borrow_mut().clear();
        let per_path: Vec<Rc<dyn PrefObserver>> = self
            .pref_observers
            .borrow()
            .values()
            .flat_map(|list| list.iter().cloned())
            .collect();
        for observer in &per_path {
            observer.on_service_destroyed(service);
        }
        self.pref_observers.borrow_mut().clear();
        *self.pref_service.borrow_mut() = Weak::new();
    }

    /// `PrefNotifierImpl::FireObservers`: notifies the observers of all prefs,
    /// then the observers of `path`. Does nothing when `path` is not registered.
    fn fire_observers(&self, path: &str) {
        let Some(service) = self.pref_service.borrow().upgrade() else {
            debug_assert!(false, "a notification needs a PrefService");
            return;
        };
        if service.find_preference(path).is_none() {
            return;
        }
        let service_any: &dyn Any = &*service;
        let all_prefs = self.all_prefs_pref_observers.borrow().clone();
        notify_each(
            all_prefs,
            |observer| contains(&self.all_prefs_pref_observers.borrow(), observer),
            |observer| observer.on_preference_changed(service_any, path),
        );
        let snapshot = self
            .pref_observers
            .borrow()
            .get(path)
            .cloned()
            .unwrap_or_default();
        notify_each(
            snapshot,
            |observer| {
                self.pref_observers
                    .borrow()
                    .get(path)
                    .is_some_and(|list| contains(list, observer))
            },
            |observer| observer.on_preference_changed(service_any, path),
        );
    }
}

impl PrefNotifier for PrefNotifierImpl {
    /// `PrefNotifierImpl::OnPreferenceChanged`.
    fn on_preference_changed(&self, pref_name: &str) {
        self.fire_observers(pref_name);
    }

    /// `PrefNotifierImpl::OnInitializationCompleted`. Runs the init observers
    /// once each, in order.
    fn on_initialization_completed(&self, succeeded: bool) {
        let observers = std::mem::take(&mut *self.init_observers.borrow_mut());
        for observer in observers {
            observer(succeeded);
        }
    }
}

impl Drop for PrefNotifierImpl {
    /// `PrefNotifierImpl::~PrefNotifierImpl`: drops the init observers that
    /// never ran. C++ logs a warning for them.
    fn drop(&mut self) {
        self.init_observers.borrow_mut().clear();
    }
}
