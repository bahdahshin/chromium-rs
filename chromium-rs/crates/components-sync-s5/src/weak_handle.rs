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
//! - The object is held in an `Rc<RefCell<T>>`, and the owner is a
//!   [`TaskQueue`], which is single-threaded. The `Weak` reference itself is
//!   not `Send`, so it is kept in a thread-local table of the owner thread,
//!   keyed by the id of the handle's core. The core that handles share holds
//!   only the id, the owner thread and a [`RemotePoster`] of the owner queue,
//!   so every `WeakHandle<T>` is `Send` and `Sync`, for any `T`.
//! - The table entry is removed when the last handle goes away. If that is on
//!   another thread, the removal is posted to the owner queue. If the owner
//!   thread has ended, its table has gone with it, and nothing is left to remove.
//! - `Call(from_here, method, args...)` takes a closure instead of a method
//!   pointer and its arguments. The closure must be `Send`, since it may be
//!   posted from another thread. It runs with `&mut T`, on the owner's queue,
//!   and only if the object is alive. Calls made on the owner thread are posted
//!   to the owner queue directly, so they keep their order with other tasks.
//! - `IsOnOwnerThread()` compares the current thread with the thread that made
//!   the handle, not with the current sequence of the owner. The `DCHECK` in
//!   `Get()` is a `debug_assert!` on it.
//! - The C++ conversion constructor from `WeakHandle<U>` to `WeakHandle<T>` is
//!   [`WeakHandle::convert`]. The caller gives the unsizing coercion as a closure.
//!   It must be called on the owner thread, as in C++.
//! - `Call` on an uninitialized handle is a no-op, after a `debug_assert!`.
//!   `get` returns `None` for it.
//! - `Get()` and `convert` return nothing on a thread other than the owner
//!   thread, where C++ would `DCHECK`.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Weak;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::ThreadId;

use chromium_base::task::{RemotePoster, TaskQueue};

/// What the owner thread keeps for one core: the weak reference to the object
/// and the owner queue on which calls run.
struct Entry<T: ?Sized> {
    ptr: Weak<RefCell<T>>,
    owner: TaskQueue,
}

thread_local! {
    /// The entries of the cores whose owner is this thread. Each value is an
    /// `Entry<T>` of the handle's type, boxed as `Any`.
    static ENTRIES: RefCell<HashMap<u64, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

/// Gives each core an id that no other core has.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Removes the entry of `id` from this thread's table. Dropping the entry can
/// run code, so it is dropped after the borrow of the table ends.
fn remove_entry(id: u64) {
    let removed = ENTRIES.try_with(|entries| entries.borrow_mut().remove(&id));
    drop(removed);
}

/// The entry of `id` on this thread, if it has the type `T`.
fn find_entry<T: ?Sized + 'static>(id: u64) -> Option<(Weak<RefCell<T>>, TaskQueue)> {
    ENTRIES
        .try_with(|entries| {
            entries
                .borrow()
                .get(&id)
                .and_then(|entry| entry.downcast_ref::<Entry<T>>())
                .map(|entry| (entry.ptr.clone(), entry.owner.clone()))
        })
        .ok()
        .flatten()
}

/// Runs `method` on the object of the core, if it is still alive. Runs on the
/// owner thread, inside the owner queue. The task holds the core, so its entry
/// is still there even if every handle has been dropped, as the C++ task keeps
/// its own copy of the `WeakPtr`.
fn deliver<T: ?Sized + 'static>(core: &WeakHandleCore, method: impl FnOnce(&mut T)) {
    if let Some((ptr, _)) = find_entry::<T>(core.id) {
        if let Some(object) = ptr.upgrade() {
            method(&mut object.borrow_mut());
        }
    }
}

/// `internal::WeakHandleCore<T>`, with the owner queue of `WeakHandleCoreBase`.
/// It is shared by all copies of a handle, as `scoped_refptr` shares it in C++.
/// It holds no `Weak` and no `TaskQueue`, so it can be sent to any thread.
struct WeakHandleCore {
    /// The key of the entry in the owner thread's table.
    id: u64,
    /// Posts to the owner queue from any thread.
    poster: RemotePoster,
    /// The thread that made the core, which is the owner thread of the C++
    /// `WeakHandleCoreBase`. The queue is `!Send`, so it runs only there.
    owner_thread: ThreadId,
}

