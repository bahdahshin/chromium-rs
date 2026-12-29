// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `device/bluetooth/device_unittest.cc`, the fixture
//! `BluetoothInterfaceDeviceTest`. The C++ fixture uses gmock mocks of the
//! adapter, the device, the services, the characteristics and the connection.
//! Here each mock is a small fake of the trait that the device uses.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TestClock;
use chromium_mojom::bindings::{pipe, Remote};
use chromium_mojom::device::bluetooth::public::mojom::device::{
    CharacteristicInfo, Device as MojomDevice, ServiceInfo,
};
use device_bluetooth_s1::bluetooth_common::BluetoothTransport;
use device_bluetooth_s1::bluetooth_gatt_characteristic::NotificationType;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    BluetoothGattCharacteristic, Permissions, Properties, NUM_PERMISSION, NUM_PROPERTY,
};
use device_bluetooth_s1::bluetooth_gatt_service::{BluetoothGattService, GattErrorCode};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::not_in_slice::BluetoothDevice as NotInSliceDevice;
use device_bluetooth_s4::bluetooth_device::{
    AddressType, BatteryType, BluetoothAdapter as BluetoothAdapterBase, BluetoothDevice,
    BluetoothGattConnection as GattConnectionBase, ConnectErrorCode, ConnectionInfoCallback,
    ConnectionLatency, DeviceBase, PairingDelegate, VendorIdSource,
};
use device_bluetooth_s5::bluetooth_remote_gatt_characteristic::{
    BluetoothRemoteGattCharacteristic, BluetoothRemoteGattCharacteristicPlatform, DescriptorHandle,
    ErrorCallback, OnceClosure, ValueCallback, WriteType,
};
use device_bluetooth_s5::bluetooth_remote_gatt_service::{
    BluetoothRemoteGattService, BluetoothRemoteGattServicePlatform,
};

use super::{uuid_to_mojom, Device};
use crate::adapter_view::{AdapterObserver, AdapterView, RemoteGattDevice};
use crate::bluetooth_gatt_connection::BluetoothGattConnection;

const TEST_LE_DEVICE_ADDRESS: &str = "11:22:33:44:55:66";
const TEST_LE_DEVICE_NAME: &str = "Test LE Device 0";
const TEST_SERVICE_ID_0: &str = "service_id0";
const TEST_SERVICE_UUID_0: &str = "1234";
const TEST_SERVICE_ID_1: &str = "service_id1";
const TEST_SERVICE_UUID_1: &str = "5678";
const TEST_CHARACTERISTIC_ID_0: &str = "characteristic_id0";
const TEST_CHARACTERISTIC_UUID_0: &str = "1234";
const TEST_CHARACTERISTIC_ID_1: &str = "characteristic_id1";
const TEST_CHARACTERISTIC_UUID_1: &str = "5678";
const TEST_CHARACTERISTIC_ID_2: &str = "characteristic_id2";
const TEST_CHARACTERISTIC_UUID_2: &str = "9012";

/// `kReadWriteProperties`: `PROPERTY_READ | PROPERTY_WRITE`, which are the
/// values 2 and 8 of `BluetoothGattCharacteristic::Property`.
const READ_WRITE_PROPERTIES: Properties = 2 | 8;
/// `kAllProperties`: `NUM_PROPERTY - 1`, all the bits below `NUM_PROPERTY`.
const ALL_PROPERTIES: Properties = NUM_PROPERTY - 1;
/// `kReadWritePermissions`: `PERMISSION_READ | PERMISSION_WRITE`.
const READ_WRITE_PERMISSIONS: Permissions = 1 | 2;
/// `kAllPermissions`: `NUM_PERMISSION - 1`, all the bits below `NUM_PERMISSION`.
const ALL_PERMISSIONS: Permissions = NUM_PERMISSION - 1;

/// The adapter of the base class. The fixture's device is never connected
/// through its base class, so these methods are not reached by the tests.
struct BaseAdapter;

