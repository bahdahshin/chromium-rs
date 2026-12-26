// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/interface_binder.h.
//!
//! The C++ BinderArgs... are one tuple type argument `A` here, and `()` when
//! there are none.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingReceiver;

use crate::stand_ins::ScopedMessagePipeHandle;

/// A RepeatingCallback of a pipe and the binder arguments.
pub type BinderCallback<A> = Rc<dyn Fn(ScopedMessagePipeHandle, A)>;

/// A binder for a named interface: the name, the pipe and the binder arguments.
pub type NamedBinderCallback<A> = Rc<dyn Fn(&str, ScopedMessagePipeHandle, A)>;

/// A binder for the typed receiver of `T` and the binder arguments.
pub type TypedBinderCallback<T, A> = Rc<dyn Fn(PendingReceiver<T>, A)>;

/// Passes the pipe and the arguments on to `callback`, ignoring the name.
pub fn bind_callback_adapter<A>(
    callback: &BinderCallback<A>,
    _interface_name: &str,
    handle: ScopedMessagePipeHandle,
    args: A,
) {
    callback(handle, args);
}

/// Asks for an interface to be bound to a pipe.
pub trait InterfaceBinder<A> {
    /// Binds an implementation of `interface_name` to `handle`. If the binder
    /// binds it, it takes the pipe.
    fn bind_interface(&self, interface_name: &str, handle: ScopedMessagePipeHandle, args: A);
}

/// Binds a typed receiver with a callback, on `task_queue` if it is set.
pub struct CallbackBinder<T: ?Sized + 'static, A> {
    callback: TypedBinderCallback<T, A>,
    task_queue: Option<TaskQueue>,
}

impl<T: ?Sized + 'static, A: 'static> CallbackBinder<T, A> {
    pub fn new(callback: TypedBinderCallback<T, A>, task_queue: Option<TaskQueue>) -> Self {
        Self {
            callback,
            task_queue,
        }
    }

    fn run_callback(callback: &TypedBinderCallback<T, A>, receiver: PendingReceiver<T>, args: A) {
        callback(receiver, args);
    }

    fn run_bind_receiver_callback(
        callback: &TypedBinderCallback<T, A>,
        receiver: PendingReceiver<T>,
        args: A,
    ) {
        callback(receiver, args);
    }
}

impl<T: ?Sized + 'static, A: 'static> InterfaceBinder<A> for CallbackBinder<T, A> {
    fn bind_interface(&self, _interface_name: &str, handle: ScopedMessagePipeHandle, args: A) {
        // A pipe of another interface is dropped, which closes it.
        let Some(receiver) = handle.into_receiver::<T>() else {
            return;
        };
        match &self.task_queue {
            Some(queue) => {
                let callback = Rc::clone(&self.callback);
                queue.post(move || Self::run_bind_receiver_callback(&callback, receiver, args));
            }
            None => Self::run_callback(&self.callback, receiver, args),
        }
    }
}

/// Binds any pipe by its interface name, on `task_queue` if it is set.
pub struct GenericCallbackBinder<A> {
    callback: NamedBinderCallback<A>,
    task_queue: Option<TaskQueue>,
}

impl<A: 'static> GenericCallbackBinder<A> {
    pub fn new(callback: NamedBinderCallback<A>, task_queue: Option<TaskQueue>) -> Self {
        Self {
            callback,
            task_queue,
        }
    }

    /// Binds with a callback that does not take the name.
    pub fn from_handle_callback(
        callback: BinderCallback<A>,
        task_queue: Option<TaskQueue>,
    ) -> Self {
        let adapter: NamedBinderCallback<A> = Rc::new(move |name: &str, handle, args| {
            bind_callback_adapter(&callback, name, handle, args);
        });
        Self::new(adapter, task_queue)
    }

    fn run_callback(
        callback: &NamedBinderCallback<A>,
        interface_name: &str,
        handle: ScopedMessagePipeHandle,
        args: A,
    ) {
        callback(interface_name, handle, args);
    }
}

impl<A: 'static> InterfaceBinder<A> for GenericCallbackBinder<A> {
    fn bind_interface(&self, interface_name: &str, handle: ScopedMessagePipeHandle, args: A) {
        match &self.task_queue {
            Some(queue) => {
                let callback = Rc::clone(&self.callback);
                let name = interface_name.to_string();
                queue.post(move || Self::run_callback(&callback, &name, handle, args));
            }
            None => Self::run_callback(&self.callback, interface_name, handle, args),
        }
    }
}
