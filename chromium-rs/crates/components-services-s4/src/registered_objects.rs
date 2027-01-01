// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/registered_objects.h`.
//!
//! The container keeps references to the registered objects, sorted by their
//! type IDs. The C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` and the sequence
//! checker are not ported: every method takes `&mut self` or `&self`, so the
//! borrow rules of Rust allow one use at a time.

/// `RegisteredType`: an object with a type ID, which is unique per type.
pub trait Registered {
    /// `GetTypeId()`.
    fn get_type_id(&self) -> usize;
}

/// `performance_manager::RegisteredObjects`: at most one object of each type
/// ID may be registered at a time.
pub struct RegisteredObjects<'a, T: Registered + ?Sized> {
    /// Sorted by type ID, with no two objects of the same type ID.
    objects: Vec<&'a T>,
}

impl<'a, T: Registered + ?Sized> Default for RegisteredObjects<'a, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, T: Registered + ?Sized> RegisteredObjects<'a, T> {
    /// If there are ever so many registered objects, the container should
    /// change its data structure (`CHECK_GT(100u, objects_.size())`).
    const MAX_OBJECTS: usize = 100;

    /// `RegisteredObjects()`.
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
        }
    }

    /// Index of the first object whose type ID is not less than `type_id`.
    fn lower_bound(&self, type_id: usize) -> usize {
        self.objects
            .partition_point(|object| object.get_type_id() < type_id)
    }

    /// `RegisterObject`: registers `object`. Fails if an object of the same
    /// type ID is registered.
    pub fn register_object(&mut self, object: &'a T) {
        let type_id = object.get_type_id();
        // Find the location to insert the object before, and check if it already
        // contains an object of `type_id`.
        let position = self.lower_bound(type_id);
        assert!(
            position == self.objects.len() || self.objects[position].get_type_id() != type_id,
            "an object of this type is already registered"
        );
        self.objects.insert(position, object);
        assert!(
            Self::MAX_OBJECTS > self.objects.len(),
            "too many registered objects"
        );
    }

    /// `UnregisterObject`: unregisters `object`, which must have been
    /// registered.
    pub fn unregister_object(&mut self, object: &T) {
        let position = self.lower_bound(object.get_type_id());
        assert!(
            position < self.objects.len()
                && self.objects[position].get_type_id() == object.get_type_id(),
            "the object is not registered"
        );
        assert!(
            std::ptr::eq(object, self.objects[position]),
            "another object is registered with this type ID"
        );
        self.objects.remove(position);
    }

    /// `GetRegisteredObject`: the object with the registered type ID, or
    /// `None` if there is none.
    pub fn get_registered_object(&self, type_id: usize) -> Option<&'a T> {
        let position = self.lower_bound(type_id);
        let object = *self.objects.get(position)?;
        (object.get_type_id() == type_id).then_some(object)
    }

    /// `size()`: the number of registered objects.
    pub fn size(&self) -> usize {
        self.objects.len()
    }

    /// `empty()`: true if no object is registered.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

impl<'a, T: Registered + ?Sized> Drop for RegisteredObjects<'a, T> {
    /// `~RegisteredObjects() { CHECK(objects_.empty()); }`.
    fn drop(&mut self) {
        assert!(
            self.objects.is_empty(),
            "RegisteredObjects dropped with objects in it"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    struct Foo;
    impl Foo {
        const TYPE_ID: usize = 0;
    }
    impl Registered for Foo {
        fn get_type_id(&self) -> usize {
            Self::TYPE_ID
        }
    }

    struct Bar;
    impl Bar {
        const TYPE_ID: usize = 1;
    }
    impl Registered for Bar {
        fn get_type_id(&self) -> usize {
            Self::TYPE_ID
        }
    }

    /// Whether `found` is `expected`, the same object.
    fn same_object(found: Option<&dyn Registered>, expected: &dyn Registered) -> bool {
        found.is_some_and(|found| std::ptr::eq(found, expected))
    }

    /// `EXPECT_CHECK_DEATH(statement)`: the call must fail a CHECK.
    fn expect_check_death(statement: impl FnOnce()) {
        assert!(catch_unwind(AssertUnwindSafe(statement)).is_err());
    }

    #[test]
    fn container_works_as_advertised() {
        let foo = Foo;
        let foo2 = Foo;
        let bar = Bar;
        let mut registry: RegisteredObjects<'_, dyn Registered> = RegisteredObjects::new();
        assert_ne!(Foo::TYPE_ID, Bar::TYPE_ID);
        assert!(registry.get_registered_object(Foo::TYPE_ID).is_none());
        assert!(registry.get_registered_object(Bar::TYPE_ID).is_none());

        // Insertion works.
        assert_eq!(0, registry.size());
        registry.register_object(&foo);
        assert_eq!(1, registry.size());
        assert!(same_object(
            registry.get_registered_object(Foo::TYPE_ID),
            &foo
        ));
        assert!(registry.get_registered_object(Bar::TYPE_ID).is_none());

        // Inserting again fails.
        expect_check_death(|| registry.register_object(&foo));
        assert_eq!(1, registry.size());

        // Unregistered the wrong object fails.
        expect_check_death(|| registry.unregister_object(&foo2));
        assert_eq!(1, registry.size());

        // Unregistering works.
        registry.unregister_object(&foo);
        assert_eq!(0, registry.size());
        assert!(registry.get_registered_object(Foo::TYPE_ID).is_none());
        assert!(registry.get_registered_object(Bar::TYPE_ID).is_none());

        // Unregistering again fails.
        expect_check_death(|| registry.unregister_object(&foo));
        expect_check_death(|| registry.unregister_object(&foo2));

        // Registering multiple objects works.
        registry.register_object(&foo);
        assert_eq!(1, registry.size());
        registry.register_object(&bar);
        assert_eq!(2, registry.size());
        assert!(same_object(
            registry.get_registered_object(Foo::TYPE_ID),
            &foo
        ));
        assert!(same_object(
            registry.get_registered_object(Bar::TYPE_ID),
            &bar
        ));

        // Empty the registry.
        registry.unregister_object(&bar);
        assert_eq!(1, registry.size());
        registry.unregister_object(&foo);
        assert_eq!(0, registry.size());
    }

    #[test]
    fn container_explodes_when_deleted_with_objects() {
        let foo = Foo;
        let bar = Bar;
        let mut registry: RegisteredObjects<'_, dyn Registered> = RegisteredObjects::new();
        registry.register_object(&foo);
        registry.register_object(&bar);
        // Expect the container to explode if deleted with objects.
        expect_check_death(move || drop(registry));
    }
}
