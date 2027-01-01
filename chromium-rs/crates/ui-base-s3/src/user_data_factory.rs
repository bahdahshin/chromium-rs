// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/unowned_user_data/user_data_factory.h` and `.cc`.
//!
//! A [`UserDataFactoryWithOwner`] makes the values of an owner, and lets tests
//! replace the value of a type with an override while the override lives. The
//! override is a [`ScopedOverride`]: when it is dropped, the factory is back to
//! its default.
//!
//! The C++ factory keeps `std::map` entries of `Entry` objects. Here each entry
//! is an `Rc<dyn Any>` holding the typed override, and the factory is a shared
//! handle, so that a `ScopedOverride` can find its entry.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use crate::scoped_unowned_user_data::UserData;
use crate::unowned_user_data_host::UntypedKey;

/// The overrides of a factory, by key. Each entry is a `TypedEntry`. It is
/// checked when the factory is dropped: all overrides must end first.
#[derive(Default)]
struct Entries {
    map: RefCell<BTreeMap<UntypedKey, Rc<dyn Any>>>,
}

impl Drop for Entries {
    /// # Panics
    ///
    /// Panics if an override is still in place (`CHECK(entries_.empty())`).
    fn drop(&mut self) {
        assert!(
            self.map.borrow().is_empty(),
            "All scoped overrides must end before this object is freed."
        );
    }
}

/// `UserDataFactory::ScopedOverride`: an override that ends when it is dropped,
/// or when it is assigned over. The default value has no override.
#[must_use]
#[derive(Default)]
pub struct ScopedOverride {
    entries: Weak<Entries>,
    key: Option<UntypedKey>,
}

impl ScopedOverride {
    /// `ScopedOverride(UserDataFactory&, UntypedKey)`.
    fn new(entries: &Rc<Entries>, key: UntypedKey) -> Self {
        Self {
            entries: Rc::downgrade(entries),
            key: Some(key),
        }
    }
}

impl Drop for ScopedOverride {
    /// `Release()`.
    ///
    /// # Panics
    ///
    /// Panics if the override is not in the factory (`CHECK_EQ(result, 1U)`).
    fn drop(&mut self) {
        let Some(key) = self.key.take() else {
            return;
        };
        let Some(entries) = self.entries.upgrade() else {
            return;
        };
        let removed = entries.map.borrow_mut().remove(&key);
        assert!(removed.is_some(), "Expected to remove one entry");
        drop(removed);
    }
}

/// `TestingOverrideFactoryMethod<T>`: makes a value of `T` from the owner.
pub type OverrideFactoryMethod<Owner, T> = Rc<dyn Fn(&Owner) -> Rc<T>>;

/// The override of one type: the factory method that makes its values.
struct TypedEntry<Owner, T> {
    factory_method: OverrideFactoryMethod<Owner, T>,
}

/// `ui::UserDataFactoryWithOwner<Owner>`: makes the user data of `Owner`, with
/// overrides for tests. Clones share the same overrides.
pub struct UserDataFactoryWithOwner<Owner> {
    entries: Rc<Entries>,
    _owner: PhantomData<fn(&Owner)>,
}

impl<Owner> Clone for UserDataFactoryWithOwner<Owner> {
    fn clone(&self) -> Self {
        Self {
            entries: Rc::clone(&self.entries),
            _owner: PhantomData,
        }
    }
}

impl<Owner> Default for UserDataFactoryWithOwner<Owner> {
    fn default() -> Self {
        Self {
            entries: Rc::new(Entries::default()),
            _owner: PhantomData,
        }
    }
}

impl<Owner: 'static> UserDataFactoryWithOwner<Owner> {
    /// `UserDataFactoryWithOwner()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `CreateInstance<ConcreteType>(owner, args...)`. If an override is in place,
    /// returns what it makes. Otherwise returns `make_default()`.
    ///
    /// Rust has no subclasses here, so the C++ `ConcreteType` is the closure
    /// that makes the value, and the value has the type `T` of its key.
    pub fn create_instance<T: UserData>(
        &self,
        owner: &Owner,
        make_default: impl FnOnce() -> Rc<T>,
    ) -> Rc<T> {
        if let Some(entry) = self.get_entry::<T>(T::DATA_KEY.identifier()) {
            return (entry.factory_method)(owner);
        }
        make_default()
    }

    /// `CreateInstanceWithFactoryMethod`: like [`Self::create_instance`]. The
    /// factory method is the closure, which captures the arguments.
    pub fn create_instance_with_factory_method<T: UserData>(
        &self,
        owner: &Owner,
        factory_method: impl FnOnce() -> Rc<T>,
    ) -> Rc<T> {
        self.create_instance(owner, factory_method)
    }

    /// `AddOverrideForTesting`: makes `factory_method` the factory of `T` while the
    /// returned override lives.
    ///
    /// # Panics
    ///
    /// Panics if `T` already has an override in this factory.
    pub fn add_override_for_testing<T: UserData>(
        &self,
        factory_method: OverrideFactoryMethod<Owner, T>,
    ) -> ScopedOverride {
        let key = T::DATA_KEY.identifier();
        let entry: Rc<dyn Any> = Rc::new(TypedEntry::<Owner, T> { factory_method });
        {
            let mut map = self.entries.map.borrow_mut();
            // `emplace` in C++ keeps the existing entry when the key is taken.
            assert!(
                !map.contains_key(&key),
                "Attempted to add duplicate factory override for user data type {}",
                key.get_name()
            );
            map.insert(key, entry);
        }
        ScopedOverride::new(&self.entries, key)
    }

    /// `GetEntry<FactoryMethod>(key)`: the override of `T` for `key`, if any and
    /// of the same type.
    fn get_entry<T: UserData>(&self, key: UntypedKey) -> Option<Rc<TypedEntry<Owner, T>>> {
        let entry = self.entries.map.borrow().get(&key).cloned()?;
        entry.downcast::<TypedEntry<Owner, T>>().ok()
    }
}

#[cfg(test)]
mod tests;
