// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/tabs/public/supports_handles.h`, with the definitions
//! of `HandleFactory` and `SupportsHandlesBase` from
//! `components/tabs/impl/supports_handles.cc`, which the header declares.
//!
//! A handle is a 32-bit value that stands for an object, and that can be
//! stored after the object is gone. Lookup returns `None` once the object has
//! been dropped.
//!
//! Differences from the C++:
//! - Objects that support handles live in an `Rc`, because a handle can only
//!   return a reference that is kept alive. `Handle::get` returns `Rc<T>`
//!   instead of a raw pointer.
//! - The factory is passed to `Handle::get` and to `SupportsHandles::new_object`
//!   instead of being found through `Factory::GetInstance()`. The
//!   `DECLARE_HANDLE_FACTORY` and `DEFINE_HANDLE_FACTORY` pair is
//!   [`define_handle_factory`], which makes a `thread_local` singleton.
//! - `Rc` is not `Send`, so a factory and its objects stay on one thread. The
//!   sequence check of the C++ is a debug check that the thread is the one
//!   that created the factory.
//! - The rollover check is `assert!` on the value after the increment, as in
//!   the C++. The increment wraps.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

/// `tabs::internal::HandleFactory`: the lookup table of the handle values of
/// one object type `T`.
pub struct HandleFactory<T> {
    state: RefCell<FactoryState<T>>,
    on_handle_freed: Option<Box<dyn Fn(i32)>>,
    // The thread of the factory, which is the only thread that may use it.
    thread: std::thread::ThreadId,
}

struct FactoryState<T> {
    last_handle_value: i32,
    lookup_table: BTreeMap<i32, Weak<T>>,
}

impl<T> Default for HandleFactory<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> HandleFactory<T> {
    /// Creates a factory without a hook for freed handles.
    pub fn new() -> Self {
        Self {
            state: RefCell::new(FactoryState {
                last_handle_value: 0,
                lookup_table: BTreeMap::new(),
            }),
            on_handle_freed: None,
            thread: std::thread::current().id(),
        }
    }

    /// Creates a factory whose `on_handle_freed` runs for every freed handle
    /// value, as the virtual `OnHandleFreed` of the C++ does.
    pub fn with_handle_freed_hook(on_handle_freed: impl Fn(i32) + 'static) -> Self {
        Self {
            state: RefCell::new(FactoryState {
                last_handle_value: 0,
                lookup_table: BTreeMap::new(),
            }),
            on_handle_freed: Some(Box::new(on_handle_freed)),
            thread: std::thread::current().id(),
        }
    }

    /// `HandleFactory::sequence`: checks, in debug builds, that the factory is
    /// used on the thread that created it (`DCHECK_CALLED_ON_VALID_SEQUENCE`).
    pub fn check_called_on_valid_sequence(&self) {
        debug_assert_eq!(self.thread, std::thread::current().id());
    }

    /// Assigns a new, unused handle value for `object` and returns the value.
    ///
    /// Panics if the value rolls over to zero, which is the null handle.
    pub fn assign_handle_value(&self, object: Weak<T>) -> i32 {
        self.check_called_on_valid_sequence();
        let mut state = self.state.borrow_mut();
        // Use the next available handle value; it is an error if the value
        // rolls back over to zero.
        state.last_handle_value = state.last_handle_value.wrapping_add(1);
        let value = state.last_handle_value;
        assert!(
            value != 0,
            "Fatal handle reuse! Please curtail object creation."
        );
        state.lookup_table.insert(value, object);
        value
    }

    /// Frees the handle with `handle_value`, and runs the hook.
    ///
    /// Panics if no object has that handle value.
    pub fn free_handle_value(&self, handle_value: i32) {
        self.check_called_on_valid_sequence();
        let removed = self.state.borrow_mut().lookup_table.remove(&handle_value);
        assert!(
            removed.is_some(),
            "freeing a handle value that is not in use"
        );
        // The hook runs with no borrow held: it may look up handles again.
        if let Some(hook) = &self.on_handle_freed {
            hook(handle_value);
        }
    }

