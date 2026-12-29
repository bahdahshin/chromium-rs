// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_adapter_client_unittest.cc`.
//!
//! The C++ tests use a mock bus and a mock exported object. The fakes here are
//! [`FakeBus`], which implements [`AdapterBus`] and answers each method call
//! with a handler, and [`FakeExported`], which keeps the exported callbacks.
//! Both use the in-memory libdbus of `crate::test_support`. A handler that is
//! not set gets no reply, as a gmock expectation without an action does.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use dbus_s1::exported_object::{MethodCallCallback, OnExportedCallback, ResponseSender};
use dbus_s1::message::{MessageReader, MessageType, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::floss::version::get_maximal_supported_version;
use device_bluetooth_s3::exported_callback_manager::{ExportCallbackBus, ExportMethodTarget};
use device_bluetooth_s3::floss_dbus_client::{
    adapter, BluetoothTransport, DBusResult, FlossDBusClient, FlossDeviceId, Void,
    ADAPTER_INTERFACE,
};

use super::{
    AdapterBus, BluetoothDeviceType, BluetoothSspVariant, BtPropertyType, ErrorResponseCallback,
    FlossAdapterClient, Observer,
};
use crate::test_support::FakeLib;

const ADAPTER_INDEX: i32 = 5;
const ADAPTER_ADDRESS: &str = "00:11:22:33:44:55";
const ADAPTER_NAME: &str = "floss";
const ADAPTER_DISCOVERABLE: bool = false;
const EXT_ADV_SUPPORTED: bool = true;

const TEST_METHOD0: &str = "TestMethod0";
const TEST_METHOD1: &str = "TestMethod1";
const TEST_METHOD2: &str = "TestMethod2";

const FAKE_U8_RETURN: u8 = 100;
const FAKE_U32_RETURN: u32 = 20000;
const FAKE_STR_RETURN: &str = "fake return";
const FAKE_U32_PARAM: u32 = 30;
const FAKE_STR_PARAM: &str = "fake param";
const FAKE_BOOL_PARAM: bool = true;
const FAKE_CALLBACK_ID: u32 = 23;
const FAKE_CONNECTION_CALLBACK_ID: u32 = 24;

const FAKE_DEVICE_ADDR: &str = "11:22:33:44:55:66";
const FAKE_DEVICE_NAME: &str = "Some Device";
const FAKE_BYTES: [u8; 7] = [1, 1, 2, 3, 5, 8, 13];
const FAKE_UUID_BYTE_ARRAY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const FAKE_UUID_STR: &str = "00010203-0405-0607-0809-0a0b0c0d0e0f";
const FAKE_TYPE: BluetoothDeviceType = BluetoothDeviceType::BLE;

const SERVICE_NAME: &str = ADAPTER_INTERFACE;

/// The reply of a handler: None sends no reply.
type Reply = Option<Box<Response<FakeLib>>>;

/// A handler of the method calls of one member.
type Handler = Rc<dyn Fn(&MethodCall<FakeLib>) -> Reply>;

/// Makes a reply, which `write` fills in.
fn reply_with(write: impl FnOnce(&mut MessageWriter<FakeLib>)) -> Reply {
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        write(&mut writer);
    }
    Some(response)
}

/// A reply with no value.
fn empty_reply() -> Reply {
    reply_with(|_| {})
}

/// Writes `device_id` as the `{sv}` array of `FlossDeviceId`, as the C++ test
/// `EncodeFlossDeviceId` does.
fn encode_floss_device_id(
    writer: &mut MessageWriter<FakeLib>,
    device_id: &FlossDeviceId,
    include_required_keys: bool,
    include_extra_keys: bool,
) {
    let mut array = MessageWriter::<FakeLib>::new(None);
    let mut dict = MessageWriter::<FakeLib>::new(None);

    writer.open_array("{sv}", &mut array);

    // Required keys for FlossDeviceId to parse correctly.
    if include_required_keys {
        array.open_dict_entry(&mut dict);
        dict.append_string("name");
        dict.append_variant_of_string(&device_id.name);
        array.close_container(&mut dict);

        array.open_dict_entry(&mut dict);
        dict.append_string("address");
        dict.append_variant_of_string(&device_id.address);
        array.close_container(&mut dict);
    }

    // Extra keys shouldn't affect parsing.
    if include_extra_keys {
        array.open_dict_entry(&mut dict);
        dict.append_string("ignored key");
        dict.append_variant_of_string("ignored");
        array.close_container(&mut dict);
    }

    writer.close_container(&mut array);
}

/// `ExpectErrorResponse`.
fn expect_error_response() -> ResponseSender<FakeLib> {
    Box::new(|response: Option<Box<Response<FakeLib>>>| {
        let response = response.expect("the reply is sent");
        assert_eq!(response.get_message_type(), MessageType::MessageError);
    })
}

