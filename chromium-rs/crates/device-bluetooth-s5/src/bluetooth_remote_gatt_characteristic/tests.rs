// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the base class of the remote characteristic, with a fake platform.
//! The C++ tests of this class run the BlueZ and other platform classes through
//! a fixture, so they are not ported (see the crate documentation). These tests
//! drive the notification queue directly, and finish each platform operation by
//! hand, as the platform would do later.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    BluetoothGattCharacteristic, NotificationType, Permissions, Properties, PROPERTY_INDICATE,
    PROPERTY_NOTIFY,
};
use device_bluetooth_s1::bluetooth_gatt_descriptor::{
    client_characteristic_configuration_uuid, BluetoothGattDescriptor,
};
use device_bluetooth_s1::bluetooth_gatt_service::GattErrorCode;
use device_bluetooth_s1::bluetooth_remote_gatt_descriptor::BluetoothRemoteGattDescriptor;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::not_in_slice::BluetoothRemoteGattCharacteristic as NotInSliceCharacteristic;

use super::{
    is_notification_type_supported, BluetoothRemoteGattCharacteristic,
    BluetoothRemoteGattCharacteristicPlatform, DescriptorHandle, ErrorCallback, OnceClosure,
    ValueCallback, WriteType,
};
use crate::bluetooth_gatt_notify_session::BluetoothGattNotifySession;
use crate::bluetooth_remote_gatt_service::BluetoothRemoteGattService;

/// A subscription or an unsubscription that the fake platform has not answered.
type Pending = (OnceClosure, ErrorCallback);

/// What the fake platform has been asked to do.
#[derive(Default)]
struct Calls {
    subscribes: Vec<NotificationType>,
    unsubscribes: usize,
    subscribe_pending: VecDeque<Pending>,
    unsubscribe_pending: VecDeque<Pending>,
}

/// A platform whose operations wait until the test answers them.
struct FakePlatform {
    identifier: String,
    uuid: BluetoothUuid,
    properties: Properties,
    calls: RefCell<Calls>,
}

impl FakePlatform {
    fn new(identifier: &str, properties: Properties) -> Self {
        Self {
            identifier: identifier.to_string(),
            uuid: BluetoothUuid::new("2a00"),
            properties,
            calls: RefCell::new(Calls::default()),
        }
    }
}

impl BluetoothGattCharacteristic for FakePlatform {
    fn get_identifier(&self) -> String {
        self.identifier.clone()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.uuid.clone()
    }

    fn get_properties(&self) -> Properties {
        self.properties
    }

    fn get_permissions(&self) -> Permissions {
        0
    }
}

impl BluetoothRemoteGattCharacteristicPlatform for FakePlatform {
    fn get_value(&self) -> Vec<u8> {
        Vec::new()
    }

    fn get_service(&self) -> Option<BluetoothRemoteGattService> {
        None
    }

    fn read_remote_characteristic(&self, _callback: ValueCallback) {}

