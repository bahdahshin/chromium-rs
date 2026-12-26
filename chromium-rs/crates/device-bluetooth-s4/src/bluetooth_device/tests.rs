// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the plain `TEST`s of `device/bluetooth/bluetooth_device_unittest.cc`.
//!
//! The C++ tests use gmock's `MockBluetoothDevice` and `MockBluetoothAdapter`.
//! Here [`FakeDevice`] and [`FakeAdapter`] stand in for them. The fake device
//! answers `is_gatt_connected` from a queue, and runs the action that the
//! test scripts for `create_gatt_connection_impl`. The fake adapter records
//! nothing, since the tests do not check the notifications.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TestClock};
use device_bluetooth_s1::bluetooth_address::{
    canonicalize_bluetooth_address, canonicalize_bluetooth_address_bytes, parse_bluetooth_address,
};
use device_bluetooth_s1::bluetooth_common::BluetoothTransport;
use device_bluetooth_s1::bluetooth_gatt_service::ErrorCallback as GattErrorCallback;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use super::{
    AddressType, BatteryType, BluetoothAdapter, BluetoothDevice, BluetoothGattConnection,
    ConnectCallback, ConnectErrorCode, ConnectToServiceCallback, ConnectToServiceErrorCallback,
    ConnectionInfo, ConnectionInfoCallback, ConnectionLatency, DeviceBase, ErrorCallback,
    GattConnectionCallback, ManufacturerDataMap, PairingDelegate, ServiceDataMap, UuidList,
    UuidSet, VendorIdSource,
};

/// What `create_gatt_connection_impl` does in the fake device, as the test
/// scripts it with `EXPECT_CALL(...).WillOnce(...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImplBehavior {
    /// `device.DidDisconnectGatt()`.
    DidDisconnectGatt,
    /// `device.DidConnectGatt(ERROR_FAILED)`.
    DidConnectFailed,
}

/// A device for the GATT tests. It is a `MockBluetoothDevice` with the methods
/// that the tests use.
struct FakeDevice {
    base: DeviceBase,
    address: String,
    /// The answers of `is_gatt_connected`, in order. Once they run out the
    /// answer is `false`.
    gatt_connected_answers: RefCell<VecDeque<bool>>,
    impl_behavior: Cell<Option<ImplBehavior>>,
    /// The `service_uuid` that `create_gatt_connection_impl` was called with.
    impl_calls: RefCell<Vec<Option<BluetoothUuid>>>,
    /// The name that the device was created with, `None` when it has none.
    name: RefCell<Option<String>>,
    /// The transport that the device reports.
    transport: Cell<BluetoothTransport>,
    /// The advertised service UUIDs, as the BlueZ property keeps them.
    advertised_uuids: RefCell<UuidList>,
}

impl FakeDevice {
    fn new(
        adapter: Rc<dyn BluetoothAdapter>,
        address: &str,
        gatt_connected_answers: &[bool],
    ) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        Self {
            base: DeviceBase::new(adapter, clock),
            address: address.to_owned(),
            gatt_connected_answers: RefCell::new(gatt_connected_answers.iter().copied().collect()),
            impl_behavior: Cell::new(None),
            impl_calls: RefCell::new(Vec::new()),
            name: RefCell::new(None),
            transport: Cell::new(BluetoothTransport::Le),
            advertised_uuids: RefCell::new(Vec::new()),
        }
    }
}

