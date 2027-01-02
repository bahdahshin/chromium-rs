// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `remoting/host/ftl_echo_message_listener_unittest.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingEchoMessage, ChromotingMessage, ChromotingMessage_MessageOneof,
};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_s2::ftl_signal_strategy::FtlListener;

use super::FtlEchoMessageListener;
use crate::ftl_listener_host::FtlListenerHost;

const OWNER_EMAIL: &str = "machine_owner@gmail.com";
const REGISTRATION_ID: &str = "lkfhilawhfilauefiuw";
const UNKNOWN_EMAIL: &str = "not_the_machine_owner@gmail.com";
const ECHO_MESSAGE_PAYLOAD: &str = "Echo!";
const SUPER_LONG_MESSAGE_PAYLOAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TRUNCATED_MESSAGE_PAYLOAD: &str = "aaaaaaaaaaaaaaaa";

/// The calls of `FtlSignalStrategy` that the listener makes, recorded. It is
/// the fake for `MockFtlSignalStrategy` of the C++ tests.
#[derive(Default)]
struct FakeFtlSignalStrategy {
    listeners: Vec<Weak<RefCell<dyn FtlListener>>>,
    sent: Vec<(SignalingAddress, ChromotingMessage)>,
}

impl FtlListenerHost for FakeFtlSignalStrategy {
    fn add_ftl_listener(&mut self, listener: Weak<RefCell<dyn FtlListener>>) {
        self.listeners.push(listener);
    }

    fn remove_ftl_listener(&mut self, listener: &Weak<RefCell<dyn FtlListener>>) {
        let before = self.listeners.len();
        self.listeners
            .retain(|candidate| !Weak::ptr_eq(candidate, listener));
        assert_eq!(before - self.listeners.len(), 1);
    }

    fn send_ftl_message(
        &mut self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
    ) -> bool {
        self.sent.push((destination_address.clone(), message));
        true
    }
}

fn create_echo_message_with_payload(message_payload: &str) -> ChromotingMessage {
    ChromotingMessage {
        message: Some(ChromotingMessage_MessageOneof::Echo(
            ChromotingEchoMessage {
                message: Some(message_payload.to_string()),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// Returns the payload of an echo message.
fn echo_payload(message: &ChromotingMessage) -> &str {
    message.echo().message()
}

struct FtlEchoMessageListenerTest {
    strategy: Rc<RefCell<FakeFtlSignalStrategy>>,
    listener: Option<Rc<RefCell<FtlEchoMessageListener<FakeFtlSignalStrategy>>>>,
}

impl FtlEchoMessageListenerTest {
    fn new() -> Self {
        let strategy = Rc::new(RefCell::new(FakeFtlSignalStrategy::default()));
        let owner = OWNER_EMAIL.to_string();
        let listener = FtlEchoMessageListener::new(
            Box::new(move |email: &str| email == owner),
            Rc::clone(&strategy),
        );
        assert_eq!(strategy.borrow().listeners.len(), 1);
        Self {
            strategy,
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
}

impl Drop for FtlEchoMessageListenerTest {
    fn drop(&mut self) {
        // `TearDown`: the listener is removed from the strategy.
        self.listener = None;
        assert!(self.strategy.borrow().listeners.is_empty());
    }
}

#[test]
fn echo_request_from_owner_handled() {
    let test = FtlEchoMessageListenerTest::new();
    let message_proto = create_echo_message_with_payload(ECHO_MESSAGE_PAYLOAD);
    let is_handled = test.on_incoming_ftl_message(
        &SignalingAddress::create_ftl_signaling_address(OWNER_EMAIL, REGISTRATION_ID),
        &message_proto,
    );
    assert!(is_handled);
    let strategy = test.strategy.borrow();
    assert_eq!(strategy.sent.len(), 1);
    let (destination_address, message) = &strategy.sent[0];
    assert_eq!(
        destination_address.get_ftl_info(),
        Some((OWNER_EMAIL.to_string(), REGISTRATION_ID.to_string()))
    );
    assert!(message.has_echo());
    assert_eq!(echo_payload(message), ECHO_MESSAGE_PAYLOAD);
}

#[test]
fn echo_request_from_service_rejected() {
    let test = FtlEchoMessageListenerTest::new();
    let message_proto = create_echo_message_with_payload(ECHO_MESSAGE_PAYLOAD);
    let is_handled = test.on_incoming_ftl_message(
        &SignalingAddress::from_id("not-ftl-address"),
        &message_proto,
    );
    assert!(!is_handled);
    assert!(test.strategy.borrow().sent.is_empty());
}

#[test]
fn echo_request_from_non_owner_rejected() {
    let test = FtlEchoMessageListenerTest::new();
    let message_proto = create_echo_message_with_payload(ECHO_MESSAGE_PAYLOAD);
    let is_handled = test.on_incoming_ftl_message(
        &SignalingAddress::create_ftl_signaling_address(UNKNOWN_EMAIL, REGISTRATION_ID),
        &message_proto,
    );
    assert!(!is_handled);
    assert!(test.strategy.borrow().sent.is_empty());
}

#[test]
fn super_long_message_is_truncated() {
    let test = FtlEchoMessageListenerTest::new();
    let message_proto = create_echo_message_with_payload(SUPER_LONG_MESSAGE_PAYLOAD);
    let is_handled = test.on_incoming_ftl_message(
        &SignalingAddress::create_ftl_signaling_address(OWNER_EMAIL, REGISTRATION_ID),
        &message_proto,
    );
    assert!(is_handled);
    let strategy = test.strategy.borrow();
    assert_eq!(strategy.sent.len(), 1);
    assert_eq!(echo_payload(&strategy.sent[0].1), TRUNCATED_MESSAGE_PAYLOAD);
}

#[test]
fn empty_message_is_rejected() {
    let test = FtlEchoMessageListenerTest::new();
    let is_handled = test.on_incoming_ftl_message(
        &SignalingAddress::create_ftl_signaling_address(OWNER_EMAIL, REGISTRATION_ID),
        &ChromotingMessage::default(),
    );
    assert!(!is_handled);
    assert!(test.strategy.borrow().sent.is_empty());
}

#[test]
fn empty_message_payload_is_handled() {
    let test = FtlEchoMessageListenerTest::new();
    let message_proto = create_echo_message_with_payload("");
    let is_handled = test.on_incoming_ftl_message(
        &SignalingAddress::create_ftl_signaling_address(OWNER_EMAIL, REGISTRATION_ID),
        &message_proto,
    );
    assert!(is_handled);
    let strategy = test.strategy.borrow();
    assert_eq!(strategy.sent.len(), 1);
    assert!(strategy.sent[0].1.has_echo());
    assert!(echo_payload(&strategy.sent[0].1).is_empty());
}