    /// Returns the object with `handle_value`, or `None` if there is no such
    /// object, or it has been dropped.
    pub fn lookup_object(&self, handle_value: i32) -> Option<Rc<T>> {
        self.check_called_on_valid_sequence();
        let state = self.state.borrow();
        state
            .lookup_table
            .get(&handle_value)
            .and_then(Weak::upgrade)
    }
}

/// `tabs::internal::SupportsHandlesBase` and `SupportsHandles<Factory>`: the
/// handle of one object of type `T`. It is stored in the object and frees its
/// handle value when the object is dropped.
pub struct SupportsHandles<T> {
    handle_factory: Rc<HandleFactory<T>>,
    handle_value: i32,
}

impl<T> SupportsHandles<T> {
    /// Creates an object of type `T` in `handle_factory` with a new handle.
    ///
    /// `build` receives the handle part and returns the object. The object is
    /// registered with the factory before `build` returns.
    pub fn new_object(
        handle_factory: &Rc<HandleFactory<T>>,
        build: impl FnOnce(SupportsHandles<T>) -> T,
    ) -> Rc<T> {
        Rc::new_cyclic(|weak| {
            let handle_value = handle_factory.assign_handle_value(weak.clone());
            build(SupportsHandles {
                handle_factory: Rc::clone(handle_factory),
                handle_value,
            })
        })
    }

    /// Returns the handle value of the object.
    pub fn handle_value(&self) -> i32 {
        self.handle_value
    }

    /// `SupportsHandles::GetHandle`: returns the handle of this object.
    pub fn get_handle(&self) -> Handle<T> {
        Handle::new(self.handle_value)
    }
}

impl<T> Drop for SupportsHandles<T> {
    fn drop(&mut self) {
        self.handle_factory.free_handle_value(self.handle_value);
    }
}

/// `SupportsHandles<Factory>::Handle`: a value that stands for an object of
/// type `T`. It can be copied, stored and compared, also after the object is
/// gone.
pub struct Handle<T> {
    raw_value: i32,
    _object: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    /// The null value of handles.
    pub const NULL_VALUE: i32 = 0;

    /// Converts a raw, opaque handle value into a handle.
    pub const fn new(raw_value: i32) -> Self {
        Self {
            raw_value,
            _object: PhantomData,
        }
    }

    /// Returns the null handle.
    pub const fn null() -> Self {
        Self::new(Self::NULL_VALUE)
    }

    /// Returns the raw handle value.
    pub fn raw_value(&self) -> i32 {
        self.raw_value
    }

    /// Returns the object in `handle_factory`, or `None` if it is no longer
    /// present.
    pub fn get(&self, handle_factory: &HandleFactory<T>) -> Option<Rc<T>> {
        handle_factory.lookup_object(self.raw_value)
    }
}

impl<T> Default for Handle<T> {
    fn default() -> Self {
        Self::null()
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw_value == other.raw_value
    }
}

impl<T> Eq for Handle<T> {}

impl<T> PartialOrd for Handle<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Handle<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.raw_value.cmp(&other.raw_value)
    }
}

impl<T> Hash for Handle<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw_value.hash(state);
    }
}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Handle").field(&self.raw_value).finish()
    }
}

