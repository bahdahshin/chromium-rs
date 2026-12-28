// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/onboarding_ui_tracker.{h,cc}`.
//!
//! The C++ class has pure virtual methods and a `base::ObserverList`, so it
//! is a trait with the observer list as a required method. The C++ base-class
//! methods `AddObserver`, `RemoveObserver` and `NotifyShouldShowOnboardingUiChanged`
//! are default methods here.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `OnboardingUiTracker::Observer`.
pub trait OnboardingUiObserver {
    /// `OnShouldShowOnboardingUiChanged`.
    fn on_should_show_onboarding_ui_changed(&self);
}

/// `ash::phonehub::OnboardingUiTracker`.
pub trait OnboardingUiTracker {
    /// The observers that [`add_observer`](Self::add_observer) adds to. An
    /// implementor keeps an [`ObserverList`] and returns it here.
    fn observer_list(&self) -> &ObserverList<dyn OnboardingUiObserver>;

    /// `ShouldShowOnboardingUi`: whether the setup UI should be shown.
    fn should_show_onboarding_ui(&self) -> bool;

    /// `DismissSetupUi`: after this call, [`should_show_onboarding_ui`](Self::should_show_onboarding_ui)
    /// is false for this user on this device.
    fn dismiss_setup_ui(&mut self);

    /// `HandleGetStarted`: the user clicked the get started button.
    fn handle_get_started(&mut self, is_icon_clicked_when_nudge_visible: bool);

    /// `AddObserver`. Adding an observer again has no effect.
    fn add_observer(&self, observer: &Rc<dyn OnboardingUiObserver>) {
        self.observer_list().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn OnboardingUiObserver>) {
        self.observer_list().remove(observer);
    }

    /// `NotifyShouldShowOnboardingUiChanged`: calls every observer, in order.
    fn notify_should_show_onboarding_ui_changed(&self) {
        self.observer_list()
            .notify(|observer| observer.on_should_show_onboarding_ui_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct FakeTracker {
        observers: ObserverList<dyn OnboardingUiObserver>,
        show: Cell<bool>,
        get_started_calls: RefCell<Vec<bool>>,
    }

    impl OnboardingUiTracker for FakeTracker {
        fn observer_list(&self) -> &ObserverList<dyn OnboardingUiObserver> {
            &self.observers
        }
        fn should_show_onboarding_ui(&self) -> bool {
            self.show.get()
        }
        fn dismiss_setup_ui(&mut self) {
            self.show.set(false);
        }
        fn handle_get_started(&mut self, is_icon_clicked_when_nudge_visible: bool) {
            self.get_started_calls
                .borrow_mut()
                .push(is_icon_clicked_when_nudge_visible);
        }
    }

    #[derive(Default)]
    struct CountingObserver {
        calls: Cell<u32>,
    }

    impl OnboardingUiObserver for CountingObserver {
        fn on_should_show_onboarding_ui_changed(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn notify_calls_added_observers_and_skips_removed_ones() {
        let tracker = FakeTracker::default();
        let observer = Rc::new(CountingObserver::default());
        let dyn_observer: Rc<dyn OnboardingUiObserver> = observer.clone();
        tracker.add_observer(&dyn_observer);
        tracker.notify_should_show_onboarding_ui_changed();
        assert_eq!(observer.calls.get(), 1);
        tracker.remove_observer(&dyn_observer);
        tracker.notify_should_show_onboarding_ui_changed();
        assert_eq!(observer.calls.get(), 1);
    }

    #[test]
    fn dismiss_hides_the_setup_ui() {
        let mut tracker = FakeTracker::default();
        tracker.show.set(true);
        tracker.dismiss_setup_ui();
        assert!(!tracker.should_show_onboarding_ui());
    }

    #[test]
    fn handle_get_started_passes_the_icon_flag() {
        let mut tracker = FakeTracker::default();
        tracker.handle_get_started(true);
        tracker.handle_get_started(false);
        assert_eq!(*tracker.get_started_calls.borrow(), vec![true, false]);
    }
}