impl BluetoothAdapterBase for BaseAdapter {
    fn notify_device_changed(&self, _device_address: &str) {}

    fn notify_device_battery_changed(&self, _device_address: &str, _battery_type: BatteryType) {}

    fn notify_device_is_blocked_by_policy_changed(&self, _device_address: &str, _blocked: bool) {}

    fn create_gatt_connection(&self, _device_address: &str) -> Rc<dyn GattConnectionBase> {
        Rc::new(BaseConnection)
    }

    fn get_string_f(&self, _message_id: &str, substitution: &str) -> Vec<u16> {
        substitution.encode_utf16().collect()
    }

    fn has_graphic_character(&self, _text: &str) -> bool {
        true
    }
}

struct BaseConnection;

impl GattConnectionBase for BaseConnection {
    fn invalidate_connection_reference(&self) {}
}

/// `NiceMockBluetoothGattService`: a service with a fixed identifier and UUID.
struct FakeServicePlatform {
    identifier: String,
    uuid: BluetoothUuid,
    primary: bool,
}

impl BluetoothGattService for FakeServicePlatform {
    fn get_identifier(&self) -> String {
        self.identifier.clone()
    }

    fn get_uuid(&self) -> BluetoothUuid {
        self.uuid.clone()
    }

    fn is_primary(&self) -> bool {
        self.primary
    }
}

impl BluetoothRemoteGattServicePlatform for FakeServicePlatform {
    /// The services of the fixture have no device link.
    fn get_device(&self) -> Option<Rc<dyn NotInSliceDevice>> {
        None
    }

    fn get_included_services(&self) -> Vec<BluetoothRemoteGattService> {
        Vec::new()
    }
}

/// `NiceMockBluetoothGattCharacteristic`. A read gives the stored value. The
/// fixture never writes or subscribes, so those report that they are not
/// supported.
struct FakeCharacteristicPlatform {
    identifier: String,
    uuid: BluetoothUuid,
    properties: Properties,
    permissions: Permissions,
    value: Vec<u8>,
}

impl BluetoothGattCharacteristic for FakeCharacteristicPlatform {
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
        self.permissions
    }
}

impl BluetoothRemoteGattCharacteristicPlatform for FakeCharacteristicPlatform {
    fn get_value(&self) -> Vec<u8> {
        self.value.clone()
    }

    fn get_service(&self) -> Option<BluetoothRemoteGattService> {
        None
    }

    fn read_remote_characteristic(&self, callback: ValueCallback) {
        callback(None, &self.value);
    }

    fn write_remote_characteristic(
        &self,
        _value: &[u8],
        _write_type: WriteType,
        callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
        callback();
    }

    fn deprecated_write_remote_characteristic(
        &self,
        _value: &[u8],
        callback: OnceClosure,
        _error_callback: ErrorCallback,
    ) {
        callback();
    }

    fn prepare_write_remote_characteristic(
        &self,
        _value: &[u8],
        _callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        error_callback(GattErrorCode::NotSupported);
    }

    fn subscribe_to_notifications(
        &self,
        _ccc_descriptor: DescriptorHandle,
        _notification_type: NotificationType,
        _callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        error_callback(GattErrorCode::NotSupported);
    }

    fn unsubscribe_from_notifications(
        &self,
        _ccc_descriptor: DescriptorHandle,
        _callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        error_callback(GattErrorCode::NotSupported);
    }
}

/// `NiceMockBluetoothDevice`. Its service discovery answers the values of
/// `discovery_script` in turn, then `discovery_default`, as the gmock
/// expectations of the C++ test do.
struct FakeDevice {
    base: DeviceBase,
    address: String,
    name: String,
    connected: Cell<bool>,
    discovery_script: RefCell<VecDeque<bool>>,
    discovery_default: bool,
    services: Vec<BluetoothRemoteGattService>,
}

