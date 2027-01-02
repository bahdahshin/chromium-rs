// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remote_device_life_cycle_impl_unittest.cc`, with fakes of the secure
//! channel client, the connection attempt and the client channel.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelBase};
use chromeos_ash_s4::remote_device::RemoteDevice;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s43::connection_attempt::{
    ConnectionAttempt, ConnectionAttemptBase, ConnectionAttemptDelegate,
};
use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::nearby_connector::NearbyConnector;
use chromeos_ash_s43::secure_channel_client::{ConnectionMedium, SecureChannelClient};
use chromeos_ash_s43::secure_channel_structured_metrics_logger::SecureChannelStructuredMetricsLogger;
use chromeos_ash_s5::proximity_auth::messenger::Messenger;
use chromeos_ash_s8::proximity_auth::remote_device_life_cycle::{Observer, State};
use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    ConnectionAttemptFailureReason, ConnectionMetadata,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferUpdate, PayloadFiles,
};

use crate::remote_device_life_cycle_impl::RemoteDeviceLifeCycleImpl;

/// The feature that the connection is looked for with.
const SMART_LOCK_FEATURE_NAME: &str = "easy_unlock";

/// `CreateRemoteDeviceRefForTest()`: a device with the given name.
fn create_remote_device_ref_for_test(name: &str) -> RemoteDeviceRef {
    RemoteDeviceRef::new(Arc::new(RemoteDevice {
        name: name.to_string(),
        ..RemoteDevice::default()
    }))
}

/// The delegate of a fake connection attempt. The test notifies the life cycle
/// through it, as the secure channel would.
#[derive(Default)]
struct AttemptState {
    delegate: RefCell<Option<Weak<dyn ConnectionAttemptDelegate>>>,
}

impl AttemptState {
    /// Gives `channel` to the life cycle, as an authenticated connection does.
    fn notify_connection(&self, channel: Box<dyn ClientChannel>) {
        let delegate = self.delegate.borrow().clone();
        if let Some(delegate) = delegate.and_then(|weak| weak.upgrade()) {
            delegate.on_connection(channel);
        }
    }

    /// Reports a failure to authenticate the connection.
    fn notify_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
        let delegate = self.delegate.borrow().clone();
        if let Some(delegate) = delegate.and_then(|weak| weak.upgrade()) {
            delegate.on_connection_attempt_failure(reason);
        }
    }
}

/// `FakeConnectionAttempt`: records its delegate in the shared state.
struct FakeConnectionAttempt {
    state: Rc<AttemptState>,
    base: ConnectionAttemptBase,
}

impl ConnectionAttempt for FakeConnectionAttempt {
    fn base(&self) -> &ConnectionAttemptBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut ConnectionAttemptBase {
        &mut self.base
    }

    fn set_delegate(&mut self, delegate: Option<Weak<dyn ConnectionAttemptDelegate>>) {
        *self.state.delegate.borrow_mut() = delegate;
    }
}

/// `FakeSecureChannelClient`: the next listen returns the fake attempt that
/// was set for it. A listen for any other device is a test failure.
#[derive(Default)]
struct FakeSecureChannelClient {
    expected_names: RefCell<Option<(String, String)>>,
    next_attempt: RefCell<Option<Rc<AttemptState>>>,
}

impl SecureChannelClient for FakeSecureChannelClient {
    fn initiate_connection_to_device(
        &self,
        _device_to_connect: RemoteDeviceRef,
        _local_device: RemoteDeviceRef,
        _feature: &str,
        _connection_medium: ConnectionMedium,
        _connection_priority: ConnectionPriority,
        _secure_channel_structured_metrics_logger: Option<&SecureChannelStructuredMetricsLogger>,
    ) -> Box<dyn ConnectionAttempt> {
        panic!("the life cycle only listens for connections");
    }

