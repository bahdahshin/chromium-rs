// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_device.h` and `.cc`: the platform-independent
//! `BluetoothDevice`.
//!
//! The C++ class is a base class with pure virtual methods and state. Here the
//! state is [`DeviceBase`], and the class is the trait [`BluetoothDevice`]. The
//! C++ non-virtual methods and the virtual methods with a base implementation
//! are default methods of the trait.
//!
//! Every method takes `&self`. The callbacks of the class run inside the
//! device, and a callback may call the device again (see
//! `GattConnectionErrorReentrancy`). So the state is in `RefCell`s, and no
//! borrow of it is held while a callback, a virtual method or the adapter runs.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, Time, TimeDelta};
use device_bluetooth_1::devices::DEVICE_TIMEOUT;
use device_bluetooth_s1::bluetooth_common::{BluetoothDeviceType, BluetoothTransport};
use device_bluetooth_s1::bluetooth_gatt_service::{
    BluetoothGattService, ErrorCallback as GattErrorCallback,
};
use device_bluetooth_s1::bluetooth_socket::BluetoothSocket;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `BluetoothDevice::kUnknownPower`.
pub const UNKNOWN_POWER: i32 = 127;

/// `BluetoothDevice::kAppearanceNotPresent`.
pub const APPEARANCE_NOT_PRESENT: u16 = 0xffc0;

/// `BluetoothDevice::IsChromeOS` branches. This port follows the ChromeOS
/// build of `bluetooth_device.cc`. A build for Linux alone differs only where
/// a `IS_CHROMEOS` check reads this constant.
pub const IS_CHROMEOS: bool = true;

/// `BluetoothDevice::VendorIDSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VendorIdSource {
    #[default]
    Unknown,
    Bluetooth,
    Usb,
}

/// `VENDOR_ID_MAX_VALUE`.
pub const VENDOR_ID_MAX_VALUE: VendorIdSource = VendorIdSource::Usb;

/// `BluetoothDevice::AddressType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AddressType {
    #[default]
    Unknown,
    Public,
    Random,
}

/// `BluetoothDevice::ConnectionLatency`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionLatency {
    Low,
    Medium,
    High,
}

/// `BluetoothDevice::ConnectErrorCode`. The discriminants are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ConnectErrorCode {
    AuthCanceled = 0,
    AuthFailed = 1,
    AuthRejected = 2,
    AuthTimeout = 3,
    Failed = 4,
    InProgress = 5,
    Unknown = 6,
    UnsupportedDevice = 7,
    DeviceNotReady = 8,
    AlreadyConnected = 9,
    DeviceAlreadyExists = 10,
    DeviceUnconnected = 11,
    DoesNotExist = 12,
    InvalidArgs = 13,
    NonAuthTimeout = 14,
    NoMemory = 15,
    JniEnvironment = 16,
    JniThreadAttach = 17,
    Wakelock = 18,
    UnexpectedState = 19,
    Socket = 20,
}

/// `NUM_CONNECT_ERROR_CODES`.
pub const NUM_CONNECT_ERROR_CODES: i32 = 21;

/// `BluetoothDevice::BatteryType`. The order is the C++ order, which is the
/// order of the battery map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BatteryType {
    #[default]
    Default,
    LeftBudTrueWireless,
    RightBudTrueWireless,
    CaseTrueWireless,
}

/// `BluetoothDevice::BatteryInfo::ChargeState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChargeState {
    #[default]
    Unknown,
    Charging,
    Discharging,
}

/// `BluetoothDevice::BatteryInfo`. The C++ member `type` is `battery_type`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryInfo {
    pub battery_type: BatteryType,
    pub percentage: Option<u8>,
    pub charge_state: ChargeState,
}

impl BatteryInfo {
    /// `BatteryInfo()`: the default battery, with no percentage.
    pub fn new() -> Self {
        Self::with_percentage(BatteryType::Default, None)
    }

    /// `BatteryInfo(type, percentage)`. The charge state is unknown.
    pub fn with_percentage(battery_type: BatteryType, percentage: Option<u8>) -> Self {
        Self::with_charge_state(battery_type, percentage, ChargeState::Unknown)
    }

    /// `BatteryInfo(type, percentage, charge_state)`.
    pub fn with_charge_state(
        battery_type: BatteryType,
        percentage: Option<u8>,
        charge_state: ChargeState,
    ) -> Self {
        Self {
            battery_type,
            percentage,
            charge_state,
        }
    }
}

impl Default for BatteryInfo {
    fn default() -> Self {
        Self::new()
    }
}

/// `BluetoothDevice::ConnectionInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub rssi: i32,
    pub transmit_power: i32,
    pub max_transmit_power: i32,
}

impl ConnectionInfo {
    pub const fn new(rssi: i32, transmit_power: i32, max_transmit_power: i32) -> Self {
        Self {
            rssi,
            transmit_power,
            max_transmit_power,
        }
    }
}