impl WeakHandleCore {
    /// `WeakHandleCoreBase::IsOnOwnerThread`.
    fn is_on_owner_thread(&self) -> bool {
        std::thread::current().id() == self.owner_thread
    }
}

impl Drop for WeakHandleCore {
    /// The core may be destroyed on any thread. The entry is removed on the
    /// owner thread. If the owner queue is gone, so is its thread's table.
    fn drop(&mut self) {
        let id = self.id;
        if self.is_on_owner_thread() {
            remove_entry(id);
        } else {
            self.poster.post(move || remove_entry(id));
        }
    }
}

/// `WeakHandle<T>`: a weak reference to an object that can be used from its
/// owner's queue. Copies share the same core. An uninitialized handle is the
/// default. It is `Send` and `Sync` for every `T`, as in C++.
pub struct WeakHandle<T: ?Sized> {
    core: Option<Arc<WeakHandleCore>>,
    _object: PhantomData<fn() -> T>,
}

impl<T: ?Sized> Default for WeakHandle<T> {
    /// `WeakHandle()`: an uninitialized handle.
    fn default() -> Self {
        Self {
            core: None,
            _object: PhantomData,
        }
    }
}

impl<T: ?Sized> Clone for WeakHandle<T> {
    /// The copy shares the core, as in C++.
    fn clone(&self) -> Self {
        Self {
            core: self.core.clone(),
            _object: PhantomData,
        }
    }
}

