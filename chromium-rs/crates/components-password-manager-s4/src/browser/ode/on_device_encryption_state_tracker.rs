// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/ode/on_device_encryption_state_tracker.{h,cc}`.
//!
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported: the tracker holds `Rc`s, so
//! it is not `Send` and cannot leave the thread it was made on.

use chromium_base::observers::ObserverList;
use std::rc::Rc;

/// `password_manager::OnDeviceEncryptionState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OnDeviceEncryptionState {
    /// Not yet enough information to know the actual on-device encryption state.
    #[default]
    OnDeviceEncryptionStateNotAvailable,
    /// On-device encryption is not enabled for the user.
    OnDeviceEncryptionNotEnabled,
    /// On-device encryption is enabled, but the device is not ready (locked).
    DeviceNotReady,
    /// On-device encryption is enabled, and the device is ready (unlocked).
    DeviceReady,
    /// The user disabled syncing of passwords and passkeys.
    PasswordAndPasskeySyncDisabled,
    /// The profile is not signed in to a primary Google account.
    ProfileNotSignedIn,
    /// The profile has an account, but re-auth is required (sync is paused).
    ProfileSignInPending,
}

/// `OnDeviceEncryptionStateTracker::Observer`.
pub trait OnDeviceEncryptionStateObserver {
    /// Notifies the observer when the encryption state changes.
    fn on_device_encryption_state_changed(
        &self,
        previous_state: OnDeviceEncryptionState,
        new_state: OnDeviceEncryptionState,
    );

    /// Notifies the observer that the tracker is shutting down. Observers that
    /// outlive the tracker should clear their references to it here.
    fn on_device_encryption_state_tracker_shutting_down(&self);
}

/// `password_manager::OnDeviceEncryptionStateTracker`.
pub struct OnDeviceEncryptionStateTracker {
    state: OnDeviceEncryptionState,
    observer_list: Rc<ObserverList<dyn OnDeviceEncryptionStateObserver>>,
}

impl Default for OnDeviceEncryptionStateTracker {
    fn default() -> Self {
        Self {
            state: OnDeviceEncryptionState::OnDeviceEncryptionStateNotAvailable,
            observer_list: Rc::new(ObserverList::default()),
        }
    }
}

impl OnDeviceEncryptionStateTracker {
    /// `OnDeviceEncryptionStateTracker()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver()`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>) {
        self.observer_list.remove(observer);
    }

    /// `GetEncryptionState()`.
    pub fn get_encryption_state(&self) -> OnDeviceEncryptionState {
        self.state
    }

    /// `SetStateForTesting()`.
    pub fn set_state_for_testing(&mut self, new_state: OnDeviceEncryptionState) {
        self.set_state(new_state);
    }

    /// `SetState()`: sets the state and notifies the observers if it changed.
    /// The observers are called in the order they were added.
    pub fn set_state(&mut self, new_state: OnDeviceEncryptionState) {
        if self.state == new_state {
            return;
        }
        let previous_state = std::mem::replace(&mut self.state, new_state);
        self.observer_list.notify(|observer| {
            observer.on_device_encryption_state_changed(previous_state, new_state);
        });
    }
}

