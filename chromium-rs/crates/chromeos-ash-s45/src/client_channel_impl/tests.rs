// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `client_channel_impl_unittest.cc`.
//!
//! [`FakeChannel`] stands for the `Channel` pipe of the Secure Channel service:
//! it keeps the sent messages, and the file payloads that were registered. It
//! replies to the calls as the service does. [`FakeClientChannelObserver`]
//! records what the observers of the channel were told.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelObserver};
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStateListener, NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    BluetoothConnectionMetadata, Channel, ConnectionCreationDetail, ConnectionMetadata,
    MessageReceiver,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferStatus, FileTransferUpdate, FilePayloadListener, PayloadFiles,
};
use chromium_mojom::mojo::public::mojom::base::file::{File, ReadOnlyFile};

use super::*;

/// A message that was sent, and its sent callback.
type SentMessage = (String, Box<dyn FnOnce()>);

/// The updates that a registered payload callback got, and the results of its
/// registration.
type PayloadRecords = (Rc<RefCell<Vec<FileTransferUpdate>>>, Rc<RefCell<Vec<bool>>>);

/// The `Channel` pipe of the service, as the test sees it.
#[derive(Default)]
struct FakeChannel {
    queue: RefCell<Option<TaskQueue>>,
    sent_messages: RefCell<Vec<SentMessage>>,
    connection_metadata_for_next_call: RefCell<Option<ConnectionMetadata>>,
    file_payload_listeners: RefCell<BTreeMap<i64, Remote<dyn FilePayloadListener>>>,
}

impl FakeChannel {
    fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue: RefCell::new(Some(queue)),
            ..Self::default()
        })
    }

    /// Sends an update of the file payload `payload_id` to the channel.
    fn send_file_transfer_update(
        &self,
        payload_id: i64,
        status: FileTransferStatus,
        total_bytes: u64,
        bytes_transferred: u64,
    ) {
        let listeners = self.file_payload_listeners.borrow();
        let listener = listeners
            .get(&payload_id)
            .expect("the payload must be registered");
        listener.call(move |listener| {
            listener.on_file_transfer_update(FileTransferUpdate {
                payload_id,
                status,
                total_bytes,
                bytes_transferred,
            });
        });
        drop(listeners);
        self.run_queue();
    }

    fn run_queue(&self) {
        if let Some(queue) = self.queue.borrow().as_ref() {
            queue.run_until_idle();
        }
    }

    fn has_payload(&self, payload_id: i64) -> bool {
        self.file_payload_listeners
            .borrow()
            .contains_key(&payload_id)
    }
}

impl Channel for FakeChannel {
    fn send_message(&self, message: String, callback: Box<dyn FnOnce()>) {
        self.sent_messages.borrow_mut().push((message, callback));
    }

    fn register_payload_file(
        &self,
        payload_id: i64,
        _payload_files: PayloadFiles,
        listener: PendingRemote<dyn FilePayloadListener>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.file_payload_listeners
            .borrow_mut()
            .insert(payload_id, listener.bind());
        callback(true);
    }

    fn get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
        let metadata = self
            .connection_metadata_for_next_call
            .borrow_mut()
            .take()
            .expect("the metadata must be set for the next call");
        callback(metadata);
    }
}

/// The observer of the channel, as the test sees it.
#[derive(Default)]
struct FakeClientChannelObserver {
    is_disconnected: Cell<bool>,
    received_messages: RefCell<Vec<Vec<u8>>>,
    nearby_connection_step: Cell<NearbyConnectionStep>,
    nearby_connection_step_result: Cell<NearbyConnectionStepResult>,
}

impl ClientChannelObserver for FakeClientChannelObserver {
    fn on_disconnected(&self) {
        self.is_disconnected.set(true);
    }

    fn on_message_received(&self, payload: &[u8]) {
        self.received_messages.borrow_mut().push(payload.to_vec());
    }