impl Default for ConnectionInfo {
    /// Every value is `kUnknownPower`.
    fn default() -> Self {
        Self::new(UNKNOWN_POWER, UNKNOWN_POWER, UNKNOWN_POWER)
    }
}

/// `BluetoothDevice::UUIDList`.
pub type UuidList = Vec<BluetoothUuid>;

/// `BluetoothDevice::UUIDSet`. `base::flat_set` keeps its items sorted.
pub type UuidSet = BTreeSet<BluetoothUuid>;

/// `BluetoothDevice::ServiceDataMap`. The C++ map is unordered, so its order
/// is not part of the behaviour.
pub type ServiceDataMap = BTreeMap<BluetoothUuid, Vec<u8>>;

/// `BluetoothDevice::ManufacturerId`.
pub type ManufacturerId = u16;

/// `BluetoothDevice::ManufacturerData`.
pub type ManufacturerData = Vec<u8>;

/// `BluetoothDevice::ManufacturerDataMap`.
pub type ManufacturerDataMap = BTreeMap<ManufacturerId, ManufacturerData>;

/// `BluetoothDevice::ManufacturerIDSet`.
pub type ManufacturerIdSet = BTreeSet<ManufacturerId>;

/// `BluetoothDevice::GattServiceMap`. The services are shared with the caller,
/// which takes them out as `Rc` clones, not as raw pointers.
pub type GattServiceMap = BTreeMap<String, Rc<dyn BluetoothGattService>>;

/// `BluetoothDevice::ErrorCallback` (`base::OnceClosure`).
pub type ErrorCallback = Box<dyn FnOnce()>;

/// `BluetoothDevice::ConnectCallback`.
pub type ConnectCallback = Box<dyn FnOnce(Option<ConnectErrorCode>)>;

/// `BluetoothDevice::ConnectionInfoCallback`.
pub type ConnectionInfoCallback = Box<dyn FnOnce(ConnectionInfo)>;

/// `BluetoothDevice::ConnectToServiceCallback`.
pub type ConnectToServiceCallback = Box<dyn FnOnce(Rc<dyn BluetoothSocket>)>;

/// `BluetoothDevice::ConnectToServiceErrorCallback`.
pub type ConnectToServiceErrorCallback = Box<dyn FnOnce(&str)>;

/// `BluetoothDevice::GattConnectionCallback`. The `unique_ptr` of the C++
/// connection is an `Rc`, because the device keeps a reference to it.
pub type GattConnectionCallback =
    Box<dyn FnOnce(Option<Rc<dyn BluetoothGattConnection>>, Option<ConnectErrorCode>)>;

/// `BluetoothDevice::PairingDelegate`.
pub trait PairingDelegate {
    /// `RequestPinCode(device)`.
    fn request_pin_code(&self, device: &dyn BluetoothDevice);
    /// `RequestPasskey(device)`.
    fn request_passkey(&self, device: &dyn BluetoothDevice);
    /// `DisplayPinCode(device, pincode)`.
    fn display_pin_code(&self, device: &dyn BluetoothDevice, pincode: &str);
    /// `DisplayPasskey(device, passkey)`.
    fn display_passkey(&self, device: &dyn BluetoothDevice, passkey: u32);
    /// `KeysEntered(device, entered)`.
    fn keys_entered(&self, device: &dyn BluetoothDevice, entered: u32);
    /// `ConfirmPasskey(device, passkey)`.
    fn confirm_passkey(&self, device: &dyn BluetoothDevice, passkey: u32);
    /// `AuthorizePairing(device)`.
    fn authorize_pairing(&self, device: &dyn BluetoothDevice);
}

/// The part of `BluetoothAdapter` and of the other classes that a device calls.
/// The adapter is not ported in this crate, so the calls are a trait.
///
/// The C++ notifications take the device pointer. Here the device is given by
/// its address, which the adapter uses to find it.
pub trait BluetoothAdapter {
    /// `NotifyDeviceChanged(device)`.
    fn notify_device_changed(&self, device_address: &str);
    /// `NotifyDeviceBatteryChanged(device, type)`.
    fn notify_device_battery_changed(&self, device_address: &str, battery_type: BatteryType);
    /// `NotifyDeviceIsBlockedByPolicyChanged(device, blocked)`.
    fn notify_device_is_blocked_by_policy_changed(&self, device_address: &str, blocked: bool);
    /// The constructor `BluetoothGattConnection(adapter, address)`. The class
    /// is not ported in this crate.
    fn create_gatt_connection(&self, device_address: &str) -> Rc<dyn BluetoothGattConnection>;
    /// `l10n_util::GetStringFUTF16(message_id, substitution)`. The message
    /// ids are the C++ `IDS_` names; the strings come from the grd file, which
    /// is not in the tree.
    fn get_string_f(&self, message_id: &str, substitution: &str) -> Vec<u16>;
    /// `device::HasGraphicCharacter`, declared in
    /// `device/base/public/cpp/string_util.h`, which no crate ports.
    fn has_graphic_character(&self, text: &str) -> bool;
}

