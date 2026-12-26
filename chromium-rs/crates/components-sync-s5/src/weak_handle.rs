// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/weak_handle.h` and `.cc`.
//!
//! A [`WeakHandle`] refers to an object through a weak reference, and calls
//! methods of it by posting them to the task queue of the object's owner. The
//! call runs only if the object is still alive when the task runs.
//!
//! ## Differences from the C++
//!
//! - The object is held in an `Rc<RefCell<T>>`, and the handle keeps a
//!   `Weak` to it. The owner is a [`TaskQueue`], which is single-threaded.
//!   A handle therefore cannot be sent to another thread, and the calls from
//!   other threads of the C++ are not possible here.
//! - `Call(from_here, method, args...)` takes a closure instead of a method
//!   pointer and its arguments. The closure runs with `&mut T`, on the owner's
//!   queue, and only if the object is alive.
//! - `IsOnOwnerThread()` compares the current thread with the thread that made
//!   the handle, not with the current sequence of the owner. The `DCHECK` in
//!   `Get()` is a `debug_assert!` on it.
//! - The C++ conversion constructor from `WeakHandle<U>` to `WeakHandle<T>` is
//!   [`WeakHandle::convert`]. The caller gives the unsizing coercion as a closure.
//! - `Call` on an uninitialized handle is a no-op, after a `debug_assert!`.
//!   `get` returns `None` for it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// `internal::WeakHandleCore<T>`, with the owner queue of `WeakHandleCoreBase`.
/// It is shared by all copies of a handle, as `scoped_refptr` shares it in C++.
struct WeakHandleCore<T: ?Sized> {
    /// The weak reference to the object. Its target is used only on the owner's
    /// queue.
    ptr: Weak<RefCell<T>>,
    /// The queue on which calls are run.
    owner: TaskQueue,
    /// The thread that made the core, which is the owner thread of the C++
    /// `WeakHandleCoreBase`: the current default task runner when the core is
    /// made. A [`TaskQueue`] is `!Send`, so the queue is only ever run on this
    /// thread.
    owner_thread: std::thread::ThreadId,
}

impl<T: ?Sized> WeakHandleCore<T> {
    /// `WeakHandleCoreBase::IsOnOwnerThread`.
    fn is_on_owner_thread(&self) -> bool {
        std::thread::current().id() == self.owner_thread
    }
}

/// `WeakHandle<T>`: a weak reference to an object that can be used from its
/// owner's queue. Copies share the same core. An uninitialized handle is the
/// default.
pub struct WeakHandle<T: ?Sized> {
    core: Option<Rc<WeakHandleCore<T>>>,
}

impl<T: ?Sized> Default for WeakHandle<T> {
    /// `WeakHandle()`: an uninitialized handle.
    fn default() -> Self {
        Self { core: None }
    }
}

impl<T: ?Sized> Clone for WeakHandle<T> {
    /// The copy shares the core, as in C++.
    fn clone(&self) -> Self {
        Self {
            core: self.core.clone(),
        }
    }
}

impl<T: ?Sized + 'static> WeakHandle<T> {
    /// `WeakHandle(ptr)`: an initialized handle. Its calls run on `owner`.
    pub fn new(ptr: Weak<RefCell<T>>, owner: TaskQueue) -> Self {
        Self {
            core: Some(Rc::new(WeakHandleCore {
                ptr,
                owner,
                owner_thread: std::thread::current().id(),
            })),
        }
    }

    /// `WeakHandle::IsOnOwnerThread` through the core: whether the current
    /// thread is the owner thread of the handle. An uninitialized handle has no
    /// owner, so this returns false for it.
    pub fn is_on_owner_thread(&self) -> bool {
        self.core
            .as_ref()
            .is_some_and(|core| core.is_on_owner_thread())
    }

    /// `IsInitialized()`. Being initialized does not mean that the object is
    /// still alive.
    pub fn is_initialized(&self) -> bool {
        self.core.is_some()
    }

    /// `Reset()`: makes the handle uninitialized.
    pub fn reset(&mut self) {
        self.core = None;
    }

    /// `Get()`: the weak reference to the object, or `None` if the handle is
    /// not initialized. C++ requires it to be initialized (`DCHECK`).
    pub fn get(&self) -> Option<Weak<RefCell<T>>> {
        debug_assert!(self.is_initialized());
        debug_assert!(self.is_on_owner_thread());
        self.core.as_ref().map(|core| core.ptr.clone())
    }

    /// `Call(from_here, method, args...)`. Posts `method` to the owner's queue.
    /// It runs there only if the object is still alive by then. `method` is
    /// given the object as `&mut T`. On an uninitialized handle, nothing runs.
    pub fn call(&self, method: impl FnOnce(&mut T) + 'static) {
        debug_assert!(self.is_initialized());
        let Some(core) = self.core.as_ref() else {
            return;
        };
        let ptr = core.ptr.clone();
        core.owner.post(move || {
            if let Some(object) = ptr.upgrade() {
                method(&mut object.borrow_mut());
            }
        });
    }

    /// The C++ conversion constructor, from a handle to `U` to a handle to `T`.
    /// `coerce` gives the conversion of the weak reference, which is an unsizing
    /// coercion such as `|weak| weak` for a concrete type and a trait. An
    /// uninitialized handle stays uninitialized. The new handle has the same
    /// owner queue.
    pub fn convert<U: ?Sized + 'static>(
        &self,
        coerce: impl FnOnce(Weak<RefCell<T>>) -> Weak<RefCell<U>>,
    ) -> WeakHandle<U> {
        match self.core.as_ref() {
            Some(core) => WeakHandle::new(coerce(core.ptr.clone()), core.owner.clone()),
            None => WeakHandle::default(),
        }
    }
}

