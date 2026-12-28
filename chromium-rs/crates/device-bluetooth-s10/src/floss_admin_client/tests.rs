// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_admin_client_unittest.cc`.
//!
//! The C++ tests use gmock mocks of the bus and of the object proxy. Here the
//! fake bus of [`crate::floss_test_support`] answers each call with a handler,
//! and records the calls.

use std::cell::RefCell;
use std::rc::Rc;

use components_update_client_s1::version::Version;
use dbus_s1::message::{MessageReader, MessageWriter, MethodCall};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::floss::version::get_maximal_supported_version;
use device_bluetooth_s3::floss_dbus_client::{
    admin, DBusResult, FlossDBusClient, FlossDeviceId, Void,
};

use super::{FlossAdminClient, FlossAdminClientObserver, PolicyEffect, EXPORTED_CALLBACKS_PATH};
use crate::floss_test_support::{expect_normal_response, read_all_args, uint32_reply, FakeBus};
use crate::test_support::FakeLib;

/// `kAdapterInterface`, the service of the adapter.
const SERVICE_NAME: &str = "org.chromium.bluetooth";
/// The adapter index of the tests.
const ADAPTER_INDEX: i32 = 5;
/// `kTestCallbackId`.
const TEST_CALLBACK_ID: u32 = 1000;
/// `kUUIDSize`.
const UUID_SIZE: usize = 16;

/// `kTestUuidInBytes`.
const TEST_UUID_IN_BYTES: [[u8; UUID_SIZE]; 2] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
];

/// `kTestUuidStr`.
fn test_uuids() -> Vec<BluetoothUuid> {
    vec![
        BluetoothUuid::new("00010203-0405-0607-0809-0a0b0c0d0e0f"),
        BluetoothUuid::new("0f0e0d0c-0b0a-0908-0706-050403020100"),
    ]
}

/// The observer of the tests. It keeps the last notification of each kind.
#[derive(Default)]
struct TestObserver {
    device_policy_effect: RefCell<Option<(FlossDeviceId, Option<PolicyEffect>)>>,
    service_allowlist: RefCell<Vec<BluetoothUuid>>,
}

impl FlossAdminClientObserver for TestObserver {
    fn device_policy_effect_changed(
        &self,
        device_id: &FlossDeviceId,
        effect: Option<&PolicyEffect>,
    ) {
        *self.device_policy_effect.borrow_mut() = Some((device_id.clone(), effect.cloned()));
    }

    fn service_allowlist_changed(&self, allowlist: &[BluetoothUuid]) {
        *self.service_allowlist.borrow_mut() = allowlist.to_vec();
    }
}

/// `FlossAdminClientTest`.
struct Fixture {
    bus: Rc<FakeBus>,
    client: Option<Rc<FlossAdminClient<FakeLib>>>,
    observer: Rc<TestObserver>,
    callback_path: ObjectPath,
    version: Version,
}

impl Fixture {
    /// `SetUp()`: the object proxy of the admin path exists, and the client is
    /// created with the observer added.
    fn new() -> Self {
        let admin_path = FlossDBusClient::generate_admin_path(ADAPTER_INDEX);
        let callback_path = ObjectPath::new(EXPORTED_CALLBACKS_PATH);
        let bus = FakeBus::new(&[(SERVICE_NAME, admin_path.value())], callback_path.value());
        let client = FlossAdminClient::<FakeLib>::create();
        let observer = Rc::new(TestObserver::default());
        let observer_dyn: Rc<dyn FlossAdminClientObserver> = observer.clone();
        client.add_observer(&observer_dyn);
        Self {
            bus,
            client: Some(client),
            observer,
            callback_path,
            version: get_maximal_supported_version(),
        }
    }

    fn client(&self) -> &Rc<FlossAdminClient<FakeLib>> {
        self.client.as_ref().expect("the client is alive")
    }

    fn is_client_registered(&self) -> bool {
        self.client().is_client_registered()
    }

