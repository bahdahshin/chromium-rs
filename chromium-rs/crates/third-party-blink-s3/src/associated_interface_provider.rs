// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/associated_interfaces/associated_interface_provider.h`,
//! with `third_party/blink/common/associated_interfaces/associated_interface_provider.cc`.
//!
//! The Mojo remote `mojom::AssociatedInterfaceProvider` is the trait
//! [`AssociatedInterfaceProviderRemote`], which the caller supplies. The local
//! provider of the C++ loops a call back to its own receiver. Here that call
//! runs at once, and an interface without a binder drops its handle as the C++
//! receiver does.
//!
//! The task runner of the C++ is the [`RemotePoster`] of `chromium_base::task`,
//! which is the task runner that `chromium-base` has. It is `None` when the C++
//! passes `nullptr`.
//!
//! `GetInterface(mojo::AssociatedRemote*)` takes the trait
//! [`AssociatedRemoteBinder`], because chromium-mojom has no `AssociatedRemote`.
//! The `EmptyAssociatedInterfaceProvider` is made with no task runner, as
//! chromium-base has no current default task runner.

use crate::associated_interface_registry::{
    AssociatedInterface, Binder, PendingAssociatedReceiver,
};
use chromium_base::task::RemotePoster;
use chromium_mojom::bindings::InterfaceEndpointHandle;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The remote `mojom::AssociatedInterfaceProvider` of the other end.
pub trait AssociatedInterfaceProviderRemote {
    /// `GetAssociatedInterface(name, receiver)`.
    fn get_associated_interface(&self, name: &str, handle: InterfaceEndpointHandle);
}

/// `AssociatedInterfaceProvider::LocalProvider`.
#[derive(Default)]
struct LocalProvider {
    binders: BTreeMap<String, Binder>,
}

impl LocalProvider {
    fn set_binder_for_name(&mut self, name: &str, binder: Binder) {
        self.binders.insert(name.to_string(), binder);
    }

    fn reset_binder_for_name(&mut self, name: &str) {
        self.binders.remove(name);
    }

    fn has_interface(&self, name: &str) -> bool {
        self.binders.contains_key(name)
    }

    /// The binder of `name`, if there is one. The caller calls it after it has
    /// released the borrow of the provider, as the binder may change the binders.
    fn binder_for(&self, name: &str) -> Option<Binder> {
        self.binders.get(name).cloned()
    }
}

/// `mojo::AssociatedRemote<Interface>`, as far as `GetInterface(remote*)` uses
/// it: a remote that makes a new endpoint and returns its handle.
pub trait AssociatedRemoteBinder {
    /// `BindNewEndpointAndPassReceiver(task_runner)`: the handle of the new
    /// endpoint, which is the receiver of the pending receiver.
    fn bind_new_endpoint_and_pass_receiver(
        &mut self,
        task_runner: Option<RemotePoster>,
    ) -> InterfaceEndpointHandle;
}

/// `blink::AssociatedInterfaceProvider`.
pub struct AssociatedInterfaceProvider {
    proxy: Option<Box<dyn AssociatedInterfaceProviderRemote>>,
    local_provider: RefCell<Option<LocalProvider>>,
    task_runner: Option<RemotePoster>,
}

impl AssociatedInterfaceProvider {
    /// The constructor that takes the remote of the other end, with no task
    /// runner.
    pub fn new(proxy: Box<dyn AssociatedInterfaceProviderRemote>) -> Self {
        Self::new_with_task_runner(proxy, None)
    }

    /// The constructor that takes the remote of the other end and its task runner.
    pub fn new_with_task_runner(
        proxy: Box<dyn AssociatedInterfaceProviderRemote>,
        task_runner: Option<RemotePoster>,
    ) -> Self {
        Self {
            proxy: Some(proxy),
            local_provider: RefCell::new(None),
            task_runner,
        }
    }

    /// The constructor with only a local provider and no task runner.
    pub fn new_local() -> Self {
        Self::new_local_with_task_runner(None)
    }

    /// The constructor with only a local provider and a task runner.
    pub fn new_local_with_task_runner(task_runner: Option<RemotePoster>) -> Self {
        Self {
            proxy: None,
            local_provider: RefCell::new(Some(LocalProvider::default())),
            task_runner,
        }
    }

    /// `GetTaskRunner()`: the task runner of this provider, for callers that make
    /// pending receivers. `None` when there is none.
    pub fn get_task_runner(&self) -> Option<RemotePoster> {
        self.task_runner.clone()
    }

    /// `GetInterface(mojo::AssociatedRemote<Interface>*)`: binds a new endpoint of
    /// `remote` with the task runner of this provider, and passes the receiver on
    /// as `GetInterface(PendingAssociatedReceiver)` does.
    pub fn get_interface_for_remote<I, R>(&self, remote: &mut R)
    where
        I: AssociatedInterface,
        R: AssociatedRemoteBinder,
    {
        let handle = remote.bind_new_endpoint_and_pass_receiver(self.get_task_runner());
        self.get_interface(I::NAME, handle);
    }

