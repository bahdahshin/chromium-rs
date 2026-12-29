// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The process-wide instance that the `*ServiceProvider` classes keep in C++
//! as `g_instance`.
//!
//! Rust has no process-wide static for a generic trait object, so the owner of
//! a provider keeps a [`ProviderSingleton`] and passes it on. The C++ `Get()`
//! is [`ProviderSingleton::get`]. The C++ constructor and destructor are
//! [`ProviderSingleton::register`] and dropping its [`Registration`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The slot that holds the one registered instance of a provider class.
pub struct ProviderSingleton<T: ?Sized> {
    current: RefCell<Option<Weak<T>>>,
}

impl<T: ?Sized> Default for ProviderSingleton<T> {
    fn default() -> Self {
        Self {
            current: RefCell::new(None),
        }
    }
}

impl<T: ?Sized> ProviderSingleton<T> {
    /// Creates an empty slot.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Returns the registered instance, or `None` if there is none.
    pub fn try_get(&self) -> Option<Rc<T>> {
        self.current.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `CHECK_DEREF(g_instance)`: returns the registered instance.
    ///
    /// # Panics
    ///
    /// Panics if no instance is registered.
    pub fn get(&self) -> Rc<T> {
        match self.try_get() {
            Some(instance) => instance,
            None => panic!("no provider is registered"),
        }
    }

    /// `CHECK(!g_instance); g_instance = this;`. The returned guard clears the
    /// slot when it is dropped, as the C++ destructor does.
    ///
    /// # Panics
    ///
    /// Panics if an instance is already registered.
    pub fn register(self: &Rc<Self>, instance: &Rc<T>) -> Registration<T> {
        assert!(self.try_get().is_none(), "a provider is already registered");
        *self.current.borrow_mut() = Some(Rc::downgrade(instance));
        Registration {
            slot: Rc::clone(self),
            instance: Rc::downgrade(instance),
        }
    }
}

/// Keeps an instance registered in a [`ProviderSingleton`] until it is dropped.
pub struct Registration<T: ?Sized> {
    slot: Rc<ProviderSingleton<T>>,
    instance: Weak<T>,
}

impl<T: ?Sized> Drop for Registration<T> {
    /// `CHECK_EQ(g_instance, this); g_instance = nullptr;`.
    ///
    /// # Panics
    ///
    /// Panics if the slot holds another instance than the one registered.
    fn drop(&mut self) {
        let mut current = self.slot.current.borrow_mut();
        let is_this = current
            .as_ref()
            .is_some_and(|c| std::ptr::addr_eq(c.as_ptr(), self.instance.as_ptr()));
        assert!(is_this, "a different provider is registered");
        *current = None;
    }
}