/// `device::BluetoothGattConnection`, as far as the device uses it.
pub trait BluetoothGattConnection {
    /// `InvalidateConnectionReference()`.
    fn invalidate_connection_reference(&self);
}

/// `BluetoothDevice::DeviceUUIDs`: the advertised and service UUIDs, and their
/// union, which is the set of device UUIDs.
#[derive(Clone, Debug, Default)]
pub struct DeviceUuids {
    advertised_uuids: UuidSet,
    service_uuids: UuidSet,
    device_uuids: UuidSet,
}

impl DeviceUuids {
    /// `ReplaceAdvertisedUUIDs(new_advertised_uuids)`.
    pub fn replace_advertised_uuids(&mut self, new_advertised_uuids: UuidList) {
        self.advertised_uuids.clear();
        self.advertised_uuids.extend(new_advertised_uuids);
        self.update_device_uuids();
    }

    /// `ClearAdvertisedUUIDs()`.
    pub fn clear_advertised_uuids(&mut self) {
        self.advertised_uuids.clear();
        self.update_device_uuids();
    }

    /// `ReplaceServiceUUIDs(gatt_services)`: the UUIDs of the services.
    pub fn replace_service_uuids_from_gatt_services(&mut self, gatt_services: &GattServiceMap) {
        self.service_uuids.clear();
        for service in gatt_services.values() {
            self.service_uuids.insert(service.get_uuid());
        }
        self.update_device_uuids();
    }

    /// `ReplaceServiceUUIDs(new_service_uuids)`.
    pub fn replace_service_uuids(&mut self, new_service_uuids: UuidList) {
        self.service_uuids.clear();
        self.service_uuids.extend(new_service_uuids);
        self.update_device_uuids();
    }

    /// `ClearServiceUUIDs()`.
    pub fn clear_service_uuids(&mut self) {
        self.service_uuids.clear();
        self.update_device_uuids();
    }

    /// `GetUUIDs()`.
    pub fn get_uuids(&self) -> &UuidSet {
        &self.device_uuids
    }

    /// `UpdateDeviceUUIDs()`: the union of the advertised and service UUIDs.
    fn update_device_uuids(&mut self) {
        self.device_uuids = self
            .advertised_uuids
            .union(&self.service_uuids)
            .cloned()
            .collect();
    }
}

/// The state of a `BluetoothDevice`: the members of the C++ base class.
///
/// The members that the C++ class changes after construction are in `RefCell`s.
pub struct DeviceBase {
    adapter: Rc<dyn BluetoothAdapter>,
    clock: Rc<dyn Clock>,
    supports_service_specific_discovery: Cell<bool>,
    inner: RefCell<DeviceInner>,
}

/// The members that change after construction.
#[derive(Default)]
struct DeviceInner {
    target_service: Option<BluetoothUuid>,
    create_gatt_connection_callbacks: Vec<GattConnectionCallback>,
    gatt_connections: Vec<Weak<dyn BluetoothGattConnection>>,
    gatt_services: GattServiceMap,
    gatt_services_discovery_complete: bool,
    inquiry_rssi: Option<i8>,
    advertising_data_flags: Option<u8>,
    inquiry_tx_power: Option<i8>,
    device_uuids: DeviceUuids,
    service_data: ServiceDataMap,
    manufacturer_data: ManufacturerDataMap,
    last_update_time: Time,
    battery_info_map: BTreeMap<BatteryType, BatteryInfo>,
    is_blocked_by_policy: bool,
}

impl DeviceBase {
    /// `BluetoothDevice(adapter)`. The C++ `base::Time::NowFromSystemTime()` is
    /// the time of `clock`.
    pub fn new(adapter: Rc<dyn BluetoothAdapter>, clock: Rc<dyn Clock>) -> Self {
        Self {
            adapter,
            clock,
            supports_service_specific_discovery: Cell::new(false),
            inner: RefCell::new(DeviceInner::default()),
        }
    }

    /// Sets `supports_service_specific_discovery_`, which a subclass sets.
    pub fn set_supports_service_specific_discovery(&self, supported: bool) {
        self.supports_service_specific_discovery.set(supported);
    }

    /// Gives a subclass access to `gatt_services_`.
    pub fn with_gatt_services<R>(&self, f: impl FnOnce(&mut GattServiceMap) -> R) -> R {
        f(&mut self.inner.borrow_mut().gatt_services)
    }
}

impl Drop for DeviceBase {
    /// `~BluetoothDevice()`: invalidates the connections that are still open.
    fn drop(&mut self) {
        let inner = self.inner.get_mut();
        for connection in inner.gatt_connections.drain(..) {
            if let Some(connection) = connection.upgrade() {
                connection.invalidate_connection_reference();
            }
        }
    }
}

