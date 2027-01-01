// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/remoting_bridge.{h,cc}`.
//!
//! The implementation of `media::mojom::Remoter` for one media source in a
//! render frame. It is a bridge that passes calls between a [`Client`] and a
//! `media::mojom::RemotingSource`.
//!
//! A source may be served by several clients, in order of preference. The
//! first one that reports itself available is the active one, and only it
//! takes part in remoting.
//!
//! Ownership: the clients are owned by their creators and are held here as
//! `Weak` pointers, as the C++ holds raw pointers that a client reports the
//! destruction of with `OnClientDestroyed()`. A bridge made by
//! [`RemotingBridge::create_media_remoter`] is owned by its own receiver, as
//! `mojo::MakeSelfOwnedReceiver` does: the disconnect handler of the receiver
//! holds it until the remote end of the pipe goes away. The receiver is bound
//! to a target that holds only a `Weak` to the bridge, so there is no cycle
//! through the receiver itself.
//!
//! Everything runs on one thread. The C++ thread checker is not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{
    DataPipeConsumer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::media::mojo::mojom::remoting::{
    Remoter, RemotingDataStreamSender, RemotingSource,
};
use chromium_mojom::media::mojo::mojom::remoting_common::{
    RemotingSinkMetadata, RemotingStartFailReason, RemotingStopReason,
};
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;

/// `RemotingBridge::Client`: an object that manages remoting sessions.
pub trait Client {
    /// Called once a bridge is created with this client as one of its clients.
    fn register_bridge(&self, bridge: &RemotingBridge);

    /// Called when a bridge no longer uses this client.
    fn deregister_bridge(&self, bridge: &RemotingBridge, reason: RemotingStopReason);

    /// Called when the source asks to start remoting.
    fn start_remoting(&self, bridge: &RemotingBridge);

    /// Called when the source asks to start the data streams.
    fn start_remoting_data_streams(
        &self,
        bridge: &RemotingBridge,
        audio_pipe: Option<DataPipeConsumer>,
        video_pipe: Option<DataPipeConsumer>,
        audio_sender: Option<PendingReceiver<dyn RemotingDataStreamSender>>,
        video_sender: Option<PendingReceiver<dyn RemotingDataStreamSender>>,
    );

    /// Called when the source or the bridge asks to stop remoting.
    fn stop_remoting(
        &self,
        bridge: &RemotingBridge,
        reason: RemotingStopReason,
        is_initiated_by_source: bool,
    );

    /// Called when the source sends a message to the sink.
    fn send_message_to_sink(&self, bridge: &RemotingBridge, message: &[u8]);

    /// Called when this client starts serving `bridge`.
    fn on_client_activated(&self, _bridge: &RemotingBridge) {}

    /// Called when this client stops serving `bridge`.
    fn on_client_deactivated(&self, _bridge: &RemotingBridge) {}
}

/// One client and its current ability to serve the source.
struct ClientEntry {
    /// Weak, and reset to `None` once the client reports its destruction.
    client: Option<Weak<dyn Client>>,
    is_available: bool,
}

impl ClientEntry {
    fn is_ready(&self) -> bool {
        self.client.is_some() && self.is_available
    }

    /// Whether this entry holds `client`, by identity.
    fn holds(&self, client: &dyn Client) -> bool {
        self.client
            .as_ref()
            .is_some_and(|weak| std::ptr::addr_eq(weak.as_ptr(), client as *const dyn Client))
    }

    fn upgrade(&self) -> Option<Rc<dyn Client>> {
        self.client.as_ref().and_then(Weak::upgrade)
    }

    fn reset(&mut self) {
        self.client = None;
        self.is_available = false;
    }
}

#[derive(Default)]
struct BridgeState {
    /// The clients in order of preference. Never resized after construction,
    /// so that a client destroyed part way through does not change the order
    /// of the others.
    clients: Vec<ClientEntry>,
    /// Index into `clients` of the client that serves the source.
    active: Option<usize>,
}