/// `ExpectNormalResponse`.
fn expect_normal_response() -> ResponseSender<FakeLib> {
    Box::new(|response: Option<Box<Response<FakeLib>>>| {
        let response = response.expect("the reply is sent");
        assert_ne!(response.get_message_type(), MessageType::MessageError);
    })
}

/// The bus of the tests: a fake of the object proxy and of the exported object.
#[derive(Default)]
struct FakeBus {
    /// The handler of each member, which answers every call.
    handlers: RefCell<HashMap<String, Handler>>,
    /// Handlers that answer the next call of a member, in order.
    once: RefCell<HashMap<String, VecDeque<Handler>>>,
    /// How many times each member was called.
    calls: RefCell<HashMap<String, usize>>,
    /// The exported object of every object path.
    exported: Rc<FakeExported>,
    /// The object paths that were unregistered.
    unregistered: RefCell<Vec<String>>,
}

impl FakeBus {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Answers every call of `member` with `handler`.
    fn on_call(&self, member: &str, handler: impl Fn(&MethodCall<FakeLib>) -> Reply + 'static) {
        self.handlers
            .borrow_mut()
            .insert(member.to_string(), Rc::new(handler));
    }

    /// Answers the next call of `member` with `handler`, before the handlers
    /// that `on_call` sets.
    fn on_call_once(
        &self,
        member: &str,
        handler: impl Fn(&MethodCall<FakeLib>) -> Reply + 'static,
    ) {
        self.once
            .borrow_mut()
            .entry(member.to_string())
            .or_default()
            .push_back(Rc::new(handler));
    }

    /// How many times `member` was called.
    fn calls(&self, member: &str) -> usize {
        self.calls.borrow().get(member).copied().unwrap_or(0)
    }
}

impl AdapterBus<FakeLib> for FakeBus {
    /// The C++ mock returns the object proxy only for `kAdapterInterface` and
    /// the adapter's object path, and null for any other argument.
    fn has_object_proxy(&self, service_name: &str, object_path: &ObjectPath) -> bool {
        service_name == SERVICE_NAME
            && object_path.value() == FlossDBusClient::generate_adapter_path(ADAPTER_INDEX).value()
    }

    fn call_method_with_error_response(
        &self,
        _service_name: &str,
        _object_path: &ObjectPath,
        method_call: &mut MethodCall<FakeLib>,
        _timeout_ms: i32,
        callback: ErrorResponseCallback<FakeLib>,
    ) {
        let member = method_call.get_member();
        *self.calls.borrow_mut().entry(member.clone()).or_insert(0) += 1;
        let once = self
            .once
            .borrow_mut()
            .get_mut(&member)
            .and_then(VecDeque::pop_front);
        let handler = match once {
            Some(handler) => Some(handler),
            None => self.handlers.borrow().get(&member).cloned(),
        };
        let Some(handler) = handler else {
            return;
        };
        if let Some(response) = handler(&*method_call) {
            callback(Some(&*response), None);
        }
    }
}

impl ExportCallbackBus<FakeLib> for FakeBus {
    fn get_exported_object(
        &self,
        _object_path: &ObjectPath,
    ) -> Option<Rc<dyn ExportMethodTarget<FakeLib>>> {
        Some(Rc::clone(&self.exported) as Rc<dyn ExportMethodTarget<FakeLib>>)
    }

    fn unregister_exported_object(&self, object_path: &ObjectPath) {
        self.unregistered
            .borrow_mut()
            .push(object_path.value().to_string());
    }
}

/// The exported callbacks, by interface and method name.
#[derive(Default)]
struct FakeExported {
    exports: RefCell<HashMap<(String, String), MethodCallCallback<FakeLib>>>,
}

impl FakeExported {
    /// Calls the exported method `method` on `interface`, as the daemon does.
    fn invoke(
        &self,
        interface: &str,
        method: &str,
        method_call: &MethodCall<FakeLib>,
        response_sender: ResponseSender<FakeLib>,
    ) {
        let callback = self
            .exports
            .borrow()
            .get(&(interface.to_string(), method.to_string()))
            .cloned();
        let Some(callback) = callback else {
            panic!("{method} is not exported");
        };
        callback.run(method_call, response_sender);
    }
}

impl ExportMethodTarget<FakeLib> for FakeExported {
    fn export_method(
        self: Rc<Self>,
        interface_name: &str,
        method_name: &str,
        method_call_callback: MethodCallCallback<FakeLib>,
        on_exported_callback: OnExportedCallback,
    ) {
        self.exports.borrow_mut().insert(
            (interface_name.to_string(), method_name.to_string()),
            method_call_callback,
        );
        on_exported_callback(interface_name, method_name, true);
    }
}