impl FakeDevice {
    fn new(
        services: Vec<BluetoothRemoteGattService>,
        discovery_script: Vec<bool>,
        discovery_default: bool,
    ) -> Self {
        Self {
            base: DeviceBase::new(Rc::new(BaseAdapter), Rc::new(TestClock::default())),
            address: TEST_LE_DEVICE_ADDRESS.to_string(),
            name: TEST_LE_DEVICE_NAME.to_string(),
            connected: Cell::new(true),
            discovery_script: RefCell::new(discovery_script.into()),
            discovery_default,
            services,
        }
    }

    fn set_connected(&self, connected: bool) {
        self.connected.set(connected);
    }
}

impl BluetoothDevice for FakeDevice {
    fn base(&self) -> &DeviceBase {
        &self.base
    }

    fn get_bluetooth_class(&self) -> u32 {
        0
    }

    fn get_type(&self) -> BluetoothTransport {
        BluetoothTransport::Le
    }

    fn get_address(&self) -> String {
        self.address.clone()
    }

    fn get_address_type(&self) -> AddressType {
        AddressType::Public
    }

    fn get_vendor_id_source(&self) -> VendorIdSource {
        VendorIdSource::Unknown
    }

    fn get_vendor_id(&self) -> u16 {
        0
    }

    fn get_product_id(&self) -> u16 {
        0
    }

    fn get_device_id(&self) -> u16 {
        0
    }

    fn get_appearance(&self) -> u16 {
        0
    }

    fn get_name(&self) -> Option<String> {
        Some(self.name.clone())
    }

    fn is_paired(&self) -> bool {
        false
    }

    fn is_bonded(&self) -> bool {
        false
    }

    fn is_connected(&self) -> bool {
        false
    }

    fn is_gatt_connected(&self) -> bool {
        self.connected.get()
    }

    fn is_connectable(&self) -> bool {
        false
    }

    fn is_connecting(&self) -> bool {
        false
    }

    fn expecting_pin_code(&self) -> bool {
        false
    }

    fn expecting_passkey(&self) -> bool {
        false
    }

    fn expecting_confirmation(&self) -> bool {
        false
    }

    /// `GetConnectionInfo`: the fixture's device is never connected through the
    /// base class, so the callback is dropped.
    fn get_connection_info(&self, _callback: ConnectionInfoCallback) {}

    fn set_connection_latency(
        &self,
        _connection_latency: ConnectionLatency,
        _callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce()>,
    ) {
    }

    fn connect(
        &self,
        _pairing_delegate: Option<&dyn PairingDelegate>,
        _callback: Box<dyn FnOnce(Option<ConnectErrorCode>)>,
    ) {
    }

    fn connect_classic(
        &self,
        _pairing_delegate: Option<&dyn PairingDelegate>,
        _callback: Box<dyn FnOnce(Option<ConnectErrorCode>)>,
    ) {
    }

    fn set_pin_code(&self, _pincode: &str) {}

    fn set_passkey(&self, _passkey: u32) {}

    fn confirm_pairing(&self) {}

    fn reject_pairing(&self) {}

    fn cancel_pairing(&self) {}

    fn disconnect(&self, _callback: Box<dyn FnOnce()>, _error_callback: Box<dyn FnOnce()>) {}

    fn forget(&self, _callback: Box<dyn FnOnce()>, _error_callback: Box<dyn FnOnce()>) {}

    fn connect_to_service(
        &self,
        _uuid: &BluetoothUuid,
        _callback: Box<dyn FnOnce(Rc<dyn device_bluetooth_s1::bluetooth_socket::BluetoothSocket>)>,
        _error_callback: Box<dyn FnOnce(&str)>,
    ) {
    }

    fn connect_to_service_insecurely(
        &self,
        _uuid: &BluetoothUuid,
        _callback: Box<dyn FnOnce(Rc<dyn device_bluetooth_s1::bluetooth_socket::BluetoothSocket>)>,
        _error_callback: Box<dyn FnOnce(&str)>,
    ) {
    }

    fn disconnect_gatt(&self) {}

