// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/advanced_protection/advanced_protection_status_manager.{h,cc}`.
//!
//! The C++ class is a base class: its two pure virtual methods are the trait
//! [`AdvancedProtectionStatus`], and the observer list and its notification are
//! [`AdvancedProtectionStatusManagerBase`]. The platform classes are not in
//! this crate.
//!
//! `KeyedService` is not ported here: the service's lifetime is the caller's.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `AdvancedProtectionStatusManager::StatusChangedObserver`.
///
/// The observer is held weakly by the manager, as the C++ observer list holds
/// a raw pointer that the observer removes itself from.
pub trait StatusChangedObserver {
    fn on_advanced_protection_status_changed(&self, enabled: bool);
}

/// The two pure virtual methods of `AdvancedProtectionStatusManager`.
pub trait AdvancedProtectionStatus {
    /// Sets the enrolment state that the platform reports. For tests.
    fn set_advanced_protection_status_for_testing(&self, enrolled: bool);

    /// Returns whether the unconsented primary account of the associated
    /// profile is under Advanced Protection.
    fn is_under_advanced_protection(&self) -> bool;
}

/// The observer list of `AdvancedProtectionStatusManager`.
#[derive(Default)]
pub struct AdvancedProtectionStatusManagerBase {
    observers: ObserverList<dyn StatusChangedObserver>,
}

impl AdvancedProtectionStatusManagerBase {
    /// Creates a manager with no observers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an observer. Adding the same observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn StatusChangedObserver>) {
        self.observers.add(observer);
    }

    /// Removes an observer.
    pub fn remove_observer(&self, observer: &Rc<dyn StatusChangedObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyObserversStatusChanged`: calls `is_under_advanced_protection` once,
    /// then tells each observer the result, in the order they were added.
    pub fn notify_observers_status_changed(
        &self,
        is_under_advanced_protection: impl FnOnce() -> bool,
    ) {
        let enabled = is_under_advanced_protection();
        self.observers
            .notify(|observer| observer.on_advanced_protection_status_changed(enabled));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Records every notification it gets.
    #[derive(Default)]
    struct Recorder {
        seen: RefCell<Vec<bool>>,
    }

    impl StatusChangedObserver for Recorder {
        fn on_advanced_protection_status_changed(&self, enabled: bool) {
            self.seen.borrow_mut().push(enabled);
        }
    }

    fn as_observer(recorder: &Rc<Recorder>) -> Rc<dyn StatusChangedObserver> {
        recorder.clone()
    }

    #[test]
    fn notifies_observers_with_current_status() {
        let manager = AdvancedProtectionStatusManagerBase::new();
        let first = Rc::new(Recorder::default());
        let second = Rc::new(Recorder::default());
        manager.add_observer(&as_observer(&first));
        manager.add_observer(&as_observer(&second));

        let calls = Cell::new(0);
        manager.notify_observers_status_changed(|| {
            calls.set(calls.get() + 1);
            true
        });
        assert_eq!(1, calls.get());
        assert_eq!(vec![true], *first.seen.borrow());
        assert_eq!(vec![true], *second.seen.borrow());
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let manager = AdvancedProtectionStatusManagerBase::new();
        let observer = Rc::new(Recorder::default());
        let handle = as_observer(&observer);
        manager.add_observer(&handle);
        manager.remove_observer(&handle);
        manager.notify_observers_status_changed(|| false);
        assert!(observer.seen.borrow().is_empty());
    }

    #[test]
    fn adding_twice_notifies_once() {
        let manager = AdvancedProtectionStatusManagerBase::new();
        let observer = Rc::new(Recorder::default());
        let handle = as_observer(&observer);
        manager.add_observer(&handle);
        manager.add_observer(&handle);
        manager.notify_observers_status_changed(|| false);
        assert_eq!(vec![false], *observer.seen.borrow());
    }
}
