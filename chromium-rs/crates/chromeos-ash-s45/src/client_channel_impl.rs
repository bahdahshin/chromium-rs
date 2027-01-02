// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/client_channel_impl.{h,cc}`.
//!
//! The concrete [`ClientChannel`]. It forwards the messages and the file
//! transfer updates of the Secure Channel service to its observers and to the
//! callbacks of the registered payload files.
//!
//! The mojom pipes hold only a `Weak` to the channel's state, so that the state
//! does not own the pipes that call it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelBase};
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, ReceiverSet, Remote};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStateListener, NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    Channel, ConnectionMetadata, MessageReceiver,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferStatus, FileTransferUpdate, FilePayloadListener, PayloadFiles,
};

#[cfg(test)]
mod tests;

/// The callback of a registered payload file. It runs for each update.
type FileTransferUpdateCallback = Box<dyn FnMut(FileTransferUpdate)>;

/// `ClientChannelImpl::Factory`: the test factory, which makes the channels of
/// the tests.
pub trait ClientChannelFactory {
    /// `CreateInstance`.
    fn create_instance(
        &self,
        channel: PendingRemote<dyn Channel>,
        message_receiver_receiver: PendingReceiver<dyn MessageReceiver>,
    ) -> Box<dyn ClientChannel>;
}

thread_local! {
    // `ClientChannelImpl::Factory::test_factory_`. Per thread, so that tests on
    // different threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn ClientChannelFactory>>> =
        const { RefCell::new(None) };
}

/// `ClientChannelImpl::Factory::Create`. `queue` is the queue that the channel
/// runs on. The channel is disconnected when the returned value is dropped.
pub fn create(
    queue: TaskQueue,
    channel: PendingRemote<dyn Channel>,
    message_receiver_receiver: PendingReceiver<dyn MessageReceiver>,
    nearby_connection_state_listener_receiver: PendingReceiver<dyn NearbyConnectionStateListener>,
) -> Box<dyn ClientChannel> {
    let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
    match test_factory {
        Some(factory) => factory.create_instance(channel, message_receiver_receiver),
        None => Box::new(ClientChannelImpl::new(
            queue,
            channel,
            message_receiver_receiver,
            nearby_connection_state_listener_receiver,
        )),
    }
}

/// `ClientChannelImpl::Factory::SetFactoryForTesting`. `None` removes the test
/// factory.
pub fn set_factory_for_testing(factory: Option<Rc<dyn ClientChannelFactory>>) {
    TEST_FACTORY.with(|slot| *slot.borrow_mut() = factory);
}

/// The owner of a channel. Dropping it disconnects the channel.
pub struct ClientChannelImpl {
    state: Rc<ChannelState>,
}

impl ClientChannelImpl {
    /// `ClientChannelImpl(...)`.
    pub fn new(
        queue: TaskQueue,
        channel: PendingRemote<dyn Channel>,
        message_receiver_receiver: PendingReceiver<dyn MessageReceiver>,
        nearby_connection_state_listener_receiver: PendingReceiver<
            dyn NearbyConnectionStateListener,
        >,
    ) -> Self {
        let state = Rc::new_cyclic(|weak_self| ChannelState {
            weak_self: weak_self.clone(),
            queue,
            base: ClientChannelBase::default(),
            channel: RefCell::new(None),
            receiver: RefCell::new(None),
            nearby_connection_state_listener_receiver: RefCell::new(None),
            file_payload_listeners: ReceiverSet::default(),
            listener_payload_ids: RefCell::new(BTreeMap::new()),
            file_transfer_update_callbacks: RefCell::new(BTreeMap::new()),
        });

        let remote = channel.bind();
        let weak = state.weak_self.clone();
        remote.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                state.on_channel_disconnected();
            }
        });
        *state.channel.borrow_mut() = Some(remote);

        let message_target: Rc<dyn MessageReceiver> = Rc::new(MessageReceiverTarget {
            state: state.weak_self.clone(),
        });
        *state.receiver.borrow_mut() = Some(message_receiver_receiver.bind(message_target));

        let nearby_target: Rc<dyn NearbyConnectionStateListener> =
            Rc::new(NearbyConnectionStateListenerTarget {
                state: state.weak_self.clone(),
            });
        *state.nearby_connection_state_listener_receiver.borrow_mut() =
            Some(nearby_connection_state_listener_receiver.bind(nearby_target));

        let weak = state.weak_self.clone();
        state
            .file_payload_listeners
            .set_disconnect_handler(move |id| {
                if let Some(state) = weak.upgrade() {
                    state.on_file_payload_listener_remote_disconnected(id);
                }
            });

        Self { state }
    }

    /// `FlushForTesting`: runs the queue until it is idle, so that the messages
    /// that were sent are delivered.
    pub fn flush_for_testing(&self) {
        self.state.queue.run_until_idle();
    }
}

