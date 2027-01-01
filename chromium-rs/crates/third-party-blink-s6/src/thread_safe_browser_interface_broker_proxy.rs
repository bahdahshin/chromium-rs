// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/thread_safe_browser_interface_broker_proxy.h`
//! and `third_party/blink/common/thread_safe_browser_interface_broker_proxy.cc`.
//!
//! The base class of the C++ holds a map of binders for testing, and
//! `GetInterface` gives a receiver to the binder of its name, or passes it to
//! the subclass. The subclass implements [`ThreadSafeBrowserInterfaceBrokerProxy::get_interface_impl`].
//!
//! The binder map is behind a mutex, as the C++ map is behind its lock. The
//! lock is released before the binder or `get_interface_impl` runs. The C++
//! keeps it held while `GetInterfaceImpl` runs, which this port does not do,
//! since the lock must not be held while code of the caller runs.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use chromium_mojom::bindings::Handle;

/// `mojo::GenericPendingReceiver`: the name of an interface and the message
/// pipe that the receiver is on.
#[derive(Debug, PartialEq, Eq)]
pub struct GenericPendingReceiver {
    pub interface_name: String,
    pub pipe: Handle,
}

/// `ThreadSafeBrowserInterfaceBrokerProxy::Binder`: a callback that takes the
/// message pipe of a receiver. Clones share the callback.
pub type Binder = Arc<dyn Fn(Handle) + Send + Sync>;

/// `binder_map_for_testing_` with its lock `binder_map_lock_`.
#[derive(Default)]
pub struct BinderMapForTesting {
    binders: Mutex<BTreeMap<String, Binder>>,
}

impl BinderMapForTesting {
    /// `ThreadSafeBrowserInterfaceBrokerProxy::SetBinderForTesting`. A `None`
    /// binder cancels the registered one. Returns `true` if the binder was set,
    /// or if it was `None`. Returns `false` if a binder for the name already
    /// exists.
    pub fn set_binder_for_testing(&self, interface_name: &str, binder: Option<Binder>) -> bool {
        let mut binders = lock(&self.binders);
        match binder {
            None => {
                binders.remove(interface_name);
                true
            }
            Some(binder) => {
                if binders.contains_key(interface_name) {
                    false
                } else {
                    binders.insert(interface_name.to_owned(), binder);
                    true
                }
            }
        }
    }

    /// The binder of `interface_name`, if one is registered.
    pub fn find(&self, interface_name: &str) -> Option<Binder> {
        lock(&self.binders).get(interface_name).cloned()
    }
}

/// Takes the lock. A poisoned lock still gives its data, since the map is only
/// changed by whole insertions and removals.
fn lock(
    binders: &Mutex<BTreeMap<String, Binder>>,
) -> std::sync::MutexGuard<'_, BTreeMap<String, Binder>> {
    match binders.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// `ThreadSafeBrowserInterfaceBrokerProxy`. A subclass provides the binder map
/// and `get_interface_impl`, and gets `get_interface` and
/// `set_binder_for_testing`.
pub trait ThreadSafeBrowserInterfaceBrokerProxy {
    /// `GetInterfaceImpl(mojo::GenericPendingReceiver)`, the pure virtual method.
    fn get_interface_impl(&self, receiver: GenericPendingReceiver);

    /// The binders for testing of this proxy.
    fn binder_map_for_testing(&self) -> &BinderMapForTesting;

    /// `ThreadSafeBrowserInterfaceBrokerProxy::GetInterface`. Asks the browser to
    /// bind the given receiver. If a binder was set by `SetBinderForTesting` for
    /// the name, the receiver goes to that binder instead.
    fn get_interface(&self, receiver: GenericPendingReceiver) {
        // `DCHECK(receiver.interface_name())`: the name is always set here.
        match self.binder_map_for_testing().find(&receiver.interface_name) {
            Some(binder) => binder(receiver.pipe),
            None => self.get_interface_impl(receiver),
        }
    }