/// `BluetoothDevice::ClampPower`: clamps to the range of `int8_t`.
pub fn clamp_power(power: i32) -> i8 {
    power.clamp(i8::MIN as i32, i8::MAX as i32) as i8
}

/// The audio UUIDs of the ChromeOS branch of `GetDeviceType`: the audio sink
/// and the hands-free profile.
fn audio_uuids() -> [BluetoothUuid; 2] {
    [BluetoothUuid::new("0x110B"), BluetoothUuid::new("0x111E")]
}

/// `BluetoothDevice`: the interface of a device. See the module docs.
pub trait BluetoothDevice {
    /// The state of the device, which the default methods use.
    fn base(&self) -> &DeviceBase;

    /// `GetBluetoothClass()`.
    fn get_bluetooth_class(&self) -> u32;
    /// `GetType()`: the transport of the device.
    fn get_type(&self) -> BluetoothTransport;
    /// `GetAddress()`.
    fn get_address(&self) -> String;
    /// `GetAddressType()`.
    fn get_address_type(&self) -> AddressType;
    /// `GetVendorIDSource()`.
    fn get_vendor_id_source(&self) -> VendorIdSource;
    /// `GetVendorID()`.
    fn get_vendor_id(&self) -> u16;
    /// `GetProductID()`.
    fn get_product_id(&self) -> u16;
    /// `GetDeviceID()`.
    fn get_device_id(&self) -> u16;
    /// `GetAppearance()`.
    fn get_appearance(&self) -> u16;
    /// `GetName()`.
    fn get_name(&self) -> Option<String>;
    /// `IsPaired()`.
    fn is_paired(&self) -> bool;
    /// `IsBonded()`, on ChromeOS.
    fn is_bonded(&self) -> bool;
    /// `IsConnected()`.
    fn is_connected(&self) -> bool;
    /// `IsGattConnected()`.
    fn is_gatt_connected(&self) -> bool;
    /// `IsConnectable()`.
    fn is_connectable(&self) -> bool;
    /// `IsConnecting()`.
    fn is_connecting(&self) -> bool;
    /// `ExpectingPinCode()`.
    fn expecting_pin_code(&self) -> bool;
    /// `ExpectingPasskey()`.
    fn expecting_passkey(&self) -> bool;
    /// `ExpectingConfirmation()`.
    fn expecting_confirmation(&self) -> bool;
    /// `GetConnectionInfo(callback)`.
    fn get_connection_info(&self, callback: ConnectionInfoCallback);
    /// `SetConnectionLatency(latency, callback, error_callback)`.
    fn set_connection_latency(
        &self,
        connection_latency: ConnectionLatency,
        callback: ErrorCallback,
        error_callback: ErrorCallback,
    );
    /// `Connect(pairing_delegate, callback)`.
    fn connect(&self, pairing_delegate: Option<&dyn PairingDelegate>, callback: ConnectCallback);
    /// `ConnectClassic(pairing_delegate, callback)`, on ChromeOS.
    fn connect_classic(
        &self,
        pairing_delegate: Option<&dyn PairingDelegate>,
        callback: ConnectCallback,
    );
    /// `SetPinCode(pincode)`.
    fn set_pin_code(&self, pincode: &str);
    /// `SetPasskey(passkey)`.
    fn set_passkey(&self, passkey: u32);
    /// `ConfirmPairing()`.
    fn confirm_pairing(&self);
    /// `RejectPairing()`.
    fn reject_pairing(&self);
    /// `CancelPairing()`.
    fn cancel_pairing(&self);
    /// `Disconnect(callback, error_callback)`.
    fn disconnect(&self, callback: ErrorCallback, error_callback: ErrorCallback);
    /// `Forget(callback, error_callback)`.
    fn forget(&self, callback: ErrorCallback, error_callback: ErrorCallback);
    /// `ConnectToService(uuid, callback, error_callback)`.
    fn connect_to_service(
        &self,
        uuid: &BluetoothUuid,
        callback: ConnectToServiceCallback,
        error_callback: ConnectToServiceErrorCallback,
    );
    /// `ConnectToServiceInsecurely(uuid, callback, error_callback)`.
    fn connect_to_service_insecurely(
        &self,
        uuid: &BluetoothUuid,
        callback: ConnectToServiceCallback,
        error_callback: ConnectToServiceErrorCallback,
    );
    /// `DisconnectGatt()`.
    fn disconnect_gatt(&self);
    /// `IsLowEnergyDevice()` is only on Apple systems and is not here.
    /// `CreateGattConnectionImpl(service_uuid)`.
    fn create_gatt_connection_impl(&self, service_uuid: Option<BluetoothUuid>);
    /// `ExecuteWrite(callback, error_callback)`, on ChromeOS.
    fn execute_write(&self, callback: ErrorCallback, error_callback: GattErrorCallback);
    /// `AbortWrite(callback, error_callback)`, on ChromeOS.
    fn abort_write(&self, callback: ErrorCallback, error_callback: GattErrorCallback);