    fn on_nearby_connection_state_changed(
        &self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        self.nearby_connection_step.set(step);
        self.nearby_connection_step_result.set(result);
    }
}

/// The channel under test, with the pipes that the test holds.
struct Fixture {
    queue: TaskQueue,
    fake_channel: Rc<FakeChannel>,
    // The other end of the `Channel` pipe. Dropping it disconnects the channel,
    // as `DisconnectGeneratedRemote()` does.
    channel_receiver: Option<Receiver<dyn Channel>>,
    message_receiver_remote: Remote<dyn MessageReceiver>,
    nearby_connection_state_listener_remote: Remote<dyn NearbyConnectionStateListener>,
    observer: Rc<FakeClientChannelObserver>,
    client_channel: Option<ClientChannelImpl>,
    // The counter of the next message that `call_send_message` sends.
    next_message_counter: Cell<i32>,
    // The counters of the messages whose sent callback ran.
    message_counters_received: Rc<RefCell<BTreeSet<i32>>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let fake_channel = FakeChannel::new(queue.clone());
        let (channel_remote, channel_pending_receiver) = pipe::<dyn Channel>(&queue);
        let channel_receiver = channel_pending_receiver.bind(fake_channel.clone());

        let (message_receiver_remote, message_receiver_receiver) =
            pipe::<dyn MessageReceiver>(&queue);
        let (nearby_remote, nearby_receiver) = pipe::<dyn NearbyConnectionStateListener>(&queue);

        let client_channel = ClientChannelImpl::new(
            queue.clone(),
            channel_remote,
            message_receiver_receiver,
            nearby_receiver,
        );
        let observer = Rc::new(FakeClientChannelObserver::default());
        let observer_dyn: Rc<dyn ClientChannelObserver> = observer.clone();
        client_channel.add_observer(&observer_dyn);

        Self {
            queue,
            fake_channel,
            channel_receiver: Some(channel_receiver),
            message_receiver_remote: message_receiver_remote.bind(),
            nearby_connection_state_listener_remote: nearby_remote.bind(),
            observer,
            client_channel: Some(client_channel),
            next_message_counter: Cell::new(0),
            message_counters_received: Rc::new(RefCell::new(BTreeSet::new())),
        }
    }

    fn channel(&self) -> &ClientChannelImpl {
        self.client_channel
            .as_ref()
            .expect("the channel must not have been dropped")
    }

    fn flush(&self) {
        self.queue.run_until_idle();
    }

    /// Asks for the connection metadata, and returns the answer.
    fn call_get_connection_metadata(&self) -> ConnectionMetadata {
        let slot: Rc<RefCell<Option<ConnectionMetadata>>> = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        assert!(self
            .channel()
            .get_connection_metadata(Box::new(move |metadata| {
                *sink.borrow_mut() = Some(metadata);
            })));
        self.flush();
        let metadata = slot.borrow_mut().take();
        metadata.expect("the metadata must have been returned")
    }

    /// Sends `message`, and returns the counter that its sent callback records.
    fn call_send_message(&self, message: &str) -> i32 {
        let counter = self.next_message_counter.get();
        self.next_message_counter.set(counter + 1);
        let received = self.message_counters_received.clone();
        assert!(self.channel().send_message(
            message.as_bytes(),
            Box::new(move || {
                received.borrow_mut().insert(counter);
            }),
        ));
        self.flush();
        counter
    }

    /// Runs the sent callback of the message at `index`, as the service does.
    fn run_sent_callback(&self, index: usize) {
        let callback = {
            let mut sent = self.fake_channel.sent_messages.borrow_mut();
            let (_, callback) = sent.remove(index);
            callback
        };
        callback();
        self.flush();
    }

    /// Registers a payload file, and returns the updates that the callback gets.
    fn register_payload(&self, payload_id: i64) -> PayloadRecords {
        let updates = Rc::new(RefCell::new(Vec::new()));
        let results = Rc::new(RefCell::new(Vec::new()));
        let update_sink = updates.clone();
        let result_sink = results.clone();
        self.channel().register_payload_file(
            payload_id,
            create_payload_files(),
            Box::new(move |update| update_sink.borrow_mut().push(update)),
            Box::new(move |success| result_sink.borrow_mut().push(success)),
        );
        self.flush();
        (updates, results)
    }
}

