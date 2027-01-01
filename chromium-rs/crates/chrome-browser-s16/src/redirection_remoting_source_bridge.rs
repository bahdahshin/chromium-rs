// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/redirection_remoting_source_bridge.{h,cc}`.
//!
//! The bridge is owned by the remoting session. It holds the `RemotingSource`
//! receiver through a small target that holds only a [`Weak`] to the bridge, so
//! there is no cycle. The client and the remoting bridge are also held as
//! [`Weak`], as the C++ holds raw pointers that the owners outlive.
//!
//! The C++ `CHECK_CURRENTLY_ON(UI)` calls are not ported: the bridge is not
//! `Send` (it holds `Rc`s), so it stays on the thread that created it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chrome_browser_s7::remoting_bridge::{Client, RemotingBridge};
use chromium_mojom::bindings::{
    DataPipeConsumer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::chrome::services::redirection::public::mojom::redirection_service::RedirectionSessionHost;
use chromium_mojom::media::mojo::mojom::remoting::{
    Remoter, RemotingDataStreamSender, RemotingSource,
};
use chromium_mojom::media::mojo::mojom::remoting_common::{
    RemotingSinkFeature, RemotingSinkMetadata, RemotingStartFailReason, RemotingStopReason,
};

/// `RedirectionRemotingSourceBridge`.
pub struct RedirectionRemotingSourceBridge {
    /// The client this bridge relays for. It is only used to tag the notifications
    /// that go to `bridge`.
    client: Weak<dyn Client>,
    bridge: Weak<RemotingBridge>,
    is_started: Cell<bool>,
    /// Runs at most once, when the utility process drops the session.
    disconnected_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    remoter: Remote<dyn Remoter>,
    /// Receives the calls of the remoting source.
    receiver: Receiver<dyn RemotingSource>,
    /// Keeps the per-source session alive in the utility process.
    session_host: Remote<dyn RedirectionSessionHost>,
}

/// The `RemotingSource` implementation of the bridge: it passes the calls on to
/// the bridge, and does nothing once the bridge is gone.
struct ReceiverTarget {
    bridge: Weak<RedirectionRemotingSourceBridge>,
}

impl ReceiverTarget {
    fn with_bridge(&self, call: impl FnOnce(&RedirectionRemotingSourceBridge)) {
        if let Some(bridge) = self.bridge.upgrade() {
            call(&bridge);
        }
    }
}

impl RemotingSource for ReceiverTarget {
    fn on_sink_available(&self, metadata: RemotingSinkMetadata) {
        self.with_bridge(|bridge| bridge.handle_on_sink_available(metadata));
    }
    fn on_sink_gone(&self) {
        self.with_bridge(|bridge| bridge.stop_remoting(RemotingStopReason::SERVICE_GONE));
    }
    fn on_started(&self) {
        self.with_bridge(|bridge| bridge.handle_on_started());
    }
    fn on_start_failed(&self, reason: RemotingStartFailReason) {
        self.with_bridge(|bridge| bridge.handle_on_start_failed(reason));
    }
    fn on_message_from_sink(&self, message: Vec<u8>) {
        self.with_bridge(|bridge| bridge.handle_on_message_from_sink(&message));
    }
    fn on_stopped(&self, reason: RemotingStopReason) {
        self.with_bridge(|bridge| bridge.stop_remoting(reason));
    }
}

impl RedirectionRemotingSourceBridge {
    /// The constructor. `disconnected_callback` may destroy the bridge, so the
    /// bridge is only used through the [`Rc`] that this returns.
    pub fn new(
        client: Weak<dyn Client>,
        bridge: Weak<RemotingBridge>,
        session_host: PendingRemote<dyn RedirectionSessionHost>,
        remoter: PendingRemote<dyn Remoter>,
        receiver: PendingReceiver<dyn RemotingSource>,
        disconnected_callback: Box<dyn FnOnce()>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let target: Rc<dyn RemotingSource> = Rc::new(ReceiverTarget {
                bridge: this.clone(),
            });
            let remoter = remoter.bind();
            let receiver = receiver.bind(target);
            let session_host = session_host.bind();
            let bridge_handle = Self {
                client,
                bridge,
                is_started: Cell::new(false),
                disconnected_callback: RefCell::new(Some(disconnected_callback)),
                remoter,
                receiver,
                session_host,
            };
            // Any one of these closing means the utility process can no longer
            // serve this source.
            let weak_remoter = this.clone();
            bridge_handle
                .remoter
                .set_disconnect_handler(move || notify_disconnected(&weak_remoter));
            let weak_receiver = this.clone();
            bridge_handle
                .receiver
                .set_disconnect_handler(move || notify_disconnected(&weak_receiver));
            let weak_host = this.clone();
            bridge_handle
                .session_host
                .set_disconnect_handler(move || notify_disconnected(&weak_host));
            bridge_handle
        })
    }

    /// `Start`: asks the remoter to start.
    pub fn start(&self) {
        self.is_started.set(true);
        self.remoter.call(|remoter| remoter.start());
    }

    /// `StartRemotingDataStreams`.
    pub fn start_remoting_data_streams(
        &self,
        audio_pipe: DataPipeConsumer,
        video_pipe: DataPipeConsumer,
        audio_sender: PendingReceiver<dyn RemotingDataStreamSender>,
        video_sender: PendingReceiver<dyn RemotingDataStreamSender>,
    ) {
        self.remoter.call(move |remoter| {
            remoter.start_data_streams(
                Some(audio_pipe),
                Some(video_pipe),
                Some(audio_sender),
                Some(video_sender),
            );
        });
    }

    /// `SendMessageToSink`.
    pub fn send_message_to_sink(&self, message: &[u8]) {
        let message = message.to_vec();
        self.remoter
            .call(move |remoter| remoter.send_message_to_sink(message));
    }

    /// `StopRemoting`.
    pub fn stop_remoting(&self, reason: RemotingStopReason) {
        // Prevent the source from trying to start again before the utility
        // process has torn the session down.
        if let (Some(client), Some(bridge)) = (self.client.upgrade(), self.bridge.upgrade()) {
            bridge.on_sink_gone(client.as_ref());
        }
        // A source that never started remoting would read OnStopped() as the end
        // of a session it does not believe it is in.
        if !self.is_started.get() {
            return;
        }
        self.is_started.set(false);
        self.remoter.call(move |remoter| remoter.stop(reason));
        if let (Some(client), Some(bridge)) = (self.client.upgrade(), self.bridge.upgrade()) {
            bridge.on_stopped(client.as_ref(), reason);
        }
    }

    /// `OnSinkAvailable`. The session describes the codecs it accepts. RENDERING
    /// says the source may hand its media pipeline to the remote renderer.
    fn handle_on_sink_available(&self, mut metadata: RemotingSinkMetadata) {
        metadata.features.push(RemotingSinkFeature::RENDERING);
        if let (Some(client), Some(bridge)) = (self.client.upgrade(), self.bridge.upgrade()) {
            bridge.on_sink_available(client.as_ref(), &metadata);
        }
    }

    /// `OnStarted`.
    fn handle_on_started(&self) {
        if let (Some(client), Some(bridge)) = (self.client.upgrade(), self.bridge.upgrade()) {
            bridge.on_started(client.as_ref());
        }
    }

    /// `OnStartFailed`.
    fn handle_on_start_failed(&self, reason: RemotingStartFailReason) {
        self.is_started.set(false);
        if let (Some(client), Some(bridge)) = (self.client.upgrade(), self.bridge.upgrade()) {
            bridge.on_start_failed(client.as_ref(), reason);
        }
    }

    /// `OnMessageFromSink`.
    fn handle_on_message_from_sink(&self, message: &[u8]) {
        if let (Some(client), Some(bridge)) = (self.client.upgrade(), self.bridge.upgrade()) {
            bridge.on_message_from_sink(client.as_ref(), message);
        }
    }

    /// Runs `disconnected_callback`, at most once.
    fn on_session_disconnected(&self) {
        let callback = self.disconnected_callback.borrow_mut().take();
        let Some(callback) = callback else {
            return;
        };
        // Report why this source stopped, before the teardown reports a bare
        // route termination.
        self.stop_remoting(RemotingStopReason::UNEXPECTED_FAILURE);
        // The callback may destroy this object, so nothing follows it.
        callback();
    }
}

/// Runs `on_session_disconnected` if the bridge is still alive.
fn notify_disconnected(weak: &Weak<RedirectionRemotingSourceBridge>) {
    if let Some(bridge) = weak.upgrade() {
        bridge.on_session_disconnected();
    }
}
