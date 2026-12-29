// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/binder_registry.h.

use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

use crate::interface_binder::{
    BinderCallback, CallbackBinder, GenericCallbackBinder, InterfaceBinder, NamedBinderCallback,
    TypedBinderCallback,
};
use crate::stand_ins::{InterfaceName, ScopedMessagePipeHandle};

type BinderMap<A> = BTreeMap<String, Box<dyn InterfaceBinder<A>>>;

/// The binders of the interfaces that a service can bind, by name. `A` is the
/// tuple of binder arguments.
pub struct BinderRegistryWithArgs<A> {
    binders: BinderMap<A>,
}

/// A registry without binder arguments.
pub type BinderRegistry = BinderRegistryWithArgs<()>;

impl<A: 'static> Default for BinderRegistryWithArgs<A> {
    fn default() -> Self {
        Self {
            binders: BTreeMap::new(),
        }
    }
}

impl<A: 'static> BinderRegistryWithArgs<A> {
    /// Adds a binder for the typed interface `T`.
    pub fn add_interface<T: InterfaceName + ?Sized + 'static>(
        &mut self,
        callback: TypedBinderCallback<T, A>,
        task_queue: Option<TaskQueue>,
    ) {
        self.set_interface_binder(
            T::NAME,
            Box::new(CallbackBinder::<T, A>::new(callback, task_queue)),
        );
    }

    /// Adds a binder for the interface called `interface_name`, given the pipe
    /// and the arguments.
    pub fn add_handle_interface(
        &mut self,
        interface_name: &str,
        callback: BinderCallback<A>,
        task_queue: Option<TaskQueue>,
    ) {
        self.set_interface_binder(
            interface_name,
            Box::new(GenericCallbackBinder::from_handle_callback(
                callback, task_queue,
            )),
        );
    }

    /// Adds a binder for the interface called `interface_name`, which also gets
    /// the name.
    pub fn add_generic_interface(
        &mut self,
        interface_name: &str,
        binder: NamedBinderCallback<A>,
        task_queue: Option<TaskQueue>,
    ) {
        self.set_interface_binder(
            interface_name,
            Box::new(GenericCallbackBinder::new(binder, task_queue)),
        );
    }

    /// Removes the binder for the typed interface `T`.
    pub fn remove_interface<T: InterfaceName + ?Sized + 'static>(&mut self) {
        self.remove_interface_by_name(T::NAME);
    }

    /// Removes the binder for `interface_name`, if there is one.
    pub fn remove_interface_by_name(&mut self, interface_name: &str) {
        self.binders.remove(interface_name);
    }

    pub fn clear(&mut self) {
        self.binders.clear();
    }

    /// Whether a binder is registered for `interface_name`.
    pub fn can_bind_interface(&self, interface_name: &str) -> bool {
        self.binders.contains_key(interface_name)
    }

    /// Binds `interface_name` with its binder. Without a binder the pipe is
    /// dropped, and an error is written.
    pub fn bind_interface(
        &self,
        interface_name: &str,
        interface_pipe: ScopedMessagePipeHandle,
        args: A,
    ) {
        match self.binders.get(interface_name) {
            Some(binder) => binder.bind_interface(interface_name, interface_pipe, args),
            None => eprintln!("Failed to locate a binder for interface \"{interface_name}\"."),
        }
    }

    /// Binds `interface_name` if there is a binder, and takes the pipe out of
    /// `interface_pipe`. Returns whether it bound.
    pub fn try_bind_interface(
        &self,
        interface_name: &str,
        interface_pipe: &mut ScopedMessagePipeHandle,
        args: A,
    ) -> bool {
        let can_bind = self.can_bind_interface(interface_name);
        if can_bind {
            self.bind_interface(interface_name, std::mem::take(interface_pipe), args);
        }
        can_bind
    }

    /// A weak reference to the registry, which is held in an Rc.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// Appends the interface names to `out`.
    pub fn get_interfaces_for_testing(&self, out: &mut Vec<String>) {
        out.extend(self.binders.keys().cloned());
    }

    fn set_interface_binder(&mut self, interface_name: &str, binder: Box<dyn InterfaceBinder<A>>) {
        self.remove_interface_by_name(interface_name);
        self.binders.insert(interface_name.to_string(), binder);
    }
}
