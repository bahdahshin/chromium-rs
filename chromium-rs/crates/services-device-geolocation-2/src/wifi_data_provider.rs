// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The callback list of a Wi-Fi data provider (`wifi_data_provider.h`,
//! `wifi_data_provider.cc`).
//!
//! `WifiDataProvider` in C++ is a base class. Its subclasses implement the
//! scanning. In Rust the scanning part is the [`WifiDataProviderBackend`]
//! trait, and [`WifiDataCallbacks`] holds the part that the base class owns.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Unbounded};
use std::rc::Rc;

use chromium_base::task::TaskQueue;

use crate::env::Env;
use crate::wifi_data::WifiData;

/// `WifiDataUpdateCallback`. A shared closure, so that the same callback can
/// be registered and removed by identity.
pub type WifiDataUpdateCallback = Rc<dyn Fn()>;

type CallbackMap = BTreeMap<usize, WifiDataUpdateCallback>;

/// The scanning part of a provider, implemented by each platform backend.
pub trait WifiDataProviderBackend {
    /// Starts looking for data. Callbacks get notified after this.
    fn start_data_provider(&mut self);
    /// Stops looking for data. Callbacks stop getting notified after this.
    fn stop_data_provider(&mut self);
    /// Whether scanning is delayed by the scanning policy.
    fn delayed_by_policy(&mut self) -> bool;
    /// Fills `data` with whatever the provider has, which may be nothing.
    /// Returns whether this is all the data the provider could ever get.
    fn get_data(&mut self, data: &mut WifiData) -> bool;
    fn force_rescan(&mut self);
}

/// The callback set of a `WifiDataProvider`. Callbacks are ordered by their
/// address, as `std::set<raw_ptr<...>>` orders them, so the order here is
/// the order of the `Rc` allocations, which is not guaranteed.
#[derive(Clone)]
pub struct WifiDataCallbacks {
    tasks: TaskQueue,
    callbacks: Rc<RefCell<CallbackMap>>,
}

fn key_of(callback: &WifiDataUpdateCallback) -> usize {
    Rc::as_ptr(callback).cast::<()>() as usize
}

impl WifiDataCallbacks {
    /// The client task runner is the current sequence. In Rust it is the
    /// queue in `env`, so the constructor takes it instead of looking it up.
    pub fn new(env: &Env) -> Self {
        Self {
            tasks: env.tasks.clone(),
            callbacks: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    /// Adds a callback. Adding one that is already there does nothing.
    pub fn add_callback(&self, callback: &WifiDataUpdateCallback) {
        self.callbacks
            .borrow_mut()
            .entry(key_of(callback))
            .or_insert_with(|| callback.clone());
    }

    /// Returns whether the callback was registered.
    pub fn remove_callback(&self, callback: &WifiDataUpdateCallback) -> bool {
        // Removed after the borrow ends. Dropping a callback may drop state
        // that holds more callbacks.
        let removed = self.callbacks.borrow_mut().remove(&key_of(callback));
        removed.is_some()
    }

    pub fn has_callbacks(&self) -> bool {
        !self.callbacks.borrow().is_empty()
    }

    /// Runs all callbacks by a posted task, so that the caller's stack
    /// unwinds before any client code runs. This avoids client re-entrancy.
    pub fn run_callbacks(&self) {
        let callbacks = self.callbacks.clone();
        self.tasks.post(move || do_run_callbacks(&callbacks));
    }
}

/// Runs the callbacks that are registered when each one is reached. A
/// callback that unregisters itself, or a later one, is handled: a removed
/// callback is not run after it is removed.
fn do_run_callbacks(callbacks: &RefCell<CallbackMap>) {
    // It is possible that all the callbacks went away while this task was
    // pending. Then the loop does nothing.
    let mut last: Option<usize> = None;
    loop {
        let next = {
            let map = callbacks.borrow();
            match last {
                None => map.iter().next().map(|(key, cb)| (*key, cb.clone())),
                Some(key) => map
                    .range((Excluded(key), Unbounded))
                    .next()
                    .map(|(key, cb)| (*key, cb.clone())),
            }
        };
        let Some((key, callback)) = next else {
            break;
        };
        // Moves past the callback before it runs, so that a callback that
        // unregisters itself does not stop the loop.
        last = Some(key);
        callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_registered_callbacks_once_per_post() {
        let env = Env::default();
        let callbacks = WifiDataCallbacks::new(&env);
        let count = Rc::new(RefCell::new(0));
        let counter = {
            let count = count.clone();
            Rc::new(move || *count.borrow_mut() += 1) as WifiDataUpdateCallback
        };
        callbacks.add_callback(&counter);
        callbacks.add_callback(&counter);
        assert!(callbacks.has_callbacks());
        callbacks.run_callbacks();
        assert_eq!(0, *count.borrow(), "callbacks run in a posted task");
        env.tasks.run_until_idle();
        assert_eq!(1, *count.borrow());
        assert!(callbacks.remove_callback(&counter));
        assert!(!callbacks.remove_callback(&counter));
        assert!(!callbacks.has_callbacks());
        callbacks.run_callbacks();
        env.tasks.run_until_idle();
        assert_eq!(1, *count.borrow());
    }

    #[test]
    fn callback_removing_a_later_one_skips_it() {
        let env = Env::default();
        let callbacks = WifiDataCallbacks::new(&env);
        let log = Rc::new(RefCell::new(Vec::new()));
        let later: WifiDataUpdateCallback = {
            let log = log.clone();
            Rc::new(move || log.borrow_mut().push("later"))
        };
        let first: WifiDataUpdateCallback = {
            let log = log.clone();
            let callbacks = callbacks.clone();
            let later = later.clone();
            Rc::new(move || {
                log.borrow_mut().push("first");
                callbacks.remove_callback(&later);
            })
        };
        // The order is by address, which the test does not control. If
        // `later` is reached first it runs, and then `first` removes nothing.
        // If `first` is reached first, `later` is skipped.
        callbacks.add_callback(&first);
        callbacks.add_callback(&later);
        callbacks.run_callbacks();
        env.tasks.run_until_idle();
        let log = log.borrow().clone();
        assert!(
            log == ["first"] || log == ["later", "first"],
            "unexpected log: {log:?}"
        );
    }
}