/// `RemotingBridge`. See the module documentation.
pub struct RemotingBridge {
    /// The `media::mojom::RemotingSource` that this bridge calls.
    source: Remote<dyn RemotingSource>,
    state: RefCell<BridgeState>,
    /// The render frame that this bridge was created for. It may be invalid if
    /// the bridge was not created from a render frame host.
    render_frame_host_id: GlobalRenderFrameHostId,
    /// The receiver of the `Remoter` interface, when the bridge is self-owned.
    receiver: RefCell<Option<Receiver<dyn Remoter>>>,
}

impl RemotingBridge {
    /// Creates a bridge between `source` and `clients`, which must be non-empty
    /// and must all still exist. `clients` is in order of preference.
    ///
    /// # Panics
    ///
    /// Panics if `clients` is empty or holds a client that no longer exists.
    /// The C++ checks the same two conditions with `CHECK`.
    pub fn new(
        clients: &[Weak<dyn Client>],
        source: PendingRemote<dyn RemotingSource>,
        render_frame_host_id: GlobalRenderFrameHostId,
    ) -> Rc<Self> {
        assert!(!clients.is_empty());
        let entries: Vec<ClientEntry> = clients
            .iter()
            .map(|client| {
                assert!(client.strong_count() > 0);
                ClientEntry {
                    client: Some(client.clone()),
                    is_available: false,
                }
            })
            .collect();
        let bridge = Rc::new(RemotingBridge {
            source: source.bind(),
            state: RefCell::new(BridgeState {
                clients: entries,
                active: None,
            }),
            render_frame_host_id,
            receiver: RefCell::new(None),
        });

        // A source that goes away stops remoting, as the C++ disconnect handler
        // does. The handler holds only a `Weak`, so the source does not keep
        // the bridge alive.
        let weak = Rc::downgrade(&bridge);
        bridge.source.set_disconnect_handler(move || {
            if let Some(bridge) = weak.upgrade() {
                Remoter::stop(bridge.as_ref(), RemotingStopReason::SOURCE_GONE);
            }
        });

        // Registering is done once every client is in place, since a client may
        // report its availability from within RegisterBridge(), and a client of
        // lower preference must not be activated before the better ones are
        // known.
        for client in bridge.clients_snapshot() {
            client.register_bridge(&bridge);
        }
        bridge
    }

    /// `CreateMediaRemoter()`: creates a bridge that is owned by its receiver,
    /// for the `Remoter` interface.
    pub fn create_media_remoter(
        clients: &[Weak<dyn Client>],
        source: PendingRemote<dyn RemotingSource>,
        receiver: PendingReceiver<dyn Remoter>,
        render_frame_host_id: GlobalRenderFrameHostId,
    ) {
        let bridge = RemotingBridge::new(clients, source, render_frame_host_id);
        bridge.bind_self_owned(receiver);
    }

    /// Binds `receiver` to this bridge, and keeps the bridge alive until the
    /// remote end of the pipe is gone (`mojo::MakeSelfOwnedReceiver`).
    fn bind_self_owned(self: &Rc<Self>, receiver: PendingReceiver<dyn Remoter>) {
        let target: Rc<dyn Remoter> = Rc::new(ReceiverTarget(Rc::downgrade(self)));
        let receiver = receiver.bind(target);
        let keep_alive = Rc::clone(self);
        receiver.set_disconnect_handler(move || drop(keep_alive));
        *self.receiver.borrow_mut() = Some(receiver);
    }

    /// `render_frame_host_id()`.
    pub fn render_frame_host_id(&self) -> GlobalRenderFrameHostId {
        self.render_frame_host_id
    }

    /// A stable identity of this bridge, for clients that keep track of it.
    pub fn id(&self) -> usize {
        self as *const RemotingBridge as usize
    }

