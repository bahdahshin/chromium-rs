// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of ui/base/glib/scoped_gsignal.{h,cc}.
//!
//! The GLib signal calls are the trait [`GSignalOps`]. The lifetime of the
//! connection is the port: the handler is disconnected when the `ScopedGSignal`
//! is dropped or reset, and when the GObject finalizes the closure.
//!
//! The C++ handler takes the signal's extra arguments as template parameters.
//! GLib marshals those with the C ABI, so this port passes only the sender.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::scoped_gobject::{GObjectOps, ScopedGObject};

/// `G_CONNECT_AFTER`.
pub const G_CONNECT_AFTER: u32 = 1 << 0;
/// `G_CONNECT_SWAPPED`.
pub const G_CONNECT_SWAPPED: u32 = 1 << 1;

/// The GLib signal calls on a GObject, in addition to the reference counting.
pub trait GSignalOps: GObjectOps + 'static {
    /// A `GClosure`. Cloning copies the pointer.
    type Closure: Clone;

    /// `g_cclosure_new`: a floating closure that calls `callback` with the
    /// object, and that calls `finalize` when the closure is finalized.
    fn g_cclosure_new(
        &self,
        swapped: bool,
        callback: Rc<dyn Fn(&Self)>,
        finalize: Box<dyn FnOnce()>,
    ) -> Self::Closure;

    /// `g_signal_connect_closure`. Returns the handler id, or 0 if the signal does
    /// not exist. A successful connection takes over the closure.
    fn g_signal_connect_closure(
        &self,
        detailed_signal: &str,
        closure: &Self::Closure,
        after: bool,
    ) -> u64;

    /// `g_signal_handler_disconnect`.
    fn g_signal_handler_disconnect(&self, handler_id: u64);

    /// `g_closure_remove_finalize_notifier`.
    fn g_closure_remove_finalize_notifier(&self, closure: &Self::Closure);

    /// `g_closure_unref`.
    fn g_closure_unref(&self, closure: &Self::Closure);
}

/// The handler of a signal: called with the sender.
type Handler<T> = Rc<dyn Fn(&T)>;

/// The state that the closure of a connection refers to. The closure holds a
/// `Weak` to it, so that the closure does not keep the state alive.
struct SignalState<T: GSignalOps> {
    /// 0 when not connected.
    signal_id: u64,
    sender: Option<T>,
    gclosure: Option<T::Closure>,
    handler: Option<Handler<T>>,
}

/// What `OnDisconnected` releases. The caller drops it after the borrow of the
/// state has ended, since a drop can run code.
struct Released<T: GSignalOps> {
    _sender: Option<T>,
    _gclosure: Option<T::Closure>,
    _handler: Option<Handler<T>>,
}

impl<T: GSignalOps> SignalState<T> {
    fn connected(&self) -> bool {
        self.signal_id != 0
    }

    /// The sender, signal id and closure that a disconnect needs.
    fn disconnect_target(&self) -> Option<(T, u64, T::Closure)> {
        match (&self.sender, &self.gclosure) {
            (Some(sender), Some(gclosure)) if self.connected() => {
                Some((sender.clone(), self.signal_id, gclosure.clone()))
            }
            _ => None,
        }
    }

    /// `OnDisconnected`.
    fn on_disconnected(&mut self) -> Released<T> {
        assert!(self.connected(), "OnDisconnected while not connected");
        self.signal_id = 0;
        Released {
            _sender: self.sender.take(),
            _gclosure: self.gclosure.take(),
            _handler: self.handler.take(),
        }
    }
}

/// `SignalImpl`: one connection of a handler to a signal.
struct SignalImpl<T: GSignalOps> {
    state: Rc<RefCell<SignalState<T>>>,
}

