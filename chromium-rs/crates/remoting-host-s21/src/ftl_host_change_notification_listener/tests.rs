// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `remoting/host/ftl_host_change_notification_listener_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingMessage, ChromotingMessage_MessageOneof, HostStatusChangeMessage,
    HostStatusChangeMessage_DirectoryState,
};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_s2::ftl_signal_strategy::FtlListener;

use super::{FtlHostChangeNotificationListener, Listener};
use crate::ftl_listener_host::FtlListenerHost;

const SYSTEM_SENDER_ID: &str = "chromoting-backend-service";

/// The calls of `FtlSignalStrategy` that the listener makes, recorded. It is
/// the fake for `MockFtlSignalStrategy` of the C++ tests.
#[derive(Default)]
struct FakeFtlSignalStrategy {
    listeners: Vec<Weak<RefCell<dyn FtlListener>>>,
}

impl FtlListenerHost for FakeFtlSignalStrategy {
    fn add_ftl_listener(&mut self, listener: Weak<RefCell<dyn FtlListener>>) {
        self.listeners.push(listener);
    }

    fn remove_ftl_listener(&mut self, listener: &Weak<RefCell<dyn FtlListener>>) {
        self.listeners
            .retain(|candidate| !Weak::ptr_eq(candidate, listener));
    }

    fn send_ftl_message(
        &mut self,
        _destination_address: &SignalingAddress,
        _message: ChromotingMessage,
    ) -> bool {
        false
    }
}

/// Counts the calls of `OnHostDeleted`.
#[derive(Default)]
struct MockListener {
    host_deleted_calls: Cell<usize>,
}

impl Listener for MockListener {
    fn on_host_deleted(&mut self) {
        self.host_deleted_calls
            .set(self.host_deleted_calls.get() + 1);
    }
}

fn create_message_with_directory_state(
    state: HostStatusChangeMessage_DirectoryState,
) -> ChromotingMessage {
    ChromotingMessage {
        message: Some(ChromotingMessage_MessageOneof::Status(
            HostStatusChangeMessage {
                directory_state: Some(state),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

struct FtlHostChangeNotificationListenerTest {
    task_queue: TaskQueue,
    mock_listener: Rc<RefCell<MockListener>>,
    // The listener holds this as a `Weak`, so the fixture keeps it alive.
    _listener_handle: Rc<RefCell<dyn Listener>>,
    strategy: Rc<RefCell<FakeFtlSignalStrategy>>,
    system_sender_address: SignalingAddress,
    peer_sender_address: SignalingAddress,
    listener: Option<Rc<RefCell<FtlHostChangeNotificationListener<FakeFtlSignalStrategy>>>>,
}

impl FtlHostChangeNotificationListenerTest {
    fn new() -> Self {
        let task_queue = TaskQueue::default();
        let mock_listener = Rc::new(RefCell::new(MockListener::default()));
        let strategy = Rc::new(RefCell::new(FakeFtlSignalStrategy::default()));
        let _listener_handle: Rc<RefCell<dyn Listener>> = mock_listener.clone();
        let listener = FtlHostChangeNotificationListener::new(
            Rc::downgrade(&_listener_handle),
            Rc::clone(&strategy),
            task_queue.clone(),
        );
        assert_eq!(strategy.borrow().listeners.len(), 1);
        Self {
            task_queue,
            mock_listener,
            _listener_handle,
            strategy,
            system_sender_address: SignalingAddress::create_ftl_system_address(SYSTEM_SENDER_ID),
            peer_sender_address: SignalingAddress::create_ftl_signaling_address(
                "fake_peer@gmail.com",
                "fake_registration_id",
            ),
            listener: Some(listener),
        }
    }

    /// Passes a message to the listener, as the strategy does.
    fn on_incoming_ftl_message(
        &self,
        sender_address: &SignalingAddress,
        message: &ChromotingMessage,
    ) -> bool {
        let listener = self.listener.clone().expect("listener is alive");
        let is_handled = listener
            .borrow_mut()
            .on_incoming_ftl_message(sender_address, message);
        is_handled
    }

    /// Runs the tasks that are posted, as the `RunLoop` of the C++ test does.
    fn run_tasks(&self) {
        self.task_queue.run_until_idle();
    }

    fn host_deleted_calls(&self) -> usize {
        self.mock_listener.borrow().host_deleted_calls.get()
    }
}

impl Drop for FtlHostChangeNotificationListenerTest {
    fn drop(&mut self) {
        // `TearDown`: the listener is removed from the strategy.
        self.listener = None;
        assert!(self.strategy.borrow().listeners.is_empty());
    }
}

#[test]
fn receive_valid_notification() {
    let test = FtlHostChangeNotificationListenerTest::new();
    let is_handled = test.on_incoming_ftl_message(
        &test.system_sender_address,
        &create_message_with_directory_state(HostStatusChangeMessage_DirectoryState::DELETED),
    );
    assert!(is_handled);
    test.run_tasks();
    assert_eq!(test.host_deleted_calls(), 1);
}

#[test]
fn receive_notification_then_delete_object_callback_not_called() {
    let mut test = FtlHostChangeNotificationListenerTest::new();
    let is_handled = test.on_incoming_ftl_message(
        &test.system_sender_address,
        &create_message_with_directory_state(HostStatusChangeMessage_DirectoryState::DELETED),
    );
    assert!(is_handled);
    // Deleting the listener stops the posted notification.
    test.listener = None;
    test.run_tasks();
    assert_eq!(test.host_deleted_calls(), 0);
}

#[test]
fn receive_non_system_notification_ignored() {
    let test = FtlHostChangeNotificationListenerTest::new();
    let is_handled = test.on_incoming_ftl_message(
        &test.peer_sender_address,
        &create_message_with_directory_state(HostStatusChangeMessage_DirectoryState::DELETED),
    );
    assert!(!is_handled);
    test.run_tasks();
    assert_eq!(test.host_deleted_calls(), 0);
}

#[test]
fn receive_unknown_chromoting_message_ignored() {
    let test = FtlHostChangeNotificationListenerTest::new();
    let is_handled =
        test.on_incoming_ftl_message(&test.system_sender_address, &ChromotingMessage::default());
    assert!(!is_handled);
    test.run_tasks();
    assert_eq!(test.host_deleted_calls(), 0);
}

#[test]
fn receive_unknown_directory_state_ignored() {
    let test = FtlHostChangeNotificationListenerTest::new();
    let is_handled = test.on_incoming_ftl_message(
        &test.system_sender_address,
        &create_message_with_directory_state(HostStatusChangeMessage_DirectoryState::NOT_SET),
    );
    assert!(!is_handled);
    test.run_tasks();
    assert_eq!(test.host_deleted_calls(), 0);
}
