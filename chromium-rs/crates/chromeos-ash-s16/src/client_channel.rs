// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/client_channel.{h,cc}`.
//!
//! The C++ class is abstract. Here the subclass implements [`ClientChannel`]'s
//! `perform_*` methods and returns its [`ClientChannelBase`] from `base`, and
//! the public methods are default methods of the trait.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionMetadata;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferUpdate, PayloadFiles,
};

/// `ClientChannel::Observer`.
pub trait ClientChannelObserver {
    /// Called when the channel is disconnected.
    fn on_disconnected(&self);
    /// Called when a payload message is received.
    fn on_message_received(&self, payload: &[u8]);
    /// Called when the state of the Nearby connection changes.
    fn on_nearby_connection_state_changed(
        &self,
        _step: NearbyConnectionStep,
        _result: NearbyConnectionStepResult,
    ) {
    }
}

/// The state and the observers that every `ClientChannel` has.
#[derive(Default)]
pub struct ClientChannelBase {
    observer_list: ObserverList<dyn ClientChannelObserver>,
    is_disconnected: Cell<bool>,
}

/// A full-duplex communication channel which is guaranteed to be authenticated
/// (i.e., the two sides of the channel both belong to the same underlying
/// user). All messages sent and received over the channel are encrypted.
///
/// To disconnect the channel, the client drops its handle.
pub trait ClientChannel {
    /// The state that the subclass keeps, as the C++ base class does.
    fn base(&self) -> &ClientChannelBase;

    /// Performs the sending of `payload`. The channel is not disconnected.
    fn perform_send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>);

    /// Performs the registration of `payload_files`. The channel is not
    /// disconnected.
    fn perform_register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    );

    /// Performs the request for the connection metadata. The channel is not
    /// disconnected.
    fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>);

    /// Requests the connection metadata. Returns `false` when the channel is
    /// disconnected, and then `callback` is not run.
    fn get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) -> bool {
        if self.is_disconnected() {
            return false;
        }
        self.perform_get_connection_metadata(callback);
        true
    }

    /// Sends a message with `payload`. Once the message has been sent,
    /// `on_sent_callback` is run. Returns whether the channel was able to start
    /// sending the message. This only fails when the connection has been
    /// disconnected.
    fn send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) -> bool {
        if self.is_disconnected() {
            return false;
        }
        self.perform_send_message(payload, on_sent_callback);
        true
    }

    /// Registers `payload_files` to receive an incoming file transfer with the
    /// given `payload_id`. `registration_result_callback` gets `true` when the
    /// file was registered, and `false` when the registration failed or when
    /// the connection type does not support it.
    fn register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        if self.is_disconnected() {
            registration_result_callback(false);
            return;
        }
        self.perform_register_payload_file(
            payload_id,
            payload_files,
            file_transfer_update_callback,
            registration_result_callback,
        );
    }

    /// Whether the channel has been disconnected.
    fn is_disconnected(&self) -> bool {
        self.base().is_disconnected.get()
    }

    /// Adds `observer`. Adding it again has no effect.
    fn add_observer(&self, observer: &Rc<dyn ClientChannelObserver>) {
        self.base().observer_list.add(observer);
    }

    /// Removes `observer`.
    fn remove_observer(&self, observer: &Rc<dyn ClientChannelObserver>) {
        self.base().observer_list.remove(observer);
    }

    /// Marks the channel as disconnected and tells the observers.
    fn notify_disconnected(&self) {
        self.base().is_disconnected.set(true);
        self.base()
            .observer_list
            .notify(|observer| observer.on_disconnected());
    }

    /// Tells the observers about `payload`. The payload is copied first, so
    /// that an observer that deletes the channel cannot leave the others with a
    /// dangling payload.
    fn notify_message_received(&self, payload: &[u8]) {
        let payload_copy = payload.to_vec();
        self.base()
            .observer_list
            .notify(|observer| observer.on_message_received(&payload_copy));
    }

    /// Tells the observers about the state of the Nearby connection.
    fn notify_nearby_connection_state_changed(
        &self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_nearby_connection_state_changed(step, result));
    }
}