    fn write_remote_characteristic(
        &self,
        _value: &[u8],
        _write_type: WriteType,
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn deprecated_write_remote_characteristic(
        &self,
        _value: &[u8],
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn prepare_write_remote_characteristic(
        &self,
        _value: &[u8],
        _callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
    }

    fn subscribe_to_notifications(
        &self,
        _ccc_descriptor: DescriptorHandle,
        notification_type: NotificationType,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut calls = self.calls.borrow_mut();
        calls.subscribes.push(notification_type);
        calls
            .subscribe_pending
            .push_back((callback, error_callback));
    }

    fn unsubscribe_from_notifications(
        &self,
        _ccc_descriptor: DescriptorHandle,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut calls = self.calls.borrow_mut();
        calls.unsubscribes += 1;
        calls
            .unsubscribe_pending
            .push_back((callback, error_callback));
    }
}

/// A descriptor with a fixed identifier and UUID.
struct FakeDescriptor {
    identifier: String,
    uuid: BluetoothUuid,
    value: Vec<u8>,
}

impl BluetoothGattDescriptor for FakeDescriptor {
    fn get_identifier(&self) -> String {
        self.identifier.clone()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.uuid.clone()
    }

    fn get_permissions(&self) -> Permissions {
        0
    }
}

impl BluetoothRemoteGattDescriptor for FakeDescriptor {
    fn get_value(&self) -> &[u8] {
        &self.value
    }

    fn get_characteristic(&self) -> Option<&dyn NotInSliceCharacteristic> {
        None
    }

    fn read_remote_descriptor(
        &mut self,
        callback: device_bluetooth_s1::bluetooth_remote_gatt_descriptor::ValueCallback,
    ) {
        callback(None, &self.value);
    }

    fn write_remote_descriptor(
        &mut self,
        new_value: &[u8],
        callback: Box<dyn FnOnce()>,
        _error_callback: ErrorCallback,
    ) {
        self.value = new_value.to_vec();
        callback();
    }
}

fn ccc_descriptor(identifier: &str) -> DescriptorHandle {
    Rc::new(RefCell::new(FakeDescriptor {
        identifier: identifier.to_string(),
        uuid: client_characteristic_configuration_uuid().clone(),
        value: Vec::new(),
    }))
}

/// A characteristic with one Client Characteristic Configuration descriptor.
fn make_characteristic(
    properties: Properties,
) -> (
    TaskQueue,
    Rc<FakePlatform>,
    BluetoothRemoteGattCharacteristic,
) {
    let queue = TaskQueue::default();
    let platform = Rc::new(FakePlatform::new("char1", properties));
    let characteristic = BluetoothRemoteGattCharacteristic::new(platform.clone(), queue.clone());
    assert!(characteristic.add_descriptor(Some(ccc_descriptor("ccc"))));
    (queue, platform, characteristic)
}

/// Answers the oldest subscription with success.
fn finish_subscribe_ok(platform: &FakePlatform) {
    let next = platform.calls.borrow_mut().subscribe_pending.pop_front();
    if let Some((callback, _error)) = next {
        callback();
    }
}

/// Answers the oldest subscription with an error.
fn finish_subscribe_err(platform: &FakePlatform, error: GattErrorCode) {
    let next = platform.calls.borrow_mut().subscribe_pending.pop_front();
    if let Some((_callback, error_callback)) = next {
        error_callback(error);
    }
}

/// Answers the oldest unsubscription with success.
fn finish_unsubscribe_ok(platform: &FakePlatform) {
    let next = platform.calls.borrow_mut().unsubscribe_pending.pop_front();
    if let Some((callback, _error)) = next {
        callback();
    }
}

type Sessions = Rc<RefCell<Vec<BluetoothGattNotifySession>>>;
type Errors = Rc<RefCell<Vec<GattErrorCode>>>;

fn session_callback(sessions: &Sessions) -> Box<dyn FnOnce(BluetoothGattNotifySession)> {
    let sessions = Rc::clone(sessions);
    Box::new(move |session| sessions.borrow_mut().push(session))
}

fn error_callback(errors: &Errors) -> ErrorCallback {
    let errors = Rc::clone(errors);
    Box::new(move |error| errors.borrow_mut().push(error))
}

#[test]
fn notify_property_subscribes_with_notification() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert_eq!(
        platform.calls.borrow().subscribes,
        vec![NotificationType::Notification]
    );
    finish_subscribe_ok(&platform);
    queue.run_until_idle();
    assert_eq!(sessions.borrow().len(), 1);
    assert!(errors.borrow().is_empty());
    assert!(characteristic.is_notifying());
    assert!(sessions.borrow()[0].is_active());
}

#[test]
fn indicate_property_subscribes_with_indication() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_INDICATE);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert_eq!(
        platform.calls.borrow().subscribes,
        vec![NotificationType::Indication]
    );
}