impl BluetoothDevice for FakeDevice {
    fn base(&self) -> &DeviceBase {
        &self.base
    }
    fn get_bluetooth_class(&self) -> u32 {
        // The unspecified device class that the fake BlueZ device reports.
        0x1F00
    }
    fn get_type(&self) -> BluetoothTransport {
        self.transport.get()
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
        self.name.borrow().clone()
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
        self.gatt_connected_answers
            .borrow_mut()
            .pop_front()
            .unwrap_or(false)
    }
    fn is_connectable(&self) -> bool {
        true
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
    fn get_connection_info(&self, callback: ConnectionInfoCallback) {
        callback(ConnectionInfo::default());
    }
    fn set_connection_latency(&self, _: ConnectionLatency, _: ErrorCallback, _: ErrorCallback) {
        unreachable!("not used by the GATT tests");
    }
    fn connect(&self, _: Option<&dyn PairingDelegate>, _: ConnectCallback) {
        unreachable!("not used by the GATT tests");
    }
    fn connect_classic(&self, _: Option<&dyn PairingDelegate>, _: ConnectCallback) {
        unreachable!("not used by the GATT tests");
    }
    fn set_pin_code(&self, _: &str) {
        unreachable!("not used by the GATT tests");
    }
    fn set_passkey(&self, _: u32) {
        unreachable!("not used by the GATT tests");
    }
    fn confirm_pairing(&self) {
        unreachable!("not used by the GATT tests");
    }
    fn reject_pairing(&self) {
        unreachable!("not used by the GATT tests");
    }
    fn cancel_pairing(&self) {
        unreachable!("not used by the GATT tests");
    }
    fn disconnect(&self, _: ErrorCallback, _: ErrorCallback) {
        unreachable!("not used by the GATT tests");
    }
    fn forget(&self, _: ErrorCallback, _: ErrorCallback) {
        unreachable!("not used by the GATT tests");
    }
    fn connect_to_service(
        &self,
        _: &BluetoothUuid,
        _: ConnectToServiceCallback,
        _: ConnectToServiceErrorCallback,
    ) {
        unreachable!("not used by the GATT tests");
    }
    fn connect_to_service_insecurely(
        &self,
        _: &BluetoothUuid,
        _: ConnectToServiceCallback,
        _: ConnectToServiceErrorCallback,
    ) {
        unreachable!("not used by the GATT tests");
    }
    fn disconnect_gatt(&self) {
        // The mock's `DisconnectGatt` is not expected by the GATT tests.
    }
    fn create_gatt_connection_impl(&self, service_uuid: Option<BluetoothUuid>) {
        self.impl_calls.borrow_mut().push(service_uuid);
        match self.impl_behavior.get() {
            Some(ImplBehavior::DidDisconnectGatt) => self.did_disconnect_gatt(),
            Some(ImplBehavior::DidConnectFailed) => {
                self.did_connect_gatt(Some(ConnectErrorCode::Failed))
            }
            None => {}
        }
    }
    fn execute_write(&self, _: ErrorCallback, _: GattErrorCallback) {
        unreachable!("not used by the GATT tests");
    }
    fn abort_write(&self, _: ErrorCallback, _: GattErrorCallback) {
        unreachable!("not used by the GATT tests");
    }
}

/// The adapter of the fake device. It makes plain connection objects.
struct FakeAdapter;

impl BluetoothAdapter for FakeAdapter {
    fn notify_device_changed(&self, _device_address: &str) {}
    fn notify_device_battery_changed(&self, _device_address: &str, _battery_type: BatteryType) {}
    fn notify_device_is_blocked_by_policy_changed(&self, _device_address: &str, _blocked: bool) {}
    fn create_gatt_connection(&self, _device_address: &str) -> Rc<dyn BluetoothGattConnection> {
        Rc::new(FakeConnection)
    }
    fn get_string_f(&self, message_id: &str, substitution: &str) -> Vec<u16> {
        // The English text of `IDS_BLUETOOTH_DEVICE_UNKNOWN`, which the
        // unit test expects. The resource file is not in the tree.
        let text = match message_id {
            "IDS_BLUETOOTH_DEVICE_UNKNOWN" => {
                format!("Unknown or Unsupported Device ({substitution})")
            }
            _ => format!("{message_id}:{substitution}"),
        };
        text.encode_utf16().collect()
    }
    fn has_graphic_character(&self, _text: &str) -> bool {
        // The GATT tests do not reach the display name.
        true
    }
}

/// A GATT connection of the fake adapter.
struct FakeConnection;

impl BluetoothGattConnection for FakeConnection {
    fn invalidate_connection_reference(&self) {}
}

/// `CanonicalizeAddressFormat_AcceptsAllValidFormats`.
#[test]
fn canonicalize_address_format_accepts_all_valid_formats() {
    let valid_formats = [
        "1A:2B:3C:4D:5E:6F",
        "1a:2B:3c:4D:5e:6F",
        "1a:2b:3c:4d:5e:6f",
        "1A-2B-3C-4D-5E-6F",
        "1a-2B-3c-4D-5e-6F",
        "1a-2b-3c-4d-5e-6f",
        "1A2B3C4D5E6F",
        "1a2B3c4D5e6F",
        "1a2b3c4d5e6f",
    ];
    for input in valid_formats {
        assert_eq!(
            canonicalize_bluetooth_address(input),
            "1A:2B:3C:4D:5E:6F",
            "input {input}"
        );
        let mut parsed = [0u8; 6];
        assert!(
            parse_bluetooth_address(input.as_bytes(), &mut parsed),
            "input {input}"
        );
        assert_eq!(
            parsed,
            [0x1a, 0x2b, 0x3c, 0x4d, 0x5e, 0x6f],
            "input {input}"
        );
    }
}

/// `CanonicalizeAddressFormat_AcceptsAllValidFormatsBytes`.
#[test]
fn canonicalize_address_format_accepts_all_valid_formats_bytes() {
    let valid_bytes: [u8; 6] = [12, 14, 76, 200, 5, 8];
    assert_eq!(
        canonicalize_bluetooth_address_bytes(&valid_bytes),
        "0C:0E:4C:C8:05:08"
    );
}

/// `CanonicalizeAddressFormat_RejectsInvalidFormats`.
#[test]
fn canonicalize_address_format_rejects_invalid_formats() {
    let invalid_formats = [
        "",
        "1A:2B:3C:4D:5E",
        "1A:2B:3C:4D:5E:6F:70",
        "1A:2B:3C:4D:5E6F",
        "1A:2B-3C:4D-5E:6F",
        "1A:2B:3C:4D:5E:6X",
        "1:A2:B3:C4:D5:E6F",
        "1A|2B|3C|4D|5E|6F",
    ];
    for input in invalid_formats {
        assert_eq!(canonicalize_bluetooth_address(input), "", "input {input:?}");
        let mut parsed = [0u8; 6];
        assert!(
            !parse_bluetooth_address(input.as_bytes(), &mut parsed),
            "input {input:?}"
        );
    }
}

/// Records what a GATT connection request answered.
type Answers = Rc<RefCell<Vec<(bool, Option<ConnectErrorCode>)>>>;

fn record(answers: &Answers) -> GattConnectionCallback {
    let answers = Rc::clone(answers);
    Box::new(move |connection, error_code| {
        answers
            .borrow_mut()
            .push((connection.is_some(), error_code));
    })
}

/// `GattDisconnectionFailsPendingConnection`.
#[test]
fn gatt_disconnection_fails_pending_connection() {
    const TEST_DEVICE_ADDRESS: &str = "00:11:22:33:44:55";
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    let device = FakeDevice::new(adapter, TEST_DEVICE_ADDRESS, &[]);
    device
        .impl_behavior
        .set(Some(ImplBehavior::DidDisconnectGatt));

    let answers: Answers = Rc::default();
    device.create_gatt_connection(record(&answers), None);

    // The connection failed, with no connection and ERROR_FAILED.
    assert_eq!(
        *answers.borrow(),
        vec![(false, Some(ConnectErrorCode::Failed))]
    );
    assert_eq!(device.impl_calls.borrow().as_slice(), &[None]);
}

/// `GattConnectionErrorReentrancy`: the callback of a failed connection starts
/// a new connection, which succeeds.
#[test]
fn gatt_connection_error_reentrancy() {
    const TEST_DEVICE_ADDRESS: &str = "00:11:22:33:44:55";
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    // The first request finds the device not connected, the second one
    // connected.
    let device = Rc::new(FakeDevice::new(
        adapter,
        TEST_DEVICE_ADDRESS,
        &[false, true],
    ));
    device
        .impl_behavior
        .set(Some(ImplBehavior::DidConnectFailed));

    let second_answers: Answers = Rc::default();
    let weak: Weak<FakeDevice> = Rc::downgrade(&device);
    let nested_answers = Rc::clone(&second_answers);
    device.create_gatt_connection(
        Box::new(move |connection, error_code| {
            assert!(connection.is_none());
            assert_eq!(error_code, Some(ConnectErrorCode::Failed));
            let device = weak.upgrade().expect("the device is alive");
            device.create_gatt_connection(record(&nested_answers), None);
        }),
        None,
    );

    assert_eq!(*second_answers.borrow(), vec![(true, None)]);
    assert_eq!(device.impl_calls.borrow().len(), 1);
}

/// `BluetoothTestBase::kTestDeviceName`.
const TEST_DEVICE_NAME: &str = "FakeBluetoothDevice";
/// `BluetoothTestBase::kTestDeviceAddress1`.
const TEST_DEVICE_ADDRESS_1: &str = "01:00:00:90:1E:BE";
/// `BluetoothTestBase::kTestDeviceAddress2`.
const TEST_DEVICE_ADDRESS_2: &str = "02:00:00:8B:74:63";
/// `BluetoothTestBase::kTestDeviceAddress3`.
const TEST_DEVICE_ADDRESS_3: &str = "03:00:00:17:C0:57";
/// `BluetoothTestBase::kTestUUIDGenericAccess`.
const TEST_UUID_GENERIC_ACCESS: &str = "00001800-0000-1000-8000-00805f9b34fb";
/// `BluetoothTestBase::kTestUUIDGenericAttribute`.
const TEST_UUID_GENERIC_ATTRIBUTE: &str = "00001801-0000-1000-8000-00805f9b34fb";
/// `BluetoothTestBase::kTestUUIDImmediateAlert`.
const TEST_UUID_IMMEDIATE_ALERT: &str = "00001802-0000-1000-8000-00805f9b34fb";
/// `BluetoothTestBase::kTestUUIDLinkLoss`.
const TEST_UUID_LINK_LOSS: &str = "00001803-0000-1000-8000-00805f9b34fb";
/// `BluetoothTestBase::kTestUUIDHeartRate`.
const TEST_UUID_HEART_RATE: &str = "0000180d-0000-1000-8000-00805f9b34fb";
/// `BluetoothTestBase::kTestManufacturerId`.
const TEST_MANUFACTURER_ID: u16 = 0x00E0;

/// The advertisement that one simulated device sends. These are the fields of
/// `BluetoothTestBase::GetLowEnergyDeviceData` that the tests below use. The
/// flags, RSSI and transmit power are not kept, since the BlueZ device does not
/// report the flags, and the tests do not check the others.
struct AdvertisementCase {
    /// `None` when the device sends no name.
    name: Option<&'static str>,
    address: &'static str,
    transport: BluetoothTransport,
    advertised_uuids: Vec<&'static str>,
    service_data: Vec<(&'static str, Vec<u8>)>,
    manufacturer_data: Vec<(u16, Vec<u8>)>,
}

impl AdvertisementCase {
    /// A low energy device with no data, the default of the C++ struct.
    fn new(name: Option<&'static str>, address: &'static str) -> Self {
        Self {
            name,
            address,
            transport: BluetoothTransport::Le,
            advertised_uuids: Vec::new(),
            service_data: Vec::new(),
            manufacturer_data: Vec::new(),
        }
    }
}

/// `BluetoothTestBase::GetLowEnergyDeviceData` for the ordinals of the tests.
fn low_energy_device_case(ordinal: u8) -> AdvertisementCase {
    match ordinal {
        1 => AdvertisementCase {
            advertised_uuids: vec![TEST_UUID_GENERIC_ACCESS, TEST_UUID_GENERIC_ATTRIBUTE],
            service_data: vec![(TEST_UUID_HEART_RATE, vec![1])],
            manufacturer_data: vec![(TEST_MANUFACTURER_ID, vec![1, 2, 3, 4])],
            ..AdvertisementCase::new(Some(TEST_DEVICE_NAME), TEST_DEVICE_ADDRESS_1)
        },
        2 => AdvertisementCase {
            advertised_uuids: vec![TEST_UUID_IMMEDIATE_ALERT, TEST_UUID_LINK_LOSS],
            service_data: vec![
                (TEST_UUID_HEART_RATE, Vec::new()),
                (TEST_UUID_IMMEDIATE_ALERT, vec![0, 2]),
            ],
            manufacturer_data: vec![(TEST_MANUFACTURER_ID, Vec::new())],
            ..AdvertisementCase::new(Some(TEST_DEVICE_NAME), TEST_DEVICE_ADDRESS_1)
        },
        3 => AdvertisementCase::new(Some(""), TEST_DEVICE_ADDRESS_1),
        4 => AdvertisementCase::new(Some(""), TEST_DEVICE_ADDRESS_2),
        5 => AdvertisementCase::new(None, TEST_DEVICE_ADDRESS_1),
        6 => AdvertisementCase {
            transport: BluetoothTransport::Dual,
            ..AdvertisementCase::new(Some(TEST_DEVICE_NAME), TEST_DEVICE_ADDRESS_2)
        },
        _ => unreachable!("the tests use only the ordinals above"),
    }
}

/// The message of `BluetoothTestBase::SimulateLowEnergyDevice`: the device with
/// the address of `case` is created on the first call, and later calls with the
/// same address only update its advertisement. The data is merged as the
/// `FakeBluetoothDeviceClient` merges it: the new values win, and the values
/// that the new advertisement does not send are kept, as BlueZ caches them.
fn simulate_device(
    adapter: &Rc<dyn BluetoothAdapter>,
    devices: &mut Vec<Rc<FakeDevice>>,
    case: AdvertisementCase,
) -> Rc<FakeDevice> {
    if let Some(device) = devices.iter().find(|device| device.address == case.address) {
        let device = Rc::clone(device);
        device.merge_advertisement(&case);
        return device;
    }
    let device = Rc::new(FakeDevice::new(Rc::clone(adapter), case.address, &[]));
    *device.name.borrow_mut() = case.name.map(str::to_owned);
    device.transport.set(case.transport);
    device.merge_advertisement(&case);
    devices.push(Rc::clone(&device));
    device
}

impl FakeDevice {
    /// Merges an advertisement into the device, as the fake BlueZ device does.
    fn merge_advertisement(&self, case: &AdvertisementCase) {
        // The cached UUIDs come first, then the new ones: the C++ code inserts
        // the cached list at the front of the new one.
        let mut uuids: UuidList = self.advertised_uuids.borrow().clone();
        uuids.extend(case.advertised_uuids.iter().map(BluetoothUuid::new));
        *self.advertised_uuids.borrow_mut() = uuids.clone();

        let mut service_data: ServiceDataMap = case
            .service_data
            .iter()
            .map(|(uuid, data)| (BluetoothUuid::new(uuid), data.clone()))
            .collect();
        for (uuid, data) in self.get_service_data() {
            service_data.entry(uuid).or_insert(data);
        }

        let mut manufacturer_data: ManufacturerDataMap =
            case.manufacturer_data.iter().cloned().collect();
        for (id, data) in self.get_manufacturer_data() {
            manufacturer_data.entry(id).or_insert(data);
        }

        // BlueZ does not report the advertising flags, so they are not passed.
        self.update_advertisement_data(0, None, uuids, None, service_data, manufacturer_data);
    }
}

/// `BluetoothTestBase::SimulateLowEnergyDevice`.
fn simulate_low_energy_device(
    adapter: &Rc<dyn BluetoothAdapter>,
    devices: &mut Vec<Rc<FakeDevice>>,
    ordinal: u8,
) -> Rc<FakeDevice> {
    simulate_device(adapter, devices, low_energy_device_case(ordinal))
}

/// `BluetoothTestBase::SimulateClassicDevice`.
fn simulate_classic_device(
    adapter: &Rc<dyn BluetoothAdapter>,
    devices: &mut Vec<Rc<FakeDevice>>,
) -> Rc<FakeDevice> {
    let case = AdvertisementCase {
        transport: BluetoothTransport::Classic,
        ..AdvertisementCase::new(Some(TEST_DEVICE_NAME), TEST_DEVICE_ADDRESS_3)
    };
    simulate_device(adapter, devices, case)
}

/// The UTF-16 form of a display name, as `base::UTF8ToUTF16` gives it.
fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `BluetoothDeviceTest.LowEnergyDeviceProperties`, on Linux. The test runs
/// the BlueZ adapter, which is not in this crate. The fake device reports the
/// same values, as the fake adapter and device of this module.
#[test]
fn low_energy_device_properties() {
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    let mut devices = Vec::new();
    let device = simulate_low_energy_device(&adapter, &mut devices, 1);
    assert_eq!(device.get_bluetooth_class(), 0x1F00);
    assert_eq!(device.get_address(), TEST_DEVICE_ADDRESS_1);
    assert_eq!(device.get_vendor_id_source(), VendorIdSource::Unknown);
    assert_eq!(device.get_vendor_id(), 0);
    assert_eq!(device.get_product_id(), 0);
    assert_eq!(device.get_device_id(), 0);
    assert_eq!(device.get_name_for_display(), utf16(TEST_DEVICE_NAME));
    assert!(!device.is_paired());
    let uuids = device.get_uuids();
    assert!(uuids.contains(&BluetoothUuid::new(TEST_UUID_GENERIC_ACCESS)));
    assert!(uuids.contains(&BluetoothUuid::new(TEST_UUID_GENERIC_ATTRIBUTE)));
}

/// `BluetoothDeviceTest.LowEnergyDeviceNoUUIDs`: a device with no advertised
/// service UUIDs.
#[test]
fn low_energy_device_no_uuids() {
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    let mut devices = Vec::new();
    let device = simulate_low_energy_device(&adapter, &mut devices, 3);
    assert!(device.get_uuids().is_empty());
}

/// `BluetoothDeviceTest.GetServiceDataUUIDs_GetServiceDataForUUID`, for the
/// Linux and ChromeOS branches. The service data that BlueZ caches is kept when
/// a later advertisement sends none.
#[test]
fn get_service_data_uuids_get_service_data_for_uuid() {
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    let mut devices = Vec::new();

    // An advertisement with empty service data.
    let device1 = simulate_low_energy_device(&adapter, &mut devices, 4);
    assert_eq!(device1.get_advertising_data_flags(), None);
    assert!(device1.get_service_data().is_empty());
    assert!(device1.get_service_data_uuids().is_empty());
    assert!(device1.get_manufacturer_data().is_empty());

    // An advertisement with service data.
    let device2 = simulate_low_energy_device(&adapter, &mut devices, 1);
    let heart_rate = BluetoothUuid::new(TEST_UUID_HEART_RATE);
    assert_eq!(
        device2.get_service_data(),
        ServiceDataMap::from([(heart_rate.clone(), vec![1])])
    );
    assert_eq!(
        device2.get_service_data_uuids(),
        UuidSet::from([heart_rate.clone()])
    );
    assert_eq!(
        device2.get_service_data_for_uuid(&heart_rate),
        Some(vec![1])
    );
    assert_eq!(
        device2.get_manufacturer_data_for_id(TEST_MANUFACTURER_ID),
        Some(vec![1, 2, 3, 4])
    );

    // An advertisement with no flags and no service and manufacturer data. On
    // Linux, BlueZ keeps the service data of the earlier advertisement.
    simulate_low_energy_device(&adapter, &mut devices, 3);
    assert_eq!(
        device2.get_service_data(),
        ServiceDataMap::from([(heart_rate.clone(), vec![1])])
    );
    assert_eq!(
        device2.get_service_data_uuids(),
        UuidSet::from([heart_rate.clone()])
    );
    assert_eq!(
        device2.get_service_data_for_uuid(&heart_rate),
        Some(vec![1])
    );

    // An advertisement with new service data and empty manufacturer data.
    simulate_low_energy_device(&adapter, &mut devices, 2);
    let immediate_alert = BluetoothUuid::new(TEST_UUID_IMMEDIATE_ALERT);
    assert_eq!(
        device2.get_service_data(),
        ServiceDataMap::from([
            (heart_rate.clone(), Vec::new()),
            (immediate_alert.clone(), vec![0, 2]),
        ])
    );
    assert_eq!(
        device2.get_service_data_uuids(),
        UuidSet::from([heart_rate.clone(), immediate_alert.clone()])
    );
    assert_eq!(
        device2.get_service_data_for_uuid(&heart_rate),
        Some(Vec::new())
    );
    assert_eq!(
        device2.get_manufacturer_data_for_id(TEST_MANUFACTURER_ID),
        Some(Vec::new())
    );
    assert_eq!(
        device2.get_service_data_for_uuid(&immediate_alert),
        Some(vec![0, 2])
    );
}

/// `BluetoothDeviceTest.GetName_NullName`: a device with no name. Its display
/// name is the address, with the unknown device type.
#[test]
fn get_name_null_name() {
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    let mut devices = Vec::new();
    let device = simulate_low_energy_device(&adapter, &mut devices, 5);
    assert_eq!(device.get_name(), None);
    assert_eq!(
        device.get_name_for_display(),
        utf16("Unknown or Unsupported Device (01:00:00:90:1E:BE)")
    );
}

/// `BluetoothDeviceTest.GetDeviceTransportType`, for the Linux, ChromeOS and
/// Android branches.
#[test]
fn get_device_transport_type() {
    let adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter);
    let mut devices = Vec::new();
    let device = simulate_low_energy_device(&adapter, &mut devices, 1);
    assert_eq!(device.get_type(), BluetoothTransport::Le);

    let device2 = simulate_low_energy_device(&adapter, &mut devices, 6);
    assert_eq!(device2.get_type(), BluetoothTransport::Dual);

    let device3 = simulate_classic_device(&adapter, &mut devices);
    assert_eq!(device3.get_type(), BluetoothTransport::Classic);
}
