// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/key_data_provider.{h,cc}`: the interface
//! of the providers of [`KeyData`], and the list of their observers.
//!
//! The C++ class holds `base::ObserverList`. Here that list is a field that the
//! implementor gives: [`KeyDataProvider::observers`]. The methods that the C++
//! base implements are default methods.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

use super::key_data::KeyData;

/// `KeyDataProvider::Observer`: told when the keys are ready.
pub trait KeyDataProviderObserver {
    /// Called when the key is ready.
    fn on_key_ready(&self);
}

/// The interface of the providers of [`KeyData`].
pub trait KeyDataProvider {
    /// The observers that are told when the key is ready.
    fn observers(&self) -> &ObserverList<dyn KeyDataProviderObserver>;

    /// `KeyDataProvider::AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn KeyDataProviderObserver>) {
        self.observers().add(observer);
    }

    /// `KeyDataProvider::RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn KeyDataProviderObserver>) {
        self.observers().remove(observer);
    }

    /// Whether the keys are ready.
    fn is_ready(&mut self) -> bool;

    /// Whether the keys of the profile are ready. Not by default.
    fn is_profile_ready(&mut self) -> bool {
        false
    }

    /// The id of the project named `project_name`, if there is one.
    fn get_id(&mut self, project_name: &str) -> Option<u64>;

    /// The secondary id of the project named `project_name`. None by default.
    fn get_secondary_id(&mut self, _project_name: &str) -> Option<u64> {
        None
    }

    /// The keys of the project named `project_name`, if there are any.
    fn get_key_data(&mut self, project_name: &str) -> Option<&mut KeyData>;

    /// Deletes all keys.
    fn purge(&mut self);

    /// `KeyDataProvider::NotifyKeyReady`: calls `OnKeyReady()` on each observer.
    fn notify_key_ready(&self) {
        self.observers().notify(|observer| observer.on_key_ready());
    }
}