    /// The clients that still exist, in order of preference.
    fn clients_snapshot(&self) -> Vec<Rc<dyn Client>> {
        self.state
            .borrow()
            .clients
            .iter()
            .filter_map(ClientEntry::upgrade)
            .collect()
    }

    /// The active client, if it still exists.
    fn active_client(&self) -> Option<Rc<dyn Client>> {
        let state = self.state.borrow();
        let index = state.active?;
        state.clients.get(index)?.upgrade()
    }

    /// Whether `client` is the active client. Notifications from other clients
    /// are dropped.
    fn is_active(&self, client: &dyn Client) -> bool {
        let state = self.state.borrow();
        state
            .active
            .and_then(|index| state.clients.get(index))
            .is_some_and(|entry| entry.holds(client))
    }

    /// The index of the entry of `client`.
    ///
    /// # Panics
    ///
    /// Panics if `client` is not one of the clients of this bridge (`GetEntry`
    /// checks the same with `CHECK`).
    fn entry_index(clients: &[ClientEntry], client: &dyn Client) -> usize {
        match clients.iter().position(|entry| entry.holds(client)) {
            Some(index) => index,
            None => panic!("the client is not one of the clients of this bridge"),
        }
    }

    /// `OnSinkAvailable()`, called by the client.
    pub fn on_sink_available(&self, client: &dyn Client, metadata: &RemotingSinkMetadata) {
        if !self.is_active(client) {
            return;
        }
        let metadata = metadata.clone();
        self.source
            .call(move |source| source.on_sink_available(metadata));
    }

    /// `OnSinkGone()`, called by the client.
    pub fn on_sink_gone(&self, client: &dyn Client) {
        if !self.is_active(client) {
            return;
        }
        self.source.call(|source| source.on_sink_gone());
    }

    /// `OnStarted()`, called by the client.
    pub fn on_started(&self, client: &dyn Client) {
        if !self.is_active(client) {
            return;
        }
        self.source.call(|source| source.on_started());
    }

    /// `OnStartFailed()`, called by the client.
    pub fn on_start_failed(&self, client: &dyn Client, reason: RemotingStartFailReason) {
        if !self.is_active(client) {
            return;
        }
        self.source
            .call(move |source| source.on_start_failed(reason));
    }

    /// `OnMessageFromSink()`, called by the client.
    pub fn on_message_from_sink(&self, client: &dyn Client, message: &[u8]) {
        if !self.is_active(client) {
            return;
        }
        let message = message.to_vec();
        self.source
            .call(move |source| source.on_message_from_sink(message));
    }

    /// `OnStopped()`, called by the client.
    pub fn on_stopped(&self, client: &dyn Client, reason: RemotingStopReason) {
        if !self.is_active(client) {
            return;
        }
        self.source.call(move |source| source.on_stopped(reason));
    }

    /// `OnClientDestroyed()`, called by the client when it is being destroyed.
    ///
    /// # Panics
    ///
    /// Panics if `client` is not one of the clients of this bridge.
    pub fn on_client_destroyed(&self, client: &dyn Client) {
        {
            let mut state = self.state.borrow_mut();
            let index = Self::entry_index(&state.clients, client);
            if let Some(entry) = state.clients.get_mut(index) {
                entry.reset();
            }
            if state.active == Some(index) {
                state.active = None;
            }
        }
        self.update_active_client();
    }

    /// `SetClientAvailable()`, called by a client when its ability to serve
    /// this source changes.
    ///
    /// # Panics
    ///
    /// Panics if `client` is not one of the clients of this bridge.
    pub fn set_client_available(&self, client: &dyn Client, available: bool) {
        {
            let mut state = self.state.borrow_mut();
            let index = Self::entry_index(&state.clients, client);
            if let Some(entry) = state.clients.get_mut(index) {
                entry.is_available = available;
            }
        }
        self.update_active_client();
    }