    fn create_gatt_connection_impl(&self, _service_uuid: Option<BluetoothUuid>) {}

    fn execute_write(
        &self,
        _callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce(GattErrorCode)>,
    ) {
    }

    fn abort_write(
        &self,
        _callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce(GattErrorCode)>,
    ) {
    }

    /// `IsGattServicesDiscoveryComplete()`, as the gmock expectations give it.
    fn is_gatt_services_discovery_complete(&self) -> bool {
        self.discovery_script
            .borrow_mut()
            .pop_front()
            .unwrap_or(self.discovery_default)
    }
}

impl RemoteGattDevice for FakeDevice {
    fn get_remote_gatt_service(&self, identifier: &str) -> Option<BluetoothRemoteGattService> {
        self.services
            .iter()
            .find(|service| service.get_identifier() == identifier)
            .cloned()
    }

    fn get_remote_gatt_services(&self) -> Vec<BluetoothRemoteGattService> {
        self.services.clone()
    }
}

/// The adapter of the fixture. It has one device, and it keeps its observers
/// weakly, as the adapter does.
struct FakeAdapter {
    device: Rc<FakeDevice>,
    observers: RefCell<Vec<Weak<dyn AdapterObserver>>>,
}

impl FakeAdapter {
    /// `GetObservers()`: the observers that are alive. The list is copied, so
    /// no borrow is held while an observer runs.
    fn observers(&self) -> Vec<Rc<dyn AdapterObserver>> {
        self.observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `SimulateGattServicesDiscovered()`.
    fn simulate_gatt_services_discovered(&self) {
        let device: Rc<dyn RemoteGattDevice> = self.device.clone();
        for observer in self.observers() {
            observer.gatt_services_discovered(device.as_ref());
        }
    }

    /// `SimulateDeviceChanged()`.
    fn simulate_device_changed(&self) {
        let device: Rc<dyn RemoteGattDevice> = self.device.clone();
        for observer in self.observers() {
            observer.device_changed(device.as_ref());
        }
    }
}

impl AdapterView for FakeAdapter {
    fn get_device(&self, address: &str) -> Option<Rc<dyn RemoteGattDevice>> {
        if address == self.device.address {
            let device: Rc<dyn RemoteGattDevice> = self.device.clone();
            Some(device)
        } else {
            None
        }
    }

    fn add_observer(&self, observer: Weak<dyn AdapterObserver>) {
        self.observers.borrow_mut().push(observer);
    }

