// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cast/api_bindings/scoped_api_binding.h` and `.cc`.
//!
//! The binding is shared as an `Rc`, because the manager calls it through a
//! handler that holds a `Weak` reference, and because a port keeps the binding
//! as its receiver, which must not borrow anything. The manager and the delegate
//! are shared the same way. The C++ passes them as raw pointers that must outlive
//! the binding. A delegate that is gone is treated as no delegate.

use crate::manager::{BindingsBackend, Manager};
use crate::message_port::{MessagePortReceiver, Port};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `ScopedApiBinding::Delegate`: the messages of the binding's port.
pub trait Delegate {
    /// The name for which port connection requests are routed to the delegate.
    fn get_port_name(&self) -> &[u8];

    /// Called when the port is connected. It can send the client its first
    /// state, for example.
    fn on_connected(&self) {}

    /// Called for each message that arrives on the port. Returns whether the
    /// message was accepted.
    fn on_message(&self, message: &[u8]) -> bool;

    /// Called when the port is disconnected.
    fn on_disconnected(&self) {}
}

/// `cast_api_bindings::ScopedApiBinding`.
pub struct ScopedApiBinding<B: BindingsBackend + 'static> {
    bindings_manager: Rc<Manager<B>>,
    delegate: Option<Weak<dyn Delegate>>,
    /// The port name that the handler was registered under, if there is a
    /// delegate.
    port_name: Option<Vec<u8>>,
    js_bindings_id: String,
    /// The port that the page uses to send messages to this binding.
    message_port: RefCell<Option<Port>>,
    weak_self: Weak<ScopedApiBinding<B>>,
}

impl<B: BindingsBackend + 'static> ScopedApiBinding<B> {
    /// `ScopedApiBinding(bindings_manager, delegate, js_bindings_id,
    /// js_bindings)`.
    ///
    /// `bindings_manager` is where the binding is published. `delegate` is
    /// optional: without it, the bindings need no communication. `js_bindings_id`
    /// must not be empty and must be unique, and `js_bindings` is the script to
    /// inject.
    pub fn new(
        bindings_manager: Rc<Manager<B>>,
        delegate: Option<Weak<dyn Delegate>>,
        js_bindings_id: &str,
        js_bindings: &str,
    ) -> Rc<Self> {
        debug_assert!(!js_bindings_id.is_empty());
        bindings_manager.add_binding(js_bindings_id, js_bindings);
        let port_name = delegate
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|delegate| delegate.get_port_name().to_vec());
        Rc::new_cyclic(|weak: &Weak<Self>| {
            if let Some(port_name) = &port_name {
                let binding = weak.clone();
                bindings_manager.register_port_handler(
                    port_name,
                    Rc::new(move |port| {
                        if let Some(binding) = binding.upgrade() {
                            binding.on_port_connected(port);
                        }
                    }),
                );
            }
            Self {
                bindings_manager,
                delegate,
                port_name,
                js_bindings_id: js_bindings_id.to_owned(),
                message_port: RefCell::new(None),
                weak_self: weak.clone(),
            }
        })
    }

    /// `SendMessage`: sends `data` to the page. Returns false when the port is
    /// not connected, or when the message could not be posted.
    pub fn send_message(&self, data: &[u8]) -> bool {
        let port = self.message_port.borrow().clone();
        let Some(port) = port.filter(|port| port.can_post_message()) else {
            // A message for a port that is not connected is dropped.
            return false;
        };
        port.post_message(data)
    }

    /// The id that the bindings script is published under.
    pub fn js_bindings_id(&self) -> &str {
        &self.js_bindings_id
    }

    /// `OnPortConnected`: the page has connected its port to this binding.
    fn on_port_connected(&self, port: Port) {
        port.set_receiver(self.weak_self.clone());
        // The old port, if any, is dropped after the state is free.
        let old = self.message_port.replace(Some(port));
        drop(old);
        if let Some(delegate) = self.delegate() {
            delegate.on_connected();
        }
    }

    fn delegate(&self) -> Option<Rc<dyn Delegate>> {
        self.delegate.as_ref().and_then(Weak::upgrade)
    }
}

impl<B: BindingsBackend + 'static> Drop for ScopedApiBinding<B> {
    fn drop(&mut self) {
        if let Some(port_name) = &self.port_name {
            self.bindings_manager.unregister_port_handler(port_name);
        }
    }
}

impl<B: BindingsBackend + 'static> MessagePortReceiver for ScopedApiBinding<B> {
    fn on_message(&self, message: &[u8], _ports: Vec<Port>) -> bool {
        // A message with no delegate is not accepted.
        self.delegate()
            .is_some_and(|delegate| delegate.on_message(message))
    }

    fn on_pipe_error(&self) {
        let old = self.message_port.replace(None);
        drop(old);
        if let Some(delegate) = self.delegate() {
            delegate.on_disconnected();
        }
    }
}
