// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SessionMappedTabHandleFactory` and `SupportsTabHandles`, from
//! `components/tabs/public/tab_handle_factory.h` and
//! `components/tabs/impl/tab_handle_factory.cc`.
//!
//! The handle factory of the C++ is a singleton for `TabInterface`. Here the
//! object type is a parameter, and `get_instance` gives the factory of each
//! type, once per thread. The factory is passed to the objects that use it (see `components_reporting_s1::supports_handles`). The mapping
//! between handle values and session IDs is kept next to the factory, and the
//! factory's freed-handle hook clears it, as `OnHandleFreed` does in C++.

use components_reporting_s1::supports_handles::{Handle, HandleFactory, SupportsHandles};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

thread_local! {
    /// The factories of `GetInstance()`, one for each object type. The
    /// values are `Rc<SessionMappedTabHandleFactory<T>>` boxed as `Any`.
    static INSTANCES: RefCell<HashMap<TypeId, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

/// The two maps of the factory. They are kept in step: an entry in one map has
/// its partner in the other.
#[derive(Default)]
struct SessionMappings {
    session_id_to_handle_value: BTreeMap<i32, i32>,
    handle_value_to_session_id: BTreeMap<i32, i32>,
}

impl SessionMappings {
    /// `SetSessionIdForHandle`, after the check that the handle is not null.
    fn set_session_id_for_handle(&mut self, handle_value: i32, session_id: i32) {
        // Clean up any old mapping for this handle.
        if let Some(old_session_id) = self.handle_value_to_session_id.remove(&handle_value) {
            self.session_id_to_handle_value.remove(&old_session_id);
        }

        // Clean up any old mapping for this session ID.
        if let Some(old_handle_value) = self.session_id_to_handle_value.get(&session_id).copied() {
            self.handle_value_to_session_id.remove(&old_handle_value);
        }
        self.session_id_to_handle_value
            .insert(session_id, handle_value);
        // `emplace` does not overwrite an existing entry.
        self.handle_value_to_session_id
            .entry(handle_value)
            .or_insert(session_id);
    }

    /// `ClearHandleMappings`, and `OnHandleFreed`: removes the mapping of the
    /// handle, if there is one.
    fn clear_handle_mappings(&mut self, handle_value: i32) {
        if let Some(session_id) = self.handle_value_to_session_id.remove(&handle_value) {
            self.session_id_to_handle_value.remove(&session_id);
        }
    }
}

/// `SessionMappedTabHandleFactory` for objects of type `T`. It keeps a
/// mapping between handle values and session IDs.
pub struct SessionMappedTabHandleFactory<T> {
    handle_factory: Rc<HandleFactory<T>>,
    mappings: Rc<RefCell<SessionMappings>>,
}

impl<T: 'static> SessionMappedTabHandleFactory<T> {
    /// `SessionMappedTabHandleFactory::GetInstance()`: the factory of the
    /// objects of type `T`. The C++ keeps one factory per process for
    /// `TabInterface`. A `Rc` cannot be kept in a `static`, so each thread has
    /// its own factory per type, and the factory is created on first use.
    pub fn get_instance() -> Rc<Self> {
        INSTANCES.with(|instances| {
            let mut instances = instances.borrow_mut();
            let key = TypeId::of::<T>();
            let existing = instances
                .get(&key)
                .and_then(|factory| factory.downcast_ref::<Rc<Self>>())
                .cloned();
            if let Some(factory) = existing {
                return factory;
            }
            let factory = Rc::new(Self::new());
            instances.insert(key, Box::new(Rc::clone(&factory)));
            factory
        })
    }
}

impl<T> SessionMappedTabHandleFactory<T> {
    /// `SessionMappedTabHandleFactory()`. Handles that are freed clear their
    /// mappings.
    pub fn new() -> Self {
        let mappings = Rc::new(RefCell::new(SessionMappings::default()));
        let hook_mappings = Rc::clone(&mappings);
        let handle_factory = Rc::new(HandleFactory::with_handle_freed_hook(move |handle_value| {
            // `OnHandleFreed`. The factory runs the hook with no borrow held.
            hook_mappings
                .borrow_mut()
                .clear_handle_mappings(handle_value);
        }));
        Self {
            handle_factory,
            mappings,
        }
    }