/// `TestAdapterObserver`: counts the notifications and keeps the last values.
#[derive(Default)]
struct TestObserver {
    address_changed_count: Cell<i32>,
    address: RefCell<String>,
    discoverable_changed_count: Cell<i32>,
    discoverable: Cell<bool>,
    discovering_changed_count: Cell<i32>,
    discovering_state: Cell<bool>,
    found_device_count: Cell<i32>,
    found_device: RefCell<FlossDeviceId>,
    cleared_device_count: Cell<i32>,
    cleared_device: RefCell<FlossDeviceId>,
    ssp_request_count: Cell<i32>,
    ssp_device: RefCell<FlossDeviceId>,
    cod: Cell<u32>,
    variant: Cell<u32>,
    passkey: Cell<u32>,
}

impl TestObserver {
    /// Makes an observer and adds it to `client`. The test keeps the `Rc`
    /// alive, and the client drops it when the test does.
    fn observe(client: &FlossAdapterClient<FakeLib>) -> Rc<Self> {
        let observer = Rc::new(Self::default());
        let as_dyn: Rc<dyn Observer> = Rc::clone(&observer) as Rc<dyn Observer>;
        client.add_observer(&as_dyn);
        observer
    }
}

impl Observer for TestObserver {
    fn adapter_address_changed(&self, address: &str) {
        self.address_changed_count
            .set(self.address_changed_count.get() + 1);
        *self.address.borrow_mut() = address.to_string();
    }

    fn discoverable_changed(&self, discoverable: bool) {
        self.discoverable_changed_count
            .set(self.discoverable_changed_count.get() + 1);
        self.discoverable.set(discoverable);
    }

    fn adapter_discovering_changed(&self, state: bool) {
        self.discovering_changed_count
            .set(self.discovering_changed_count.get() + 1);
        self.discovering_state.set(state);
    }

    fn adapter_found_device(&self, device_found: &FlossDeviceId) {
        self.found_device_count
            .set(self.found_device_count.get() + 1);
        *self.found_device.borrow_mut() = device_found.clone();
    }

    fn adapter_cleared_device(&self, device_cleared: &FlossDeviceId) {
        self.cleared_device_count
            .set(self.cleared_device_count.get() + 1);
        *self.cleared_device.borrow_mut() = device_cleared.clone();
    }

    fn adapter_ssp_request(
        &self,
        remote_device: &FlossDeviceId,
        cod: u32,
        variant: BluetoothSspVariant,
        passkey: u32,
    ) {
        self.ssp_request_count.set(self.ssp_request_count.get() + 1);
        *self.ssp_device.borrow_mut() = remote_device.clone();
        self.cod.set(cod);
        self.variant.set(variant.0);
        self.passkey.set(passkey);
    }
}

/// The fixture: a client on a fake bus, and the serial of the callbacks.
struct Fixture {
    bus: Rc<FakeBus>,
    client: Option<Rc<FlossAdapterClient<FakeLib>>>,
    serial: Cell<u32>,
}

impl Fixture {
    /// `SetUpMocks`: the bus answers the property getters of the adapter.
    fn new() -> Self {
        let bus = FakeBus::new();
        bus.on_call(adapter::GET_ADDRESS, |_| {
            reply_with(|writer| writer.append_string(ADAPTER_ADDRESS))
        });
        bus.on_call(adapter::GET_NAME, |_| {
            reply_with(|writer| writer.append_string(ADAPTER_NAME))
        });
        bus.on_call(adapter::GET_DISCOVERABLE, |_| {
            reply_with(|writer| writer.append_bool(ADAPTER_DISCOVERABLE))
        });
        bus.on_call(adapter::IS_LE_EXTENDED_ADVERTISING_SUPPORTED, |_| {
            reply_with(|writer| writer.append_bool(EXT_ADV_SUPPORTED))
        });
        Self {
            bus,
            client: Some(FlossAdapterClient::<FakeLib>::create()),
            serial: Cell::new(1),
        }
    }

    /// The client, while it is alive.
    fn client(&self) -> Rc<FlossAdapterClient<FakeLib>> {
        Rc::clone(self.client.as_ref().expect("the client is alive"))
    }

    /// `client_->Init(bus_, kAdapterInterface, adapter_index_, ...)`.
    fn init(&self) {
        self.client().init(
            self.bus.clone(),
            SERVICE_NAME,
            ADAPTER_INDEX,
            get_maximal_supported_version(),
            Box::new(|| {}),
        );
    }

    /// Destroys the client, as `client_.reset()` does.
    fn release_client(&mut self) {
        self.client.take();
    }

    fn next_serial(&self) -> u32 {
        let serial = self.serial.get();
        self.serial.set(serial + 1);
        serial
    }

    /// `SendAddressChangeCallback`.
    fn send_address_change(&self, error: bool, address: &str, sender: ResponseSender<FakeLib>) {
        let mut method_call =
            MethodCall::<FakeLib>::new(adapter::CALLBACK_INTERFACE, adapter::ON_ADDRESS_CHANGED);
        method_call.set_serial(self.next_serial());
        if !error {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_string(address);
        }
        self.bus.exported.invoke(
            adapter::CALLBACK_INTERFACE,
            adapter::ON_ADDRESS_CHANGED,
            &method_call,
            sender,
        );
    }

