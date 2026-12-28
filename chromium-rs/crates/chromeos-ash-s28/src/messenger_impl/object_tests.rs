// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the messenger, ported from `messenger_impl_unittest.cc`. The C++
//! fixture uses `ash::secure_channel::FakeClientChannel`, which no crate has. The
//! fake here records the sent messages with their callbacks, and the test runs a
//! callback to complete the send, as the C++ test does. The mock observer records
//! its calls, so that a test can check that no call was made.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelBase};
use chromeos_ash_s3::messenger_observer::MessengerObserver;
use chromeos_ash_s5::proximity_auth::messenger::Messenger;
use chromeos_ash_s8::proximity_auth::remote_status_update::{
    RemoteStatusUpdate, SecureScreenLockState, TrustAgentState, UserPresence,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionMetadata;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferUpdate, PayloadFiles,
};

use super::*;

/// A sent message, and the callback that reports its send result.
type SentMessage = (Vec<u8>, Box<dyn FnOnce()>);

/// The fake channel of the tests. Its sent messages wait for their callbacks.
#[derive(Default)]
struct FakeChannel {
    base: ClientChannelBase,
    sent_messages: RefCell<Vec<SentMessage>>,
}

impl FakeChannel {
    /// `sent_messages()`: runs the callback of the first message, then takes
    /// the message out, as `GetLastSentMessage` does.
    fn take_first_sent_message(&self) -> String {
        let (payload, callback) = self.sent_messages.borrow_mut().remove(0);
        callback();
        String::from_utf8(payload).expect("the messages of the tests are UTF-8")
    }
}

impl ClientChannel for FakeChannel {
    fn base(&self) -> &ClientChannelBase {
        &self.base
    }

    fn perform_send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) {
        self.sent_messages
            .borrow_mut()
            .push((payload.to_vec(), on_sent_callback));
    }

    /// The tests never register a payload file, so the registration fails.
    fn perform_register_payload_file(
        &self,
        _payload_id: i64,
        _payload_files: PayloadFiles,
        _file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        registration_result_callback(false);
    }

    /// The messenger never asks for the connection metadata, so the callback is
    /// not run.
    fn perform_get_connection_metadata(&self, _callback: Box<dyn FnOnce(ConnectionMetadata)>) {}
}

/// `MockMessengerObserver`: records the calls it gets.
#[derive(Default)]
struct RecordingObserver {
    unlock_event_sent: Vec<bool>,
    remote_status_updates: Vec<RemoteStatusUpdate>,
    unlock_responses: Vec<bool>,
    disconnected: usize,
}

impl MessengerObserver for RecordingObserver {
    type RemoteStatusUpdate = RemoteStatusUpdate;

    fn on_unlock_event_sent(&mut self, success: bool) {
        self.unlock_event_sent.push(success);
    }

    fn on_remote_status_update(&mut self, status_update: &RemoteStatusUpdate) {
        self.remote_status_updates.push(*status_update);
    }

    fn on_unlock_response(&mut self, success: bool) {
        self.unlock_responses.push(success);
    }

    fn on_disconnected(&mut self) {
        self.disconnected += 1;
    }
}

/// The messenger of the tests, with an observer that is kept alive by the test.
fn create_messenger() -> (MessengerImpl<FakeChannel>, Rc<RefCell<RecordingObserver>>) {
    let messenger = MessengerImpl::new(FakeChannel::default());
    let observer = Rc::new(RefCell::new(RecordingObserver::default()));
    let observer_cell: Rc<MessengerObserverCell> = observer.clone();
    messenger.add_observer(&observer_cell);
    (messenger, observer)
}

/// The channel of the messenger, which the tests look at.
fn channel(messenger: &MessengerImpl<FakeChannel>) -> &FakeChannel {
    messenger
        .get_channel()
        .expect("the channel of the tests is connected")
}

#[test]
fn dispatch_unlock_event_sends_expected_message() {
    let (messenger, _observer) = create_messenger();
    messenger.dispatch_unlock_event();
    assert_eq!(
        channel(&messenger).take_first_sent_message(),
        "{\"name\":\"easy_unlock\",\"type\":\"event\"}"
    );
}

#[test]
fn request_unlock_sends_expected_message() {
    let (messenger, _observer) = create_messenger();
    messenger.request_unlock();
    assert_eq!(
        channel(&messenger).take_first_sent_message(),
        "{\"type\":\"unlock_request\"}"
    );
}

#[test]
fn request_unlock_send_succeeds_notifies_observers_on_reply() {
    let (messenger, observer) = create_messenger();
    messenger.request_unlock();
    channel(&messenger).notify_message_received(b"{\"type\":\"unlock_response\"}");
    assert_eq!(observer.borrow().unlock_responses, vec![true]);
}

#[test]
fn on_message_received_remote_status_update_invalid() {
    let (messenger, observer) = create_messenger();
    // A status update that is missing all the data.
    channel(&messenger).notify_message_received(b"{\"type\":\"status_update\"}, but encoded");
    assert!(observer.borrow().remote_status_updates.is_empty());
}

#[test]
fn on_message_received_remote_status_update_valid() {
    let (messenger, observer) = create_messenger();
    channel(&messenger).notify_message_received(
        b"{\"type\":\"status_update\",\"user_presence\":\"present\",\
          \"secure_screen_lock\":\"enabled\",\"trust_agent\":\"unsupported\"}",
    );
    let updates = observer.borrow().remote_status_updates.clone();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].user_presence, UserPresence::UserPresent);
    assert_eq!(
        updates[0].secure_screen_lock_state,
        SecureScreenLockState::SecureScreenLockEnabled
    );
    assert_eq!(
        updates[0].trust_agent_state,
        TrustAgentState::TrustAgentUnsupported
    );
}

#[test]
fn on_message_received_invalid_json() {
    let (messenger, observer) = create_messenger();
    messenger.request_unlock();
    channel(&messenger).notify_message_received(b"Not JSON");
    let observer = observer.borrow();
    assert!(observer.unlock_responses.is_empty());
    assert!(observer.remote_status_updates.is_empty());
}

#[test]
fn on_message_received_missing_type_field() {
    let (messenger, observer) = create_messenger();
    messenger.request_unlock();
    channel(&messenger).notify_message_received(b"{\"some key that's not 'type'\":\"some value\"}");
    let observer = observer.borrow();
    assert!(observer.unlock_responses.is_empty());
    assert!(observer.remote_status_updates.is_empty());
}

/// `PendingMessage(const std::string&)`: the text is kept, and the type is empty.
#[test]
fn pending_message_from_json_string_has_no_type() {
    let message = PendingMessage::from_json_string(b"{\"type\":\"unlock_request\"}");
    assert_eq!(
        message.json_message,
        b"{\"type\":\"unlock_request\"}".to_vec()
    );
    assert_eq!(message.message_type, "");
}

#[test]
fn on_message_received_unexpected_reply() {
    let (messenger, observer) = create_messenger();
    channel(&messenger).notify_message_received(b"{\"type\":\"unlock_response\"}");
    let observer = observer.borrow();
    assert!(observer.unlock_responses.is_empty());
    assert!(observer.unlock_event_sent.is_empty());
}