/// `MakeWeakHandle(ptr)`.
pub fn make_weak_handle<T: ?Sized + 'static>(
    ptr: Weak<RefCell<T>>,
    owner: TaskQueue,
) -> WeakHandle<T> {
    WeakHandle::new(ptr, owner)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    use chromium_base::task::TaskQueue;

    use super::*;

    /// The class of the C++ test, as a trait. Each method records its call.
    trait Base {
        fn test(&mut self);
        fn test1(&mut self, a: i32);
        fn test2(&mut self, a: i32, b: i32);
        fn test3(&mut self, a: i32, b: i32, c: f32);
        fn test4(&mut self, a: i32, b: i32, c: f32, d: &str);
    }

    /// The mock object of the C++ test. It records what was called. The C++
    /// `StrictMock` fails on an unexpected call, which the tests check by
    /// counting calls.
    #[derive(Default)]
    struct Mock {
        calls: Vec<String>,
    }

    impl Base for Mock {
        fn test(&mut self) {
            self.calls.push("Test".to_owned());
        }
        fn test1(&mut self, a: i32) {
            self.calls.push(format!("Test1({a})"));
        }
        fn test2(&mut self, a: i32, b: i32) {
            self.calls.push(format!("Test2({a}, {b})"));
        }
        fn test3(&mut self, a: i32, b: i32, c: f32) {
            self.calls.push(format!("Test3({a}, {b}, {c})"));
        }
        fn test4(&mut self, a: i32, b: i32, c: f32, d: &str) {
            self.calls.push(format!("Test4({a}, {b}, {c}, {d})"));
        }
    }

    /// `AsWeakHandle()`, for an object that is held by `Rc`.
    fn as_weak_handle<T: 'static>(object: &Rc<RefCell<T>>, owner: &TaskQueue) -> WeakHandle<T> {
        make_weak_handle(Rc::downgrade(object), owner.clone())
    }

    /// The unsizing coercion of the weak reference, as the C++ conversion does it.
    fn upcast(weak: Weak<RefCell<Mock>>) -> Weak<RefCell<dyn Base>> {
        weak
    }

    fn new_mock() -> Rc<RefCell<Mock>> {
        Rc::new(RefCell::new(Mock::default()))
    }

    /// `Base::Kill()`. The C++ object stays alive, but its weak pointers are
    /// invalidated. Here the owner drops its only strong reference instead.
    fn kill<T>(object: Rc<RefCell<T>>) {
        drop(object);
    }

    #[test]
    fn uninitialized() {
        let h: WeakHandle<i32> = WeakHandle::default();
        assert!(!h.is_initialized());

        // Copy.
        {
            let h2 = h.clone();
            assert!(!h2.is_initialized());
        }
        // Assign.
        {
            let h2 = h.clone();
            assert!(!h2.is_initialized());
            assert!(!h.is_initialized());
        }
    }

    #[test]
    fn initialized_after_destroy() {
        let queue = TaskQueue::default();
        let h;
        {
            let b = new_mock();
            h = as_weak_handle(&b, &queue);
        }
        assert!(h.is_initialized());
        assert!(h.get().and_then(|w| w.upgrade()).is_none());
    }

    #[test]
    fn initialized_after_invalidate() {
        let queue = TaskQueue::default();
        let b = new_mock();
        let h = as_weak_handle(&b, &queue);
        kill(b);
        assert!(h.is_initialized());
        assert!(h.get().and_then(|w| w.upgrade()).is_none());
    }

    #[test]
    fn call() {
        let queue = TaskQueue::default();
        let b = new_mock();
        let h = as_weak_handle(&b, &queue);
        assert!(h.is_initialized());

        // Should run.
        h.call(|o| o.test());
        h.call(|o| o.test1(5));
        h.call(|o| o.test2(5, 6));
        h.call(|o| o.test3(5, 6, 5.0));
        h.call(|o| o.test4(5, 6, 5.0, "test"));
        queue.run_until_idle();

        assert_eq!(
            b.borrow().calls,
            vec![
                "Test",
                "Test1(5)",
                "Test2(5, 6)",
                "Test3(5, 6, 5)",
                "Test4(5, 6, 5, test)",
            ]
        );
    }

    #[test]
    fn call_after_destroy() {
        let queue = TaskQueue::default();
        let calls = Rc::new(RefCell::new(0));
        {
            let b = new_mock();
            let h = as_weak_handle(&b, &queue);
            assert!(h.is_initialized());
            // Should not run.
            let counter = calls.clone();
            h.call(move |_o| *counter.borrow_mut() += 1);
        }
        queue.run_until_idle();
        assert_eq!(*calls.borrow(), 0);
    }

    #[test]
    fn call_after_invalidate() {
        let queue = TaskQueue::default();
        let b = new_mock();
        let h = as_weak_handle(&b, &queue);
        assert!(h.is_initialized());
        // Should not run.
        h.call(|o| o.test());
        kill(b);
        queue.run_until_idle();
        assert!(h.get().and_then(|w| w.upgrade()).is_none());
    }

    #[test]
    fn initialized_across_copy_assign() {
        let queue = TaskQueue::default();
        let b = new_mock();
        assert!(as_weak_handle(&b, &queue).is_initialized());
        as_weak_handle(&b, &queue).call(|o| o.test());
        {
            let mut h = as_weak_handle(&b, &queue);
            assert!(h.is_initialized());
            h.call(|o| o.test());
            h.reset();
            assert!(!h.is_initialized());
        }
        {
            let mut h;
            h = as_weak_handle(&b, &queue);
            assert!(h.is_initialized());
            h.call(|o| o.test());
            h.reset();
            assert!(!h.is_initialized());
        }
        queue.run_until_idle();
        assert_eq!(b.borrow().calls.len(), 3);
    }

    #[test]
    fn type_conversion_constructor() {
        let queue = TaskQueue::default();
        let d = new_mock();
        let weak_handle: WeakHandle<Mock> = as_weak_handle(&d, &queue);

        // Should trigger the conversion to the base type.
        let base_weak_handle: WeakHandle<dyn Base> = weak_handle.convert(upcast);
        // Should trigger the regular copy.
        let derived_weak_handle = weak_handle.clone();

        assert!(base_weak_handle.is_initialized());
        base_weak_handle.call(|o| o.test());
        assert!(derived_weak_handle.is_initialized());
        // Copy should not construct a new core.
        assert!(Rc::ptr_eq(
            weak_handle.core.as_ref().unwrap(),
            derived_weak_handle.core.as_ref().unwrap()
        ));
        derived_weak_handle.call(|o| o.test());
        queue.run_until_idle();
        assert_eq!(d.borrow().calls.len(), 2);
    }

    #[test]
    fn type_conversion_constructor_make_weak_handle() {
        let queue = TaskQueue::default();
        let weak_ptr: Weak<RefCell<Mock>> = Weak::new();
        // Should trigger the conversion after make_weak_handle.
        let base_weak_handle: WeakHandle<dyn Base> =
            make_weak_handle(weak_ptr.clone(), queue.clone()).convert(upcast);
        // Should trigger the regular copy after make_weak_handle.
        let derived_weak_handle = make_weak_handle(weak_ptr, queue);
        assert!(base_weak_handle.is_initialized());
        assert!(derived_weak_handle.is_initialized());
    }

    #[test]
    fn type_conversion_constructor_assignment() {
        let queue = TaskQueue::default();
        let weak_handle = {
            let temporary = new_mock();
            as_weak_handle(&temporary, &queue)
        };
        // Should trigger the conversion before the assignment.
        let base_weak_handle: WeakHandle<dyn Base> = weak_handle.convert(upcast);
        // Should trigger the regular copy before the assignment.
        let derived_weak_handle = weak_handle.clone();

        assert!(base_weak_handle.is_initialized());
        assert!(derived_weak_handle.is_initialized());
        // Copy should not construct a new core.
        assert!(Rc::ptr_eq(
            weak_handle.core.as_ref().unwrap(),
            derived_weak_handle.core.as_ref().unwrap()
        ));
    }

    #[test]
    fn type_conversion_constructor_uninitialized() {
        let uninitialized: WeakHandle<Mock> = WeakHandle::default();
        let base_weak_handle: WeakHandle<dyn Base> = uninitialized.convert(upcast);
        assert!(!base_weak_handle.is_initialized());
    }

    #[test]
    fn type_conversion_constructor_uninitialized_assignment() {
        let uninitialized: WeakHandle<Mock> = WeakHandle::default();
        let base_weak_handle: WeakHandle<dyn Base> = uninitialized.convert(upcast);
        assert!(!base_weak_handle.is_initialized());
    }
}
