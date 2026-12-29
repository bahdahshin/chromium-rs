// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/phone_model.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

use super::browser_tabs_model::BrowserTabsModel;
use super::phone_status_model::PhoneStatusModel;

/// `PhoneModel::Observer`.
pub trait Observer {
    /// Some part of the model has changed.
    fn on_model_changed(&self);
}

/// The model of the phone used for Phone Hub.
///
/// The getters return copies, so that an observer can read the model while the
/// model is changing. Each field is `None` when the phone is disconnected.
pub struct PhoneModel {
    phone_name: RefCell<Option<String>>,
    phone_status_model: RefCell<Option<PhoneStatusModel>>,
    browser_tabs_model: RefCell<Option<BrowserTabsModel>>,
    observers: ObserverList<dyn Observer>,
}

impl PhoneModel {
    /// The constructor. In C++ it is protected: [`super::mutable_phone_model::MutablePhoneModel`]
    /// is the only subclass.
    pub(crate) fn new() -> Self {
        Self {
            phone_name: RefCell::new(None),
            phone_status_model: RefCell::new(None),
            browser_tabs_model: RefCell::new(None),
            observers: ObserverList::default(),
        }
    }

    pub fn phone_name(&self) -> Option<String> {
        self.phone_name.borrow().clone()
    }

    pub fn phone_status_model(&self) -> Option<PhoneStatusModel> {
        self.phone_status_model.borrow().clone()
    }

    pub fn browser_tabs_model(&self) -> Option<BrowserTabsModel> {
        self.browser_tabs_model.borrow().clone()
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `NotifyModelChanged`. Callers must not hold a borrow of the fields.
    pub(crate) fn notify_model_changed(&self) {
        self.observers
            .notify(|observer| observer.on_model_changed());
    }

    pub(crate) fn phone_name_cell(&self) -> &RefCell<Option<String>> {
        &self.phone_name
    }

    pub(crate) fn phone_status_model_cell(&self) -> &RefCell<Option<PhoneStatusModel>> {
        &self.phone_status_model
    }

    pub(crate) fn browser_tabs_model_cell(&self) -> &RefCell<Option<BrowserTabsModel>> {
        &self.browser_tabs_model
    }
}