    /// `GetAdapter()`.
    fn get_adapter(&self) -> &dyn BluetoothAdapter {
        &*self.base().adapter
    }

    /// `Pair(pairing_delegate, callback)`. The base class is `NOTREACHED`.
    ///
    /// # Panics
    ///
    /// Panics when a platform does not override it, as `NOTREACHED()` does.
    fn pair(&self, _pairing_delegate: Option<&dyn PairingDelegate>, _callback: ConnectCallback) {
        panic!("BluetoothDevice::Pair is not implemented by this platform");
    }

    /// `UpgradeToFullDiscovery()`. The base class is `NOTREACHED`.
    ///
    /// # Panics
    ///
    /// Panics when a platform does not override it, as `NOTREACHED()` does.
    fn upgrade_to_full_discovery(&self) {
        panic!("BluetoothDevice::UpgradeToFullDiscovery is not implemented by this platform");
    }

    /// `GetIdentifier()`: the address.
    fn get_identifier(&self) -> String {
        self.get_address()
    }

    /// `GetOuiPortionOfBluetoothAddress()`: the first eight characters of the
    /// address, which is the manufacturer part.
    ///
    /// The C++ `substr` works on bytes. The result is converted lossily, which
    /// changes nothing for an address that is text, since the callers compare
    /// it with ASCII.
    fn get_oui_portion_of_bluetooth_address(&self) -> String {
        let address = self.get_address();
        let bytes = address.as_bytes();
        String::from_utf8_lossy(&bytes[..bytes.len().min(8)]).into_owned()
    }

    /// `GetNameForDisplay()`.
    fn get_name_for_display(&self) -> Vec<u16> {
        if let Some(name) = self.get_name() {
            if self.get_adapter().has_graphic_character(&name) {
                return name.encode_utf16().collect();
            }
        }
        address_with_localized_device_type_name(self)
    }

    /// `GetDeviceType()`.
    fn get_device_type(&self) -> BluetoothDeviceType {
        use BluetoothDeviceType as T;
        let bluetooth_class = self.get_bluetooth_class();
        match (bluetooth_class & 0x1f00) >> 8 {
            0x01 => return T::Computer,
            0x02 => match (bluetooth_class & 0xfc) >> 2 {
                0x01..=0x03 => return T::Phone,
                0x04 | 0x05 => return T::Modem,
                _ => {}
            },
            0x04 => {
                return match (bluetooth_class & 0xfc) >> 2 {
                    0x08 => T::CarAudio,
                    0x0b..=0x10 => T::Video,
                    _ => T::Audio,
                };
            }
            0x05 => match (bluetooth_class & 0xc0) >> 6 {
                0x00 => {
                    return match (bluetooth_class & 0x01e) >> 2 {
                        0x01 => T::Joystick,
                        0x02 => T::Gamepad,
                        _ => T::Peripheral,
                    };
                }
                0x01 => return T::Keyboard,
                0x02 => {
                    return match (bluetooth_class & 0x01e) >> 2 {
                        0x05 => T::Tablet,
                        _ => T::Mouse,
                    };
                }
                0x03 => return T::KeyboardMouseCombo,
                _ => {}
            },
            _ => {}
        }

        let appearance = u32::from(self.get_appearance());
        match (appearance & 0xffc0) >> 6 {
            0x01 => return T::Phone,
            0x02 => return T::Computer,
            0x0f => match appearance & 0x3f {
                0x01 => return T::Keyboard,
                0x02 => return T::Mouse,
                0x03 => return T::Joystick,
                0x04 => return T::Gamepad,
                0x05 => return T::Tablet,
                _ => {}
            },
            _ => {}
        }

        if IS_CHROMEOS {
            let uuids = self.get_uuids();
            for audio_uuid in audio_uuids() {
                if uuids.contains(&audio_uuid) {
                    return T::Audio;
                }
            }
        }
        T::Unknown
    }

    /// `IsPairable()`. Two mouse vendors do not pair.
    fn is_pairable(&self) -> bool {
        let device_type = self.get_device_type();
        let vendor = self.get_oui_portion_of_bluetooth_address();
        if device_type == BluetoothDeviceType::Mouse && vendor == "00:12:A1" {
            return false;
        }
        if device_type == BluetoothDeviceType::Mouse && vendor == "7C:ED:8D" {
            return false;
        }
        true
    }

    /// `GetUUIDs()`: the advertised and service UUIDs. A copy, since the set is
    /// kept behind a `RefCell`.
    fn get_uuids(&self) -> UuidSet {
        self.base().inner.borrow().device_uuids.get_uuids().clone()
    }

