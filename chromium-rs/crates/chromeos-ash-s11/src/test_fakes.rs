// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fakes for the tether operations. They stand for the fakes of the C++
//! tests: `fake_host_connection.cc`, `fake_connection_preserver.cc` and the
//! mock response recorder, which are not in any crate.
//!
//! Compiled for tests only.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use chromeos_ash_s4::remote_device::RemoteDevice;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s8::tether::connection_preserver::ConnectionPreserver;
use chromeos_ash_s9::tether::host_connection::{
    ConnectionPriority, Factory, HostConnection, HostConnectionBase, PayloadListener,
};
use chromeos_ash_s9::tether::message_wrapper::MessageWrapper;
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};

use crate::tether::tether_availability_operation::TetherAvailabilityResponseRecorder;

/// The presence device of the tests. The tests use remote devices, so this
/// type is only needed for the parameter of `TetherHost`.
#[derive(Clone, Debug, PartialEq)]
pub struct FakePresenceDevice;

impl PresenceDevice for FakePresenceDevice {
    fn device_id(&self) -> String {
        String::new()
    }

    fn device_name(&self) -> String {
        String::new()
    }
}

/// `multidevice::CreateRemoteDeviceRefListForTest()`: `count` devices with
/// different keys.
pub fn create_remote_device_ref_list_for_test(count: u8) -> Vec<RemoteDeviceRef> {
    (1..=count)
        .map(|i| {
            RemoteDeviceRef::new(Arc::new(RemoteDevice {
                user_email: format!("user{i}@example.com"),
                instance_id: format!("instance{i}"),
                name: format!("Device {i}"),
                pii_free_name: format!("Device {i}"),
                public_key: vec![i; 32],
                persistent_symmetric_key: vec![i; 32],
                last_update_time_millis: 1000 * i64::from(i),
                software_features: BTreeMap::new(),
                beacon_seeds: Vec::new(),
                bluetooth_public_address: format!("00:00:00:00:00:0{i}"),
            }))
        })
        .collect()
}

/// `multidevice::CreateRemoteDeviceRefForTest()`.
pub fn create_tether_host() -> TetherHost<FakePresenceDevice> {
    let refs = create_remote_device_ref_list_for_test(1);
    let remote_device_ref = refs.into_iter().next().unwrap_or_else(|| {
        unreachable!("create_remote_device_ref_list_for_test(1) returns one device")
    });
    TetherHost::from_remote_device_ref(remote_device_ref)
}

/// `FakeHostConnection`: records the messages that are sent, and delivers the
/// messages that the test receives.
pub struct FakeHostConnection {
    base: HostConnectionBase,
    sent_raw_messages: RefCell<Vec<String>>,
}

impl FakeHostConnection {
    /// `sent_messages()`, as the raw messages.
    pub fn sent_raw_messages(&self) -> Vec<String> {
        self.sent_raw_messages.borrow().clone()
    }

    /// `ReceiveMessage()`: the message reaches the listener through the
    /// parsing of the base class, as a real connection does.
    pub fn receive_message(&self, message: &MessageWrapper) {
        self.base
            .parse_message_and_notify_listener(message.to_raw_message().as_bytes());
    }
}

/// The connection object that the factory hands out. It shares the fake.
struct SharedConnection(Rc<FakeHostConnection>);

impl HostConnection for SharedConnection {
    fn base(&self) -> &HostConnectionBase {
        &self.0.base
    }

    fn send_message(&self, message: MessageWrapper, _on_message_sent: Box<dyn FnOnce()>) {
        self.0
            .sent_raw_messages
            .borrow_mut()
            .push(message.to_raw_message());
    }
}

/// What the factory does with the next attempt to a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Connect,
    Fail,
}

/// `FakeHostConnection::Factory`.
#[derive(Default)]
pub struct FakeHostConnectionFactory {
    outcomes: RefCell<HashMap<String, Outcome>>,
    active_connections: RefCell<HashMap<String, Rc<FakeHostConnection>>>,
}

impl FakeHostConnectionFactory {
    /// `SetupConnectionAttempt()`: the next attempt to `tether_host` connects.
    pub fn setup_connection_attempt<P: PresenceDevice>(&self, tether_host: &TetherHost<P>) {
        self.outcomes
            .borrow_mut()
            .insert(tether_host.get_device_id(), Outcome::Connect);
    }

    /// `FailConnectionAttempt()`: the next attempt to `tether_host` fails.
    pub fn fail_connection_attempt<P: PresenceDevice>(&self, tether_host: &TetherHost<P>) {
        self.outcomes
            .borrow_mut()
            .insert(tether_host.get_device_id(), Outcome::Fail);
    }

    /// `GetActiveConnection()`.
    pub fn get_active_connection(&self, device_id: &str) -> Option<Rc<FakeHostConnection>> {
        self.active_connections.borrow().get(device_id).cloned()
    }
}

impl<P: PresenceDevice> Factory<P> for FakeHostConnectionFactory {
    fn scan_for_tether_host_and_create_connection(
        &self,
        _device_id: &str,
        _connection_priority: ConnectionPriority,
        _payload_listener: Rc<dyn PayloadListener>,
        on_disconnection: Box<dyn FnOnce()>,
        _on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
    ) {
        on_disconnection();
    }

    fn create(
        &self,
        tether_host: &TetherHost<P>,
        _connection_priority: ConnectionPriority,
        payload_listener: Rc<dyn PayloadListener>,
        on_disconnection: Box<dyn FnOnce()>,
        on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
    ) {
        let device_id = tether_host.get_device_id();
        let outcome = self.outcomes.borrow().get(&device_id).copied();
        match outcome {
            Some(Outcome::Connect) => {
                let connection = Rc::new(FakeHostConnection {
                    base: HostConnectionBase::new(payload_listener, on_disconnection),
                    sent_raw_messages: RefCell::new(Vec::new()),
                });
                self.active_connections
                    .borrow_mut()
                    .insert(device_id, connection.clone());
                on_connection_created(Box::new(SharedConnection(connection)));
            }
            // A failed attempt has no connection. The disconnection callback
            // reports it, as the factory of `chromeos-ash-s9` has no other way.
            Some(Outcome::Fail) => on_disconnection(),
            // Without a setup the attempt stays pending.
            None => {}
        }
    }
}

/// `MockTetherHostResponseRecorder`: counts the recorded responses.
#[derive(Default)]
pub struct RecordingResponseRecorder {
    recorded_device_ids: RefCell<Vec<String>>,
}

impl RecordingResponseRecorder {
    pub fn recorded_device_ids(&self) -> Vec<String> {
        self.recorded_device_ids.borrow().clone()
    }
}

impl TetherAvailabilityResponseRecorder for RecordingResponseRecorder {
    fn record_successful_tether_availability_response(&self, device_id: &str) {
        self.recorded_device_ids
            .borrow_mut()
            .push(device_id.to_string());
    }
}

/// `FakeConnectionPreserver`: remembers the last device it was asked to keep.
#[derive(Default)]
pub struct FakeConnectionPreserver {
    last_requested_preserved_connection_device_id: RefCell<String>,
}

impl FakeConnectionPreserver {
    pub fn last_requested_preserved_connection_device_id(&self) -> String {
        self.last_requested_preserved_connection_device_id
            .borrow()
            .clone()
    }
}

impl ConnectionPreserver for FakeConnectionPreserver {
    fn handle_successful_tether_availability_response(&self, device_id: &str) {
        *self
            .last_requested_preserved_connection_device_id
            .borrow_mut() = device_id.to_string();
    }
}
