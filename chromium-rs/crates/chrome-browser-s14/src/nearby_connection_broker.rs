// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/secure_channel/nearby_connection_broker.{h,cc}`.
//!
//! The base of a Nearby Connection to one device. It owns the Mojo ends of the
//! connection and relays the messages and the connection states.
//!
//! Differences from the C++:
//! - C++ makes the object the receiver of its own Mojo pipes. Here the receivers
//!   forward the calls through a `Weak` handle to the [`NearbyConnectionBrokerImpl`]
//!   object, so the pipes do not keep the object alive.
//! - The virtual methods that the C++ derived class overrides are the trait
//!   [`NearbyConnectionBrokerImpl`]: the two mojom calls, which are pure virtual
//!   in C++, and `on_mojo_disconnection`, which is empty by default.
//! - A Mojo end that has been reset is an empty `Option`. In C++ it is an
//!   unbound object, and calling it is an error there. Here the notifications
//!   are then dropped.
//! - A `CHECK` is an `assert!`, and panics.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStateListener, NearbyConnectionStep, NearbyConnectionStepResult,
    NearbyFilePayloadHandler, NearbyMessageReceiver, NearbyMessageSender,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FilePayloadListener, PayloadFiles,
};

/// The methods that a derived class of [`NearbyConnectionBroker`] provides.
pub trait NearbyConnectionBrokerImpl: NearbyMessageSender + NearbyFilePayloadHandler {
    /// `OnMojoDisconnection()`: runs when one of the Mojo ends disconnects.
    /// Does nothing by default.
    fn on_mojo_disconnection(&self) {}
}

/// Forwards the calls of one Mojo pipe to the object, while the object is alive.
struct Forward<I: NearbyConnectionBrokerImpl>(Weak<I>);

impl<I: NearbyConnectionBrokerImpl> NearbyMessageSender for Forward<I> {
    fn send_message(&self, message: String, callback: Box<dyn FnOnce(bool)>) {
        // The object is gone, so the pipe is closed and no reply is sent.
        if let Some(object) = self.0.upgrade() {
            object.send_message(message, callback);
        }
    }
}

impl<I: NearbyConnectionBrokerImpl> NearbyFilePayloadHandler for Forward<I> {
    fn register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        listener: PendingRemote<dyn FilePayloadListener>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        if let Some(object) = self.0.upgrade() {
            object.register_payload_file(payload_id, payload_files, listener, callback);
        }
    }
}

/// The Mojo ends that a [`NearbyConnectionBroker`] is created with.
pub struct NearbyConnectionBrokerPipes {
    pub message_sender_receiver: PendingReceiver<dyn NearbyMessageSender>,
    pub file_payload_handler_receiver: PendingReceiver<dyn NearbyFilePayloadHandler>,
    pub message_receiver_remote: PendingRemote<dyn NearbyMessageReceiver>,
    pub nearby_connection_state_listener_remote: PendingRemote<dyn NearbyConnectionStateListener>,
}