#[test]
fn explicit_type_is_passed_to_platform() {
    let (queue, platform, characteristic) =
        make_characteristic(PROPERTY_NOTIFY | PROPERTY_INDICATE);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session_with_type(
        NotificationType::Indication,
        session_callback(&sessions),
        error_callback(&errors),
    );
    queue.run_until_idle();
    assert_eq!(
        platform.calls.borrow().subscribes,
        vec![NotificationType::Indication]
    );
}

#[test]
fn no_notify_or_indicate_property_fails_not_supported() {
    let (queue, platform, characteristic) = make_characteristic(0);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert_eq!(*errors.borrow(), vec![GattErrorCode::NotSupported]);
    assert!(platform.calls.borrow().subscribes.is_empty());
    assert!(!characteristic.is_notifying());
}

#[test]
fn missing_ccc_descriptor_fails_not_supported() {
    let queue = TaskQueue::default();
    let platform = Rc::new(FakePlatform::new("char1", PROPERTY_NOTIFY));
    let characteristic = BluetoothRemoteGattCharacteristic::new(platform, queue.clone());
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert_eq!(*errors.borrow(), vec![GattErrorCode::NotSupported]);
}

#[test]
fn two_ccc_descriptors_fail_failed() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    assert!(characteristic.add_descriptor(Some(ccc_descriptor("ccc2"))));
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert_eq!(*errors.borrow(), vec![GattErrorCode::Failed]);
    assert!(platform.calls.borrow().subscribes.is_empty());
}

#[test]
fn subscribe_error_is_reported() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_err(&platform, GattErrorCode::NotPermitted);
    queue.run_until_idle();
    assert_eq!(*errors.borrow(), vec![GattErrorCode::NotPermitted]);
    assert!(sessions.borrow().is_empty());
    assert!(!characteristic.is_notifying());
}

#[test]
fn second_session_reuses_the_subscription() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_ok(&platform);
    queue.run_until_idle();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert_eq!(sessions.borrow().len(), 2);
    assert_eq!(platform.calls.borrow().subscribes.len(), 1);
}

#[test]
fn queued_start_gets_the_result_of_the_running_start() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    assert!(sessions.borrow().is_empty());
    finish_subscribe_ok(&platform);
    queue.run_until_idle();
    assert_eq!(sessions.borrow().len(), 2);
    assert!(errors.borrow().is_empty());
    assert_eq!(platform.calls.borrow().subscribes.len(), 1);
}

#[test]
fn queued_start_gets_the_error_of_the_running_start() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_err(&platform, GattErrorCode::Failed);
    queue.run_until_idle();
    assert_eq!(
        *errors.borrow(),
        vec![GattErrorCode::Failed, GattErrorCode::Failed]
    );
    assert!(sessions.borrow().is_empty());
    assert_eq!(platform.calls.borrow().subscribes.len(), 1);
}

#[test]
fn stopping_the_last_session_unsubscribes() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_ok(&platform);
    queue.run_until_idle();
    let stopped = Rc::new(RefCell::new(false));
    let flag = Rc::clone(&stopped);
    let mut session = sessions.borrow_mut().remove(0);
    session.stop(Box::new(move || *flag.borrow_mut() = true));
    queue.run_until_idle();
    assert_eq!(platform.calls.borrow().unsubscribes, 1);
    assert!(!*stopped.borrow());
    finish_unsubscribe_ok(&platform);
    queue.run_until_idle();
    assert!(*stopped.borrow());
    assert!(!characteristic.is_notifying());
    assert!(!session.is_active());
}

#[test]
fn stopping_one_of_two_sessions_keeps_notifications() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_ok(&platform);
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    let mut first = sessions.borrow_mut().remove(0);
    first.stop(Box::new(|| {}));
    queue.run_until_idle();
    assert_eq!(platform.calls.borrow().unsubscribes, 0);
    assert!(characteristic.is_notifying());
}