    /// `UpdateActiveClient()`: the most preferred available client becomes the
    /// active one.
    fn update_active_client(&self) {
        // The borrows end before any client is called, since a client may call
        // back into the bridge.
        let (outgoing, preferred) = {
            let state = self.state.borrow();
            let preferred = state.clients.iter().position(ClientEntry::is_ready);
            if preferred == state.active {
                return;
            }
            let outgoing = state
                .active
                .and_then(|index| state.clients.get(index))
                .and_then(ClientEntry::upgrade);
            (outgoing, preferred)
        };

        // The outgoing client is told while it is still the active one, so that
        // the OnSinkGone() it sends reaches the source.
        if let Some(outgoing) = outgoing {
            outgoing.on_client_deactivated(self);
        }
        self.state.borrow_mut().active = preferred;
        let incoming = preferred.and_then(|index| {
            self.state
                .borrow()
                .clients
                .get(index)
                .and_then(ClientEntry::upgrade)
        });
        if let Some(incoming) = incoming {
            incoming.on_client_activated(self);
        }
    }
}

impl Remoter for RemotingBridge {
    /// `Start()`: starts remoting through the active client.
    fn start(&self) {
        match self.active_client() {
            Some(client) => client.start_remoting(self),
            None => {
                // The source asked to start after the sink it was told about went
                // away. It is owed an answer, or it waits forever.
                self.source.call(|source| {
                    source.on_start_failed(RemotingStartFailReason::INVALID_ANSWER_MESSAGE)
                });
            }
        }
    }

    fn start_data_streams(
        &self,
        audio_pipe: Option<DataPipeConsumer>,
        video_pipe: Option<DataPipeConsumer>,
        audio_sender: Option<PendingReceiver<dyn RemotingDataStreamSender>>,
        video_sender: Option<PendingReceiver<dyn RemotingDataStreamSender>>,
    ) {
        if let Some(client) = self.active_client() {
            client.start_remoting_data_streams(
                self,
                audio_pipe,
                video_pipe,
                audio_sender,
                video_sender,
            );
        }
    }

    fn stop(&self, reason: RemotingStopReason) {
        if let Some(client) = self.active_client() {
            client.stop_remoting(self, reason, true);
        }
    }

    fn send_message_to_sink(&self, message: Vec<u8>) {
        if let Some(client) = self.active_client() {
            client.send_message_to_sink(self, &message);
        }
    }
}

impl Drop for RemotingBridge {
    /// The destructor: every client that still exists is told that the bridge
    /// goes away.
    fn drop(&mut self) {
        for client in self.clients_snapshot() {
            client.deregister_bridge(self, RemotingStopReason::SOURCE_GONE);
        }
    }
}

/// The target of the `Remoter` receiver. It holds a `Weak` to the bridge, so
/// that the receiver does not keep the bridge alive.
struct ReceiverTarget(Weak<RemotingBridge>);

impl Remoter for ReceiverTarget {
    fn start(&self) {
        if let Some(bridge) = self.0.upgrade() {
            Remoter::start(bridge.as_ref());
        }
    }

    fn start_data_streams(
        &self,
        audio_pipe: Option<DataPipeConsumer>,
        video_pipe: Option<DataPipeConsumer>,
        audio_sender: Option<PendingReceiver<dyn RemotingDataStreamSender>>,
        video_sender: Option<PendingReceiver<dyn RemotingDataStreamSender>>,
    ) {
        if let Some(bridge) = self.0.upgrade() {
            Remoter::start_data_streams(
                bridge.as_ref(),
                audio_pipe,
                video_pipe,
                audio_sender,
                video_sender,
            );
        }
    }

    fn stop(&self, reason: RemotingStopReason) {
        if let Some(bridge) = self.0.upgrade() {
            Remoter::stop(bridge.as_ref(), reason);
        }
    }

    fn send_message_to_sink(&self, message: Vec<u8>) {
        if let Some(bridge) = self.0.upgrade() {
            Remoter::send_message_to_sink(bridge.as_ref(), message);
        }
    }
}