    /// `ThreadSafeBrowserInterfaceBrokerProxy::SetBinderForTesting`. Returns
    /// `true` if the new binder was set, or if it was `None`. Returns `false`
    /// if a binder was already registered for the name.
    fn set_binder_for_testing(&self, interface_name: &str, binder: Option<Binder>) -> bool {
        self.binder_map_for_testing()
            .set_binder_for_testing(interface_name, binder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A subclass that records the receivers that reach the browser.
    struct Proxy {
        binders: BinderMapForTesting,
        to_browser: RefCell<Vec<String>>,
    }

    impl Proxy {
        fn new() -> Self {
            Self {
                binders: BinderMapForTesting::default(),
                to_browser: RefCell::new(Vec::new()),
            }
        }
    }

    impl ThreadSafeBrowserInterfaceBrokerProxy for Proxy {
        fn get_interface_impl(&self, receiver: GenericPendingReceiver) {
            self.to_browser.borrow_mut().push(receiver.interface_name);
        }

        fn binder_map_for_testing(&self) -> &BinderMapForTesting {
            &self.binders
        }
    }

    fn receiver(name: &str) -> GenericPendingReceiver {
        GenericPendingReceiver {
            interface_name: name.to_owned(),
            pipe: Handle(0),
        }
    }

    #[test]
    fn get_interface_without_binder_goes_to_the_subclass() {
        let proxy = Proxy::new();
        proxy.get_interface(receiver("blink.mojom.Foo"));
        assert_eq!(
            *proxy.to_browser.borrow(),
            vec!["blink.mojom.Foo".to_owned()]
        );
    }

    #[test]
    fn get_interface_with_binder_goes_to_the_binder() {
        let proxy = Proxy::new();
        let calls = Arc::new(Mutex::new(0));
        let counter = Arc::clone(&calls);
        assert!(proxy.set_binder_for_testing(
            "blink.mojom.Foo",
            Some(Arc::new(move |_pipe| *lock_count(&counter) += 1)),
        ));

        proxy.get_interface(receiver("blink.mojom.Foo"));
        assert_eq!(*lock_count(&calls), 1);
        assert!(proxy.to_browser.borrow().is_empty());

        // Another name still goes to the browser.
        proxy.get_interface(receiver("blink.mojom.Bar"));
        assert_eq!(*lock_count(&calls), 1);
        assert_eq!(
            *proxy.to_browser.borrow(),
            vec!["blink.mojom.Bar".to_owned()]
        );
    }

    #[test]
    fn set_binder_for_testing_refuses_a_second_binder_for_a_name() {
        let proxy = Proxy::new();
        assert!(proxy.set_binder_for_testing("blink.mojom.Foo", Some(Arc::new(|_| {}))));
        assert!(!proxy.set_binder_for_testing("blink.mojom.Foo", Some(Arc::new(|_| {}))));
    }

    #[test]
    fn a_null_binder_cancels_the_registered_one() {
        let proxy = Proxy::new();
        assert!(proxy.set_binder_for_testing("blink.mojom.Foo", Some(Arc::new(|_| {}))));
        assert!(proxy.set_binder_for_testing("blink.mojom.Foo", None));

        // The name is free again, and it goes to the browser.
        proxy.get_interface(receiver("blink.mojom.Foo"));
        assert_eq!(
            *proxy.to_browser.borrow(),
            vec!["blink.mojom.Foo".to_owned()]
        );
        assert!(proxy.set_binder_for_testing("blink.mojom.Foo", Some(Arc::new(|_| {}))));
    }

    #[test]
    fn a_null_binder_for_an_unknown_name_succeeds() {
        let proxy = Proxy::new();
        assert!(proxy.set_binder_for_testing("blink.mojom.Unknown", None));
    }

    fn lock_count(count: &Mutex<i32>) -> std::sync::MutexGuard<'_, i32> {
        match count.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}