    fn listen_for_connection_from_device(
        &self,
        device_to_connect: RemoteDeviceRef,
        local_device: RemoteDeviceRef,
        feature: &str,
        connection_medium: ConnectionMedium,
        connection_priority: ConnectionPriority,
    ) -> Box<dyn ConnectionAttempt> {
        let expected = self.expected_names.borrow().clone();
        assert_eq!(
            expected,
            Some((
                device_to_connect.name().to_string(),
                local_device.name().to_string()
            ))
        );
        assert_eq!(feature, SMART_LOCK_FEATURE_NAME);
        assert_eq!(connection_medium, ConnectionMedium::BluetoothLowEnergy);
        assert_eq!(connection_priority, ConnectionPriority::High);
        let state = self
            .next_attempt
            .borrow_mut()
            .take()
            .expect("a connection attempt was set for this listen");
        Box::new(FakeConnectionAttempt {
            state,
            base: ConnectionAttemptBase::new(),
        })
    }

    fn set_nearby_connector(&self, _nearby_connector: Weak<NearbyConnector>) {}

    fn get_last_seen_timestamp(
        &self,
        _remote_device_id: &str,
        callback: Box<dyn FnOnce(Option<Time>)>,
    ) {
        callback(None);
    }
}

/// `FakeClientChannel`. Its sends complete at once, and it has no payload files.
struct FakeClientChannel {
    base: ClientChannelBase,
}

impl ClientChannel for FakeClientChannel {
    fn base(&self) -> &ClientChannelBase {
        &self.base
    }

    fn perform_send_message(&self, _payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) {
        on_sent_callback();
    }

    fn perform_register_payload_file(
        &self,
        _payload_id: i64,
        _payload_files: PayloadFiles,
        _file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        registration_result_callback(false);
    }

    fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
        callback(ConnectionMetadata::default());
    }
}

/// Hands the shared fake channel to the life cycle as a boxed channel. The
/// fixture keeps the `Rc`, to check the base of the channel that the life cycle
/// holds.
struct SharedFake(Rc<FakeClientChannel>);

impl ClientChannel for SharedFake {
    fn base(&self) -> &ClientChannelBase {
        self.0.base()
    }

    fn perform_send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) {
        self.0.perform_send_message(payload, on_sent_callback);
    }

    fn perform_register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        self.0.perform_register_payload_file(
            payload_id,
            payload_files,
            file_transfer_update_callback,
            registration_result_callback,
        );
    }

    fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
        self.0.perform_get_connection_metadata(callback);
    }
}

/// `MockObserver`: records the state changes.
#[derive(Default)]
struct TestObserver {
    transitions: RefCell<Vec<(State, State)>>,
}

impl Observer for TestObserver {
    fn on_life_cycle_state_changed(&self, old_state: State, new_state: State) {
        self.transitions.borrow_mut().push((old_state, new_state));
    }
}

