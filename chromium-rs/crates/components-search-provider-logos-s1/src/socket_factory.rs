// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/openscreen_platform/socket_factory.h` and `.cc`: the getter of
//! the socket factory that Open Screen uses.
//!
//! The C++ keeps one process-wide getter. The network factory type is not in
//! any crate, so [`SocketFactoryGetter`] holds a getter for a factory type `F`
//! that the owner chooses. The owner keeps the holder where the C++ keeps its
//! global.

use std::rc::Rc;

/// `openscreen_platform::SocketFactoryGetter::Callback`: returns the factory,
/// or `None` when there is none. The factory is valid only while the caller
/// uses it: the caller asks again each time (as the C++ header asks).
pub type Callback<F> = Rc<dyn Fn() -> Option<Rc<F>>>;

/// `openscreen_platform::SocketFactoryGetter` and `GetSocketFactory()`.
pub struct SocketFactoryGetter<F: ?Sized> {
    getter: Option<Callback<F>>,
}

impl<F: ?Sized> Default for SocketFactoryGetter<F> {
    fn default() -> Self {
        SocketFactoryGetter { getter: None }
    }
}

impl<F: ?Sized> SocketFactoryGetter<F> {
    /// `SocketFactoryGetter::Set`. Sets the getter, or clears it when
    /// `socket_factory_getter` is `None`.
    ///
    /// # Panics
    ///
    /// Panics if a getter is already set and another one is given
    /// (`CHECK(getter->is_null() || socket_factory_getter.is_null())`).
    pub fn set(&mut self, socket_factory_getter: Option<Callback<F>>) {
        assert!(
            self.getter.is_none() || socket_factory_getter.is_none(),
            "a socket factory getter is already set"
        );
        self.getter = socket_factory_getter;
    }

    /// `SocketFactoryGetter::Clear`.
    pub fn clear(&mut self) {
        self.getter = None;
    }

    /// `SocketFactoryGetter::IsSet`.
    pub fn is_set(&self) -> bool {
        self.getter.is_some()
    }

    /// `GetSocketFactory()`: the factory from the getter, or `None` when no
    /// getter is set.
    pub fn get_socket_factory(&self) -> Option<Rc<F>> {
        self.getter.as_ref().and_then(|getter| getter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A factory whose identity is its number.
    #[derive(Debug, PartialEq)]
    struct Factory(u32);

    #[test]
    fn set_is_set_clear_and_get() {
        let mut getter = SocketFactoryGetter::<Factory>::default();
        assert!(!getter.is_set());
        assert!(getter.get_socket_factory().is_none());

        getter.set(Some(Rc::new(|| Some(Rc::new(Factory(7))))));
        assert!(getter.is_set());
        assert_eq!(getter.get_socket_factory().as_deref(), Some(&Factory(7)));

        getter.clear();
        assert!(!getter.is_set());
        assert!(getter.get_socket_factory().is_none());
    }

    #[test]
    fn set_with_null_clears_the_getter() {
        let mut getter = SocketFactoryGetter::<Factory>::default();
        getter.set(Some(Rc::new(|| None)));
        assert!(getter.is_set());
        getter.set(None);
        assert!(!getter.is_set());
    }

    #[test]
    #[should_panic(expected = "already set")]
    fn set_twice_is_a_check_failure() {
        let mut getter = SocketFactoryGetter::<Factory>::default();
        getter.set(Some(Rc::new(|| None)));
        getter.set(Some(Rc::new(|| None)));
    }
}
