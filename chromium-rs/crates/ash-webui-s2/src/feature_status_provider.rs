// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/feature_status_provider.{h,cc}`.
//!
//! The C++ base class keeps the observer list. Here the provider implements
//! [`FeatureStatusProvider::get_status`] and
//! [`FeatureStatusProvider::observer_list`], and the other methods are default
//! methods of the trait.

use std::rc::Rc;

use ash_public_s2::feature_status::FeatureStatus;
use chromium_base::observers::ObserverList;

/// `FeatureStatusProvider::Observer`.
pub trait FeatureStatusObserver {
    /// Called when the status has changed; use `get_status()` for the new status.
    fn on_feature_status_changed(&self);
}

/// `ash::eche_app::FeatureStatusProvider`.
pub trait FeatureStatusProvider {
    /// The current status.
    fn get_status(&self) -> FeatureStatus;

    /// The observer list that the provider keeps (`observer_list_`).
    fn observer_list(&self) -> &ObserverList<dyn FeatureStatusObserver>;

    /// `AddObserver`. Adding an observer again has no effect.
    fn add_observer(&self, observer: &Rc<dyn FeatureStatusObserver>) {
        self.observer_list().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn FeatureStatusObserver>) {
        self.observer_list().remove(observer);
    }

    /// `NotifyStatusChanged`. Observers are called in the order they were
    /// added, and observers may be added or removed while this runs, as in
    /// `NotifyAllowReentrancyUntriaged`.
    fn notify_status_changed(&self) {
        self.observer_list()
            .notify(|observer| observer.on_feature_status_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Counter {
        calls: Cell<u32>,
    }

    impl FeatureStatusObserver for Counter {
        fn on_feature_status_changed(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    struct Provider {
        status: Cell<FeatureStatus>,
        observers: ObserverList<dyn FeatureStatusObserver>,
    }

    impl FeatureStatusProvider for Provider {
        fn get_status(&self) -> FeatureStatus {
            self.status.get()
        }

        fn observer_list(&self) -> &ObserverList<dyn FeatureStatusObserver> {
            &self.observers
        }
    }

    fn provider(status: FeatureStatus) -> Provider {
        Provider {
            status: Cell::new(status),
            observers: ObserverList::default(),
        }
    }

    #[test]
    fn notifies_added_observers_only() {
        let provider = provider(FeatureStatus::Disabled);
        let observer = Rc::new(Counter {
            calls: Cell::new(0),
        });
        let observer_dyn: Rc<dyn FeatureStatusObserver> = observer.clone();

        provider.notify_status_changed();
        assert_eq!(observer.calls.get(), 0);

        provider.add_observer(&observer_dyn);
        provider.add_observer(&observer_dyn);
        provider.status.set(FeatureStatus::Connected);
        provider.notify_status_changed();
        assert_eq!(observer.calls.get(), 1);
        assert_eq!(provider.get_status(), FeatureStatus::Connected);

        provider.remove_observer(&observer_dyn);
        provider.notify_status_changed();
        assert_eq!(observer.calls.get(), 1);
    }

    #[test]
    fn observer_can_add_another_during_notification() {
        struct Adder {
            provider: Rc<RefCell<Option<Rc<Provider>>>>,
            late: Rc<Counter>,
            calls: Cell<u32>,
        }
        impl FeatureStatusObserver for Adder {
            fn on_feature_status_changed(&self) {
                self.calls.set(self.calls.get() + 1);
                if let Some(provider) = self.provider.borrow().as_ref() {
                    let late: Rc<dyn FeatureStatusObserver> = self.late.clone();
                    provider.add_observer(&late);
                }
            }
        }

        let provider_cell = Rc::new(RefCell::new(None));
        let late = Rc::new(Counter {
            calls: Cell::new(0),
        });
        let adder = Rc::new(Adder {
            provider: provider_cell.clone(),
            late: late.clone(),
            calls: Cell::new(0),
        });
        let provider = Rc::new(provider(FeatureStatus::Connected));
        *provider_cell.borrow_mut() = Some(provider.clone());
        let adder_dyn: Rc<dyn FeatureStatusObserver> = adder.clone();
        provider.add_observer(&adder_dyn);

        provider.notify_status_changed();
        assert_eq!(adder.calls.get(), 1);
        assert_eq!(late.calls.get(), 1);
    }
}