    fn remove_observer(&self, observer: &Weak<dyn AdapterObserver>) {
        self.observers
            .borrow_mut()
            .retain(|known| !Weak::ptr_eq(known, observer));
    }
}

/// The services and characteristics of the fixture. Service 1 has two
/// characteristics, and service 2 has one with all the properties.
fn make_services() -> Vec<BluetoothRemoteGattService> {
    let service1 = BluetoothRemoteGattService::new(Rc::new(FakeServicePlatform {
        identifier: TEST_SERVICE_ID_0.to_string(),
        uuid: BluetoothUuid::new(TEST_SERVICE_UUID_0),
        primary: true,
    }));
    let characteristics1 = [
        (
            TEST_CHARACTERISTIC_ID_0,
            TEST_CHARACTERISTIC_UUID_0,
            READ_WRITE_PROPERTIES,
            READ_WRITE_PERMISSIONS,
        ),
        (
            TEST_CHARACTERISTIC_ID_1,
            TEST_CHARACTERISTIC_UUID_1,
            READ_WRITE_PROPERTIES,
            READ_WRITE_PERMISSIONS,
        ),
    ];
    for (id, uuid, properties, permissions) in characteristics1 {
        service1.add_characteristic(Some(make_characteristic(id, uuid, properties, permissions)));
    }

    let service2 = BluetoothRemoteGattService::new(Rc::new(FakeServicePlatform {
        identifier: TEST_SERVICE_ID_1.to_string(),
        uuid: BluetoothUuid::new(TEST_SERVICE_UUID_1),
        primary: true,
    }));
    service2.add_characteristic(Some(make_characteristic(
        TEST_CHARACTERISTIC_ID_2,
        TEST_CHARACTERISTIC_UUID_2,
        ALL_PROPERTIES,
        ALL_PERMISSIONS,
    )));

    vec![service1, service2]
}

fn make_characteristic(
    identifier: &str,
    uuid: &str,
    properties: Properties,
    permissions: Permissions,
) -> BluetoothRemoteGattCharacteristic {
    BluetoothRemoteGattCharacteristic::new(
        Rc::new(FakeCharacteristicPlatform {
            identifier: identifier.to_string(),
            uuid: BluetoothUuid::new(uuid),
            properties,
            permissions,
            value: Vec::new(),
        }),
        TaskQueue::default(),
    )
}

/// The fixture of `BluetoothInterfaceDeviceTest`.
struct Fixture {
    queue: TaskQueue,
    adapter: Rc<FakeAdapter>,
    device: Rc<FakeDevice>,
    proxy: Remote<dyn MojomDevice>,
    pipe_closed: Rc<Cell<bool>>,
}

impl Fixture {
    /// The constructor of the fixture: the device has the services of
    /// [`make_services`], and the Mojo pipe is served by `Device::create`.
    fn new(discovery_script: Vec<bool>, discovery_default: bool) -> Self {
        let device = Rc::new(FakeDevice::new(
            make_services(),
            discovery_script,
            discovery_default,
        ));
        let adapter = Rc::new(FakeAdapter {
            device: device.clone(),
            observers: RefCell::new(Vec::new()),
        });

        let queue = TaskQueue::default();
        let connection = BluetoothGattConnection::new(adapter.clone(), TEST_LE_DEVICE_ADDRESS);
        let (pending_remote, pending_receiver) = pipe::<dyn MojomDevice>(&queue);
        Device::create(adapter.clone(), connection, pending_receiver);

        let proxy = pending_remote.bind();
        let pipe_closed = Rc::new(Cell::new(false));
        let closed = pipe_closed.clone();
        proxy.set_disconnect_handler(move || closed.set(true));

        Self {
            queue,
            adapter,
            device,
            proxy,
            pipe_closed,
        }
    }

