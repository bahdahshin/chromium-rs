// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_battery_manager_client_unittest.cc`.
//!
//! The C++ tests use gmock mocks of the bus, of the object proxy and of the
//! exported object. Here [`FakeBus`] answers the calls with handlers and keeps
//! the exported callbacks, as in the admin client tests.

use std::cell::Cell;
use std::rc::Rc;

use dbus_s1::message::{MessageWriter, MethodCall};
use device_bluetooth_s1::floss::version::get_maximal_supported_version;
use device_bluetooth_s3::floss_dbus_client::{
    battery_manager, FlossDBusClient, FlossDeviceId, BATTERY_MANAGER_INTERFACE,
};

use super::{
    BatterySet, FlossBatteryManagerClient, FlossBatteryManagerClientObserver,
    EXPORTED_CALLBACKS_PATH,
};
use crate::floss_test_support::{
    empty_reply, expect_normal_response, read_all_args, uint32_reply, FakeBus,
};
use crate::test_support::FakeLib;

/// `kTestCallbackId`.
const TEST_CALLBACK_ID: u32 = 42;
/// The adapter index of the tests.
const ADAPTER_INDEX: i32 = 5;
/// The address of the tests.
const TEST_ADDRESS: &str = "11:11:11:11:11:11";

/// The observer of the tests, which counts the notifications.
#[derive(Default)]
struct CountingObserver {
    count: Cell<usize>,
}

impl FlossBatteryManagerClientObserver for CountingObserver {
    fn battery_info_updated(&self, _remote_address: String, _battery_set: BatterySet) {
        self.count.set(self.count.get() + 1);
    }
}

/// `FlossBatteryManagerClientTest`.
struct Fixture {
    bus: Rc<FakeBus>,
    client: Rc<FlossBatteryManagerClient<FakeLib>>,
    observer: Rc<CountingObserver>,
    version: components_update_client_s1::version::Version,
}

impl Fixture {
    /// `SetUp()` and `SetUpMocks()`: the object proxy of the battery manager
    /// exists, and the client has the observer added.
    fn new() -> Self {
        let battery_manager_path = FlossDBusClient::generate_battery_manager_path(ADAPTER_INDEX);
        let bus = FakeBus::new(
            &[(BATTERY_MANAGER_INTERFACE, battery_manager_path.value())],
            EXPORTED_CALLBACKS_PATH,
        );
        bus.on_call(battery_manager::REGISTER_BATTERY_CALLBACK, |_| {
            uint32_reply(TEST_CALLBACK_ID)
        });
        bus.on_call(battery_manager::GET_BATTERY_INFORMATION, |_| empty_reply());
        let client = FlossBatteryManagerClient::<FakeLib>::create();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn FlossBatteryManagerClientObserver> = observer.clone();
        client.add_observer(&observer_dyn);
        Self {
            bus,
            client,
            observer,
            version: get_maximal_supported_version(),
        }
    }

    /// `Init` with `DoNothing` as the ready callback.
    fn init(&self) {
        self.client.init(
            self.bus.clone(),
            BATTERY_MANAGER_INTERFACE,
            ADAPTER_INDEX,
            self.version.clone(),
            Box::new(|| {}),
        );
    }
}

/// `InitializesCorrectly`: the callbacks are exported and registered, and the
/// callback is unregistered with its id when the client is destroyed.
#[test]
fn initializes_correctly() {
    let fx = Fixture::new();
    fx.bus.on_call(
        battery_manager::UNREGISTER_BATTERY_CALLBACK,
        |method_call| {
            let ok = read_all_args(method_call, |reader| {
                let mut id: u32 = 0;
                FlossDBusClient::read_dbus_param(reader, &mut id) && id == TEST_CALLBACK_ID
            });
            assert!(
                ok,
                "the unregistration has the callback id as its one parameter"
            );
            None
        },
    );

    fx.init();
    assert_eq!(fx.bus.calls(battery_manager::REGISTER_BATTERY_CALLBACK), 1);
    assert_eq!(
        fx.client.battery_manager_callback_id.get(),
        Some(TEST_CALLBACK_ID)
    );
    assert!(fx.bus.exported.is_exported(
        battery_manager::CALLBACK_INTERFACE,
        battery_manager::ON_BATTERY_INFO_UPDATED
    ));

    let Fixture { bus, client, .. } = fx;
    drop(client);
    assert_eq!(bus.calls(battery_manager::UNREGISTER_BATTERY_CALLBACK), 1);
}

/// `ForwardsCallbacks`: the client passes a notification to its observers.
#[test]
fn forwards_callbacks() {
    let fx = Fixture::new();
    assert_eq!(fx.observer.count.get(), 0);
    fx.init();
    fx.client
        .battery_info_updated(TEST_ADDRESS.to_string(), BatterySet::default());
    assert_eq!(fx.observer.count.get(), 1);
}

/// `ExportsDBusCorrectly`: an exported `OnBatteryInfoUpdated` call is parsed
/// and reaches the observers.
#[test]
fn exports_dbus_correctly() {
    let fx = Fixture::new();
    fx.init();
    assert_eq!(fx.observer.count.get(), 0);

    let mut method_call =
        MethodCall::<FakeLib>::new("an.interface", battery_manager::ON_BATTERY_INFO_UPDATED);
    {
        let mut writer = MessageWriter::new(Some(&mut method_call));
        FlossDBusClient::write_all_dbus_params(
            &mut writer,
            &(TEST_ADDRESS.to_string(), BatterySet::default()),
        );
    }
    fx.bus.exported.invoke(
        battery_manager::CALLBACK_INTERFACE,
        battery_manager::ON_BATTERY_INFO_UPDATED,
        &method_call,
        expect_normal_response(),
    );
    assert_eq!(fx.observer.count.get(), 1);
}

/// `GetBatteryInfo`: the call goes to the object proxy, and the callback runs
/// once the reply is handled.
#[test]
fn get_battery_info() {
    let fx = Fixture::new();
    fx.init();
    let calls_before = fx.bus.calls(battery_manager::GET_BATTERY_INFORMATION);
    let answered = Rc::new(Cell::new(0));
    let answered_in_callback = Rc::clone(&answered);
    let device = FlossDeviceId {
        address: TEST_ADDRESS.to_string(),
        name: String::new(),
    };
    fx.client.get_battery_information(
        Box::new(move |_result| {
            answered_in_callback.set(answered_in_callback.get() + 1);
        }),
        &device,
    );
    assert_eq!(
        fx.bus.calls(battery_manager::GET_BATTERY_INFORMATION),
        calls_before + 1
    );
    assert_eq!(answered.get(), 1);
}
