// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/mutable_phone_model.h` and `.cc`.

use std::ops::Deref;

use super::browser_tabs_model::BrowserTabsModel;
use super::phone_model::PhoneModel;
use super::phone_status_model::PhoneStatusModel;

/// A [`PhoneModel`] whose fields can be set. Observers are told only when a
/// value changes.
pub struct MutablePhoneModel {
    base: PhoneModel,
}

impl Default for MutablePhoneModel {
    fn default() -> Self {
        Self::new()
    }
}

impl MutablePhoneModel {
    /// The constructor.
    pub fn new() -> Self {
        Self {
            base: PhoneModel::new(),
        }
    }

    pub fn set_phone_name(&self, phone_name: Option<String>) {
        if *self.base.phone_name_cell().borrow() == phone_name {
            return;
        }
        *self.base.phone_name_cell().borrow_mut() = phone_name;
        self.base.notify_model_changed();
    }

    pub fn set_phone_status_model(&self, phone_status_model: Option<PhoneStatusModel>) {
        if *self.base.phone_status_model_cell().borrow() == phone_status_model {
            chromeos_ash_s1::pa_log!(
                Info,
                "Skipping update PhoneStatusModel since new and old are same. They are {}",
                if phone_status_model.is_some() {
                    "not empty"
                } else {
                    "empty"
                }
            );
            return;
        }
        chromeos_ash_s1::pa_log!(Info, "Updating phone status model");
        *self.base.phone_status_model_cell().borrow_mut() = phone_status_model;
        self.base.notify_model_changed();
    }

    pub fn set_browser_tabs_model(&self, browser_tabs_model: Option<BrowserTabsModel>) {
        if *self.base.browser_tabs_model_cell().borrow() == browser_tabs_model {
            return;
        }
        *self.base.browser_tabs_model_cell().borrow_mut() = browser_tabs_model;
        self.base.notify_model_changed();
    }
}

impl Deref for MutablePhoneModel {
    type Target = PhoneModel;

    fn deref(&self) -> &PhoneModel {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::phonehub::phone_model::Observer;
    use crate::phonehub::phone_model_test_util::{
        create_fake_browser_tabs_model, create_fake_phone_status_model,
    };

    #[derive(Default)]
    struct FakeObserver {
        num_calls: Cell<usize>,
    }

    impl Observer for FakeObserver {
        fn on_model_changed(&self) {
            self.num_calls.set(self.num_calls.get() + 1);
        }
    }

    struct Fixture {
        model: MutablePhoneModel,
        fake_observer: Rc<FakeObserver>,
        observer: Rc<dyn Observer>,
    }

    impl Fixture {
        fn new() -> Self {
            let fake_observer = Rc::new(FakeObserver::default());
            let observer: Rc<dyn Observer> = fake_observer.clone();
            let model = MutablePhoneModel::new();
            model.add_observer(&observer);
            Self {
                model,
                fake_observer,
                observer,
            }
        }

        fn num_observer_calls(&self) -> usize {
            self.fake_observer.num_calls.get()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.model.remove_observer(&self.observer);
        }
    }

    #[test]
    fn phone_name() {
        let fixture = Fixture::new();
        let model = &fixture.model;
        let fake_phone_name = "Phone name".to_string();

        // Setting the default (null) name does not notify, since nothing changes.
        model.set_phone_name(None);
        assert_eq!(None, model.phone_name());
        assert_eq!(0, fixture.num_observer_calls());

        model.set_phone_name(Some(fake_phone_name.clone()));
        assert_eq!(Some(fake_phone_name.clone()), model.phone_name());
        assert_eq!(1, fixture.num_observer_calls());

        // The same name does not notify.
        model.set_phone_name(Some(fake_phone_name.clone()));
        assert_eq!(Some(fake_phone_name), model.phone_name());
        assert_eq!(1, fixture.num_observer_calls());

        model.set_phone_name(None);
        assert_eq!(None, model.phone_name());
        assert_eq!(2, fixture.num_observer_calls());
    }

    #[test]
    fn phone_status_model() {
        let fixture = Fixture::new();
        let model = &fixture.model;

        model.set_phone_status_model(None);
        assert_eq!(None, model.phone_status_model());
        assert_eq!(0, fixture.num_observer_calls());

        model.set_phone_status_model(Some(create_fake_phone_status_model()));
        assert_eq!(
            Some(create_fake_phone_status_model()),
            model.phone_status_model()
        );
        assert_eq!(1, fixture.num_observer_calls());

        model.set_phone_status_model(Some(create_fake_phone_status_model()));
        assert_eq!(
            Some(create_fake_phone_status_model()),
            model.phone_status_model()
        );
        assert_eq!(1, fixture.num_observer_calls());

        model.set_phone_status_model(None);
        assert_eq!(None, model.phone_status_model());
        assert_eq!(2, fixture.num_observer_calls());
    }

    #[test]
    fn browser_tabs_model() {
        let fixture = Fixture::new();
        let model = &fixture.model;

        model.set_browser_tabs_model(None);
        assert_eq!(None, model.browser_tabs_model());
        assert_eq!(0, fixture.num_observer_calls());

        model.set_browser_tabs_model(Some(create_fake_browser_tabs_model()));
        assert_eq!(
            Some(create_fake_browser_tabs_model()),
            model.browser_tabs_model()
        );
        assert_eq!(1, fixture.num_observer_calls());

        model.set_browser_tabs_model(Some(create_fake_browser_tabs_model()));
        assert_eq!(
            Some(create_fake_browser_tabs_model()),
            model.browser_tabs_model()
        );
        assert_eq!(1, fixture.num_observer_calls());

        model.set_browser_tabs_model(None);
        assert_eq!(None, model.browser_tabs_model());
        assert_eq!(2, fixture.num_observer_calls());
    }
}
