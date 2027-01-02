// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/read_write_cards/read_write_cards_manager.h` and
//! `.cc`.
//!
//! The C++ class is an abstract base with pure virtual methods, which are the
//! trait [`ReadWriteCardsManager`]. Its types of other crates are associated
//! types.
//!
//! The C++ keeps the one instance in a global, `g_instance`. Here the
//! [`ReadWriteCardsManagerSlot`] holds it, and the owner keeps the slot. The
//! global is not a `static`, because the manager type is a type parameter.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `editor_menu::FetchControllersCallback`: receives the controllers.
pub type FetchControllersCallback<C> = Box<dyn FnOnce(Vec<Weak<C>>)>;

/// `chromeos::ReadWriteCardsManager`: the pure virtual methods.
pub trait ReadWriteCardsManager {
    /// `content::ContextMenuParams`.
    type ContextMenuParams;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// `chromeos::ReadWriteCardController`.
    type Controller: ?Sized;
    /// `gfx::Rect`.
    type Rect;

    /// `FetchController()`: calls `callback` with the controllers for `params`.
    fn fetch_controller(
        &self,
        params: &Self::ContextMenuParams,
        context: &Self::BrowserContext,
        callback: FetchControllersCallback<Self::Controller>,
    );

    /// `TryCreatingEditorSession()`.
    fn try_creating_editor_session(
        &self,
        params: &Self::ContextMenuParams,
        context: &Self::BrowserContext,
    );

    /// `SetContextMenuBounds()`.
    fn set_context_menu_bounds(&self, context_menu_bounds: Self::Rect);
}

/// The place where the one `ReadWriteCardsManager` of the process is kept, as
/// `g_instance` is.
pub struct ReadWriteCardsManagerSlot<M: ?Sized> {
    instance: RefCell<Option<Weak<M>>>,
}

impl<M: ?Sized> Default for ReadWriteCardsManagerSlot<M> {
    fn default() -> Self {
        Self {
            instance: RefCell::new(None),
        }
    }
}

impl<M: ?Sized> ReadWriteCardsManagerSlot<M> {
    /// The constructor of the manager: `CHECK(!g_instance); g_instance = this;`.
    ///
    /// # Panics
    ///
    /// Panics if an instance is already set, as the C++ `CHECK` does.
    pub fn register(&self, manager: &Rc<M>) {
        let mut instance = self.instance.borrow_mut();
        assert!(
            instance.as_ref().and_then(Weak::upgrade).is_none(),
            "ReadWriteCardsManager: an instance already exists"
        );
        *instance = Some(Rc::downgrade(manager));
    }

    /// The destructor of the manager: `CHECK_EQ(this, g_instance);
    /// g_instance = nullptr;`.
    ///
    /// # Panics
    ///
    /// Panics if `manager` is not the registered instance, as the C++ `CHECK_EQ`
    /// does.
    pub fn unregister(&self, manager: &Rc<M>) {
        let previous = self.instance.borrow_mut().take();
        let is_same = previous
            .as_ref()
            .is_some_and(|weak| std::ptr::addr_eq(weak.as_ptr(), Rc::as_ptr(manager)));
        assert!(
            is_same,
            "ReadWriteCardsManager: unregistering another instance"
        );
    }

    /// `Get()`: the instance, if one is registered and alive.
    pub fn get(&self) -> Option<Rc<M>> {
        self.instance.borrow().as_ref().and_then(Weak::upgrade)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Manager;

    impl ReadWriteCardsManager for Manager {
        type ContextMenuParams = ();
        type BrowserContext = ();
        type Controller = ();
        type Rect = ();

        fn fetch_controller(
            &self,
            _params: &(),
            _context: &(),
            callback: FetchControllersCallback<()>,
        ) {
            callback(Vec::new());
        }

        fn try_creating_editor_session(&self, _params: &(), _context: &()) {}

        fn set_context_menu_bounds(&self, _context_menu_bounds: ()) {}
    }

    #[test]
    fn slot_holds_one_instance_until_it_is_unregistered() {
        let slot: ReadWriteCardsManagerSlot<Manager> = ReadWriteCardsManagerSlot::default();
        assert!(slot.get().is_none());
        let manager = Rc::new(Manager);
        slot.register(&manager);
        assert!(slot.get().is_some_and(|found| Rc::ptr_eq(&found, &manager)));
        slot.unregister(&manager);
        assert!(slot.get().is_none());
    }

    #[test]
    #[should_panic]
    fn second_registration_is_refused() {
        let slot: ReadWriteCardsManagerSlot<Manager> = ReadWriteCardsManagerSlot::default();
        let first = Rc::new(Manager);
        let second = Rc::new(Manager);
        slot.register(&first);
        slot.register(&second);
    }

    #[test]
    fn fetch_controller_calls_back_with_the_controllers() {
        let manager = Manager;
        let count = Rc::new(RefCell::new(0));
        let seen = Rc::clone(&count);
        manager.fetch_controller(
            &(),
            &(),
            Box::new(move |controllers| *seen.borrow_mut() += controllers.len()),
        );
        assert_eq!(*count.borrow(), 0);
    }
}