    /// `SendNameChangeCallback`.
    fn send_name_change(&self, error: bool, name: &str, sender: ResponseSender<FakeLib>) {
        let mut method_call =
            MethodCall::<FakeLib>::new(adapter::CALLBACK_INTERFACE, adapter::ON_NAME_CHANGED);
        method_call.set_serial(self.next_serial());
        if !error {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_string(name);
        }
        self.bus.exported.invoke(
            adapter::CALLBACK_INTERFACE,
            adapter::ON_NAME_CHANGED,
            &method_call,
            sender,
        );
    }

    /// `SendDiscoverableChangeCallback`.
    fn send_discoverable_change(
        &self,
        error: bool,
        discoverable: bool,
        sender: ResponseSender<FakeLib>,
    ) {
        let mut method_call = MethodCall::<FakeLib>::new(
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DISCOVERABLE_CHANGED,
        );
        method_call.set_serial(self.next_serial());
        if !error {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_bool(discoverable);
        }
        self.bus.exported.invoke(
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DISCOVERABLE_CHANGED,
            &method_call,
            sender,
        );
    }

    /// `SendDiscoveringChangeCallback`. The error case sends a string, which is
    /// not a bool. It calls `OnDiscoveringChanged` directly, as the C++ test does.
    fn send_discovering_change(&self, error: bool, state: bool, sender: ResponseSender<FakeLib>) {
        let mut method_call = MethodCall::<FakeLib>::new(
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DISCOVERING_CHANGED,
        );
        method_call.set_serial(self.next_serial());
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            if error {
                writer.append_string("garbage");
            } else {
                writer.append_bool(state);
            }
        }
        self.client().on_discovering_changed(&method_call, sender);
    }

    /// `SendDeviceFoundCallback`.
    fn send_device_found(
        &self,
        error: bool,
        device_id: &FlossDeviceId,
        sender: ResponseSender<FakeLib>,
    ) {
        let mut method_call =
            MethodCall::<FakeLib>::new(adapter::CALLBACK_INTERFACE, adapter::ON_DEVICE_FOUND);
        method_call.set_serial(self.next_serial());
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            encode_floss_device_id(&mut writer, device_id, !error, true);
        }
        self.client().on_device_found(&method_call, sender);
    }

    /// `SendDeviceClearedCallback`. The C++ test sends the found member.
    fn send_device_cleared(
        &self,
        error: bool,
        device_id: &FlossDeviceId,
        sender: ResponseSender<FakeLib>,
    ) {
        let mut method_call =
            MethodCall::<FakeLib>::new(adapter::CALLBACK_INTERFACE, adapter::ON_DEVICE_FOUND);
        method_call.set_serial(self.next_serial());
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            encode_floss_device_id(&mut writer, device_id, !error, true);
        }
        self.client().on_device_cleared(&method_call, sender);
    }

    /// `SendSspRequestCallback`.
    fn send_ssp_request(
        &self,
        error: bool,
        device_id: &FlossDeviceId,
        cod: u32,
        variant: BluetoothSspVariant,
        passkey: u32,
        sender: ResponseSender<FakeLib>,
    ) {
        let mut method_call =
            MethodCall::<FakeLib>::new(adapter::CALLBACK_INTERFACE, adapter::ON_SSP_REQUEST);
        method_call.set_serial(self.next_serial());
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            encode_floss_device_id(&mut writer, device_id, !error, false);
            if !error {
                writer.append_uint32(cod);
                writer.append_uint32(variant.0);
                writer.append_uint32(passkey);
            }
        }
        self.client().on_ssp_request(&method_call, sender);
    }

    /// `SendAdapterPropertyChangedCallback`.
    fn send_adapter_property_changed(
        &self,
        prop_type: BtPropertyType,
        sender: ResponseSender<FakeLib>,
    ) {
        let mut method_call = MethodCall::<FakeLib>::new(
            adapter::CALLBACK_INTERFACE,
            adapter::ON_ADAPTER_PROPERTY_CHANGED,
        );
        method_call.set_serial(self.next_serial());
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            writer.append_uint32(prop_type.0);
        }
        self.client()
            .on_adapter_property_changed(&method_call, sender);
    }
}

/// Reads the device id of a call with one parameter.
fn read_device_param(method_call: &MethodCall<FakeLib>) -> FlossDeviceId {
    let mut reader = MessageReader::new(Some(&**method_call));
    let mut device = FlossDeviceId::default();
    assert!(FlossDBusClient::read_dbus_param(&mut reader, &mut device));
    assert!(!reader.has_more_data());
    device
}

/// The device of the generic method tests.
fn fake_device() -> FlossDeviceId {
    FlossDeviceId {
        address: FAKE_DEVICE_ADDR.to_string(),
        name: FAKE_DEVICE_NAME.to_string(),
    }
}