    /// `RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }
}

/// The replies of `GetServices`: the number of services in each reply.
type ServiceReplies = Rc<RefCell<Vec<usize>>>;

/// A `GetServices` call whose reply is recorded, as `CheckGetServicesCount`
/// records it.
fn request_services(fixture: &Fixture, replies: &ServiceReplies) {
    let replies = replies.clone();
    fixture.proxy.call(move |device| {
        device.get_services(Box::new(move |services: Vec<ServiceInfo>| {
            replies.borrow_mut().push(services.len());
        }))
    });
}

#[test]
fn get_services() {
    // `GetServices`: services are discovered, so the reply comes at once.
    let fixture = Fixture::new(Vec::new(), true);
    let replies = ServiceReplies::default();

    request_services(&fixture, &replies);
    fixture.run_until_idle();

    assert_eq!(*replies.borrow(), vec![2]);
}

#[test]
fn get_characteristics() {
    let fixture = Fixture::new(Vec::new(), true);
    let reply: Rc<RefCell<Option<Option<Vec<CharacteristicInfo>>>>> = Rc::default();

    let sink = reply.clone();
    fixture.proxy.call(move |device| {
        device.get_characteristics(
            TEST_SERVICE_ID_0.to_string(),
            Box::new(move |characteristics| *sink.borrow_mut() = Some(characteristics)),
        )
    });
    fixture.run_until_idle();

    let characteristics = reply
        .borrow_mut()
        .take()
        .flatten()
        .expect("a characteristic list was replied");
    assert_eq!(characteristics.len(), 2);
    let first = &characteristics[0];
    assert_eq!(first.id, TEST_CHARACTERISTIC_ID_0);
    assert_eq!(
        first.uuid,
        uuid_to_mojom(&BluetoothUuid::new(TEST_CHARACTERISTIC_UUID_0))
    );
    assert_eq!(first.properties, READ_WRITE_PROPERTIES);
    assert_eq!(first.permissions, READ_WRITE_PERMISSIONS);
}

#[test]
fn get_services_not_discovered() {
    // The first two calls find no services yet; the third and fourth find them.
    let fixture = Fixture::new(vec![false, false], true);
    let replies = ServiceReplies::default();

    // Two requests wait for the discovery.
    request_services(&fixture, &replies);
    request_services(&fixture, &replies);
    fixture.run_until_idle();
    assert!(replies.borrow().is_empty());

    // The discovery completes both of them. A second notice finds nothing
    // waiting.
    fixture.adapter.simulate_gatt_services_discovered();
    fixture.adapter.simulate_gatt_services_discovered();
    fixture.run_until_idle();
    assert_eq!(*replies.borrow(), vec![2, 2]);

    // Two requests run at once, since the services are discovered now.
    request_services(&fixture, &replies);
    request_services(&fixture, &replies);
    fixture.run_until_idle();
    assert_eq!(*replies.borrow(), vec![2, 2, 2, 2]);

    // No request waits any more.
    fixture.adapter.simulate_gatt_services_discovered();
    fixture.run_until_idle();
    assert_eq!(*replies.borrow(), vec![2, 2, 2, 2]);
}

#[test]
fn get_services_lost_connection_with_pending_requests() {
    let fixture = Fixture::new(vec![false, false], false);
    let replies = ServiceReplies::default();

    request_services(&fixture, &replies);
    request_services(&fixture, &replies);
    fixture.run_until_idle();
    assert!(replies.borrow().is_empty());

    // The connection is lost: the device closes the pipe, and the waiting
    // requests are dropped without a reply.
    fixture.device.set_connected(false);
    fixture.adapter.simulate_device_changed();
    fixture.run_until_idle();

    assert!(replies.borrow().is_empty());
    assert!(fixture.pipe_closed.get());
}

#[test]
fn get_services_forced_disconnection_with_pending_requests() {
    let fixture = Fixture::new(vec![false, false], false);
    let replies = ServiceReplies::default();

    request_services(&fixture, &replies);
    request_services(&fixture, &replies);
    fixture.run_until_idle();
    assert!(replies.borrow().is_empty());

    // The client disconnects: the device closes the pipe.
    fixture.proxy.call(|device| device.disconnect());
    fixture.run_until_idle();

    assert!(replies.borrow().is_empty());
    assert!(fixture.pipe_closed.get());
}

#[test]
fn get_characteristics_all_properties_and_permissions() {
    // `kAllProperties` and `kAllPermissions` of the C++ fixture: all the bits
    // below `NUM_PROPERTY` (1 << 14) and `NUM_PERMISSION` (1 << 6).
    let fixture = Fixture::new(Vec::new(), true);
    let reply: Rc<RefCell<Option<Option<Vec<CharacteristicInfo>>>>> = Rc::default();
    let sink = reply.clone();
    fixture.proxy.call(move |device| {
        device.get_characteristics(
            TEST_SERVICE_ID_1.to_string(),
            Box::new(move |characteristics| *sink.borrow_mut() = Some(characteristics)),
        )
    });
    fixture.run_until_idle();
    let characteristics = reply
        .borrow_mut()
        .take()
        .flatten()
        .expect("a characteristic list was replied");
    assert_eq!(characteristics.len(), 1);
    let only = &characteristics[0];
    assert_eq!(only.id, TEST_CHARACTERISTIC_ID_2);
    assert_eq!(only.properties, 0x3FFF);
    assert_eq!(only.permissions, 0x3F);
    assert_eq!(ALL_PROPERTIES, 0x3FFF);
    assert_eq!(ALL_PERMISSIONS, 0x3F);
}