/// The payload files of a test. The fake channel does not read them.
fn create_payload_files() -> PayloadFiles {
    PayloadFiles {
        input_file: ReadOnlyFile {
            fd: chromium_mojom::bindings::Handle(1),
            r#async: false,
        },
        output_file: File {
            fd: chromium_mojom::bindings::Handle(2),
            r#async: false,
        },
    }
}

fn expect_update(
    update: &FileTransferUpdate,
    status: FileTransferStatus,
    total_bytes: u64,
    bytes_transferred: u64,
) {
    assert_eq!(update.status, status);
    assert_eq!(update.total_bytes, total_bytes);
    assert_eq!(update.bytes_transferred, bytes_transferred);
}

#[test]
fn test_get_connection_metadata() {
    let f = Fixture::new();
    let creation_details =
        vec![ConnectionCreationDetail::REMOTE_DEVICE_USED_BACKGROUND_BLE_ADVERTISING];
    *f.fake_channel
        .connection_metadata_for_next_call
        .borrow_mut() = Some(ConnectionMetadata {
        creation_details: creation_details.clone(),
        bluetooth_connection_metadata: Some(BluetoothConnectionMetadata { current_rssi: -24 }),
        channel_binding_data: "channel_binding_data".to_string(),
    });

    let metadata = f.call_get_connection_metadata();
    assert_eq!(metadata.creation_details, creation_details);
    assert_eq!(
        metadata
            .bluetooth_connection_metadata
            .map(|bluetooth| bluetooth.current_rssi),
        Some(-24)
    );
}

#[test]
fn test_send_message() {
    let f = Fixture::new();
    let message_1_counter = f.call_send_message("payload1");
    let message_2_counter = f.call_send_message("payload2");

    {
        let sent = f.fake_channel.sent_messages.borrow();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].0, "payload1");
        assert_eq!(sent[1].0, "payload2");
    }
    f.run_sent_callback(0);
    f.run_sent_callback(0);

    let received = f.message_counters_received.borrow();
    assert!(received.contains(&message_1_counter));
    assert!(received.contains(&message_2_counter));
}

#[test]
fn test_receive_message() {
    let f = Fixture::new();
    f.message_receiver_remote
        .call(|receiver| receiver.on_message_received("payload".to_string()));
    f.flush();

    let received = f.observer.received_messages.borrow();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0], b"payload".to_vec());
}

#[test]
fn test_disconnect_remotely() {
    let mut f = Fixture::new();
    // The service drops its end of the channel pipe.
    drop(f.channel_receiver.take());
    f.flush();

    assert!(f.channel().is_disconnected());
    assert!(f.observer.is_disconnected.get());
    // The methods do not work once the channel is disconnected.
    assert!(!f.channel().get_connection_metadata(Box::new(|_| {})));
    assert!(!f.channel().send_message(b"message", Box::new(|| {})));
}

#[test]
fn test_nearby_connection_state_changed() {
    let f = Fixture::new();
    f.nearby_connection_state_listener_remote.call(|listener| {
        listener.on_nearby_connection_state_changed(
            NearbyConnectionStep::kRequestingConnectionStarted,
            NearbyConnectionStepResult::kSuccess,
        );
    });
    f.flush();

    assert_eq!(
        f.observer.nearby_connection_step.get(),
        NearbyConnectionStep::kRequestingConnectionStarted
    );
    assert_eq!(
        f.observer.nearby_connection_step_result.get(),
        NearbyConnectionStepResult::kSuccess
    );
}