/// `ProximityAuthRemoteDeviceLifeCycleImplTest`.
struct Fixture {
    queue: TaskQueue,
    test_remote_device: RemoteDeviceRef,
    test_local_device: RemoteDeviceRef,
    fake_secure_channel_client: Rc<FakeSecureChannelClient>,
    life_cycle: RemoteDeviceLifeCycleImpl,
    fake_attempt: Option<Rc<AttemptState>>,
    observer: Rc<TestObserver>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let test_remote_device = create_remote_device_ref_for_test("remote");
        let test_local_device = create_remote_device_ref_for_test("local");
        let fake_secure_channel_client = Rc::new(FakeSecureChannelClient::default());
        let life_cycle = RemoteDeviceLifeCycleImpl::new(
            queue.clone(),
            test_remote_device.clone(),
            Some(test_local_device.clone()),
            Rc::clone(&fake_secure_channel_client) as Rc<dyn SecureChannelClient>,
        );
        Self {
            queue,
            test_remote_device,
            test_local_device,
            fake_secure_channel_client,
            life_cycle,
            fake_attempt: None,
            observer: Rc::new(TestObserver::default()),
        }
    }

    /// `CreateFakeConnectionAttempt`: the next listen returns a fake attempt.
    fn create_fake_connection_attempt(&mut self) {
        let state = Rc::new(AttemptState::default());
        *self.fake_secure_channel_client.expected_names.borrow_mut() = Some((
            self.test_remote_device.name().to_string(),
            self.test_local_device.name().to_string(),
        ));
        *self.fake_secure_channel_client.next_attempt.borrow_mut() = Some(Rc::clone(&state));
        self.fake_attempt = Some(state);
    }

    fn observer_as_dyn(&self) -> Rc<dyn Observer> {
        Rc::clone(&self.observer) as Rc<dyn Observer>
    }

    fn take_transitions(&self) -> Vec<(State, State)> {
        std::mem::take(&mut *self.observer.transitions.borrow_mut())
    }

    fn attempt(&self) -> &Rc<AttemptState> {
        self.fake_attempt
            .as_ref()
            .expect("a fake connection attempt was created")
    }

    /// `StartLifeCycle`.
    fn start_life_cycle(&self) {
        assert_eq!(State::Stopped, self.life_cycle.get_state());
        self.life_cycle.add_observer(&self.observer_as_dyn());
        self.life_cycle.start();
        assert_eq!(
            vec![(State::Stopped, State::FindingConnection)],
            self.take_transitions()
        );
        assert_eq!(State::FindingConnection, self.life_cycle.get_state());
    }

    /// `SimulateSuccessfulAuthenticatedConnection`.
    fn simulate_successful_authenticated_connection(&self) {
        assert_eq!(State::FindingConnection, self.life_cycle.get_state());
        let fake_client_channel = Rc::new(FakeClientChannel {
            base: ClientChannelBase::default(),
        });
        self.attempt()
            .notify_connection(Box::new(SharedFake(Rc::clone(&fake_client_channel))));
        assert_eq!(
            vec![(State::FindingConnection, State::Authenticating)],
            self.take_transitions()
        );

        self.queue.run_until_idle();
        assert_eq!(
            vec![(State::Authenticating, State::SecureChannelEstablished)],
            self.take_transitions()
        );

        let channel = self
            .life_cycle
            .get_channel()
            .expect("the life cycle has a channel");
        assert!(std::ptr::eq(channel.base(), fake_client_channel.base()));
        let messenger = self
            .life_cycle
            .get_messenger()
            .expect("the life cycle has a messenger");
        let messenger_channel = messenger
            .get_channel()
            .expect("the messenger has a channel");
        assert!(std::ptr::eq(
            messenger_channel.base(),
            fake_client_channel.base()
        ));
    }

    /// `SimulateFailureToAuthenticateConnection`.
    fn simulate_failure_to_authenticate_connection(
        &self,
        failure_reason: ConnectionAttemptFailureReason,
        expected_life_cycle_state: State,
    ) {
        assert_eq!(State::FindingConnection, self.life_cycle.get_state());
        self.attempt()
            .notify_connection_attempt_failure(failure_reason);
        assert_eq!(
            vec![(State::FindingConnection, expected_life_cycle_state)],
            self.take_transitions()
        );
        assert!(self.life_cycle.get_channel().is_none());
        assert!(self.life_cycle.get_messenger().is_none());
        assert_eq!(expected_life_cycle_state, self.life_cycle.get_state());
    }
}

#[test]
fn multi_device_api_enabled_success() {
    let mut fixture = Fixture::new();
    fixture.create_fake_connection_attempt();
    fixture.start_life_cycle();
    fixture.simulate_successful_authenticated_connection();
}

#[test]
fn multi_device_api_enabled_failure() {
    let mut fixture = Fixture::new();
    fixture.create_fake_connection_attempt();
    fixture.start_life_cycle();
    fixture.simulate_failure_to_authenticate_connection(
        ConnectionAttemptFailureReason::AUTHENTICATION_ERROR,
        State::AuthenticationFailed,
    );
}

#[test]
fn multi_device_api_enabled_failure_bluetooth_not_present() {
    let mut fixture = Fixture::new();
    fixture.create_fake_connection_attempt();
    fixture.start_life_cycle();
    fixture.simulate_failure_to_authenticate_connection(
        ConnectionAttemptFailureReason::ADAPTER_NOT_PRESENT,
        State::Stopped,
    );
}

#[test]
fn multi_device_api_enabled_failure_bluetooth_not_powered() {
    let mut fixture = Fixture::new();
    fixture.create_fake_connection_attempt();
    fixture.start_life_cycle();
    fixture.simulate_failure_to_authenticate_connection(
        ConnectionAttemptFailureReason::ADAPTER_DISABLED,
        State::Stopped,
    );
}