// Verify initial states and assumptions.
#[test]
fn initializes_correctly() {
    let mut fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);

    fx.bus.on_call(adapter::REGISTER_CALLBACK, |method_call| {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut param1 = ObjectPath::default();
        assert!(reader.pop_object_path(&mut param1));
        assert!(!reader.has_more_data());
        reply_with(|writer| writer.append_uint32(FAKE_CALLBACK_ID))
    });
    fx.bus
        .on_call(adapter::REGISTER_CONNECTION_CALLBACK, |method_call| {
            let mut reader = MessageReader::new(Some(&**method_call));
            let mut param1 = ObjectPath::default();
            assert!(reader.pop_object_path(&mut param1));
            assert!(!reader.has_more_data());
            reply_with(|writer| writer.append_uint32(FAKE_CONNECTION_CALLBACK_ID))
        });
    fx.bus.on_call(adapter::UNREGISTER_CALLBACK, |method_call| {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut param1 = 0u32;
        assert!(reader.pop_uint32(&mut param1));
        assert_eq!(FAKE_CALLBACK_ID, param1);
        assert!(!reader.has_more_data());
        None
    });
    fx.bus
        .on_call(adapter::UNREGISTER_CONNECTION_CALLBACK, |method_call| {
            let mut reader = MessageReader::new(Some(&**method_call));
            let mut param1 = 0u32;
            assert!(reader.pop_uint32(&mut param1));
            assert_eq!(FAKE_CONNECTION_CALLBACK_ID, param1);
            assert!(!reader.has_more_data());
            None
        });

    fx.init();

    assert_eq!(observer.address_changed_count.get(), 1);
    assert_eq!(*client.get_address(), ADAPTER_ADDRESS);
    assert_eq!(*client.get_name(), ADAPTER_NAME);
    assert_eq!(observer.discoverable_changed_count.get(), 1);
    assert_eq!(client.get_discoverable(), ADAPTER_DISCOVERABLE);
    assert_eq!(client.is_ext_adv_supported(), EXT_ADV_SUPPORTED);
    assert_eq!(fx.bus.calls(adapter::GET_ADDRESS), 1);
    assert_eq!(fx.bus.calls(adapter::GET_NAME), 1);
    assert_eq!(fx.bus.calls(adapter::GET_DISCOVERABLE), 1);
    assert_eq!(fx.bus.calls(adapter::REGISTER_CALLBACK), 1);
    assert_eq!(fx.bus.calls(adapter::REGISTER_CONNECTION_CALLBACK), 1);
    assert_eq!(fx.bus.exported.exports.borrow().len(), 18);

    // The callbacks are unregistered when the client is destroyed.
    drop(client);
    fx.release_client();
    assert_eq!(fx.bus.calls(adapter::UNREGISTER_CALLBACK), 1);
    assert_eq!(fx.bus.calls(adapter::UNREGISTER_CONNECTION_CALLBACK), 1);
    assert_eq!(fx.bus.unregistered.borrow().len(), 1);
}

#[test]
fn handles_address_changes() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.address_changed_count.get(), 1);

    fx.send_address_change(true, "", expect_error_response());

    assert_eq!(observer.address_changed_count.get(), 1);

    let test_address = "11:22:33:44:55:66";
    fx.send_address_change(false, test_address, expect_normal_response());

    assert_eq!(observer.address_changed_count.get(), 2);
    assert_eq!(*observer.address.borrow(), test_address);
    assert_eq!(*client.get_address(), test_address);
}

#[test]
fn handles_name_changes() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    let test_name = "floss_test_name";
    fx.send_name_change(false, test_name, expect_normal_response());

    assert_eq!(*client.get_name(), test_name);
}

#[test]
fn handles_discoverable_changes() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.discoverable_changed_count.get(), 1);

    fx.send_discoverable_change(true, true, expect_error_response());

    assert_eq!(observer.discoverable_changed_count.get(), 1);
    assert!(!observer.discoverable.get());
    assert!(!client.get_discoverable());

    fx.send_discoverable_change(false, true, expect_normal_response());

    assert_eq!(observer.discoverable_changed_count.get(), 2);
    assert!(observer.discoverable.get());
    assert!(client.get_discoverable());
}

#[test]
fn handles_discovery_changes() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.discovering_changed_count.get(), 0);

    fx.send_discovering_change(true, false, expect_error_response());

    assert_eq!(observer.discovering_changed_count.get(), 0);
    assert!(!observer.discovering_state.get());

    // Adapter client doesn't cache the discovering state and will just forward
    // it without checking if it's the same as before.
    fx.send_discovering_change(false, false, expect_normal_response());
    assert_eq!(observer.discovering_changed_count.get(), 1);
    assert!(!observer.discovering_state.get());

    fx.send_discovering_change(false, true, expect_normal_response());
    assert_eq!(observer.discovering_changed_count.get(), 2);
    assert!(observer.discovering_state.get());
}

