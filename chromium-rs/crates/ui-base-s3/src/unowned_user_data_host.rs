// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/unowned_user_data/unowned_user_data_host.h` and `.cc`.
//!
//! An [`UnownedUserDataHost`] lets objects find other objects of their owner by
//! key, without owning them. The C++ host stores raw pointers. Here it stores
//! `Weak` references, so a value that is dropped is no longer found, and the
//! host never keeps data alive.
//!
//! The host is shared as an `Rc`, so that the guard of each value can keep it
//! alive; see [`crate::scoped_unowned_user_data`].

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use crate::typed_identifier::TypedIdentifier;

crate::unique_identifier_type!(
    /// `UnownedUserDataHost::UntypedKey`: the key of one value in a host.
    pub UntypedKey
);

/// `UnownedUserDataHost::Key<T>`: a key of values of type `T`.
pub type Key<T> = TypedIdentifier<UntypedKey, T>;

/// `ui::UnownedUserDataHost`: the values that are registered under keys.
#[derive(Default)]
pub struct UnownedUserDataHost {
    map: RefCell<BTreeMap<UntypedKey, Weak<dyn Any>>>,
}

impl UnownedUserDataHost {
    /// `UnownedUserDataHost()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Set(PassKey<T>, Key<T>, T&)`, restricted to this crate. The value is
    /// registered with a weak reference.
    ///
    /// # Panics
    ///
    /// Panics if the key is already used (`CHECK(inserted)`).
    pub(crate) fn set<T: Any>(&self, key: Key<T>, data: Weak<T>) {
        self.set_impl(key.identifier(), data);
    }

    /// `Erase(PassKey<T>, Key<T>)`, restricted to this crate.
    ///
    /// # Panics
    ///
    /// Panics if the key is not in the host (`CHECK(erased)`).
    pub(crate) fn erase<T: Any>(&self, key: Key<T>) {
        self.erase_impl(key.identifier());
    }

    /// `Get(PassKey<T>, Key<T>)`, restricted to this crate: the value for the key,
    /// or none if there is none, or if it was dropped.
    pub(crate) fn get<T: Any>(&self, key: Key<T>) -> Option<Rc<T>> {
        self.get_impl(key.identifier())
            .and_then(|data| data.downcast::<T>().ok())
    }

    fn set_impl(&self, key: UntypedKey, data: Weak<dyn Any>) {
        let previous = self.map.borrow_mut().insert(key, data);
        assert!(
            previous.is_none(),
            "Attempted to reinsert data for key: {}",
            key.get_name()
        );
    }

    fn erase_impl(&self, key: UntypedKey) {
        let removed = self.map.borrow_mut().remove(&key);
        assert!(
            removed.is_some(),
            "Erasing invalid data for key: {}",
            key.get_name()
        );
    }

    /// The value for the key, upgraded. The borrow of the map ends before the
    /// `Rc` is returned, so the value may use the host.
    fn get_impl(&self, key: UntypedKey) -> Option<Rc<dyn Any>> {
        let weak = self.map.borrow().get(&key).cloned();
        weak.and_then(|weak| weak.upgrade())
    }
}

impl Drop for UnownedUserDataHost {
    /// # Panics
    ///
    /// Panics if a value is still registered, as the C++ `CHECK(map_.empty())`.
    fn drop(&mut self) {
        let map = self.map.borrow();
        assert!(
            map.is_empty(),
            "All UnownedUserData must be removed before the corresponding UnownedUserDataHost is destroyed. First remaining key: {}",
            map.keys().next().map(|key| key.get_name()).unwrap_or_default()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    crate::unique_identifier_value!(
        UntypedKey,
        TEST_KEY,
        "unowned_user_data_host_test::kTestKey"
    );

    #[test]
    fn set_get_and_erase() {
        let host = UnownedUserDataHost::new();
        let typed: Key<u32> = TypedIdentifier::new(TEST_KEY);
        let value = Rc::new(7_u32);
        host.set(typed, Rc::downgrade(&value));
        assert_eq!(Some(7), host.get(typed).map(|v| *v));
        host.erase(typed);
        assert!(host.get(typed).is_none());
    }

    #[test]
    fn dropped_value_is_not_found() {
        let host = UnownedUserDataHost::new();
        let typed: Key<u32> = TypedIdentifier::new(TEST_KEY);
        let value = Rc::new(7_u32);
        host.set(typed, Rc::downgrade(&value));
        drop(value);
        assert!(host.get(typed).is_none());
        host.erase(typed);
    }

    #[test]
    #[should_panic(expected = "Erasing invalid data")]
    fn erase_of_missing_key_panics() {
        let host = UnownedUserDataHost::new();
        let typed: Key<u32> = TypedIdentifier::new(TEST_KEY);
        host.erase(typed);
    }
}