    /// `SetIsBlockedByPolicy(is_blocked_by_policy)`, on ChromeOS.
    fn set_is_blocked_by_policy(&self, is_blocked_by_policy: bool) {
        {
            let mut inner = self.base().inner.borrow_mut();
            if inner.is_blocked_by_policy == is_blocked_by_policy {
                return;
            }
            inner.is_blocked_by_policy = is_blocked_by_policy;
        }
        let address = self.get_address();
        self.get_adapter()
            .notify_device_is_blocked_by_policy_changed(&address, is_blocked_by_policy);
    }

    /// `IsBlockedByPolicy()`, on ChromeOS.
    fn is_blocked_by_policy(&self) -> bool {
        self.base().inner.borrow().is_blocked_by_policy
    }

    /// `GetServiceData()`. A copy of the map.
    fn get_service_data(&self) -> ServiceDataMap {
        self.base().inner.borrow().service_data.clone()
    }

    /// `GetServiceDataUUIDs()`.
    fn get_service_data_uuids(&self) -> UuidSet {
        self.base()
            .inner
            .borrow()
            .service_data
            .keys()
            .cloned()
            .collect()
    }

    /// `GetServiceDataForUUID(uuid)`: a copy of the data, or `None`.
    fn get_service_data_for_uuid(&self, uuid: &BluetoothUuid) -> Option<Vec<u8>> {
        self.base().inner.borrow().service_data.get(uuid).cloned()
    }

    /// `GetManufacturerData()`. A copy of the map.
    fn get_manufacturer_data(&self) -> ManufacturerDataMap {
        self.base().inner.borrow().manufacturer_data.clone()
    }

    /// `GetManufacturerDataIDs()`.
    fn get_manufacturer_data_ids(&self) -> ManufacturerIdSet {
        self.base()
            .inner
            .borrow()
            .manufacturer_data
            .keys()
            .copied()
            .collect()
    }

    /// `GetManufacturerDataForID(id)`: a copy of the data, or `None`.
    fn get_manufacturer_data_for_id(
        &self,
        manufacturer_id: ManufacturerId,
    ) -> Option<ManufacturerData> {
        self.base()
            .inner
            .borrow()
            .manufacturer_data
            .get(&manufacturer_id)
            .cloned()
    }

    /// `GetInquiryRSSI()`.
    fn get_inquiry_rssi(&self) -> Option<i8> {
        self.base().inner.borrow().inquiry_rssi
    }

    /// `GetInquiryTxPower()`.
    fn get_inquiry_tx_power(&self) -> Option<i8> {
        self.base().inner.borrow().inquiry_tx_power
    }

    /// `GetAdvertisingDataFlags()`.
    fn get_advertising_data_flags(&self) -> Option<u8> {
        self.base().inner.borrow().advertising_data_flags
    }

    /// `CreateGattConnection(callback, service_uuid)`.
    ///
    /// The callback is queued. When a connection is already being made, the
    /// callback waits for it. When the device is already connected, the
    /// callback runs at once.
    fn create_gatt_connection(
        &self,
        callback: GattConnectionCallback,
        service_uuid: Option<BluetoothUuid>,
    ) {
        let service_uuid = if self.base().supports_service_specific_discovery.get() {
            service_uuid
        } else {
            None
        };
        let connection_already_pending = {
            let mut inner = self.base().inner.borrow_mut();
            let pending = !inner.create_gatt_connection_callbacks.is_empty();
            inner.create_gatt_connection_callbacks.push(callback);
            pending
        };
        let target_service = self.base().inner.borrow().target_service.clone();
        if target_service.is_some() && target_service != service_uuid {
            debug_assert!(self.is_gatt_connected() || connection_already_pending);
            self.base().inner.borrow_mut().target_service = service_uuid.clone();
            self.upgrade_to_full_discovery();
        }
        if self.is_gatt_connected() {
            debug_assert!(!connection_already_pending);
            return self.did_connect_gatt(None);
        }
        if connection_already_pending {
            return;
        }
        self.base().inner.borrow_mut().target_service = service_uuid.clone();
        self.create_gatt_connection_impl(service_uuid);
    }

    /// `GetMtu()`. The base class has no MTU.
    fn get_mtu(&self) -> Option<u16> {
        None
    }

    /// `SetGattServicesDiscoveryComplete(complete)`.
    fn set_gatt_services_discovery_complete(&self, complete: bool) {
        self.base()
            .inner
            .borrow_mut()
            .gatt_services_discovery_complete = complete;
    }

    /// `IsGattServicesDiscoveryComplete()`: complete, and no service is
    /// targeted.
    fn is_gatt_services_discovery_complete(&self) -> bool {
        let inner = self.base().inner.borrow();
        inner.target_service.is_none() && inner.gatt_services_discovery_complete
    }

    /// `GetGattServices()`. The services are shared with the caller.
    fn get_gatt_services(&self) -> Vec<Rc<dyn BluetoothGattService>> {
        self.base()
            .inner
            .borrow()
            .gatt_services
            .values()
            .cloned()
            .collect()
    }