#[test]
fn handles_found_devices() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.found_device_count.get(), 0);

    let device_id = FlossDeviceId {
        address: "66:55:44:33:22:11".to_string(),
        name: "First".to_string(),
    };

    fx.send_device_found(true, &device_id, expect_error_response());

    assert_eq!(observer.found_device_count.get(), 0);

    fx.send_device_found(false, &device_id, expect_normal_response());

    assert_eq!(observer.found_device_count.get(), 1);
    assert_eq!(observer.found_device.borrow().name, device_id.name);
    assert_eq!(observer.found_device.borrow().address, device_id.address);
}

#[test]
fn handles_cleared_devices() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.cleared_device_count.get(), 0);

    let device_id = FlossDeviceId {
        address: "66:55:44:33:22:11".to_string(),
        name: "First".to_string(),
    };

    fx.send_device_cleared(true, &device_id, expect_error_response());

    assert_eq!(observer.cleared_device_count.get(), 0);

    fx.send_device_cleared(false, &device_id, expect_normal_response());

    assert_eq!(observer.cleared_device_count.get(), 1);
    assert_eq!(observer.cleared_device.borrow().name, device_id.name);
    assert_eq!(observer.cleared_device.borrow().address, device_id.address);
}

// Redesign note (b/274706838): the message should only go to one client.
#[test]
fn handles_ssp() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.ssp_request_count.get(), 0);

    let device_id = FlossDeviceId {
        address: "11:22:33:66:55:44".to_string(),
        name: "Foobar".to_string(),
    };
    let variant = BluetoothSspVariant::PASSKEY_NOTIFICATION;
    let cod = 0x0c0d_c0d0;
    let passkey = 0xc0de_c0de;

    fx.send_ssp_request(
        true,
        &device_id,
        cod,
        variant,
        passkey,
        expect_error_response(),
    );

    assert_eq!(observer.ssp_request_count.get(), 0);

    fx.send_ssp_request(
        false,
        &device_id,
        cod,
        variant,
        passkey,
        expect_normal_response(),
    );

    assert_eq!(observer.ssp_request_count.get(), 1);
    assert_eq!(observer.ssp_device.borrow().name, device_id.name);
    assert_eq!(observer.ssp_device.borrow().address, device_id.address);
    assert_eq!(observer.cod.get(), cod);
    assert_eq!(observer.variant.get(), variant.0);
    assert_eq!(observer.passkey.get(), passkey);
}

#[test]
fn create_bond() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    let bond = FlossDeviceId {
        address: "00:22:44:11:33:55".to_string(),
        name: "James".to_string(),
    };
    let transport = BluetoothTransport::BrEdr;
    let expected_bond = bond.clone();

    fx.bus.on_call(adapter::CREATE_BOND, move |method_call| {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut params = (FlossDeviceId::default(), 0u32);
        assert!(FlossDBusClient::read_all_dbus_params(
            &mut reader,
            &mut params
        ));
        assert_eq!(expected_bond, params.0);
        assert_eq!(params.1, BluetoothTransport::BrEdr as u32);
        assert!(!reader.has_more_data());
        reply_with(|writer| writer.append_bool(true))
    });

    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    client.create_bond(
        Box::new(move |ret: DBusResult<bool>| {
            called_in_callback.set(true);
            assert!(ret.expect("the bond is created"));
        }),
        bond,
        transport,
    );
    assert!(called.get());
}