/// `DECLARE_HANDLE_FACTORY` and `DEFINE_HANDLE_FACTORY`: defines a type
/// `$factory` whose `get_instance()` returns the thread-local factory of
/// `$object`. The C++ version is a `NoDestructor` singleton, and `Rc` values
/// are not `Send`, so a `thread_local` is the same thing here.
#[macro_export]
macro_rules! define_handle_factory {
    ($factory:ident, $object:ty) => {
        /// The handle factory of the object type.
        pub struct $factory;

        impl $factory {
            /// Returns the factory of this thread.
            pub fn get_instance() -> ::std::rc::Rc<$crate::supports_handles::HandleFactory<$object>> {
                thread_local! {
                    static INSTANCE: ::std::rc::Rc<$crate::supports_handles::HandleFactory<$object>> =
                        ::std::rc::Rc::new($crate::supports_handles::HandleFactory::new());
                }
                INSTANCE.with(::std::rc::Rc::clone)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    pub struct TestClass {
        handles: SupportsHandles<TestClass>,
    }

    define_handle_factory!(TestClassHandleFactory, TestClass);

    impl TestClass {
        fn new(factory: &Rc<HandleFactory<TestClass>>) -> Rc<TestClass> {
            SupportsHandles::new_object(factory, |handles| TestClass { handles })
        }
    }

    /// `SupportsHandlesTest::SetCounter`: sets the last handle value of an
    /// empty factory.
    fn set_counter(factory: &HandleFactory<TestClass>, value: i32) {
        let state = factory.state.borrow();
        assert!(state.lookup_table.is_empty());
        drop(state);
        factory.state.borrow_mut().last_handle_value = value;
    }

    #[test]
    fn null_handle() {
        let factory = Rc::new(HandleFactory::new());
        assert!(Handle::<TestClass>::null().get(&factory).is_none());
    }

    #[test]
    fn valid_handle() {
        let factory = Rc::new(HandleFactory::new());
        let c = TestClass::new(&factory);
        let found = c.handles.get_handle().get(&factory);
        assert!(found.is_some_and(|obj| Rc::ptr_eq(&obj, &c)));
    }

    #[test]
    fn handle_becomes_invalid() {
        let factory = Rc::new(HandleFactory::new());
        let handle;
        {
            let c = TestClass::new(&factory);
            handle = c.handles.get_handle();
        }
        assert!(handle.get(&factory).is_none());
    }

    #[test]
    fn increments_values() {
        let factory = Rc::new(HandleFactory::new());
        set_counter(&factory, Handle::<TestClass>::NULL_VALUE);
        let c1 = TestClass::new(&factory);
        let c2 = TestClass::new(&factory);
        let c3 = TestClass::new(&factory);
        assert_eq!(1, c1.handles.get_handle().raw_value());
        assert_eq!(2, c2.handles.get_handle().raw_value());
        assert_eq!(3, c3.handles.get_handle().raw_value());
    }

    #[test]
    #[should_panic]
    fn fails_on_rollover_signed() {
        let factory = Rc::new(HandleFactory::new());
        set_counter(&factory, Handle::<TestClass>::NULL_VALUE - 1);
        let _c = TestClass::new(&factory);
    }

    #[test]
    fn freed_hook_runs_after_the_handle_is_gone() {
        let freed = Rc::new(Cell::new(0));
        let hook_freed = Rc::clone(&freed);
        let factory: Rc<HandleFactory<TestClass>> =
            Rc::new(HandleFactory::with_handle_freed_hook(move |value| {
                hook_freed.set(value)
            }));
        let handle;
        {
            let c = TestClass::new(&factory);
            handle = c.handles.get_handle();
            assert_eq!(0, freed.get());
        }
        assert_eq!(handle.raw_value(), freed.get());
        assert!(handle.get(&factory).is_none());
    }

    #[test]
    fn handles_are_ordered_and_copied() {
        let a = Handle::<TestClass>::new(1);
        let b = a;
        assert_eq!(a, b);
        assert!(Handle::<TestClass>::new(-1) < a);
        assert_eq!(Handle::<TestClass>::default(), Handle::<TestClass>::null());
        assert_eq!(0, Handle::<TestClass>::null().raw_value());
    }

    #[test]
    fn thread_local_factory_is_shared() {
        let c = TestClass::new(&TestClassHandleFactory::get_instance());
        let handle = c.handles.get_handle();
        let instance = TestClassHandleFactory::get_instance();
        assert!(handle
            .get(&instance)
            .is_some_and(|obj| Rc::ptr_eq(&obj, &c)));
    }
}