impl ClientChannel for ClientChannelImpl {
    fn base(&self) -> &ClientChannelBase {
        ClientChannel::base(&*self.state)
    }

    fn perform_send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) {
        ClientChannel::perform_send_message(&*self.state, payload, on_sent_callback);
    }

    fn perform_register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        ClientChannel::perform_register_payload_file(
            &*self.state,
            payload_id,
            payload_files,
            file_transfer_update_callback,
            registration_result_callback,
        );
    }

    fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
        ClientChannel::perform_get_connection_metadata(&*self.state, callback);
    }
}

/// The state of a channel. The pipes hold it through a `Weak`.
struct ChannelState {
    weak_self: Weak<ChannelState>,
    queue: TaskQueue,
    base: ClientChannelBase,
    // `channel_`. Reset when the channel disconnects.
    channel: RefCell<Option<Remote<dyn Channel>>>,
    // `receiver_`. Reset when the channel disconnects.
    receiver: RefCell<Option<Receiver<dyn MessageReceiver>>>,
    nearby_connection_state_listener_receiver:
        RefCell<Option<Receiver<dyn NearbyConnectionStateListener>>>,
    // One receiver for each payload that is registered. Its id is the receiver
    // set id, which `listener_payload_ids` maps to the payload id.
    file_payload_listeners: ReceiverSet<dyn FilePayloadListener>,
    listener_payload_ids: RefCell<BTreeMap<u64, i64>>,
    // The callbacks of the registered payloads, by payload id.
    file_transfer_update_callbacks: RefCell<BTreeMap<i64, FileTransferUpdateCallback>>,
}

impl ChannelState {
    /// `OnChannelDisconnected`: drops the pipes, cancels the pending transfers,
    /// and tells the observers.
    fn on_channel_disconnected(&self) {
        // Each pipe is taken out of its cell before it is dropped, so that
        // nothing is dropped with a borrow held.
        let channel = self.channel.borrow_mut().take();
        drop(channel);
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
        self.clean_up_pending_file_transfers();
        ClientChannel::notify_disconnected(self);
    }

    /// `OnFileTransferUpdate`. `context_payload_id` is the payload id of the
    /// receiver that got the update.
    fn on_file_transfer_update(&self, context_payload_id: i64, update: FileTransferUpdate) {
        debug_assert_eq!(update.payload_id, context_payload_id);
        let payload_id = update.payload_id;
        // The callback is taken out while it runs, so that the map is not
        // borrowed during the call.
        let Some(mut callback) = self
            .file_transfer_update_callbacks
            .borrow_mut()
            .remove(&payload_id)
        else {
            // A transfer that has already completed gets no more updates.
            return;
        };
        let is_transfer_complete = update.status != FileTransferStatus::kInProgress;
        callback(update);
        if !is_transfer_complete {
            self.file_transfer_update_callbacks
                .borrow_mut()
                .entry(payload_id)
                .or_insert(callback);
        }
    }

    /// `CleanUpPendingFileTransfers`: tells the callbacks of the unfinished
    /// transfers that they were canceled, and drops the listeners.
    fn clean_up_pending_file_transfers(&self) {
        let callbacks = std::mem::take(&mut *self.file_transfer_update_callbacks.borrow_mut());
        for (payload_id, mut callback) in callbacks {
            callback(canceled_update(payload_id));
        }
        self.file_payload_listeners.clear();
        self.listener_payload_ids.borrow_mut().clear();
    }