#[test]
fn call_adapter_methods() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Counts the callbacks that ran, so that a callback that never runs fails
    // the test. There are five calls.
    let ran = Rc::new(Cell::new(0u32));

    // Method of 0 parameters with no return.
    fx.bus.on_call_once(TEST_METHOD0, |method_call| {
        let reader = MessageReader::new(Some(&**method_call));
        // D-Bus method call should have no parameters.
        assert!(!reader.has_more_data());
        // Create a fake response with no return value.
        empty_reply()
    });
    let ran_in_callback = Rc::clone(&ran);
    client.call_adapter_method(
        Box::new(move |ret: DBusResult<Void>| {
            // Check that there should be no error.
            assert!(ret.is_ok());
            ran_in_callback.set(ran_in_callback.get() + 1);
        }),
        TEST_METHOD0,
        (),
    );

    // Method of 0 parameters with uint8_t return.
    fx.bus.on_call_once(TEST_METHOD0, |method_call| {
        let reader = MessageReader::new(Some(&**method_call));
        assert!(!reader.has_more_data());
        reply_with(|writer| writer.append_byte(FAKE_U8_RETURN))
    });
    let ran_in_callback = Rc::clone(&ran);
    client.call_adapter_method(
        Box::new(move |ret: DBusResult<u8>| {
            // Check that return is correctly parsed and there should be no error.
            assert_eq!(ret.expect("the call succeeds"), 100);
            ran_in_callback.set(ran_in_callback.get() + 1);
        }),
        TEST_METHOD0,
        (),
    );

    // Method of 1 parameter with string return.
    fx.bus.on_call_once(TEST_METHOD1, |method_call| {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut param1 = 0u32;
        assert!(reader.pop_uint32(&mut param1));
        assert_eq!(FAKE_U32_PARAM, param1);
        assert!(!reader.has_more_data());
        reply_with(|writer| writer.append_string(FAKE_STR_RETURN))
    });
    let ran_in_callback = Rc::clone(&ran);
    client.call_adapter_method(
        Box::new(move |ret: DBusResult<String>| {
            // Check that return is correctly parsed and there should be no error.
            assert_eq!(ret.expect("the call succeeds"), FAKE_STR_RETURN);
            ran_in_callback.set(ran_in_callback.get() + 1);
        }),
        TEST_METHOD1,
        (FAKE_U32_PARAM,),
    );

    // Method of 2 parameters with no return.
    fx.bus.on_call_once(TEST_METHOD2, |method_call| {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut param1 = 0u32;
        let mut param2 = String::new();
        assert!(reader.pop_uint32(&mut param1));
        assert!(reader.pop_string(&mut param2));
        assert_eq!(FAKE_U32_PARAM, param1);
        assert_eq!(FAKE_STR_PARAM, param2);
        assert!(!reader.has_more_data());
        empty_reply()
    });
    let ran_in_callback = Rc::clone(&ran);
    client.call_adapter_method(
        Box::new(move |ret: DBusResult<Void>| {
            // Check that there should be no error.
            assert!(ret.is_ok());
            ran_in_callback.set(ran_in_callback.get() + 1);
        }),
        TEST_METHOD2,
        (FAKE_U32_PARAM, FAKE_STR_PARAM.to_string()),
    );

    // Method of 0 parameters with invalid return.
    fx.bus.on_call_once(TEST_METHOD0, |method_call| {
        let reader = MessageReader::new(Some(&**method_call));
        assert!(!reader.has_more_data());
        // A uint32 cannot be read as a uint8.
        reply_with(|writer| writer.append_uint32(u32::from(FAKE_U8_RETURN)))
    });
    let ran_in_callback = Rc::clone(&ran);
    client.call_adapter_method(
        Box::new(move |ret: DBusResult<u8>| {
            // Check that return cannot be parsed and there should be an error.
            let error = ret.expect_err("the return cannot be parsed");
            assert_eq!(FlossDBusClient::ERROR_INVALID_RETURN, error.to_string());
            ran_in_callback.set(ran_in_callback.get() + 1);
        }),
        TEST_METHOD0,
        (),
    );

    assert_eq!(ran.get(), 5);
}

#[test]
fn generic_method_get_connection_state() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Method of 1 parameter with uint32_t return.
    fx.bus
        .on_call_once(adapter::GET_CONNECTION_STATE, |method_call| {
            assert_eq!(fake_device(), read_device_param(method_call));
            reply_with(|writer| writer.append_uint32(FAKE_U32_RETURN))
        });
    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    client.get_connection_state(
        Box::new(move |ret: DBusResult<u32>| {
            // Check that return is correctly parsed and there should be no error.
            assert_eq!(ret.expect("the call succeeds"), FAKE_U32_RETURN);
            called_in_callback.set(true);
        }),
        &fake_device(),
    );
    assert!(called.get());
}

#[test]
fn generic_method_connect_and_disconnect_all_enabled_profiles() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Methods of 1 parameter with no return.
    fx.bus
        .on_call_once(adapter::CONNECT_ALL_ENABLED_PROFILES, |method_call| {
            assert_eq!(fake_device(), read_device_param(method_call));
            empty_reply()
        });
    fx.bus
        .on_call_once(adapter::DISCONNECT_ALL_ENABLED_PROFILES, |method_call| {
            assert_eq!(fake_device(), read_device_param(method_call));
            empty_reply()
        });
    let connected = Rc::new(Cell::new(false));
    let connected_in_callback = Rc::clone(&connected);
    client.connect_all_enabled_profiles(
        Box::new(move |ret: DBusResult<Void>| {
            // Check that there should be no error.
            assert!(ret.is_ok());
            connected_in_callback.set(true);
        }),
        &fake_device(),
    );
    let disconnected = Rc::new(Cell::new(false));
    let disconnected_in_callback = Rc::clone(&disconnected);
    client.disconnect_all_enabled_profiles(
        Box::new(move |ret: DBusResult<Void>| {
            // Check that there should be no error.
            assert!(ret.is_ok());
            disconnected_in_callback.set(true);
        }),
        &fake_device(),
    );
    assert!(connected.get());
    assert!(disconnected.get());
}