impl<T: GSignalOps> SignalImpl<T> {
    fn new(instance: &T, detailed_signal: &str, handler: Handler<T>, connect_flags: u32) -> Self {
        let swapped = connect_flags & G_CONNECT_SWAPPED != 0;
        let after = connect_flags & G_CONNECT_AFTER != 0;
        let state = Rc::new(RefCell::new(SignalState {
            signal_id: 0,
            sender: None,
            gclosure: None,
            handler: None,
        }));
        let impl_ = SignalImpl {
            state: Rc::clone(&state),
        };

        let weak_for_emit: Weak<RefCell<SignalState<T>>> = Rc::downgrade(&state);
        let callback: Rc<dyn Fn(&T)> = Rc::new(move |sender: &T| {
            // Take the handler out of the borrow before it runs: the handler may
            // disconnect this signal.
            let handler = weak_for_emit.upgrade().and_then(|state| {
                let handler = state.borrow().handler.clone();
                handler
            });
            if let Some(handler) = handler {
                handler(sender);
            }
        });
        let weak_for_finalize = Rc::downgrade(&state);
        let finalize: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(state) = weak_for_finalize.upgrade() {
                let released = state.borrow_mut().on_disconnected();
                drop(released);
            }
        });

        let gclosure = instance.g_cclosure_new(swapped, callback, finalize);
        let signal_id = instance.g_signal_connect_closure(detailed_signal, &gclosure, after);
        if signal_id == 0 {
            // Prevent the finalize notifier from running. Then drop the floating
            // reference, which frees the closure.
            instance.g_closure_remove_finalize_notifier(&gclosure);
            instance.g_closure_unref(&gclosure);
            return impl_;
        }
        {
            let mut state_ref = state.borrow_mut();
            state_ref.signal_id = signal_id;
            state_ref.sender = Some(instance.clone());
            state_ref.handler = Some(handler);
            state_ref.gclosure = Some(gclosure);
        }
        impl_
    }

    fn connected(&self) -> bool {
        self.state.borrow().connected()
    }
}

impl<T: GSignalOps> Drop for SignalImpl<T> {
    /// `~SignalImpl`.
    fn drop(&mut self) {
        if !self.state.borrow().connected() {
            return;
        }
        let connection = self.state.borrow().disconnect_target();
        if let Some((sender, signal_id, gclosure)) = connection {
            // If the finalize notifier stayed, it would run after this object is
            // gone. Remove it first, then disconnect, then release the state here.
            sender.g_closure_remove_finalize_notifier(&gclosure);
            sender.g_signal_handler_disconnect(signal_id);
        }
        let released = self.state.borrow_mut().on_disconnected();
        drop(released);
    }
}

/// `ScopedGSignal`: a handler connected to a signal, that is disconnected when
/// this object is dropped or reset.
pub struct ScopedGSignal<T: GSignalOps> {
    impl_: Option<SignalImpl<T>>,
}

impl<T: GSignalOps> Default for ScopedGSignal<T> {
    /// Constructs an unconnected `ScopedGSignal`.
    fn default() -> Self {
        ScopedGSignal { impl_: None }
    }
}

impl<T: GSignalOps> ScopedGSignal<T> {
    /// Connects `handler` to `detailed_signal` of `instance`. If the connection
    /// fails, the result is not connected, and `connected()` says so.
    ///
    /// `instance` may be a `ScopedGObject`: see [`ScopedGSignal::new_scoped`].
    pub fn new(
        instance: &T,
        detailed_signal: &str,
        handler: impl Fn(&T) + 'static,
        connect_flags: u32,
    ) -> Self {
        let impl_ = SignalImpl::new(instance, detailed_signal, Rc::new(handler), connect_flags);
        let impl_ = if impl_.connected() { Some(impl_) } else { None };
        ScopedGSignal { impl_ }
    }

    /// The overload for a `ScopedGObject`.
    ///
    /// # Panics
    ///
    /// Panics if `instance` is null (the C++ CHECK on the instance).
    pub fn new_scoped(
        instance: &ScopedGObject<T>,
        detailed_signal: &str,
        handler: impl Fn(&T) + 'static,
        connect_flags: u32,
    ) -> Self {
        let instance = instance.get().expect("ScopedGSignal needs an instance");
        Self::new(instance, detailed_signal, handler, connect_flags)
    }

    /// Whether the handler is connected.
    pub fn connected(&self) -> bool {
        self.impl_.as_ref().is_some_and(SignalImpl::connected)
    }

    /// Disconnects the handler.
    pub fn reset(&mut self) {
        self.impl_ = None;
    }
}

#[cfg(test)]
mod tests;