    /// Answers the registration with `TEST_CALLBACK_ID`, and checks the path.
    fn expect_register_callback(&self) {
        let callback_path = self.callback_path.value().to_string();
        self.bus
            .on_call(admin::REGISTER_CALLBACK, move |method_call| {
                let mut path = ObjectPath::new("");
                let mut reader = MessageReader::new(Some(&**method_call));
                let ok = reader.pop_object_path(&mut path);
                assert!(ok, "the registration has the path as its only argument");
                assert_eq!(path.value(), callback_path);
                assert!(!reader.has_more_data());
                uint32_reply(TEST_CALLBACK_ID)
            });
    }

    /// Checks that the unregistration has the callback id, and sends no reply.
    fn expect_unregister_callback(&self) {
        self.bus.on_call(admin::UNREGISTER_CALLBACK, |method_call| {
            let ok = read_all_args(method_call, |reader| {
                let mut id: u32 = 0;
                FlossDBusClient::read_dbus_param(reader, &mut id) && id == TEST_CALLBACK_ID
            });
            assert!(ok, "the unregistration has the callback id");
            None
        });
    }

    /// `TestInit`: the callbacks are exported and registered, and the
    /// unregistration happens when the client is destroyed.
    fn test_init(&self) {
        self.expect_register_callback();
        self.expect_unregister_callback();
        assert!(!self.is_client_registered());
        self.client().init(
            self.bus.clone(),
            SERVICE_NAME,
            ADAPTER_INDEX,
            self.version.clone(),
            Box::new(|| {}),
        );
        assert!(self.bus.exported.is_exported(
            admin::CALLBACK_INTERFACE,
            admin::ON_DEVICE_POLICY_EFFECT_CHANGED
        ));
        assert!(self.bus.exported.is_exported(
            admin::CALLBACK_INTERFACE,
            admin::ON_SERVICE_ALLOWLIST_CHANGED
        ));
        assert!(self.is_client_registered());
        assert_eq!(self.bus.calls(admin::REGISTER_CALLBACK), 1);
    }

    /// `TestSetServiceAllowlist`: sends the UUIDs as the bytes of each UUID.
    fn test_set_service_allowlist(&self) {
        self.bus
            .on_call(admin::SET_ALLOWED_SERVICES, |method_call| {
                let ok = read_all_args(method_call, |reader| {
                    let mut uuids: Vec<Vec<u8>> = Vec::new();
                    FlossDBusClient::read_dbus_param(reader, &mut uuids)
                        && uuids.len() == TEST_UUID_IN_BYTES.len()
                        && uuids
                            .iter()
                            .zip(TEST_UUID_IN_BYTES.iter())
                            .all(|(bytes, expected)| bytes.as_slice() == expected.as_slice())
                });
                assert!(ok, "the allowlist is the two test UUIDs, in bytes");
                uint32_reply(TEST_CALLBACK_ID)
            });
        self.client()
            .set_allowed_services(Box::new(|_: DBusResult<Void>| {}), &test_uuids());
    }

    /// `TestSetSimpleSecurePairingEnabled`: enables the pairing.
    fn test_set_simple_secure_pairing_enabled(&self) {
        self.bus
            .on_call(admin::SET_SIMPLE_SECURE_PAIRING_ENABLED, |method_call| {
                let ok = read_all_args(method_call, |reader| {
                    let mut enable = false;
                    FlossDBusClient::read_dbus_param(reader, &mut enable) && enable
                });
                assert!(ok, "the pairing is enabled");
                uint32_reply(TEST_CALLBACK_ID)
            });
        self.client()
            .set_simple_secure_pairing_enabled(Box::new(|_: DBusResult<Void>| {}), true);
    }
}

#[test]
fn test_init_export_register_admin() {
    let fx = Fixture::new();
    fx.test_init();
}

#[test]
fn test_set_service_allowlist_before_init() {
    let fx = Fixture::new();
    fx.test_set_service_allowlist();
    fx.test_init();
    assert_eq!(fx.bus.calls(admin::SET_ALLOWED_SERVICES), 1);
}