#[test]
fn generic_method_set_pairing_confirmation() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Method of 2 parameters with no return.
    fx.bus
        .on_call_once(adapter::SET_PAIRING_CONFIRMATION, |method_call| {
            let mut reader = MessageReader::new(Some(&**method_call));
            let mut param1 = FlossDeviceId::default();
            let mut param2 = false;
            assert!(FlossDBusClient::read_dbus_param(&mut reader, &mut param1));
            assert!(reader.pop_bool(&mut param2));
            assert_eq!(fake_device(), param1);
            assert_eq!(FAKE_BOOL_PARAM, param2);
            assert!(!reader.has_more_data());
            empty_reply()
        });
    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    client.set_pairing_confirmation(
        Box::new(move |ret: DBusResult<Void>| {
            // Check that there should be no error.
            assert!(ret.is_ok());
            called_in_callback.set(true);
        }),
        &fake_device(),
        FAKE_BOOL_PARAM,
    );
    assert!(called.get());
}

#[test]
fn generic_method_set_passkey() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Method of 3 parameters with no return.
    fx.bus.on_call_once(adapter::SET_PASSKEY, |method_call| {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut param1 = FlossDeviceId::default();
        let mut param2 = false;
        let mut param3 = Vec::<u8>::new();
        assert!(FlossDBusClient::read_dbus_param(&mut reader, &mut param1));
        assert!(reader.pop_bool(&mut param2));
        assert!(reader.pop_array_of_bytes(&mut param3));
        assert_eq!(fake_device(), param1);
        assert_eq!(FAKE_BOOL_PARAM, param2);
        assert_eq!(FAKE_BYTES.to_vec(), param3);
        assert!(!reader.has_more_data());
        empty_reply()
    });
    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    client.set_passkey(
        Box::new(move |ret: DBusResult<Void>| {
            // Check that there should be no error.
            assert!(ret.is_ok());
            called_in_callback.set(true);
        }),
        &fake_device(),
        FAKE_BOOL_PARAM,
        &FAKE_BYTES,
    );
    assert!(called.get());
}

#[test]
fn generic_method_get_remote_uuids() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Method of 1 parameter with UUID response.
    fx.bus
        .on_call_once(adapter::GET_REMOTE_UUIDS, |method_call| {
            assert_eq!(fake_device(), read_device_param(method_call));
            // Create a response with valid UUID. Format is array of UUIDs (array of
            // bytes).
            reply_with(|writer| {
                let mut array = MessageWriter::<FakeLib>::new(None);
                writer.open_array("ay", &mut array);
                array.append_array_of_bytes(&FAKE_UUID_BYTE_ARRAY);
                writer.close_container(&mut array);
            })
        });
    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    client.get_remote_uuids(
        Box::new(move |ret: DBusResult<Vec<BluetoothUuid>>| {
            // Check that there is no error.
            let uuid_list = ret.expect("the call succeeds");
            // Check we parse the returned UUID correctly.
            assert_eq!(uuid_list[0], BluetoothUuid::new(FAKE_UUID_STR));
            called_in_callback.set(true);
        }),
        fake_device(),
    );
    assert!(called.get());
}

#[test]
fn generic_method_get_remote_type() {
    let fx = Fixture::new();
    let client = fx.client();
    fx.init();

    // Method of 1 parameter with BluetoothDeviceType response.
    fx.bus
        .on_call_once(adapter::GET_REMOTE_TYPE, |method_call| {
            assert_eq!(fake_device(), read_device_param(method_call));
            // Create a response with valid BluetoothDeviceType.
            reply_with(|writer| writer.append_uint32(FAKE_TYPE.0))
        });
    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    client.get_remote_type(
        Box::new(move |ret: DBusResult<BluetoothDeviceType>| {
            // Check that there is no error, and that the type is parsed correctly.
            assert_eq!(ret.expect("the call succeeds"), FAKE_TYPE);
            called_in_callback.set(true);
        }),
        fake_device(),
    );
    assert!(called.get());
}

#[test]
fn on_adapter_property_changed() {
    let fx = Fixture::new();
    let client = fx.client();
    let observer = TestObserver::observe(&client);
    fx.init();
    assert_eq!(observer.found_device_count.get(), 0);

    // Method of no parameters with vector of FlossDeviceId response.
    let device_id = FlossDeviceId {
        address: "66:55:44:33:22:11".to_string(),
        name: "First".to_string(),
    };
    fx.bus
        .on_call_once(adapter::GET_BONDED_DEVICES, move |method_call| {
            let reader = MessageReader::new(Some(&**method_call));
            // D-Bus method call should have no parameters.
            assert!(!reader.has_more_data());
            // Create a response with valid array of FlossDeviceIds.
            reply_with(|writer| {
                let mut array = MessageWriter::<FakeLib>::new(None);
                writer.open_array("a{sv}", &mut array);
                encode_floss_device_id(&mut array, &device_id, true, false);
                writer.close_container(&mut array);
            })
        });

    fx.send_adapter_property_changed(
        BtPropertyType::ADAPTER_BONDED_DEVICES,
        expect_normal_response(),
    );

    assert_eq!(observer.found_device_count.get(), 1);
}