    /// The handle factory of the objects, to pass to
    /// `SupportsHandles::new_object`.
    pub fn handle_factory(&self) -> &Rc<HandleFactory<T>> {
        &self.handle_factory
    }

    /// `GetHandleForSessionId`: the handle value mapped to `session_id`, or the
    /// null value if there is none.
    pub fn get_handle_for_session_id(&self, session_id: i32) -> i32 {
        self.mappings
            .borrow()
            .session_id_to_handle_value
            .get(&session_id)
            .copied()
            .unwrap_or(Handle::<T>::NULL_VALUE)
    }

    /// `GetSessionIdForHandle`: the session ID mapped to `handle`, if any.
    pub fn get_session_id_for_handle(&self, handle: i32) -> Option<i32> {
        self.mappings
            .borrow()
            .handle_value_to_session_id
            .get(&handle)
            .copied()
    }

    /// `SetSessionIdForHandle`. Only `SupportsTabHandles` calls it, as
    /// `base::PassKey` restricts it in C++. A null handle is ignored.
    pub(crate) fn set_session_id_for_handle(&self, handle_value: i32, session_id: i32) {
        // A handle value of 0 is null and should not be used.
        if handle_value == Handle::<T>::NULL_VALUE {
            return;
        }
        self.mappings
            .borrow_mut()
            .set_session_id_for_handle(handle_value, session_id);
    }

    /// `ClearHandleMappings`. Only `SupportsTabHandles` calls it.
    pub(crate) fn clear_handle_mappings(&self, handle_value: i32) {
        self.mappings
            .borrow_mut()
            .clear_handle_mappings(handle_value);
    }
}

impl<T> Default for SessionMappedTabHandleFactory<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// `SupportsTabHandles`: the handle of a tab, whose session ID is mapped to
/// the handle while the tab has one. The handle is freed with the object, and
/// so is its mapping.
pub struct SupportsTabHandles<T> {
    handles: SupportsHandles<T>,
    factory: Rc<SessionMappedTabHandleFactory<T>>,
}

impl<T> SupportsTabHandles<T> {
    /// Makes the tab part of an object that `SupportsHandles::new_object`
    /// builds in `factory`.
    pub fn new(
        factory: &Rc<SessionMappedTabHandleFactory<T>>,
        handles: SupportsHandles<T>,
    ) -> Self {
        Self {
            handles,
            factory: Rc::clone(factory),
        }
    }

    /// `SupportsTabHandles::GetHandle`: the handle of this object.
    pub fn get_handle(&self) -> Handle<T> {
        self.handles.get_handle()
    }

    /// `SupportsTabHandles::SetSessionId` (protected in C++): maps
    /// `session_id` to the handle of this object.
    pub fn set_session_id(&self, session_id: i32) {
        self.factory
            .set_session_id_for_handle(self.handles.handle_value(), session_id);
    }

