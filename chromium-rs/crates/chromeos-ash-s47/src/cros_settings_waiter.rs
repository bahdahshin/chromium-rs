// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/cros_settings_waiter.cc`.
//!
//! The C++ class uses the global `ash::CrosSettings` and a `base::RunLoop`.
//! Here the settings service is passed in as a [`CrosSettings`] value, and the
//! run loop is a latch: `wait` returns once any observed setting has changed,
//! also when that happened before `wait` was called, as `RunLoop::Quit` does.

use std::sync::{Arc, Condvar, Mutex};

/// The part of `ash::CrosSettings` that the waiter uses.
pub trait CrosSettings {
    /// What keeps an observer registered. Dropping it removes the observer.
    type Subscription;

    /// Calls `on_changed` when the setting named `setting` is updated.
    fn add_settings_observer(
        &self,
        setting: &str,
        on_changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self::Subscription;
}

/// A one-shot latch that stays open once it has been opened.
#[derive(Default)]
struct Latch {
    quit: Mutex<bool>,
    condvar: Condvar,
}

impl Latch {
    fn quit(&self) {
        let mut quit = self
            .quit
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *quit = true;
        self.condvar.notify_all();
    }

    fn wait(&self) {
        let mut quit = self
            .quit
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while !*quit {
            quit = self
                .condvar
                .wait(quit)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

/// Waits for the update of one or more cros settings.
pub struct CrosSettingsWaiter<S: CrosSettings> {
    latch: Arc<Latch>,
    subscriptions: Vec<S::Subscription>,
}

impl<S: CrosSettings> CrosSettingsWaiter<S> {
    /// Sets up the waiter to wait for the cros settings in `settings`. It stops
    /// waiting when any of them is updated.
    pub fn new(cros_settings: &S, settings: &[&str]) -> Self {
        let latch = Arc::new(Latch::default());
        let subscriptions = settings
            .iter()
            .map(|setting| {
                let latch = Arc::clone(&latch);
                cros_settings.add_settings_observer(setting, Box::new(move || latch.quit()))
            })
            .collect();
        Self {
            latch,
            subscriptions,
        }
    }

    /// Waits for the update of the settings passed to the constructor. Returns
    /// at once if one of them was already updated.
    pub fn wait(&self) {
        self.latch.wait();
    }
}

impl<S: CrosSettings> Drop for CrosSettingsWaiter<S> {
    /// Removes the observers, as the destructor of the subscription vector does.
    fn drop(&mut self) {
        self.subscriptions.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    type Observer = Rc<dyn Fn() + Send + Sync>;

    /// Keeps the observers it hands out, and calls them on request.
    #[derive(Default)]
    struct FakeCrosSettings {
        observers: RefCell<Vec<(String, Observer)>>,
    }

    impl FakeCrosSettings {
        fn notify(&self, setting: &str) {
            for (name, observer) in self.observers.borrow().iter() {
                if name == setting {
                    observer();
                }
            }
        }
    }

    impl CrosSettings for FakeCrosSettings {
        type Subscription = ();

        fn add_settings_observer(
            &self,
            setting: &str,
            on_changed: Box<dyn Fn() + Send + Sync>,
        ) -> Self::Subscription {
            self.observers
                .borrow_mut()
                .push((setting.to_string(), Rc::from(on_changed)));
        }
    }

    #[test]
    fn wait_returns_after_a_setting_changes() {
        let settings = FakeCrosSettings::default();
        let waiter = CrosSettingsWaiter::new(&settings, &["a", "b"]);
        settings.notify("b");
        waiter.wait();
    }

    #[test]
    fn wait_returns_at_once_when_the_change_came_before() {
        let settings = FakeCrosSettings::default();
        let waiter = CrosSettingsWaiter::new(&settings, &["a"]);
        settings.notify("a");
        settings.notify("a");
        waiter.wait();
        waiter.wait();
    }

    #[test]
    fn only_the_given_settings_are_observed() {
        let settings = FakeCrosSettings::default();
        let _waiter = CrosSettingsWaiter::new(&settings, &["a"]);
        assert_eq!(settings.observers.borrow().len(), 1);
        assert_eq!(settings.observers.borrow()[0].0, "a");
    }
}
