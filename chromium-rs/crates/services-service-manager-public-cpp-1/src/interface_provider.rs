// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/interface_provider.{h,cc}.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::service_manager::public::mojom::interface_provider::InterfaceProvider as WireInterfaceProvider;

use crate::stand_ins::{InterfaceName, ScopedMessagePipeHandle};

/// A binder that takes the pipe of an interface, as a RepeatingCallback.
pub type Binder = Rc<dyn Fn(ScopedMessagePipeHandle)>;

type BinderMap = BTreeMap<String, Binder>;

/// Forwards every call to another InterfaceProvider. It is the receiving end of
/// a pipe that has been fused with the other one.
struct Forwarder {
    remote: Remote<dyn WireInterfaceProvider>,
}

impl WireInterfaceProvider for Forwarder {
    fn get_interface(&self, interface_name: String, pipe: chromium_mojom::bindings::Handle) {
        self.remote
            .call(move |provider| provider.get_interface(interface_name, pipe));
    }
}

/// A remote InterfaceProvider, with local binders for names that must not go to
/// the remote. Used by the GetInterface methods of Connection.
pub struct InterfaceProvider {
    binders: RefCell<BinderMap>,
    interface_provider: RefCell<Option<Remote<dyn WireInterfaceProvider>>>,
    pending_receiver: RefCell<Option<PendingReceiver<dyn WireInterfaceProvider>>>,
    fused_receiver: RefCell<Option<Receiver<dyn WireInterfaceProvider>>>,
}

/// Test helpers that set and clear the local binders of an InterfaceProvider.
pub struct TestApi<'a> {
    provider: &'a InterfaceProvider,
}

impl<'a> TestApi<'a> {
    pub fn new(provider: &'a InterfaceProvider) -> Self {
        Self { provider }
    }

    pub fn set_binder_for_name(&self, name: &str, binder: Binder) {
        self.provider.set_binder_for_name(name, binder);
    }

    pub fn has_binder_for_name(&self, name: &str) -> bool {
        self.provider.has_binder_for_name(name)
    }

    pub fn clear_binder_for_name(&self, name: &str) {
        self.provider.clear_binder_for_name(name);
    }

    pub fn clear_binders(&self) {
        self.provider.clear_binders();
    }
}

impl InterfaceProvider {
    /// A provider that works at once, though it is not bound to a remote yet.
    /// Call `bind` to connect it.
    pub fn new(task_queue: TaskQueue) -> Self {
        let (pending_remote, pending_receiver) = pipe::<dyn WireInterfaceProvider>(&task_queue);
        Self {
            binders: RefCell::new(BTreeMap::new()),
            interface_provider: RefCell::new(Some(pending_remote.bind())),
            pending_receiver: RefCell::new(Some(pending_receiver)),
            fused_receiver: RefCell::new(None),
        }
    }

    /// A provider that uses `interface_provider` to make remote requests.
    pub fn from_remote(
        interface_provider: PendingRemote<dyn WireInterfaceProvider>,
        _task_queue: TaskQueue,
    ) -> Self {
        Self {
            binders: RefCell::new(BTreeMap::new()),
            interface_provider: RefCell::new(Some(interface_provider.bind())),
            pending_receiver: RefCell::new(None),
            fused_receiver: RefCell::new(None),
        }
    }

    /// Closes the remote, so that another one can be bound.
    pub fn close(&self) {
        self.pending_receiver.borrow_mut().take();
        self.interface_provider.borrow_mut().take();
    }

    /// Binds the provider to `interface_provider`. If the provider was made
    /// without a remote, its own pipe is fused with it: its calls go on to
    /// `interface_provider`.
    pub fn bind(&self, interface_provider: PendingRemote<dyn WireInterfaceProvider>) {
        let pending = self.pending_receiver.borrow_mut().take();
        match pending {
            Some(receiver) => {
                let forwarder: Rc<dyn WireInterfaceProvider> = Rc::new(Forwarder {
                    remote: interface_provider.bind(),
                });
                *self.fused_receiver.borrow_mut() = Some(receiver.bind(forwarder));
            }
            None => {
                *self.interface_provider.borrow_mut() = Some(interface_provider.bind());
            }
        }
    }

    /// Runs `closure` when the remote provider pipe is closed.
    pub fn set_connection_lost_closure(&self, connection_lost_closure: impl FnOnce() + 'static) {
        if let Some(remote) = self.interface_provider.borrow().as_ref() {
            remote.set_disconnect_handler(connection_lost_closure);
        }
    }

    /// A weak reference to the provider, which is held in an Rc.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// Binds the interface `T` to `receiver`.
    pub fn get_interface<T: InterfaceName + ?Sized + 'static>(&self, receiver: PendingReceiver<T>) {
        self.get_interface_by_name(T::NAME, ScopedMessagePipeHandle::from_receiver(receiver));
    }

    /// Binds the interface called `name` to the pipe. A local binder is used if
    /// there is one, otherwise the call goes to the remote. Without a remote the
    /// pipe is dropped.
    pub fn get_interface_by_name(&self, name: &str, request_handle: ScopedMessagePipeHandle) {
        let binder = self.binders.borrow().get(name).cloned();
        if let Some(binder) = binder {
            binder(request_handle);
            return;
        }
        if let Some(remote) = self.interface_provider.borrow().as_ref() {
            let name = name.to_string();
            let handle = request_handle.into_handle();
            remote.call(move |provider| provider.get_interface(name, handle));
        }
    }

    fn set_binder_for_name(&self, name: &str, binder: Binder) {
        self.binders.borrow_mut().insert(name.to_string(), binder);
    }

    fn has_binder_for_name(&self, name: &str) -> bool {
        self.binders.borrow().contains_key(name)
    }

    fn clear_binder_for_name(&self, name: &str) {
        self.binders.borrow_mut().remove(name);
    }

    fn clear_binders(&self) {
        self.binders.borrow_mut().clear();
    }
}
