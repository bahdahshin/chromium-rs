// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/owned_objects.h`.

/// The two events of an owned object: `OnPassedMemberFunction` and
/// `OnTakenMemberFunction` of the C++ template. `A` is the argument type of
/// the C++ callback (`()` for a callback without arguments).
pub trait OwnedObjectEvents<A> {
    /// Called after the object was passed into a container.
    fn on_passed(&self, args: A);
    /// Called when the object is taken back from a container, or released.
    fn on_taken(&self, args: A);
}

/// `performance_manager::OwnedObjects`: a container that owns the objects
/// that are passed into it, until they are taken back.
pub struct OwnedObjects<T: OwnedObjectEvents<A>, A> {
    /// The owned objects, in the order in which they were passed in.
    objects: Vec<Box<T>>,
    _args: std::marker::PhantomData<fn(A)>,
}

impl<T: OwnedObjectEvents<A>, A> Default for OwnedObjects<T, A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: OwnedObjectEvents<A>, A> OwnedObjects<T, A> {
    /// `OwnedObjects()`.
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            _args: std::marker::PhantomData,
        }
    }

    /// `PassObject`: takes ownership of `object`, then calls its `on_passed`.
    pub fn pass_object(&mut self, object: Box<T>, args: A) {
        self.objects.push(object);
        if let Some(object) = self.objects.last() {
            object.on_passed(args);
        }
    }

    /// `TakeObject`: takes the object at `raw` back, and calls its
    /// `on_taken`. Returns `None` if the container does not own it.
    pub fn take_object(&mut self, raw: *const T, args: A) -> Option<Box<T>> {
        let position = self
            .objects
            .iter()
            .position(|object| std::ptr::eq(&**object, raw))?;
        let object = self.objects.remove(position);
        object.on_taken(args);
        Some(object)
    }

    /// `ReleaseObjects`: takes back every object, calling `on_taken` for each.
    pub fn release_objects(&mut self, args: A)
    where
        A: Clone,
    {
        while let Some(object) = self.objects.pop() {
            object.on_taken(args.clone());
        }
    }

    /// `size()`: the number of objects in this container.
    pub fn size(&self) -> usize {
        self.objects.len()
    }

    /// `empty()`: true if this container has no objects.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

impl<T: OwnedObjectEvents<A>, A> Drop for OwnedObjects<T, A> {
    /// `~OwnedObjects() { CHECK(objects_.empty()); }`. The objects are not
    /// destroyed when the check fails, as the C++ process ends without running
    /// destructors.
    fn drop(&mut self) {
        if !self.objects.is_empty() {
            std::mem::forget(std::mem::take(&mut self.objects));
            panic!("OwnedObjects dropped with objects in it");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<String>>>;

    /// `Owned`: records its events in a log shared with the test.
    struct Owned {
        id: u32,
        log: Log,
    }

    impl Owned {
        fn new(id: u32, log: &Log) -> Box<Self> {
            Box::new(Self {
                id,
                log: Rc::clone(log),
            })
        }
    }

    impl OwnedObjectEvents<usize> for Owned {
        fn on_passed(&self, owner: usize) {
            self.log
                .borrow_mut()
                .push(format!("OnPassedTo {} {owner}", self.id));
        }

        fn on_taken(&self, owner: usize) {
            self.log
                .borrow_mut()
                .push(format!("OnTakenFrom {} {owner}", self.id));
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            self.log
                .borrow_mut()
                .push(format!("OnDestructor {}", self.id));
        }
    }

    type Owner = OwnedObjects<Owned, usize>;

    #[test]
    fn container_works_as_advertised() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let mut owner: Owner = Owner::new();
        // The argument of the callbacks is the address of the owner.
        let owner_arg = &owner as *const Owner as usize;

        let owned1 = Owned::new(1, &log);
        let owned2 = Owned::new(2, &log);
        let raw1: *const Owned = &*owned1;

        // Pass both objects to the owner.
        assert_eq!(0, owner.size());
        owner.pass_object(owned1, owner_arg);
        assert_eq!(1, owner.size());
        assert_eq!(*log.borrow(), [format!("OnPassedTo 1 {owner_arg}")]);

        owner.pass_object(owned2, owner_arg);
        assert_eq!(2, owner.size());

        // Take one back.
        let owned1 = owner.take_object(raw1, owner_arg);
        assert!(owned1.is_some());
        assert_eq!(1, owner.size());
        assert_eq!(
            log.borrow().last().cloned(),
            Some(format!("OnTakenFrom 1 {owner_arg}"))
        );

        // Destroy that object and expect its destructor to have been invoked.
        drop(owned1);
        assert_eq!(
            log.borrow().last().cloned(),
            Some("OnDestructor 1".to_string())
        );

        // Ask the container to release the remaining objects.
        owner.release_objects(owner_arg);
        assert_eq!(0, owner.size());
        let tail = log.borrow()[log.borrow().len() - 2..].to_vec();
        assert_eq!(
            tail,
            [
                format!("OnTakenFrom 2 {owner_arg}"),
                "OnDestructor 2".to_string(),
            ]
        );

        // Destroying the container is now safe.
        drop(owner);
    }

    #[test]
    fn container_explodes_when_deleted_with_objects() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let mut owner: Owner = Owner::new();
        let owner_arg = &owner as *const Owner as usize;
        owner.pass_object(Owned::new(2, &log), owner_arg);

        // EXPECT_CHECK_DEATH(owner.reset()): the check fails, and the object
        // is not destroyed.
        let result = catch_unwind(AssertUnwindSafe(move || drop(owner)));
        assert!(result.is_err());
        assert!(!log.borrow().iter().any(|line| line == "OnDestructor 2"));
    }
}