/// `NearbyConnectionBroker`: the Mojo ends of one connection request to a device.
pub struct NearbyConnectionBroker {
    bluetooth_public_address: Vec<u8>,
    message_sender_receiver: RefCell<Option<Receiver<dyn NearbyMessageSender>>>,
    file_payload_handler_receiver: RefCell<Option<Receiver<dyn NearbyFilePayloadHandler>>>,
    message_receiver_remote: RefCell<Option<Remote<dyn NearbyMessageReceiver>>>,
    nearby_connection_state_listener_remote:
        RefCell<Option<Remote<dyn NearbyConnectionStateListener>>>,
    on_connected_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    on_disconnected_callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl NearbyConnectionBroker {
    /// The constructor of `NearbyConnectionBroker`. `this` is the object that
    /// derives from the broker, and the receivers call it.
    ///
    /// Each of the four Mojo ends calls `on_mojo_disconnection` of `this` when it
    /// disconnects.
    pub fn new<I: NearbyConnectionBrokerImpl + 'static>(
        this: &Weak<I>,
        bluetooth_public_address: &[u8],
        pipes: NearbyConnectionBrokerPipes,
        on_connected_callback: Box<dyn FnOnce()>,
        on_disconnected_callback: Box<dyn FnOnce()>,
    ) -> Self {
        let NearbyConnectionBrokerPipes {
            message_sender_receiver,
            file_payload_handler_receiver,
            message_receiver_remote,
            nearby_connection_state_listener_remote,
        } = pipes;
        let message_sender_receiver =
            message_sender_receiver.bind(std::rc::Rc::new(Forward(this.clone())));
        let file_payload_handler_receiver =
            file_payload_handler_receiver.bind(std::rc::Rc::new(Forward(this.clone())));
        let message_receiver_remote = message_receiver_remote.bind();
        let nearby_connection_state_listener_remote =
            nearby_connection_state_listener_remote.bind();

        let on_disconnect = |this: &Weak<I>| {
            let this = this.clone();
            move || {
                if let Some(object) = this.upgrade() {
                    object.on_mojo_disconnection();
                }
            }
        };
        message_sender_receiver.set_disconnect_handler(on_disconnect(this));
        file_payload_handler_receiver.set_disconnect_handler(on_disconnect(this));
        message_receiver_remote.set_disconnect_handler(on_disconnect(this));
        nearby_connection_state_listener_remote.set_disconnect_handler(on_disconnect(this));

        Self {
            bluetooth_public_address: bluetooth_public_address.to_vec(),
            message_sender_receiver: RefCell::new(Some(message_sender_receiver)),
            file_payload_handler_receiver: RefCell::new(Some(file_payload_handler_receiver)),
            message_receiver_remote: RefCell::new(Some(message_receiver_remote)),
            nearby_connection_state_listener_remote: RefCell::new(Some(
                nearby_connection_state_listener_remote,
            )),
            on_connected_callback: RefCell::new(Some(on_connected_callback)),
            on_disconnected_callback: RefCell::new(Some(on_disconnected_callback)),
        }
    }

    /// `bluetooth_public_address()`.
    pub fn bluetooth_public_address(&self) -> &[u8] {
        &self.bluetooth_public_address
    }

    /// `InvokeDisconnectedCallback()`: closes the four Mojo ends, then runs the
    /// disconnected callback.
    pub fn invoke_disconnected_callback(&self) {
        // The ends are closed outside the borrows, as their closing may run code.
        let message_sender_receiver = self.message_sender_receiver.borrow_mut().take();
        drop(message_sender_receiver);
        let file_payload_handler_receiver = self.file_payload_handler_receiver.borrow_mut().take();
        drop(file_payload_handler_receiver);
        let message_receiver_remote = self.message_receiver_remote.borrow_mut().take();
        drop(message_receiver_remote);
        let nearby_connection_state_listener_remote = self
            .nearby_connection_state_listener_remote
            .borrow_mut()
            .take();
        drop(nearby_connection_state_listener_remote);

        let callback = self.on_disconnected_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `NotifyConnected()`: runs the connected callback, once.
    ///
    /// # Panics
    ///
    /// Panics if the connected callback has already run.
    pub fn notify_connected(&self) {
        let callback = self.on_connected_callback.borrow_mut().take();
        assert!(callback.is_some(), "the connected callback has already run");
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `NotifyMessageReceived()`: sends `received_message` to the message receiver.
    pub fn notify_message_received(&self, received_message: &str) {
        let message = received_message.to_string();
        if let Some(remote) = self.message_receiver_remote.borrow().as_ref() {
            remote.call(move |receiver| receiver.on_message_received(message));
        }
    }

    /// `NotifyConnectionStateChanged()`: sends the step and its result to the
    /// connection state listener.
    pub fn notify_connection_state_changed(
        &self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        if let Some(remote) = self
            .nearby_connection_state_listener_remote
            .borrow()
            .as_ref()
        {
            remote.call(move |listener| listener.on_nearby_connection_state_changed(step, result));
        }
    }
}