    /// `OnFilePayloadListenerRemoteDisconnected`. `id` is the receiver set id of
    /// the listener that disconnected.
    fn on_file_payload_listener_remote_disconnected(&self, id: u64) {
        let Some(payload_id) = self.listener_payload_ids.borrow_mut().remove(&id) else {
            return;
        };
        // A transfer that has not completed yet is canceled.
        let callback = self
            .file_transfer_update_callbacks
            .borrow_mut()
            .remove(&payload_id);
        if let Some(mut callback) = callback {
            callback(canceled_update(payload_id));
        }
    }
}

impl Drop for ChannelState {
    /// `~ClientChannelImpl`: tells the unfinished transfers that they were
    /// canceled.
    fn drop(&mut self) {
        self.clean_up_pending_file_transfers();
    }
}

/// The update that tells a transfer it was canceled.
fn canceled_update(payload_id: i64) -> FileTransferUpdate {
    FileTransferUpdate {
        payload_id,
        status: FileTransferStatus::kCanceled,
        total_bytes: 0,
        bytes_transferred: 0,
    }
}

impl ClientChannel for ChannelState {
    fn base(&self) -> &ClientChannelBase {
        &self.base
    }

    fn perform_send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) {
        // The message is a mojom string, which holds UTF-8. A payload that is not
        // UTF-8 cannot be carried, so it is not sent, and `on_sent_callback` does
        // not run.
        let Ok(message) = String::from_utf8(payload.to_vec()) else {
            return;
        };
        if let Some(channel) = self.channel.borrow().as_ref() {
            channel.call(move |channel| channel.send_message(message, on_sent_callback));
        }
    }

    fn perform_register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        let (listener_remote, listener_receiver) = pipe::<dyn FilePayloadListener>(&self.queue);
        let target: Rc<dyn FilePayloadListener> = Rc::new(FilePayloadListenerTarget {
            state: self.weak_self.clone(),
            payload_id,
        });
        let id = self.file_payload_listeners.add(target, listener_receiver);
        self.listener_payload_ids
            .borrow_mut()
            .insert(id, payload_id);
        // `emplace`: an entry that is already there is kept.
        self.file_transfer_update_callbacks
            .borrow_mut()
            .entry(payload_id)
            .or_insert(file_transfer_update_callback);

        if let Some(channel) = self.channel.borrow().as_ref() {
            channel.call(move |channel| {
                channel.register_payload_file(
                    payload_id,
                    payload_files,
                    listener_remote,
                    registration_result_callback,
                );
            });
        }
    }

    fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
        let weak = self.weak_self.clone();
        if let Some(channel) = self.channel.borrow().as_ref() {
            channel.call(move |channel| {
                channel.get_connection_metadata(Box::new(move |metadata| {
                    on_get_connection_metadata(&weak, callback, metadata);
                }));
            });
        }
    }
}

/// `OnGetConnectionMetadata`: passes the metadata on, unless the channel is gone.
fn on_get_connection_metadata(
    state: &Weak<ChannelState>,
    callback: Box<dyn FnOnce(ConnectionMetadata)>,
    metadata: ConnectionMetadata,
) {
    if state.upgrade().is_some() {
        callback(metadata);
    }
}

/// Receives the messages of the channel, and passes them on to the observers.
struct MessageReceiverTarget {
    state: Weak<ChannelState>,
}

impl MessageReceiver for MessageReceiverTarget {
    fn on_message_received(&self, message: String) {
        if let Some(state) = self.state.upgrade() {
            ClientChannel::notify_message_received(&*state, message.as_bytes());
        }
    }
}

/// Receives the updates of the Nearby connection, and passes them on to the
/// observers.
struct NearbyConnectionStateListenerTarget {
    state: Weak<ChannelState>,
}

impl NearbyConnectionStateListener for NearbyConnectionStateListenerTarget {
    fn on_nearby_connection_state_changed(
        &self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        if let Some(state) = self.state.upgrade() {
            ClientChannel::notify_nearby_connection_state_changed(&*state, step, result);
        }
    }
}

/// Receives the updates of one registered payload. It knows its payload id,
/// which is the `current_context` of the C++ receiver set.
struct FilePayloadListenerTarget {
    state: Weak<ChannelState>,
    payload_id: i64,
}

impl FilePayloadListener for FilePayloadListenerTarget {
    fn on_file_transfer_update(&self, update: FileTransferUpdate) {
        if let Some(state) = self.state.upgrade() {
            state.on_file_transfer_update(self.payload_id, update);
        }
    }
}