    /// `GetGattService(identifier)`.
    fn get_gatt_service(&self, identifier: &str) -> Option<Rc<dyn BluetoothGattService>> {
        self.base()
            .inner
            .borrow()
            .gatt_services
            .get(identifier)
            .cloned()
    }

    /// `UpdateTimestamp()`.
    fn update_timestamp(&self) {
        let now = self.base().clock.now();
        self.base().inner.borrow_mut().last_update_time = now;
    }

    /// `GetLastUpdateTime()`.
    fn get_last_update_time(&self) -> Time {
        self.base().inner.borrow().last_update_time
    }

    /// `SetAsExpiredForTesting()`: the last update is older than the timeout.
    fn set_as_expired_for_testing(&self) {
        let expired = self.base().clock.now() - (DEVICE_TIMEOUT + TimeDelta::from_secs(1));
        self.base().inner.borrow_mut().last_update_time = expired;
    }

    /// `UpdateAdvertisementData(...)`.
    #[allow(clippy::too_many_arguments)]
    fn update_advertisement_data(
        &self,
        rssi: i8,
        flags: Option<u8>,
        advertised_uuids: UuidList,
        tx_power: Option<i8>,
        service_data: ServiceDataMap,
        manufacturer_data: ManufacturerDataMap,
    ) {
        self.update_timestamp();
        let mut inner = self.base().inner.borrow_mut();
        inner.inquiry_rssi = Some(rssi);
        inner.advertising_data_flags = flags;
        inner
            .device_uuids
            .replace_advertised_uuids(advertised_uuids);
        inner.inquiry_tx_power = tx_power;
        inner.service_data = service_data;
        inner.manufacturer_data = manufacturer_data;
    }

    /// `ClearAdvertisementData()`.
    fn clear_advertisement_data(&self) {
        {
            let mut inner = self.base().inner.borrow_mut();
            inner.inquiry_rssi = None;
            inner.advertising_data_flags = None;
            inner.inquiry_tx_power = None;
            inner.device_uuids.clear_advertised_uuids();
            inner.service_data.clear();
            inner.manufacturer_data.clear();
        }
        let address = self.get_address();
        self.get_adapter().notify_device_changed(&address);
    }

    /// `GetPrimaryServices()`.
    fn get_primary_services(&self) -> Vec<Rc<dyn BluetoothGattService>> {
        self.get_gatt_services()
            .into_iter()
            .filter(|service| service.is_primary())
            .collect()
    }

    /// `GetPrimaryServicesByUUID(service_uuid)`.
    fn get_primary_services_by_uuid(
        &self,
        service_uuid: &BluetoothUuid,
    ) -> Vec<Rc<dyn BluetoothGattService>> {
        self.get_gatt_services()
            .into_iter()
            .filter(|service| service.get_uuid() == *service_uuid && service.is_primary())
            .collect()
    }

    /// `SetBatteryInfo(info)`, on ChromeOS and Linux.
    fn set_battery_info(&self, info: &BatteryInfo) {
        // DCHECK_GE(percentage, 0) is always true for u8.
        if let Some(percentage) = info.percentage {
            debug_assert!(percentage <= 100);
        }
        let changed = {
            let mut inner = self.base().inner.borrow_mut();
            let unchanged = inner
                .battery_info_map
                .get(&info.battery_type)
                .is_some_and(|existing| existing == info);
            if unchanged {
                false
            } else {
                inner
                    .battery_info_map
                    .insert(info.battery_type, info.clone());
                true
            }
        };
        if changed {
            let address = self.get_address();
            self.get_adapter()
                .notify_device_battery_changed(&address, info.battery_type);
        }
    }

    /// `RemoveBatteryInfo(type)`. Returns whether there was such a battery.
    fn remove_battery_info(&self, battery_type: &BatteryType) -> bool {
        let removed = self
            .base()
            .inner
            .borrow_mut()
            .battery_info_map
            .remove(battery_type)
            .is_some();
        if removed {
            let address = self.get_address();
            self.get_adapter()
                .notify_device_battery_changed(&address, *battery_type);
        }
        removed
    }

    /// `GetBatteryInfo(type)`.
    fn get_battery_info(&self, battery_type: &BatteryType) -> Option<BatteryInfo> {
        self.base()
            .inner
            .borrow()
            .battery_info_map
            .get(battery_type)
            .cloned()
    }

    /// `GetAvailableBatteryTypes()`, in the order of the battery map.
    fn get_available_battery_types(&self) -> Vec<BatteryType> {
        self.base()
            .inner
            .borrow()
            .battery_info_map
            .keys()
            .copied()
            .collect()
    }

    /// `supports_service_specific_discovery()`.
    fn supports_service_specific_discovery(&self) -> bool {
        self.base().supports_service_specific_discovery.get()
    }