#[test]
fn receive_multiple_file_transfer_updates() {
    let f = Fixture::new();
    let (updates, results) = f.register_payload(1234);

    assert_eq!(f.fake_channel.file_payload_listeners.borrow().len(), 1);
    assert!(f.fake_channel.has_payload(1234));
    assert_eq!(results.borrow().as_slice(), &[true]);

    f.fake_channel
        .send_file_transfer_update(1234, FileTransferStatus::kInProgress, 1000, 100);
    f.fake_channel
        .send_file_transfer_update(1234, FileTransferStatus::kSuccess, 1000, 1000);

    let updates = updates.borrow();
    assert_eq!(updates.len(), 2);
    expect_update(&updates[0], FileTransferStatus::kInProgress, 1000, 100);
    expect_update(&updates[1], FileTransferStatus::kSuccess, 1000, 1000);
}

#[test]
fn register_multiple_payload_files() {
    let f = Fixture::new();
    let (first_updates, first_results) = f.register_payload(1234);
    let (second_updates, second_results) = f.register_payload(-5678);

    assert_eq!(f.fake_channel.file_payload_listeners.borrow().len(), 2);
    assert!(f.fake_channel.has_payload(1234));
    assert!(f.fake_channel.has_payload(-5678));
    assert_eq!(first_results.borrow().as_slice(), &[true]);
    assert_eq!(second_results.borrow().as_slice(), &[true]);

    f.fake_channel
        .send_file_transfer_update(1234, FileTransferStatus::kSuccess, 1000, 1000);
    f.fake_channel
        .send_file_transfer_update(-5678, FileTransferStatus::kFailure, 2000, 0);

    let first = first_updates.borrow();
    assert_eq!(first.len(), 1);
    expect_update(&first[0], FileTransferStatus::kSuccess, 1000, 1000);
    let second = second_updates.borrow();
    assert_eq!(second.len(), 1);
    expect_update(&second[0], FileTransferStatus::kFailure, 2000, 0);
}

#[test]
fn remote_disconnects_before_transfer_complete() {
    let f = Fixture::new();
    let (first_updates, _) = f.register_payload(1234);
    let (second_updates, _) = f.register_payload(-5678);

    f.fake_channel
        .send_file_transfer_update(1234, FileTransferStatus::kSuccess, 1000, 1000);
    f.fake_channel
        .send_file_transfer_update(-5678, FileTransferStatus::kInProgress, 2000, 1000);

    // The service drops its end of both payload listeners.
    let first_remote = f
        .fake_channel
        .file_payload_listeners
        .borrow_mut()
        .remove(&1234);
    drop(first_remote);
    let second_remote = f
        .fake_channel
        .file_payload_listeners
        .borrow_mut()
        .remove(&-5678);
    drop(second_remote);
    f.flush();

    assert_eq!(first_updates.borrow().len(), 1);
    // An incomplete transfer gets a cancelation update when its listener
    // disconnects.
    let second = second_updates.borrow();
    assert_eq!(second.len(), 2);
    expect_update(&second[1], FileTransferStatus::kCanceled, 0, 0);
}

#[test]
fn connection_destroyed_before_transfer_complete() {
    let mut f = Fixture::new();
    let (first_updates, _) = f.register_payload(1234);
    let (second_updates, _) = f.register_payload(-5678);

    f.fake_channel
        .send_file_transfer_update(1234, FileTransferStatus::kSuccess, 1000, 1000);
    f.fake_channel
        .send_file_transfer_update(-5678, FileTransferStatus::kInProgress, 2000, 1000);

    // Dropping the channel cancels the transfer that has not completed.
    drop(f.client_channel.take());

    assert_eq!(first_updates.borrow().len(), 1);
    let second = second_updates.borrow();
    assert_eq!(second.len(), 2);
    expect_update(&second[1], FileTransferStatus::kCanceled, 0, 0);
}
