// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/public/cpp/oobe_completion_tracker.{h,cc}`.
//!
//! The observers are kept in an `ObserverList`, which holds them weakly, as
//! the C++ `base::ObserverList` holds raw pointers that the owner removes.

use chromium_base::observers::ObserverList;
use std::rc::Rc;

/// `OobeCompletionTracker::Observer`.
pub trait OobeCompletionObserver {
    /// Called when OOBE is completed.
    fn on_oobe_completed(&self);
}

/// Tells its observers when the OOBE screen has been shown.
#[derive(Default)]
pub struct OobeCompletionTracker {
    observer_list: ObserverList<dyn OobeCompletionObserver>,
}

impl OobeCompletionTracker {
    /// Creates a tracker with no observers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `observer`. The tracker holds it weakly.
    pub fn add_observer(&self, observer: &Rc<dyn OobeCompletionObserver>) {
        self.observer_list.add(observer);
    }

    /// Removes `observer`.
    pub fn remove_observer(&self, observer: &Rc<dyn OobeCompletionObserver>) {
        self.observer_list.remove(observer);
    }

    /// `MarkOobeShown`: calls `on_oobe_completed` on each observer.
    pub fn mark_oobe_shown(&self) {
        self.observer_list
            .notify(|observer| observer.on_oobe_completed());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[derive(Default)]
    struct FakeObserver {
        calls: Cell<u32>,
    }

    impl OobeCompletionObserver for FakeObserver {
        fn on_oobe_completed(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn observers_are_notified_once_per_mark() {
        let tracker = OobeCompletionTracker::new();
        let observer = Rc::new(FakeObserver::default());
        let dyn_observer: Rc<dyn OobeCompletionObserver> = observer.clone();
        tracker.add_observer(&dyn_observer);

        tracker.mark_oobe_shown();
        assert_eq!(1, observer.calls.get());
        tracker.mark_oobe_shown();
        assert_eq!(2, observer.calls.get());
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let tracker = OobeCompletionTracker::new();
        let observer = Rc::new(FakeObserver::default());
        let dyn_observer: Rc<dyn OobeCompletionObserver> = observer.clone();
        tracker.add_observer(&dyn_observer);
        tracker.remove_observer(&dyn_observer);

        tracker.mark_oobe_shown();
        assert_eq!(0, observer.calls.get());
    }

    #[test]
    fn dropped_observer_is_not_notified() {
        let tracker = OobeCompletionTracker::new();
        let observer: Rc<dyn OobeCompletionObserver> = Rc::new(FakeObserver::default());
        tracker.add_observer(&observer);
        drop(observer);
        // The list holds the observer weakly, so this does not call anything.
        tracker.mark_oobe_shown();
    }
}