#[test]
fn dropping_a_session_stops_it() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_ok(&platform);
    queue.run_until_idle();
    let session = sessions.borrow_mut().remove(0);
    drop(session);
    queue.run_until_idle();
    assert_eq!(platform.calls.borrow().unsubscribes, 1);
    finish_unsubscribe_ok(&platform);
    queue.run_until_idle();
    assert!(!characteristic.is_notifying());
}

#[test]
fn stop_after_characteristic_is_gone_posts_the_callback() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_ok(&platform);
    queue.run_until_idle();
    let mut session = sessions.borrow_mut().remove(0);
    drop(characteristic);
    assert!(!session.is_active());
    assert!(session.get_characteristic().is_none());
    let stopped = Rc::new(RefCell::new(false));
    let flag = Rc::clone(&stopped);
    session.stop(Box::new(move || *flag.borrow_mut() = true));
    assert!(!*stopped.borrow());
    queue.run_until_idle();
    assert!(*stopped.borrow());
    assert_eq!(platform.calls.borrow().unsubscribes, 0);
}

#[test]
fn dropping_the_characteristic_cancels_pending_starts() {
    let (queue, _platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    drop(characteristic);
    queue.run_until_idle();
    assert_eq!(
        *errors.borrow(),
        vec![GattErrorCode::Failed, GattErrorCode::Failed]
    );
    assert!(sessions.borrow().is_empty());
}

#[test]
fn session_identifiers_are_unique() {
    let (queue, platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let sessions = Sessions::default();
    let errors = Errors::default();
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    finish_subscribe_ok(&platform);
    characteristic.start_notify_session(session_callback(&sessions), error_callback(&errors));
    queue.run_until_idle();
    let ids: Vec<_> = sessions.borrow().iter().map(|s| s.unique_id()).collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert!(ids.iter().all(|id| id.get_unsafe_value() != 0));
    assert_eq!(
        sessions.borrow()[0].get_characteristic_identifier(),
        "char1"
    );
}

#[test]
fn add_descriptor_rejects_null_and_duplicates() {
    let (_queue, _platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    assert!(!characteristic.add_descriptor(None));
    assert!(!characteristic.add_descriptor(Some(ccc_descriptor("ccc"))));
    assert_eq!(characteristic.get_descriptors().len(), 1);
    assert!(characteristic.get_descriptor("ccc").is_some());
    assert!(characteristic.get_descriptor("missing").is_none());
}

#[test]
fn descriptors_by_uuid_match_all_with_that_uuid() {
    let (_queue, _platform, characteristic) = make_characteristic(PROPERTY_NOTIFY);
    let other = Rc::new(RefCell::new(FakeDescriptor {
        identifier: "other".to_string(),
        uuid: BluetoothUuid::new("2901"),
        value: Vec::new(),
    }));
    assert!(characteristic.add_descriptor(Some(other)));
    assert_eq!(
        characteristic
            .get_descriptors_by_uuid(client_characteristic_configuration_uuid())
            .len(),
        1
    );
    assert_eq!(
        characteristic
            .get_descriptors_by_uuid(&BluetoothUuid::new("2901"))
            .len(),
        1
    );
    assert!(characteristic
        .get_descriptors_by_uuid(&BluetoothUuid::new("2903"))
        .is_empty());
}

#[test]
fn notify_type_support_follows_the_properties() {
    assert!(is_notification_type_supported(PROPERTY_NOTIFY, None));
    assert!(is_notification_type_supported(PROPERTY_INDICATE, None));
    assert!(!is_notification_type_supported(0, None));
    assert!(is_notification_type_supported(
        PROPERTY_NOTIFY,
        Some(NotificationType::Notification)
    ));
    assert!(!is_notification_type_supported(
        PROPERTY_NOTIFY,
        Some(NotificationType::Indication)
    ));
    assert!(!is_notification_type_supported(
        PROPERTY_NOTIFY | PROPERTY_INDICATE,
        Some(NotificationType::None)
    ));
}