impl<T: ?Sized + 'static> WeakHandle<T> {
    /// `WeakHandle(ptr)`: an initialized handle. Its calls run on `owner`. It
    /// must be made on the owner thread, where the queue is.
    pub fn new(ptr: Weak<RefCell<T>>, owner: TaskQueue) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let poster = owner.remote_poster();
        let owner_thread = std::thread::current().id();
        ENTRIES.with(|entries| {
            entries
                .borrow_mut()
                .insert(id, Box::new(Entry { ptr, owner }));
        });
        Self {
            core: Some(Arc::new(WeakHandleCore {
                id,
                poster,
                owner_thread,
            })),
            _object: PhantomData,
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
    /// not initialized. C++ requires it to be initialized and to be called on
    /// the owner thread (`DCHECK`). Off the owner thread this returns `None`.
    pub fn get(&self) -> Option<Weak<RefCell<T>>> {
        debug_assert!(self.is_initialized());
        debug_assert!(self.is_on_owner_thread());
        let core = self.core.as_ref()?;
        find_entry::<T>(core.id).map(|(ptr, _)| ptr)
    }

    /// `Call(from_here, method, args...)`. Posts `method` to the owner's queue,
    /// from any thread. It runs there only if the object is still alive by
    /// then. `method` is given the object as `&mut T`. On an uninitialized
    /// handle, nothing runs.
    pub fn call(&self, method: impl FnOnce(&mut T) + Send + 'static) {
        debug_assert!(self.is_initialized());
        let Some(core) = self.core.as_ref() else {
            return;
        };
        // The task keeps the core, and so the entry, until it has run.
        let pending = Arc::clone(core);
        if core.is_on_owner_thread() {
            // Posted to the queue itself, so it keeps its order with the other
            // tasks of this thread.
            if let Some((_, owner)) = find_entry::<T>(core.id) {
                owner.post(move || deliver::<T>(&pending, method));
            }
        } else {
            core.poster.post(move || deliver::<T>(&pending, method));
        }
    }

    /// The C++ conversion constructor, from a handle to `U` to a handle to `T`.
    /// `coerce` gives the conversion of the weak reference, which is an unsizing
    /// coercion such as `|weak| weak` for a concrete type and a trait. An
    /// uninitialized handle stays uninitialized. The new handle has the same
    /// owner queue. It must be called on the owner thread.
    pub fn convert<U: ?Sized + 'static>(
        &self,
        coerce: impl FnOnce(Weak<RefCell<T>>) -> Weak<RefCell<U>>,
    ) -> WeakHandle<U> {
        let Some(core) = self.core.as_ref() else {
            return WeakHandle::default();
        };
        match find_entry::<T>(core.id) {
            Some((ptr, owner)) => WeakHandle::new(coerce(ptr), owner),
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use chromium_base::task::TaskQueue;

    use super::*;

    /// The class of the C++ test, as a trait. Each method records its call.
    trait Base {
        fn test(&mut self);
        fn test1(&mut self, a: i32);
        fn test2(&mut self, a: i32, b: i32);
        fn test3(&mut self, a: i32, b: i32, c: f32);
        fn test4(&mut self, a: i32, b: i32, c: f32, d: &str);
        fn test_with_self(&mut self, other: WeakHandle<dyn Base>);
    }

    /// The mock object of the C++ test. It records what was called. The C++
    /// `StrictMock` fails on an unexpected call, which the tests check by
    /// counting calls.
    #[derive(Default)]
    struct Mock {
        calls: Vec<String>,
        /// What `SaveArg<0>` saves in the C++ test.
        saved: Option<WeakHandle<dyn Base>>,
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
        fn test_with_self(&mut self, other: WeakHandle<dyn Base>) {
            self.calls.push("TestWithSelf".to_owned());
            self.saved = Some(other);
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

    /// `CallTestFromOtherThread`: calls `Test()` on another thread, and waits
    /// for that thread to finish, as the C++ thread is joined at the end of the
    /// test.
    fn call_test_from_other_thread(h: WeakHandle<dyn Base>) {
        std::thread::spawn(move || h.call(|o| o.test()))
            .join()
            .expect("the other thread should not panic");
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
        let calls = Arc::new(AtomicUsize::new(0));
        {
            let b = new_mock();
            let h = as_weak_handle(&b, &queue);
            assert!(h.is_initialized());
            // Should not run.
            let counter = calls.clone();
            h.call(move |_o| {
                counter.fetch_add(1, Ordering::SeqCst);
            });
        }
        queue.run_until_idle();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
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
    fn call_threaded() {
        let queue = TaskQueue::default();
        let b = new_mock();
        let h = as_weak_handle(&b, &queue).convert(upcast);
        // Should run.
        call_test_from_other_thread(h);
        queue.run_until_idle();
        assert_eq!(b.borrow().calls, vec!["Test"]);
    }

    #[test]
    fn call_after_destroy_threaded() {
        let queue = TaskQueue::default();
        let h: WeakHandle<dyn Base>;
        {
            let b = new_mock();
            h = as_weak_handle(&b, &queue).convert(upcast);
        }
        // Should not run.
        call_test_from_other_thread(h);
        queue.run_until_idle();
    }

    #[test]
    fn call_after_invalidate_threaded() {
        let queue = TaskQueue::default();
        let b = new_mock();
        let h = as_weak_handle(&b, &queue).convert(upcast);
        kill(b);
        // Should not run.
        call_test_from_other_thread(h);
        queue.run_until_idle();
    }

    #[test]
    fn delete_on_other_thread() {
        let queue = TaskQueue::default();
        let b = new_mock();
        let h = as_weak_handle(&b, &queue).convert(upcast);

        // The handle is destroyed on another thread, which posts the removal of
        // its entry to this queue.
        std::thread::spawn(move || drop(h))
            .join()
            .expect("the other thread should not panic");
        queue.run_until_idle();

        assert!(b.borrow().calls.is_empty());
    }

    #[test]
    fn with_destroyed_thread() {
        let queue = TaskQueue::default();
        let b1 = new_mock();
        let h1 = as_weak_handle(&b1, &queue).convert(upcast);

        // The other thread makes its own object and handle, and calls
        // `TestWithSelf` on this thread's object with it. Then the thread is gone.
        std::thread::spawn(move || {
            let other_queue = TaskQueue::default();
            let b2 = new_mock();
            let b2_handle = as_weak_handle(&b2, &other_queue).convert(upcast);
            h1.call(move |o| o.test_with_self(b2_handle));
        })
        .join()
        .expect("the other thread should not panic");

        // Calls b1.TestWithSelf(), which saves the handle to the other thread's object.
        queue.run_until_idle();
        assert_eq!(b1.borrow().calls, vec!["TestWithSelf"]);
        let b2 = b1
            .borrow_mut()
            .saved
            .take()
            .expect("TestWithSelf should have saved a handle");

        // Shouldn't do anything, since the thread is gone.
        b2.call(|o| o.test());
        queue.run_until_idle();
        assert_eq!(b1.borrow().calls, vec!["TestWithSelf"]);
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
        assert!(Arc::ptr_eq(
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
        assert!(Arc::ptr_eq(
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