    /// `GetInterface(name, handle)`: a local binder takes the call when there is
    /// one, or when there is no remote. Otherwise the remote is called.
    pub fn get_interface(&self, name: &str, handle: InterfaceEndpointHandle) {
        // The borrow of the local provider ends before the binder runs, so that
        // a binder may change the binders of this provider.
        let local_route = {
            let local = self.local_provider.borrow();
            match local.as_ref() {
                Some(local_provider)
                    if local_provider.has_interface(name) || self.proxy.is_none() =>
                {
                    Some(local_provider.binder_for(name))
                }
                _ => None,
            }
        };
        if let Some(binder) = local_route {
            // With no binder, the handle is dropped, as the C++ receiver does.
            if let Some(binder) = binder {
                binder(handle);
            }
            return;
        }
        match &self.proxy {
            Some(proxy) => proxy.get_associated_interface(name, handle),
            // Without a remote the local provider always takes the call above.
            None => debug_assert!(false, "no provider for {name}"),
        }
    }

    /// `GetInterface(PendingAssociatedReceiver<Interface>)`.
    pub fn get_interface_receiver<I: AssociatedInterface>(
        &self,
        receiver: PendingAssociatedReceiver<I>,
    ) {
        self.get_interface(I::NAME, receiver.pass_handle());
    }

    /// `OverrideBinderForTesting`: sets the binder of a local provider, which is
    /// made when needed, or removes it when `binder` is `None`.
    pub fn override_binder_for_testing(&self, name: &str, binder: Option<Binder>) {
        let mut local = self.local_provider.borrow_mut();
        match binder {
            Some(binder) => {
                local
                    .get_or_insert_with(LocalProvider::default)
                    .set_binder_for_name(name, binder);
            }
            None => {
                if let Some(local_provider) = local.as_mut() {
                    local_provider.reset_binder_for_name(name);
                }
            }
        }
    }
}

thread_local! {
    static EMPTY_PROVIDER: AssociatedInterfaceProvider = AssociatedInterfaceProvider::new_local();
}

/// `GetEmptyAssociatedInterfaceProvider`: a provider with no binders, one per
/// thread. Returns what `f` returns, as the provider only lives in the thread.
pub fn with_empty_associated_interface_provider<R>(
    f: impl FnOnce(&AssociatedInterfaceProvider) -> R,
) -> R {
    EMPTY_PROVIDER.with(|provider| f(provider))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Recorder(Rc<RefCell<Vec<(String, u64)>>>);

    impl AssociatedInterfaceProviderRemote for Recorder {
        fn get_associated_interface(&self, name: &str, handle: InterfaceEndpointHandle) {
            self.0.borrow_mut().push((name.to_string(), handle.0));
        }
    }

    #[test]
    fn local_binder_takes_the_call() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let provider = AssociatedInterfaceProvider::new_local();
        let s = Rc::clone(&seen);
        provider.override_binder_for_testing(
            "a.Iface",
            Some(Rc::new(move |h: InterfaceEndpointHandle| {
                s.borrow_mut().push(h.0)
            })),
        );
        provider.get_interface("a.Iface", InterfaceEndpointHandle(5));
        assert_eq!(*seen.borrow(), vec![5]);
    }

    #[test]
    fn local_provider_without_binder_drops_the_handle() {
        let provider = AssociatedInterfaceProvider::new_local();
        provider.get_interface("missing", InterfaceEndpointHandle(9));
    }

    #[test]
    fn unknown_name_goes_to_the_remote() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let provider = AssociatedInterfaceProvider::new(Box::new(Recorder(Rc::clone(&log))));
        provider.override_binder_for_testing("local.Iface", Some(Rc::new(|_| {})));
        provider.get_interface("local.Iface", InterfaceEndpointHandle(1));
        provider.get_interface("remote.Iface", InterfaceEndpointHandle(2));
        assert_eq!(*log.borrow(), vec![("remote.Iface".to_string(), 2)]);
    }

    #[test]
    fn removing_the_override_sends_the_call_to_the_remote() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let provider = AssociatedInterfaceProvider::new(Box::new(Recorder(Rc::clone(&log))));
        provider.override_binder_for_testing("a.Iface", Some(Rc::new(|_| {})));
        provider.override_binder_for_testing("a.Iface", None);
        provider.get_interface("a.Iface", InterfaceEndpointHandle(4));
        assert_eq!(*log.borrow(), vec![("a.Iface".to_string(), 4)]);
    }

    #[test]
    fn binder_may_change_the_binders() {
        // The binder removes itself while it runs: the borrow of the binders
        // must have ended by then, or this panics.
        let provider = Rc::new(AssociatedInterfaceProvider::new_local());
        let weak = Rc::downgrade(&provider);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = Rc::clone(&seen);
        provider.override_binder_for_testing(
            "a.Iface",
            Some(Rc::new(move |h: InterfaceEndpointHandle| {
                if let Some(p) = weak.upgrade() {
                    p.override_binder_for_testing("a.Iface", None);
                }
                s.borrow_mut().push(h.0);
            })),
        );
        provider.get_interface("a.Iface", InterfaceEndpointHandle(6));
        provider.get_interface("a.Iface", InterfaceEndpointHandle(7));
        assert_eq!(*seen.borrow(), vec![6]);
    }

    #[test]
    fn empty_provider_drops_calls() {
        with_empty_associated_interface_provider(|provider| {
            provider.get_interface("any", InterfaceEndpointHandle(8));
        });
    }
}