    /// `CreateBluetoothGattConnectionObject()`.
    fn create_bluetooth_gatt_connection_object(&self) -> Rc<dyn BluetoothGattConnection> {
        let address = self.get_address();
        self.get_adapter().create_gatt_connection(&address)
    }

    /// `DidConnectGatt(error)`. Runs the queued callbacks. On an error, the
    /// callbacks get no connection and the target service is dropped.
    fn did_connect_gatt(&self, error: Option<ConnectErrorCode>) {
        if let Some(error) = error {
            let callbacks = {
                let mut inner = self.base().inner.borrow_mut();
                debug_assert!(inner.gatt_connections.is_empty());
                inner.target_service = None;
                std::mem::take(&mut inner.create_gatt_connection_callbacks)
            };
            for callback in callbacks {
                callback(None, Some(error));
            }
            return;
        }
        let callbacks = std::mem::take(
            &mut self
                .base()
                .inner
                .borrow_mut()
                .create_gatt_connection_callbacks,
        );
        for callback in callbacks {
            callback(Some(self.create_bluetooth_gatt_connection_object()), None);
        }
        let address = self.get_address();
        self.get_adapter().notify_device_changed(&address);
    }

    /// `DidDisconnectGatt()`. Fails the pending callbacks, and invalidates the
    /// open connections.
    fn did_disconnect_gatt(&self) {
        let has_pending = !self
            .base()
            .inner
            .borrow()
            .create_gatt_connection_callbacks
            .is_empty();
        if has_pending {
            self.did_connect_gatt(Some(ConnectErrorCode::Failed));
        }
        let connections = {
            let mut inner = self.base().inner.borrow_mut();
            inner.target_service = None;
            std::mem::take(&mut inner.gatt_connections)
        };
        for connection in connections {
            if let Some(connection) = connection.upgrade() {
                connection.invalidate_connection_reference();
            }
        }
        let address = self.get_address();
        self.get_adapter().notify_device_changed(&address);
    }

    /// `AddGattConnection(connection)`.
    fn add_gatt_connection(&self, connection: &Rc<dyn BluetoothGattConnection>) {
        let mut inner = self.base().inner.borrow_mut();
        let weak = Rc::downgrade(connection);
        let duplicate = inner
            .gatt_connections
            .iter()
            .any(|known| known.ptr_eq(&weak));
        debug_assert!(!duplicate);
        inner.gatt_connections.push(weak);
    }

    /// `RemoveGattConnection(connection)`. When no connection is left, the GATT
    /// connection of the device is closed.
    fn remove_gatt_connection(&self, connection: &Rc<dyn BluetoothGattConnection>) {
        let (erased, remaining) = {
            let mut inner = self.base().inner.borrow_mut();
            let weak = Rc::downgrade(connection);
            let before = inner.gatt_connections.len();
            inner.gatt_connections.retain(|known| !known.ptr_eq(&weak));
            (
                before - inner.gatt_connections.len(),
                inner.gatt_connections.len(),
            )
        };
        debug_assert!(erased > 0);
        if remaining == 0 {
            self.disconnect_gatt();
        }
    }
}

/// `BluetoothDevice::GetAddressWithLocalizedDeviceTypeName()` (a private
/// method in C++): the address, with the name of the device type.
fn address_with_localized_device_type_name<D: BluetoothDevice + ?Sized>(device: &D) -> Vec<u16> {
    let address = device.get_address();
    let message_id = match device.get_device_type() {
        BluetoothDeviceType::Computer => "IDS_BLUETOOTH_DEVICE_COMPUTER",
        BluetoothDeviceType::Phone => "IDS_BLUETOOTH_DEVICE_PHONE",
        BluetoothDeviceType::Modem => "IDS_BLUETOOTH_DEVICE_MODEM",
        BluetoothDeviceType::Audio => "IDS_BLUETOOTH_DEVICE_AUDIO",
        BluetoothDeviceType::CarAudio => "IDS_BLUETOOTH_DEVICE_CAR_AUDIO",
        BluetoothDeviceType::Video => "IDS_BLUETOOTH_DEVICE_VIDEO",
        BluetoothDeviceType::Joystick => "IDS_BLUETOOTH_DEVICE_JOYSTICK",
        BluetoothDeviceType::Gamepad => "IDS_BLUETOOTH_DEVICE_GAMEPAD",
        BluetoothDeviceType::Keyboard => "IDS_BLUETOOTH_DEVICE_KEYBOARD",
        BluetoothDeviceType::Mouse => "IDS_BLUETOOTH_DEVICE_MOUSE",
        BluetoothDeviceType::Tablet => "IDS_BLUETOOTH_DEVICE_TABLET",
        BluetoothDeviceType::KeyboardMouseCombo => "IDS_BLUETOOTH_DEVICE_KEYBOARD_MOUSE_COMBO",
        _ => "IDS_BLUETOOTH_DEVICE_UNKNOWN",
    };
    device.get_adapter().get_string_f(message_id, &address)
}

#[cfg(test)]
mod tests;
