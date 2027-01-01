// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/associated_interfaces/associated_interface_registry.h`,
//! with `third_party/blink/common/associated_interfaces/associated_interface_registry.cc`.
//!
//! The Mojo associated endpoint is a [`InterfaceEndpointHandle`], which the caller
//! hands over. [`AssociatedInterface`] is the trait of the interface types, with the
//! name that C++ gets from `Interface::Name_`.
//!
//! `GetWeakPtr` is [`AssociatedInterfaceRegistry::get_weak_ptr`], a `Weak` of the
//! registry, which the caller holds in an `Rc`.

use chromium_mojom::bindings::InterfaceEndpointHandle;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

/// An associated interface of Mojo, with the name that `Interface::Name_` has in C++.
pub trait AssociatedInterface {
    /// The interface name.
    const NAME: &'static str;
}

/// `mojo::PendingAssociatedReceiver<Interface>`, holding the endpoint handle.
#[derive(Debug, PartialEq, Eq)]
pub struct PendingAssociatedReceiver<I> {
    handle: InterfaceEndpointHandle,
    _interface: PhantomData<I>,
}

impl<I> PendingAssociatedReceiver<I> {
    /// Wraps an endpoint handle, as the C++ constructor from a
    /// `ScopedInterfaceEndpointHandle` does.
    pub fn new(handle: InterfaceEndpointHandle) -> Self {
        Self {
            handle,
            _interface: PhantomData,
        }
    }

    /// `PassHandle()`.
    pub fn pass_handle(self) -> InterfaceEndpointHandle {
        self.handle
    }
}

/// `AssociatedInterfaceRegistry::Binder`: called with the endpoint handle.
pub type Binder = Rc<dyn Fn(InterfaceEndpointHandle)>;

/// `blink::AssociatedInterfaceRegistry`. The names are kept in order, as in the
/// C++ `std::map`.
#[derive(Default)]
pub struct AssociatedInterfaceRegistry {
    interfaces: BTreeMap<String, Binder>,
}

impl AssociatedInterfaceRegistry {
    /// The constructor of the C++ class.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddInterface(name, binder)`. The C++ `emplace` keeps the old binder when
    /// the name is already there, and its `DCHECK` fails.
    pub fn add_interface(&mut self, name: &str, binder: Binder) {
        if self.interfaces.contains_key(name) {
            debug_assert!(false, "interface {name} is already registered");
            return;
        }
        self.interfaces.insert(name.to_string(), binder);
    }

    /// `AddInterface<Interface>(binder)`: the binder gets a typed receiver.
    pub fn add_interface_receiver<I: AssociatedInterface + 'static>(
        &mut self,
        binder: Rc<dyn Fn(PendingAssociatedReceiver<I>)>,
    ) {
        self.add_interface(
            I::NAME,
            Rc::new(move |handle| binder(PendingAssociatedReceiver::new(handle))),
        );
    }

    /// `RemoveInterface(name)`.
    pub fn remove_interface(&mut self, name: &str) {
        self.interfaces.remove(name);
    }

    /// `TryBindInterface(name, handle)`. When the name is registered, the binder
    /// takes the handle and `Ok(())` is returned. Otherwise the handle is
    /// returned unchanged in `Err`, as the C++ does not move it.
    pub fn try_bind_interface(
        &self,
        name: &str,
        handle: InterfaceEndpointHandle,
    ) -> Result<(), InterfaceEndpointHandle> {
        match self.interfaces.get(name) {
            None => Err(handle),
            Some(binder) => {
                let binder = Rc::clone(binder);
                binder(handle);
                Ok(())
            }
        }
    }

    /// `GetWeakPtr()`: a `Weak` of the registry, which is valid while the `Rc`
    /// that holds the registry lives.
    pub fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(this)
    }

    /// `GetInterfacesForTesting`: appends the names in order.
    pub fn get_interfaces_for_testing(&self, out: &mut Vec<String>) {
        out.extend(self.interfaces.keys().cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Foo;
    impl AssociatedInterface for Foo {
        const NAME: &'static str = "blink.mojom.Foo";
    }

    #[test]
    fn try_bind_calls_the_binder_with_the_handle() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut registry = AssociatedInterfaceRegistry::new();
        let s = Rc::clone(&seen);
        registry.add_interface("a.Iface", Rc::new(move |h| s.borrow_mut().push(h.0)));
        assert_eq!(
            registry.try_bind_interface("a.Iface", InterfaceEndpointHandle(7)),
            Ok(())
        );
        assert_eq!(*seen.borrow(), vec![7]);
    }

    #[test]
    fn unknown_name_gives_the_handle_back() {
        let registry = AssociatedInterfaceRegistry::new();
        assert_eq!(
            registry.try_bind_interface("missing", InterfaceEndpointHandle(3)),
            Err(InterfaceEndpointHandle(3))
        );
    }

    #[test]
    fn removed_interface_is_not_bound() {
        let mut registry = AssociatedInterfaceRegistry::new();
        registry.add_interface("a.Iface", Rc::new(|_| {}));
        registry.remove_interface("a.Iface");
        assert!(registry
            .try_bind_interface("a.Iface", InterfaceEndpointHandle(1))
            .is_err());
    }

    #[test]
    fn typed_receiver_binder_gets_the_handle() {
        let seen = Rc::new(RefCell::new(None));
        let mut registry = AssociatedInterfaceRegistry::new();
        let s = Rc::clone(&seen);
        registry.add_interface_receiver::<Foo>(Rc::new(
            move |receiver: PendingAssociatedReceiver<Foo>| {
                *s.borrow_mut() = Some(receiver.pass_handle().0);
            },
        ));
        assert!(registry
            .try_bind_interface(Foo::NAME, InterfaceEndpointHandle(42))
            .is_ok());
        assert_eq!(*seen.borrow(), Some(42));
    }

    #[test]
    fn weak_ptr_is_valid_while_the_registry_lives() {
        let registry = Rc::new(AssociatedInterfaceRegistry::new());
        let weak = AssociatedInterfaceRegistry::get_weak_ptr(&registry);
        assert!(weak.upgrade().is_some());
        drop(registry);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn names_are_listed_in_order() {
        let mut registry = AssociatedInterfaceRegistry::new();
        registry.add_interface("b", Rc::new(|_| {}));
        registry.add_interface("a", Rc::new(|_| {}));
        let mut names = Vec::new();
        registry.get_interfaces_for_testing(&mut names);
        assert_eq!(names, vec!["a".to_string(), "b".to_string()]);
    }
}
