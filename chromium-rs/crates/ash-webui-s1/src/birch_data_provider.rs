// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/birch/birch_data_provider.{h,cc}`.
//!
//! The C++ class has a virtual `RequestBirchDataFetch` and a base class that
//! keeps the changed callback. The base is [`BirchDataProviderBase`], which a
//! provider holds, and [`BirchDataProvider`] is the virtual part.

use std::cell::RefCell;
use std::rc::Rc;

/// The state that `BirchDataProvider` keeps: the changed callback.
#[derive(Default)]
pub struct BirchDataProviderBase {
    /// `data_provider_changed_callback_`. Shared so that it can run without a
    /// borrow of this object held.
    data_provider_changed_callback: RefCell<Option<Rc<dyn Fn()>>>,
}

impl BirchDataProviderBase {
    /// `SetDataProviderChangedCallback`. Panics if a callback is already set,
    /// as `CHECK` does.
    pub fn set_data_provider_changed_callback(&self, callback: impl Fn() + 'static) {
        let mut slot = self.data_provider_changed_callback.borrow_mut();
        assert!(slot.is_none());
        *slot = Some(Rc::new(callback));
    }

    /// `ResetDataProviderChangedCallback`. The callback is dropped after the
    /// borrow ends.
    pub fn reset_data_provider_changed_callback(&self) {
        let old = self.data_provider_changed_callback.borrow_mut().take();
        drop(old);
    }

    /// `NotifyDataProviderChanged`: runs the changed callback, if there is one.
    pub fn notify_data_provider_changed(&self) {
        let callback = self.data_provider_changed_callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `ash::BirchDataProvider`: a source of birch data.
pub trait BirchDataProvider {
    /// The state that the base class keeps.
    fn base(&self) -> &BirchDataProviderBase;

    /// `RequestBirchDataFetch`: starts fetching data. The provider adds the data
    /// to the BirchModel after the fetch completes.
    fn request_birch_data_fetch(&self);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeProvider {
        base: BirchDataProviderBase,
        fetches: Cell<usize>,
    }

    impl BirchDataProvider for FakeProvider {
        fn base(&self) -> &BirchDataProviderBase {
            &self.base
        }

        fn request_birch_data_fetch(&self) {
            self.fetches.set(self.fetches.get() + 1);
            self.base.notify_data_provider_changed();
        }
    }

    #[test]
    fn changed_callback_runs_on_notify() {
        let provider = FakeProvider {
            base: BirchDataProviderBase::default(),
            fetches: Cell::new(0),
        };
        let calls = Rc::new(Cell::new(0));
        let calls_in_callback = Rc::clone(&calls);
        provider.base().set_data_provider_changed_callback(move || {
            calls_in_callback.set(calls_in_callback.get() + 1);
        });
        provider.request_birch_data_fetch();
        provider.base().notify_data_provider_changed();
        assert_eq!(1, provider.fetches.get());
        assert_eq!(2, calls.get());
    }

    #[test]
    fn notify_without_callback_does_nothing() {
        let base = BirchDataProviderBase::default();
        base.notify_data_provider_changed();
    }

    #[test]
    fn reset_removes_the_callback() {
        let base = BirchDataProviderBase::default();
        let calls = Rc::new(Cell::new(0));
        let calls_in_callback = Rc::clone(&calls);
        base.set_data_provider_changed_callback(move || {
            calls_in_callback.set(calls_in_callback.get() + 1);
        });
        base.reset_data_provider_changed_callback();
        base.notify_data_provider_changed();
        assert_eq!(0, calls.get());
        // Resetting again, with no callback, does nothing.
        base.reset_data_provider_changed_callback();
        // A new callback may be set after a reset.
        base.set_data_provider_changed_callback(|| {});
    }

    #[test]
    #[should_panic]
    fn second_callback_is_refused() {
        let base = BirchDataProviderBase::default();
        base.set_data_provider_changed_callback(|| {});
        base.set_data_provider_changed_callback(|| {});
    }
}
