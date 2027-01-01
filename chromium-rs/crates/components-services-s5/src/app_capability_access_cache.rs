// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/app_capability_access_cache.{h,cc}`.
//!
//! The C++ class has a sequence checker. Here the cache is not `Send`, so it
//! stays on the thread that makes it. Each map is in its own `RefCell`: a
//! callback of an observer may read the cache or queue more deltas while the
//! cache is notifying, as in C++.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use components_services_s4::capability_access::CapabilityAccess;
use components_user_manager_s1::account_id::{empty_account_id, AccountId};

use crate::capability_access_update::CapabilityAccessUpdate;

/// `AppCapabilityAccessCache::Observer`.
pub trait Observer {
    /// `OnCapabilityAccessUpdate`.
    fn on_capability_access_update(&self, update: &CapabilityAccessUpdate<'_>);
    /// `OnAppCapabilityAccessCacheWillBeDestroyed`: called from the cache's
    /// destructor.
    fn on_app_capability_access_cache_will_be_destroyed(&self, cache: &AppCapabilityAccessCache);
}

/// The state and the delta in progress of one app, as copies. Either may be unset.
type AppPair = (Option<Box<CapabilityAccess>>, Option<Box<CapabilityAccess>>);

/// `apps::AppCapabilityAccessCache`.
pub struct AppCapabilityAccessCache {
    observers: ObserverList<dyn Observer>,
    /// `states_`: the state of each app.
    states: RefCell<BTreeMap<String, Box<CapabilityAccess>>>,
    /// `deltas_in_progress_`: the merged deltas of the batch being notified.
    deltas_in_progress: RefCell<BTreeMap<String, Box<CapabilityAccess>>>,
    /// `deltas_pending_`: deltas that arrived while a batch was notified.
    // The boxes are kept, as the C++ `std::vector` holds `unique_ptr`s.
    #[allow(clippy::vec_box)]
    deltas_pending: RefCell<Vec<Box<CapabilityAccess>>>,
    account_id: RefCell<AccountId>,
}

impl Default for AppCapabilityAccessCache {
    /// `AppCapabilityAccessCache()`: the account ID is the empty account ID.
    fn default() -> Self {
        Self::new()
    }
}

impl AppCapabilityAccessCache {
    /// `AppCapabilityAccessCache()`.
    pub fn new() -> Self {
        Self {
            observers: ObserverList::default(),
            states: RefCell::new(BTreeMap::new()),
            deltas_in_progress: RefCell::new(BTreeMap::new()),
            deltas_pending: RefCell::new(Vec::new()),
            account_id: RefCell::new(empty_account_id().clone()),
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `SetAccountId`.
    pub fn set_account_id(&self, account_id: &AccountId) {
        *self.account_id.borrow_mut() = account_id.clone();
    }

    /// `GetAppsAccessingCamera`: the apps whose camera is on.
    pub fn get_apps_accessing_camera(&self) -> BTreeSet<String> {
        let mut app_ids = BTreeSet::new();
        self.for_each_app(|update| {
            if update.camera().unwrap_or(false) {
                app_ids.insert(update.app_id().to_owned());
            }
        });
        app_ids
    }

    /// `GetAppsAccessingMicrophone`: the apps whose microphone is on.
    pub fn get_apps_accessing_microphone(&self) -> BTreeSet<String> {
        let mut app_ids = BTreeSet::new();
        self.for_each_app(|update| {
            if update.microphone().unwrap_or(false) {
                app_ids.insert(update.app_id().to_owned());
            }
        });
        app_ids
    }

    /// `GetAppsAccessingCapabilities`: the apps that use the camera or the
    /// microphone.
    pub fn get_apps_accessing_capabilities(&self) -> BTreeSet<String> {
        let mut app_ids = BTreeSet::new();
        self.for_each_app(|update| {
            if update.is_accessing_any_capability() {
                app_ids.insert(update.app_id().to_owned());
            }
        });
        app_ids
    }

    /// `OnCapabilityAccesses`. When a batch is being notified, the deltas wait
    /// for it to end and are then notified in order.
    #[allow(clippy::vec_box)]
    pub fn on_capability_accesses(&self, deltas: Vec<Box<CapabilityAccess>>) {
        if !self.deltas_in_progress.borrow().is_empty() {
            self.deltas_pending.borrow_mut().extend(deltas);
            return;
        }
        self.do_on_capability_accesses(deltas);
        loop {
            let pending = std::mem::take(&mut *self.deltas_pending.borrow_mut());
            if pending.is_empty() {
                break;
            }
            self.do_on_capability_accesses(pending);
        }
    }

    /// The (state, delta) pairs of `ForEachApp`, in its order: the apps with a
    /// state first, then the apps that only have a delta in progress. The pairs
    /// are copied, so that no `RefCell` borrow is held while a caller's function
    /// runs.
    fn app_pairs(&self) -> Vec<AppPair> {
        let states = self.states.borrow();
        let deltas = self.deltas_in_progress.borrow();
        let mut pairs = Vec::new();
        for (app_id, state) in states.iter() {
            pairs.push((
                Some(state.clone_capability_access()),
                deltas
                    .get(app_id)
                    .map(|delta| delta.clone_capability_access()),
            ));
        }
        for (app_id, delta) in deltas.iter() {
            if states.contains_key(app_id) {
                continue;
            }
            pairs.push((None, Some(delta.clone_capability_access())));
        }
        pairs
    }

    /// `ForEachApp`: calls `f` for each app with a state, then for each app
    /// that only has a delta in progress.
    pub fn for_each_app(&self, mut f: impl FnMut(&CapabilityAccessUpdate<'_>)) {
        let account_id = self.account_id.borrow().clone();
        for (state, delta) in self.app_pairs() {
            f(&CapabilityAccessUpdate::new(
                state.as_deref(),
                delta.as_deref(),
                &account_id,
            ));
        }
    }

    /// `ForOneApp`: calls `f` for the app, if it has a state or a delta in
    /// progress. Returns whether `f` was called. No `RefCell` borrow is held
    /// while `f` runs.
    pub fn for_one_app(&self, app_id: &str, f: impl FnOnce(&CapabilityAccessUpdate<'_>)) -> bool {
        let (state, delta) = {
            let states = self.states.borrow();
            let deltas = self.deltas_in_progress.borrow();
            (
                states
                    .get(app_id)
                    .map(|state| state.clone_capability_access()),
                deltas
                    .get(app_id)
                    .map(|delta| delta.clone_capability_access()),
            )
        };
        if state.is_none() && delta.is_none() {
            return false;
        }
        let account_id = self.account_id.borrow().clone();
        f(&CapabilityAccessUpdate::new(
            state.as_deref(),
            delta.as_deref(),
            &account_id,
        ));
        true
    }

    /// `DoOnCapabilityAccesses`: merges the deltas of the batch, notifies the
    /// observers of each app, then merges the batch into the states.
    #[allow(clippy::vec_box)]
    fn do_on_capability_accesses(&self, deltas: Vec<Box<CapabilityAccess>>) {
        {
            let mut in_progress = self.deltas_in_progress.borrow_mut();
            for delta in deltas {
                match in_progress.get_mut(&delta.app_id) {
                    Some(entry) => CapabilityAccessUpdate::merge(entry, Some(delta.as_ref())),
                    None => {
                        in_progress.insert(delta.app_id.clone(), delta);
                    }
                }
            }
        }

        // The observers run with no RefCell borrow held, so the (state, delta)
        // pairs are copied first, in the order of `deltas_in_progress`.
        let notifications: Vec<(Option<Box<CapabilityAccess>>, Box<CapabilityAccess>)> = {
            let in_progress = self.deltas_in_progress.borrow();
            let states = self.states.borrow();
            in_progress
                .iter()
                .map(|(app_id, delta)| {
                    (
                        states
                            .get(app_id)
                            .map(|state| state.clone_capability_access()),
                        delta.clone_capability_access(),
                    )
                })
                .collect()
        };
        for (state, delta) in &notifications {
            let account_id = self.account_id.borrow().clone();
            self.observers.notify(|observer| {
                observer.on_capability_access_update(&CapabilityAccessUpdate::new(
                    state.as_deref(),
                    Some(delta.as_ref()),
                    &account_id,
                ));
            });
        }

        {
            let in_progress = self.deltas_in_progress.borrow();
            let mut states = self.states.borrow_mut();
            for (app_id, delta) in in_progress.iter() {
                match states.get_mut(app_id) {
                    Some(state) => CapabilityAccessUpdate::merge(state, Some(delta.as_ref())),
                    None => {
                        states.insert(app_id.clone(), delta.clone_capability_access());
                    }
                }
            }
        }
        self.deltas_in_progress.borrow_mut().clear();
    }
}

impl Drop for AppCapabilityAccessCache {
    /// `~AppCapabilityAccessCache`: tells every observer that the cache is
    /// going away. The observers should have been removed by then.
    fn drop(&mut self) {
        let this: &AppCapabilityAccessCache = self;
        this.observers
            .notify(|observer| observer.on_app_capability_access_cache_will_be_destroyed(this));
        debug_assert!(this.observers.is_empty());
    }
}
