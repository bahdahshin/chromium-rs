// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The process-wide singletons of the service providers, which the C++ code
//! keeps in a `g_instance` pointer per provider class.
//!
//! A provider registers itself with [`register`]. The registration is removed
//! when it is dropped, as the C++ destructor clears `g_instance`. [`get`] gives
//! the registered provider of a type. The C++ `Get()` CHECKs that there is one,
//! and so does [`get`].
//!
//! The registry is per thread: C++ keeps the pointer for the whole process.
//!
//! The C++ `g_instance` belongs to the abstract class, not to the subclass: one
//! provider of an abstract class is registered at a time, whatever subclass
//! registers. [`register_keyed`] and [`get_keyed`] take the key of the abstract
//! class, a private marker type of each provider module. [`register`] and
//! [`get`] use the provider type itself as the key.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

thread_local! {
    /// The registered provider of each type, as a weak reference.
    static INSTANCES: RefCell<Vec<(TypeId, Weak<dyn Any>)>> = const { RefCell::new(Vec::new()) };
}

/// The registration of a provider. Dropping it unregisters the provider.
pub struct Registration<P: 'static> {
    provider: Rc<P>,
    /// The key the provider was registered under.
    key: TypeId,
}

impl<P: 'static> Registration<P> {
    /// The registered provider.
    pub fn provider(&self) -> &Rc<P> {
        &self.provider
    }
}

impl<P: 'static> Drop for Registration<P> {
    fn drop(&mut self) {
        let id = self.key;
        INSTANCES.with(|instances| {
            instances.borrow_mut().retain(|(entry, _)| *entry != id);
        });
    }
}

/// `Provider::Provider()`: registers `provider` as the singleton of its type.
///
/// # Panics
///
/// Panics when a provider of the same type is already registered, as the C++
/// constructor CHECKs `!g_instance`.
pub fn register<P: 'static>(provider: Rc<P>) -> Registration<P> {
    register_keyed::<P, P>(provider)
}

/// `Provider::Provider()` for the abstract class `K`: registers `provider` as
/// the singleton of `K`. The C++ `g_instance` is per abstract class, so two
/// subclasses cannot be registered at once.
///
/// # Panics
///
/// Panics when a provider of `K` is already registered.
pub fn register_keyed<K: 'static, P: 'static>(provider: Rc<P>) -> Registration<P> {
    let id = TypeId::of::<K>();
    INSTANCES.with(|instances| {
        let mut instances = instances.borrow_mut();
        // A provider that was dropped leaves a dead weak reference: it does
        // not count.
        instances.retain(|(entry, weak)| *entry != id || weak.strong_count() > 0);
        assert!(
            !instances.iter().any(|(entry, _)| *entry == id),
            "a provider of this class is already registered"
        );
        let weak: Weak<dyn Any> = Rc::downgrade(&provider) as Weak<dyn Any>;
        instances.push((id, weak));
    });
    Registration { provider, key: id }
}

/// `Provider::Get()`: the registered provider of type `P`.
///
/// # Panics
///
/// Panics when no provider of type `P` is registered, as the C++ `CHECK_DEREF`
/// does.
pub fn get<P: 'static>() -> Rc<P> {
    get_keyed::<P, P>()
}

/// `Provider::Get()` for the abstract class `K`: the registered provider of
/// `K`, as `P`.
///
/// # Panics
///
/// Panics when no provider of `K` is registered, or when the registered
/// provider is not a `P`.
pub fn get_keyed<K: 'static, P: 'static>() -> Rc<P> {
    let id = TypeId::of::<K>();
    let found = INSTANCES.with(|instances| {
        instances
            .borrow()
            .iter()
            .find(|(entry, _)| *entry == id)
            .and_then(|(_, weak)| weak.upgrade())
    });
    let Some(any) = found else {
        panic!("no provider of this class is registered");
    };
    match any.downcast::<P>() {
        Ok(provider) => provider,
        Err(_) => panic!("the registered provider has another type"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Alpha(u8);
    struct Beta;

    #[test]
    fn registered_provider_is_found_and_removed_on_drop() {
        let registration = register(Rc::new(Alpha(7)));
        assert_eq!(get::<Alpha>().0, 7);
        assert_eq!(registration.provider().0, 7);
        drop(registration);
        let removed = INSTANCES.with(|instances| {
            instances
                .borrow()
                .iter()
                .all(|(entry, _)| *entry != TypeId::of::<Alpha>())
        });
        assert!(removed);
    }

    #[test]
    #[should_panic(expected = "no provider of this class is registered")]
    fn get_without_registration_panics() {
        let _ = get::<Beta>();
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn second_registration_panics() {
        let _first = register(Rc::new(Beta));
        let _second = register(Rc::new(Beta));
    }

    struct Gamma(u8);
    struct Delta(u8);

    /// The C++ `g_instance` belongs to the abstract class: a second subclass of
    /// the same class is refused while the first is registered.
    #[test]
    #[should_panic(expected = "already registered")]
    fn second_subclass_under_one_class_panics() {
        struct Class;
        let _first = register_keyed::<Class, Gamma>(Rc::new(Gamma(1)));
        let _second = register_keyed::<Class, Delta>(Rc::new(Delta(2)));
    }

    /// Registrations under two classes do not block each other.
    #[test]
    fn two_classes_are_independent() {
        struct ClassA;
        struct ClassB;
        let a = register_keyed::<ClassA, Gamma>(Rc::new(Gamma(3)));
        let b = register_keyed::<ClassB, Delta>(Rc::new(Delta(4)));
        assert_eq!(get_keyed::<ClassA, Gamma>().0, 3);
        assert_eq!(get_keyed::<ClassB, Delta>().0, 4);
        drop(a);
        drop(b);
    }

    #[test]
    fn dropped_provider_does_not_block_a_new_one() {
        let first = register(Rc::new(Alpha(1)));
        drop(first);
        let second = register(Rc::new(Alpha(2)));
        assert_eq!(get::<Alpha>().0, 2);
        drop(second);
    }
}