    /// `SupportsTabHandles::ClearSessionId` (protected in C++): removes the
    /// mappings of the handle of this object.
    pub fn clear_session_id(&self) {
        self.factory
            .clear_handle_mappings(self.handles.handle_value());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestHandle = Handle<TestTab>;

    /// A tab that uses the session-mapped handle factory, as
    /// `TestSupportsTabHandles` does in C++.
    struct TestTab {
        tab: SupportsTabHandles<TestTab>,
    }

    impl TestTab {
        fn new(factory: &Rc<SessionMappedTabHandleFactory<TestTab>>) -> Rc<TestTab> {
            SupportsHandles::new_object(factory.handle_factory(), |handles| TestTab {
                tab: SupportsTabHandles::new(factory, handles),
            })
        }
    }

    /// `GetInstance()` for the test tab, as the C++ tests use it.
    fn new_factory() -> Rc<SessionMappedTabHandleFactory<TestTab>> {
        SessionMappedTabHandleFactory::<TestTab>::get_instance()
    }

    #[test]
    fn get_handle_for_session_id() {
        let factory = new_factory();
        let tab = TestTab::new(&factory);
        let session_id = 1;
        tab.tab.set_session_id(session_id);

        let handle = tab.tab.get_handle();
        assert_ne!(handle.raw_value(), TestHandle::NULL_VALUE);
        assert_eq!(
            handle.raw_value(),
            factory.get_handle_for_session_id(session_id)
        );
    }

    #[test]
    fn get_handle_for_destroyed_object() {
        let factory = new_factory();
        let session_id = 1;
        {
            let tab = TestTab::new(&factory);
            tab.tab.set_session_id(session_id);
            // `tab` is destroyed when this scope exits. The factory's mapping
            // is cleared when its handle is freed.
        }
        assert_eq!(
            TestHandle::NULL_VALUE,
            factory.get_handle_for_session_id(session_id)
        );
    }

    #[test]
    fn remap_session_id_to_new_handle() {
        let factory = new_factory();
        let tab1 = TestTab::new(&factory);
        let tab2 = TestTab::new(&factory);
        let session_id = 1;

        // Map session ID to tab1's handle.
        tab1.tab.set_session_id(session_id);
        let handle1 = tab1.tab.get_handle();
        assert_eq!(
            handle1.raw_value(),
            factory.get_handle_for_session_id(session_id)
        );

        // Now, map the same session ID to tab2's handle. This overwrites the
        // previous mapping.
        tab2.tab.set_session_id(session_id);
        let handle2 = tab2.tab.get_handle();
        assert_eq!(
            handle2.raw_value(),
            factory.get_handle_for_session_id(session_id)
        );
    }

    #[test]
    fn remap_handle_to_new_session_id() {
        let factory = new_factory();
        let tab = TestTab::new(&factory);
        let session_id1 = 1;
        let session_id2 = 2;

        // Map the tab's handle to the first session ID.
        tab.tab.set_session_id(session_id1);
        let handle = tab.tab.get_handle();
        assert_eq!(
            handle.raw_value(),
            factory.get_handle_for_session_id(session_id1)
        );

        // Now, map the same handle to the second session ID.
        tab.tab.set_session_id(session_id2);
        assert_eq!(
            handle.raw_value(),
            factory.get_handle_for_session_id(session_id2)
        );

        // The old session ID no longer maps to this handle.
        assert_eq!(
            TestHandle::NULL_VALUE,
            factory.get_handle_for_session_id(session_id1)
        );
    }

    #[test]
    fn get_session_id_for_handle() {
        let factory = new_factory();
        let tab = TestTab::new(&factory);
        let session_id = 1;
        tab.tab.set_session_id(session_id);

        let handle = tab.tab.get_handle();
        assert_ne!(handle.raw_value(), TestHandle::NULL_VALUE);
        assert_eq!(
            Some(session_id),
            factory.get_session_id_for_handle(handle.raw_value())
        );
    }

    #[test]
    fn clear_session_id() {
        let factory = new_factory();
        let tab = TestTab::new(&factory);
        let session_id = 1;
        tab.tab.set_session_id(session_id);

        let handle = tab.tab.get_handle();
        // The mappings exist before they are cleared.
        assert_eq!(
            handle.raw_value(),
            factory.get_handle_for_session_id(session_id)
        );
        assert_eq!(
            Some(session_id),
            factory.get_session_id_for_handle(handle.raw_value())
        );

        // Clearing the session ID removes the mappings.
        tab.tab.clear_session_id();
        assert_eq!(
            TestHandle::NULL_VALUE,
            factory.get_handle_for_session_id(session_id)
        );
        assert_eq!(None, factory.get_session_id_for_handle(handle.raw_value()));
    }

    #[test]
    fn null_handle_is_not_mapped() {
        let factory = new_factory();
        factory.set_session_id_for_handle(TestHandle::NULL_VALUE, 7);
        assert_eq!(TestHandle::NULL_VALUE, factory.get_handle_for_session_id(7));
        assert_eq!(
            None,
            factory.get_session_id_for_handle(TestHandle::NULL_VALUE)
        );
    }

    #[test]
    fn freed_handle_clears_its_mapping_and_the_session_is_free_again() {
        let factory = new_factory();
        let session_id = 3;
        let handle_value = {
            let tab = TestTab::new(&factory);
            tab.tab.set_session_id(session_id);
            tab.tab.get_handle().raw_value()
        };
        assert_eq!(None, factory.get_session_id_for_handle(handle_value));
        // Another tab can take the session ID afterwards.
        let other = TestTab::new(&factory);
        other.tab.set_session_id(session_id);
        assert_eq!(
            other.tab.get_handle().raw_value(),
            factory.get_handle_for_session_id(session_id)
        );
    }
}