impl Drop for OnDeviceEncryptionStateTracker {
    fn drop(&mut self) {
        self.observer_list
            .notify(|observer| observer.on_device_encryption_state_tracker_shutting_down());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct MockObserver {
        changes: RefCell<Vec<(OnDeviceEncryptionState, OnDeviceEncryptionState)>>,
        shutdowns: Cell<u32>,
        // Called during shutdown, like the `WillOnce` actions of the C++ test.
        on_shutdown: RefCell<Option<Box<dyn Fn()>>>,
    }

    impl OnDeviceEncryptionStateObserver for MockObserver {
        fn on_device_encryption_state_changed(
            &self,
            previous_state: OnDeviceEncryptionState,
            new_state: OnDeviceEncryptionState,
        ) {
            self.changes.borrow_mut().push((previous_state, new_state));
        }

        fn on_device_encryption_state_tracker_shutting_down(&self) {
            self.shutdowns.set(self.shutdowns.get() + 1);
            if let Some(action) = self.on_shutdown.borrow().as_ref() {
                action();
            }
        }
    }

    use OnDeviceEncryptionState::*;

    fn as_observer(observer: &Rc<MockObserver>) -> Rc<dyn OnDeviceEncryptionStateObserver> {
        observer.clone()
    }

    #[test]
    fn initial_state_is_not_available() {
        let tracker = OnDeviceEncryptionStateTracker::new();
        assert_eq!(
            tracker.get_encryption_state(),
            OnDeviceEncryptionStateNotAvailable
        );
    }

    #[test]
    fn notifies_observer_on_state_change() {
        let mut tracker = OnDeviceEncryptionStateTracker::new();
        let observer = Rc::new(MockObserver::default());
        tracker.add_observer(&as_observer(&observer));

        tracker.set_state_for_testing(DeviceReady);
        assert_eq!(tracker.get_encryption_state(), DeviceReady);
        tracker.set_state_for_testing(DeviceNotReady);
        assert_eq!(tracker.get_encryption_state(), DeviceNotReady);

        assert_eq!(
            *observer.changes.borrow(),
            vec![
                (OnDeviceEncryptionStateNotAvailable, DeviceReady),
                (DeviceReady, DeviceNotReady),
            ]
        );
        tracker.remove_observer(&as_observer(&observer));
    }

    #[test]
    fn does_not_notify_on_duplicate_state() {
        let mut tracker = OnDeviceEncryptionStateTracker::new();
        let observer = Rc::new(MockObserver::default());
        tracker.add_observer(&as_observer(&observer));

        tracker.set_state_for_testing(OnDeviceEncryptionStateNotAvailable);
        tracker.set_state_for_testing(DeviceReady);
        tracker.set_state_for_testing(DeviceReady);

        assert_eq!(
            *observer.changes.borrow(),
            vec![(OnDeviceEncryptionStateNotAvailable, DeviceReady)]
        );
        tracker.remove_observer(&as_observer(&observer));
    }

    #[test]
    fn does_not_notify_after_observer_removed() {
        let mut tracker = OnDeviceEncryptionStateTracker::new();
        let observer = Rc::new(MockObserver::default());
        tracker.add_observer(&as_observer(&observer));
        tracker.remove_observer(&as_observer(&observer));

        tracker.set_state_for_testing(DeviceReady);
        assert!(observer.changes.borrow().is_empty());
    }

    #[test]
    fn notifies_shutting_down_on_destruction() {
        let observer = Rc::new(MockObserver::default());
        {
            let tracker = OnDeviceEncryptionStateTracker::new();
            tracker.add_observer(&as_observer(&observer));
            assert_eq!(observer.shutdowns.get(), 0);
        }
        assert_eq!(observer.shutdowns.get(), 1);
    }

    #[test]
    fn observer_can_remove_self_during_shutting_down() {
        let observer1 = Rc::new(MockObserver::default());
        let observer2 = Rc::new(MockObserver::default());
        let list: Rc<ObserverList<dyn OnDeviceEncryptionStateObserver>> =
            Rc::new(ObserverList::default());
        {
            let tracker = OnDeviceEncryptionStateTracker {
                state: OnDeviceEncryptionStateNotAvailable,
                observer_list: list.clone(),
            };
            list.add(&as_observer(&observer1));
            list.add(&as_observer(&observer2));

            let list1 = list.clone();
            let obs1 = as_observer(&observer1);
            *observer1.on_shutdown.borrow_mut() = Some(Box::new(move || {
                list1.remove(&obs1);
            }));
            let list2 = list.clone();
            let obs2 = as_observer(&observer2);
            *observer2.on_shutdown.borrow_mut() = Some(Box::new(move || {
                list2.remove(&obs2);
            }));
            drop(tracker);
        }
        assert_eq!(observer1.shutdowns.get(), 1);
        assert_eq!(observer2.shutdowns.get(), 1);
    }
}