#[test]
fn test_set_service_allowlist_after_init() {
    let fx = Fixture::new();
    fx.test_init();
    fx.test_set_service_allowlist();
    assert_eq!(fx.bus.calls(admin::SET_ALLOWED_SERVICES), 1);
}

#[test]
fn test_set_simple_secure_pairing_enabled_after_init() {
    let fx = Fixture::new();
    fx.test_init();
    fx.test_set_simple_secure_pairing_enabled();
    assert_eq!(fx.bus.calls(admin::SET_SIMPLE_SECURE_PAIRING_ENABLED), 1);
}

#[test]
fn test_set_multiple_policy_after_init() {
    let fx = Fixture::new();
    fx.test_init();
    fx.test_set_service_allowlist();
    fx.test_set_simple_secure_pairing_enabled();
    assert_eq!(fx.bus.calls(admin::SET_ALLOWED_SERVICES), 1);
    assert_eq!(fx.bus.calls(admin::SET_SIMPLE_SECURE_PAIRING_ENABLED), 1);
}

#[test]
fn test_set_multiple_policy_before_init() {
    let fx = Fixture::new();
    fx.test_set_service_allowlist();
    fx.test_set_simple_secure_pairing_enabled();
    fx.test_init();
    assert_eq!(fx.bus.calls(admin::SET_ALLOWED_SERVICES), 1);
    assert_eq!(fx.bus.calls(admin::SET_SIMPLE_SECURE_PAIRING_ENABLED), 1);
}

/// `DestroyedByOnReady`: the client is destroyed by `on_ready`, and the queued
/// call is dropped with it, so it is never sent.
#[test]
fn destroyed_by_on_ready() {
    let mut fx = Fixture::new();
    // Hold the registration reply until `init` has stored `on_ready`.
    fx.bus.hold(admin::REGISTER_CALLBACK);
    let client = fx.client.take().expect("the client is alive");
    // This call is queued until the registration, so it is dropped with the client.
    client.set_allowed_services(Box::new(|_: DBusResult<Void>| {}), &test_uuids());

    // The only owner of the client is the holder, which `on_ready` clears.
    let holder: Rc<RefCell<Option<Rc<FlossAdminClient<FakeLib>>>>> =
        Rc::new(RefCell::new(Some(client)));
    let on_ready_holder = Rc::clone(&holder);
    {
        let client = holder.borrow().clone().expect("the client is alive");
        client.init(
            fx.bus.clone(),
            SERVICE_NAME,
            ADAPTER_INDEX,
            fx.version.clone(),
            Box::new(move || {
                on_ready_holder.borrow_mut().take();
            }),
        );
    }
    assert!(holder.borrow().is_some());

    let reply = fx
        .bus
        .take_held(admin::REGISTER_CALLBACK)
        .expect("the registration is held");
    let response = uint32_reply(TEST_CALLBACK_ID).expect("a reply is made");
    reply(Some(&*response), None);

    assert!(holder.borrow().is_none(), "on_ready dropped the client");
    assert_eq!(fx.bus.calls(admin::SET_ALLOWED_SERVICES), 0);
}

/// The exported callbacks reach the observers with the values they carry.
#[test]
fn exported_signals_reach_observers() {
    let fx = Fixture::new();
    fx.test_init();

    let uuid_bytes: Vec<Vec<u8>> = TEST_UUID_IN_BYTES.iter().map(|b| b.to_vec()).collect();
    let mut method_call = MethodCall::<FakeLib>::new(
        admin::CALLBACK_INTERFACE,
        admin::ON_SERVICE_ALLOWLIST_CHANGED,
    );
    {
        let mut writer = MessageWriter::new(Some(&mut method_call));
        FlossDBusClient::write_all_dbus_params(&mut writer, &(uuid_bytes,));
    }
    fx.bus.exported.invoke(
        admin::CALLBACK_INTERFACE,
        admin::ON_SERVICE_ALLOWLIST_CHANGED,
        &method_call,
        expect_normal_response(),
    );
    assert_eq!(*fx.observer.service_allowlist.borrow(), test_uuids());
}
