// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of ui/base/glib/scoped_gobject.h.
//!
//! GLib is not in any crate. The reference counting of a GObject is taken as
//! the trait [`GObjectOps`]. A `T` is a pointer to a GObject: cloning it copies
//! the pointer and does not add a reference. The reference that a
//! `ScopedGObject` holds is added and removed with the trait calls.

/// The GObject calls that the scoped wrappers use.
pub trait GObjectOps: Clone {
    /// `g_object_ref`.
    fn g_object_ref(&self);
    /// `g_object_unref`.
    fn g_object_unref(&self);
    /// `g_object_is_floating`.
    fn g_object_is_floating(&self) -> bool;
    /// `g_object_ref_sink`.
    fn g_object_ref_sink(&self);
}

/// `ScopedGObject<T>`: holds one reference to a GObject, and releases it when it
/// is dropped or reset. The C++ implicit conversion `operator T*()` has no
/// counterpart: use [`ScopedGObject::get`].
pub struct ScopedGObject<T: GObjectOps> {
    obj: Option<T>,
}

impl<T: GObjectOps> Default for ScopedGObject<T> {
    /// The null pointer.
    fn default() -> Self {
        ScopedGObject { obj: None }
    }
}

impl<T: GObjectOps> Clone for ScopedGObject<T> {
    /// Copies the pointer and adds a reference.
    fn clone(&self) -> Self {
        if let Some(obj) = &self.obj {
            Self::ref_object(obj);
        }
        ScopedGObject {
            obj: self.obj.clone(),
        }
    }
}

impl<T: GObjectOps> Drop for ScopedGObject<T> {
    fn drop(&mut self) {
        self.reset();
    }
}

impl<T: GObjectOps> ScopedGObject<T> {
    /// The private `ScopedGObject(T* obj)` constructor: adopts `obj` and does not
    /// add a reference. Only `take_gobject` and `wrap_gobject` use it.
    fn adopt(obj: T) -> Self {
        ScopedGObject { obj: Some(obj) }
    }

    /// `Ref()`: adds a reference. The C++ CHECK that the object is not floating
    /// has the argument `NotFatalUntil::M163`, so before that milestone it only
    /// dumps a report. This port does not panic.
    fn ref_object(obj: &T) {
        obj.g_object_ref();
    }

    /// Removes the floating reference of the object, if it has one.
    fn ref_sink(&self) {
        if let Some(obj) = &self.obj {
            if obj.g_object_is_floating() {
                obj.g_object_ref_sink();
            }
        }
    }

    /// Releases the reference, if any.
    pub fn reset(&mut self) {
        if let Some(obj) = self.obj.take() {
            obj.g_object_unref();
        }
    }

    /// Gives up the reference without releasing it. The caller now owns it.
    pub fn release(&mut self) -> Option<T> {
        self.obj.take()
    }

    /// The object, or `None` for the null pointer.
    pub fn get(&self) -> Option<&T> {
        self.obj.as_ref()
    }
}

/// `TakeGObject`: takes over the reference of `obj`, removing its floating
/// reference first if it has one.
pub fn take_gobject<T: GObjectOps>(obj: T) -> ScopedGObject<T> {
    let scoped = ScopedGObject::adopt(obj);
    scoped.ref_sink();
    scoped
}

/// `WrapGObject`: adds a reference to `obj`.
pub fn wrap_gobject<T: GObjectOps>(obj: T) -> ScopedGObject<T> {
    let scoped = ScopedGObject::adopt(obj);
    if let Some(obj) = &scoped.obj {
        ScopedGObject::<T>::ref_object(obj);
    }
    scoped
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// A fake GObject: a reference count and a floating flag, shared by its
    /// clones, as a GObject pointer is.
    #[derive(Clone)]
    struct FakeObject {
        refs: Rc<Cell<u32>>,
        floating: Rc<Cell<bool>>,
    }

    impl FakeObject {
        /// `g_object_new`: one reference, which is floating.
        fn new_floating() -> Self {
            FakeObject {
                refs: Rc::new(Cell::new(1)),
                floating: Rc::new(Cell::new(true)),
            }
        }
    }

    impl GObjectOps for FakeObject {
        fn g_object_ref(&self) {
            self.refs.set(self.refs.get() + 1);
        }

        fn g_object_unref(&self) {
            self.refs.set(self.refs.get() - 1);
        }

        fn g_object_is_floating(&self) -> bool {
            self.floating.get()
        }

        fn g_object_ref_sink(&self) {
            self.floating.set(false);
        }
    }

    #[test]
    fn take_keeps_the_reference_of_a_new_object() {
        let object = FakeObject::new_floating();
        let scoped = take_gobject(object.clone());
        // The floating reference is taken over, not added to.
        assert_eq!(object.refs.get(), 1);
        assert!(!object.floating.get());
        assert!(scoped.get().is_some());
        drop(scoped);
        assert_eq!(object.refs.get(), 0);
    }

    #[test]
    fn wrap_adds_a_reference() {
        let object = FakeObject::new_floating();
        object.floating.set(false);
        let scoped = wrap_gobject(object.clone());
        assert_eq!(object.refs.get(), 2);
        drop(scoped);
        assert_eq!(object.refs.get(), 1);
    }

    #[test]
    fn clone_adds_a_reference_and_reset_releases_it() {
        let object = FakeObject::new_floating();
        object.floating.set(false);
        let mut first = wrap_gobject(object.clone());
        let second = first.clone();
        assert_eq!(object.refs.get(), 3);
        first.reset();
        assert!(first.get().is_none());
        assert_eq!(object.refs.get(), 2);
        drop(second);
        assert_eq!(object.refs.get(), 1);
    }

    #[test]
    fn release_gives_the_reference_away() {
        let object = FakeObject::new_floating();
        object.floating.set(false);
        let mut scoped = wrap_gobject(object.clone());
        let released = scoped.release();
        assert!(released.is_some());
        // The reference is not released by the scoped object any more.
        drop(scoped);
        assert_eq!(object.refs.get(), 2);
    }
}
