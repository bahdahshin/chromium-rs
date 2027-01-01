// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/decoder/decoder_engine.{h,cc}`.
//!
//! The entry points of the IME shared library are the [`EntryPoints`] of
//! `chromeos-ash-s41`. The client delegate that the library calls back is an
//! [`ImeClientDelegate`], and the Mojo `InputChannel` is the generated trait.
//!
//! The receiver set is bound to a target that holds only copies of the entry
//! points, so that no reference cycle is made with the engine.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s41::ime_shared_library_wrapper::EntryPoints;
use chromeos_ash_s41::shared_lib_interfaces::{ImeClientDelegate, ImeCrosPlatform};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, Remote};
use chromium_mojom::chromeos::ash::services::ime::public::mojom::input_engine::InputChannel;

/// The client delegate that the shared library calls to send replies back to
/// the engine. Replies are sent to the client's remote.
struct ClientDelegate {
    /// The `InputChannel` remote used to talk to the client. It is reset when the
    /// client disconnects, or when the library destroys the delegate.
    client_remote: Rc<RefCell<Option<Remote<dyn InputChannel>>>>,
}

impl ClientDelegate {
    /// `ClientDelegate(ime_spec, remote)`. The IME specification only names the
    /// engine in the C++ log message, which this port does not write.
    fn new(_ime_spec: &str, remote: PendingRemote<dyn InputChannel>) -> Self {
        let client_remote = Rc::new(RefCell::new(Some(remote.bind())));
        // The handler holds a weak reference: the remote is in the cell, and it
        // must not keep the cell alive.
        let weak: Weak<RefCell<Option<Remote<dyn InputChannel>>>> = Rc::downgrade(&client_remote);
        if let Some(remote) = client_remote.borrow().as_ref() {
            remote.set_disconnect_handler(move || {
                if let Some(cell) = weak.upgrade() {
                    // Take the remote out before it is dropped, with no borrow held.
                    let old = cell.borrow_mut().take();
                    drop(old);
                }
            });
        }
        Self { client_remote }
    }
}

impl ImeClientDelegate for ClientDelegate {
    /// `Unused1`: `NOTIMPLEMENTED()` only logs, so this does nothing.
    fn unused1(&self) {}

    /// `Process`: sends the reply to the client, if its remote is still bound.
    fn process(&self, data: &[u8]) {
        let bound = self
            .client_remote
            .borrow()
            .as_ref()
            .is_some_and(Remote::is_connected);
        if bound {
            let message = data.to_vec();
            if let Some(remote) = self.client_remote.borrow().as_ref() {
                remote.call(move |channel| channel.process_message(message, Box::new(|_| {})));
            }
        }
    }

    /// `Destroy`: the C++ object deletes itself. The remote is released here, as
    /// the C++ destructor releases it.
    fn destroy(&self) {
        let old = self.client_remote.borrow_mut().take();
        drop(old);
    }
}

/// The target of the receivers of the engine. It holds copies of the entry
/// points, which are function pointers, and no reference to the engine.
struct DecoderChannel {
    decoder_entry_points: Option<EntryPoints>,
}

impl InputChannel for DecoderChannel {
    /// `ProcessMessage`: passes the message to the shared library, then replies
    /// with an empty result, as the C++ code does.
    fn process_message(&self, message: Vec<u8>, callback: Box<dyn FnOnce(Vec<u8>)>) {
        // crbug.com/837156 will set a default protobuf message here.
        let result: Vec<u8> = Vec::new();
        // Handle message via corresponding functions of loaded decoder.
        if let Some(process) = self
            .decoder_entry_points
            .as_ref()
            .and_then(|entry_points| entry_points.proto_mode_process)
        {
            process(&message);
        }
        callback(result);
    }
}

/// `ash::ime::DecoderEngine`: a Mojo wrapper around a "decoder" that converts key
/// events and pointer events to text.
pub struct DecoderEngine {
    /// The entry points, or `None` when the shared library is not complete.
    decoder_entry_points: Option<EntryPoints>,
    decoder_channel_receivers: ReceiverSet<dyn InputChannel>,
    channel: Rc<DecoderChannel>,
}

impl DecoderEngine {
    /// `DecoderEngine(platform, entry_points)`. Without entry points the engine
    /// does nothing (the C++ code logs that the init is incomplete).
    pub fn new(platform: &dyn ImeCrosPlatform, entry_points: Option<EntryPoints>) -> Self {
        let decoder_entry_points = entry_points;
        if let Some(init) =
            decoder_entry_points.and_then(|entry_points| entry_points.init_proto_mode)
        {
            init(platform);
        }
        Self {
            decoder_entry_points,
            decoder_channel_receivers: ReceiverSet::default(),
            channel: Rc::new(DecoderChannel {
                decoder_entry_points,
            }),
        }
    }

    /// `BindRequest`: activates an IME engine via the shared library, and binds
    /// `receiver` to this engine. Returns true if `ime_spec` is supported by the
    /// engine. `remote` receives the replies. `extra` is not used, as in C++.
    pub fn bind_request(
        &self,
        ime_spec: &str,
        receiver: PendingReceiver<dyn InputChannel>,
        remote: PendingRemote<dyn InputChannel>,
        _extra: &[u8],
    ) -> bool {
        // Passing a client delegate for the engine instance created by the shared
        // library makes safe calls on the client.
        let Some(entry_points) = self.decoder_entry_points else {
            return false;
        };
        let (Some(supports), Some(activate)) = (
            entry_points.proto_mode_supports,
            entry_points.proto_mode_activate_ime,
        ) else {
            return false;
        };
        if supports(ime_spec.as_bytes())
            && activate(
                ime_spec.as_bytes(),
                Box::new(ClientDelegate::new(ime_spec, remote)),
            )
        {
            let channel: Rc<dyn InputChannel> = self.channel.clone();
            self.decoder_channel_receivers.add(channel, receiver);
            // No connection error handler is registered yet (crbug.com/837156).
            return true;
        }
        false
    }
}

impl InputChannel for DecoderEngine {
    /// `ProcessMessage`: see the target of the receivers.
    fn process_message(&self, message: Vec<u8>, callback: Box<dyn FnOnce(Vec<u8>)>) {
        self.channel.process_message(message, callback);
    }
}

impl Drop for DecoderEngine {
    /// The destructor closes the protocol mode, if the engine was set up.
    fn drop(&mut self) {
        if let Some(close) = self
            .decoder_entry_points
            .and_then(|entry_points| entry_points.close_proto_mode)
        {
            close();
        }
    }
}
