// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the platform that the adapter core calls, and the types the
//! core reports to its observers.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeDelta};
use device_bluetooth_s1::bluetooth_low_energy_scan_session::{
    BluetoothLowEnergyScanSession, Delegate as LowEnergyScanSessionDelegate,
};
use device_bluetooth_s2::bluetooth_low_energy_scan_filter::BluetoothLowEnergyScanFilter;

use crate::adapter::ServiceOptions;
use crate::advertisement::BluetoothAdvertisement;
use crate::devices::{AddressType, BatteryType, ManufacturerDataMap, ServiceDataMap, UuidList};
use crate::filter::DiscoveryFilter;
use crate::gatt::{GattCharacteristic, GattDescriptor, GattService, LocalGattService};

/// `BluetoothAdapter::PermissionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionStatus {
    Undetermined,
    Denied,
    Allowed,
}

/// `UMABluetoothDiscoverySessionOutcome`. The values are the same as the C++
/// enum, in the same order. The `COUNT` entry is not needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoverySessionOutcome {
    Success = 0,
    Unknown = 1,
    NotImplemented = 2,
    AdapterNotPresent = 3,
    AdapterRemoved = 4,
    NotActive = 5,
    RemoveWithPendingRequest = 6,
    ActiveSessionNotInAdapter = 7,
    Failed = 8,
    BluezDbusUnknownAdapter = 9,
    BluezDbusNoResponse = 10,
    BluezDbusInProgress = 11,
    BluezDbusNotReady = 12,
    BluezDbusFailedMaybeUnsupportedTransport = 13,
    BluezDbusUnsupportedDevice = 14,
    StopInProgress = 15,
}

/// `BluetoothAdapter::LowEnergyScanSessionHardwareOffloadingStatus`. ChromeOS
/// only in C++, and ported for the Linux and ChromeOS side of the crate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LowEnergyScanSessionHardwareOffloadingStatus {
    #[default]
    Undetermined = 0,
    NotSupported,
    Supported,
}

/// `BluetoothAdapter::BluetoothRole`, for ChromeOS in C++. Ported for the
/// Linux and ChromeOS side of the crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BluetoothRole {
    Central = 0,
    Peripheral,
    CentralPeripheral,
}

/// A device as the adapter sees it. `BluetoothDevice` is not part of this
/// crate; the platform implements this trait for its device type.
pub trait AdapterDevice {
    /// The canonical Bluetooth address, as stored in the adapter's map.
    fn address(&self) -> &str;
    fn is_paired(&self) -> bool;
    fn is_connected(&self) -> bool;
    fn is_gatt_connected(&self) -> bool;
    /// `GetLastUpdateTime()`.
    fn last_update_time(&self) -> Time;
}

/// The platform side of the adapter. Each platform (BlueZ, WinRT, Android, ...)
/// implements this trait for its adapter state.
///
/// Scan requests are asynchronous. When `start_scan_with_filter`,
/// `update_filter` or `stop_scan` is called, the platform must later report the
/// end of the request by calling
/// [`BluetoothAdapter::on_discovery_change_complete`](crate::BluetoothAdapter::on_discovery_change_complete).
/// The platform may do this from its event loop, after the call has returned.
pub trait Platform {
    type Filter: DiscoveryFilter;
    type Device: AdapterDevice;
    /// A pairing delegate handle. In C++ this is a raw pointer. Only identity
    /// matters to the adapter.
    type PairingDelegate: Copy + PartialEq;
    /// `BluetoothSocket`: the socket that a created service hands out. Its
    /// methods are in another part of the platform, not in this crate.
    type Socket;
    /// `BluetoothAdvertisement`: an advertisement that the platform registers.
    type Advertisement: BluetoothAdvertisement;
    /// `BluetoothAdvertisement::Data`: the data that an advertisement sends.
    type AdvertisementData;

    /// `BluetoothAdapter::CanonicalizeBluetoothAddress`. Returns an empty string
    /// when the address is not valid.
    fn canonicalize_address(address: &str) -> String;

    /// `IsPresent()`.
    fn is_present(&self) -> bool;

    /// `IsPowered()`.
    fn is_powered(&self) -> bool;

    /// `SetPoweredImpl()`. Returns false if the request cannot be made.
    fn set_powered_impl(&mut self, powered: bool) -> bool;

    /// Starts scanning with `filter`. Reports completion as described on the
    /// trait.
    fn start_scan_with_filter(&mut self, filter: Self::Filter);

    /// Changes the running scan to `filter`. Reports completion as described on
    /// the trait.
    fn update_filter(&mut self, filter: Self::Filter);

    /// Stops scanning. Reports completion as described on the trait.
    fn stop_scan(&mut self);

    /// Called by `RemovePairingDelegate()` before the delegate is removed, so
    /// that the platform can clean up any pairing that uses it.
    fn remove_pairing_delegate_internal(&mut self, delegate: Self::PairingDelegate);

    /// `GetOsPermissionStatus()`. Platforms that need no OS permission keep the
    /// default, which allows scanning.
    fn os_permission_status(&self) -> PermissionStatus {
        PermissionStatus::Allowed
    }

    /// `IsExtendedAdvertisementsAvailable()`. Defaults to false.
    fn is_extended_advertisements_available(&self) -> bool {
        false
    }

    /// `IsPeripheralRoleSupported()`. Defaults to true.
    fn is_peripheral_role_supported(&self) -> bool {
        true
    }

    /// `GetAddress()`: the adapter's Bluetooth address.
    fn get_address(&self) -> String;

    /// `GetName()`: the adapter's name.
    fn get_name(&self) -> String;

    /// `SetName()`. Runs `callback` when the name is set, or `error_callback`
    /// when it is not.
    fn set_name(
        &mut self,
        name: &str,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `IsDiscoverable()`.
    fn is_discoverable(&self) -> bool;

    /// `SetDiscoverable()`. Runs `callback` or `error_callback` when the
    /// platform has answered.
    fn set_discoverable(
        &mut self,
        discoverable: bool,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `GetDiscoverableTimeout()`: the time that the adapter stays discoverable.
    /// Only Linux and ChromeOS.
    fn get_discoverable_timeout(&self) -> TimeDelta;

    /// `IsDiscovering()`.
    fn is_discovering(&self) -> bool;

    /// `GetUUIDs()`: the UUIDs of the adapter's services, in canonical form.
    fn get_uuids(&self) -> Vec<String>;

    /// `SetServiceAllowList()`. Runs `callback` or `error_callback` when the
    /// platform has answered.
    fn set_service_allow_list(
        &mut self,
        uuids: &[String],
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `SetSimpleSecurePairingEnabled()`. Runs `callback` or `error_callback`
    /// when the platform has answered.
    fn set_simple_secure_pairing_enabled(
        &mut self,
        enabled: bool,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
    );

    /// `GetSupportedRoles()`: the roles the adapter supports.
    fn get_supported_roles(&mut self) -> Vec<BluetoothRole>;

    /// `SetStandardChromeOSAdapterName()`.
    fn set_standard_chromeos_adapter_name(&mut self);

    /// `GetGattService()`: the local GATT service with `identifier`, if any.
    fn get_gatt_service(&self, identifier: &str) -> Option<Rc<dyn LocalGattService>>;

    /// `GetLowEnergyScanSessionHardwareOffloadingStatus()`. Only ChromeOS.
    fn get_low_energy_scan_session_hardware_offloading_status(
        &mut self,
    ) -> LowEnergyScanSessionHardwareOffloadingStatus;

    /// `IsInitialized()`. A platform that needs asynchronous setup overrides
    /// this together with [`Platform::initialize`]. Defaults to true.
    fn is_initialized(&self) -> bool {
        true
    }

    /// `Initialize(callback)`: runs `callback` once the adapter is ready. The
    /// default runs it at once, as a platform with no setup does.
    fn initialize(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    /// `RetrieveGattConnectedDevicesWithDiscoveryFilter()`. The base class
    /// returns no devices, and a platform that has GATT connections overrides
    /// this.
    fn retrieve_gatt_connected_devices_with_discovery_filter(
        &self,
        _discovery_filter: &Self::Filter,
    ) -> Vec<(&Self::Device, BTreeSet<String>)> {
        Vec::new()
    }

    /// `CreateLocalGattService()`. The base class returns no service, and a
    /// platform that supports a GATT server overrides this. The delegate that
    /// C++ passes is not part of this trait.
    fn create_local_gatt_service(
        &self,
        _uuid: &str,
        _is_primary: bool,
    ) -> Option<Rc<dyn LocalGattService>> {
        None
    }

    /// `CreateRfcommService()`. Creates a listening RFCOMM service advertised
    /// with `uuid`. `callback` receives the socket, and `error_callback` the
    /// message of the failure.
    fn create_rfcomm_service(
        &mut self,
        uuid: &str,
        options: &ServiceOptions,
        callback: Box<dyn FnOnce(Rc<Self::Socket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    );

    /// `CreateL2capService()`. Like [`Platform::create_rfcomm_service`], for an
    /// L2CAP service on `options.psm`.
    fn create_l2cap_service(
        &mut self,
        uuid: &str,
        options: &ServiceOptions,
        callback: Box<dyn FnOnce(Rc<Self::Socket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    );

    /// `RegisterAdvertisement()`. Creates and registers an advertisement for
    /// broadcast over the LE channel.
    fn register_advertisement(
        &mut self,
        advertisement_data: Self::AdvertisementData,
        callback: Box<dyn FnOnce(Rc<Self::Advertisement>)>,
        error_callback: Box<dyn FnOnce(<Self::Advertisement as BluetoothAdvertisement>::ErrorCode)>,
    );

    /// `SetAdvertisingInterval()`, for Linux and ChromeOS. Valid intervals are
    /// from 20 ms to 10.24 s, with `min <= max`. This is a best effort.
    fn set_advertising_interval(
        &mut self,
        min: TimeDelta,
        max: TimeDelta,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(<Self::Advertisement as BluetoothAdvertisement>::ErrorCode)>,
    );

    /// `ResetAdvertising()`, for Linux and ChromeOS. Unregisters all the
    /// advertisements of the adapter.
    fn reset_advertising(
        &mut self,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(<Self::Advertisement as BluetoothAdvertisement>::ErrorCode)>,
    );

    /// `ConnectDevice()`, for Linux and ChromeOS. Connects to a device with
    /// `address` that is not discovered or paired. `callback` receives the new
    /// device, and `error_callback` the message of the failure.
    fn connect_device(
        &mut self,
        address: &str,
        address_type: Option<AddressType>,
        callback: DeviceCallback<Self::Device>,
        error_callback: Box<dyn FnOnce(&str)>,
    );

    /// `StartLowEnergyScanSession()`, for ChromeOS. Starts a scan that reports
    /// session start, invalidation, device found and device lost through
    /// `delegate`. The client ends the session by dropping the returned value.
    /// The platform holds only a weak pointer to `delegate`.
    fn start_low_energy_scan_session(
        &mut self,
        filter: Box<BluetoothLowEnergyScanFilter>,
        delegate: Weak<RefCell<dyn LowEnergyScanSessionDelegate>>,
    ) -> Box<dyn BluetoothLowEnergyScanSession>;

    /// `GetPendingAdvertisementsForTesting()`: the advertisements that are not
    /// registered yet. The base class returns none.
    fn pending_advertisements_for_testing(&self) -> Vec<&Self::Advertisement> {
        Vec::new()
    }
}

/// A callback that receives a device by reference: the C++
/// `base::OnceCallback<void(BluetoothDevice*)>`.
pub type DeviceCallback<D> = Box<dyn FnOnce(&D)>;

/// The arguments of `BluetoothAdapter::Observer::DeviceAdvertisementReceived`,
/// the form that takes the values parsed from an advertisement. Unset values
/// are `None`, as the C++ `std::optional` values are unset.
#[derive(Clone, Copy, Debug)]
pub struct AdvertisementReceived<'a> {
    pub device_address: &'a str,
    pub device_name: Option<&'a str>,
    pub advertisement_name: Option<&'a str>,
    pub rssi: Option<i8>,
    pub tx_power: Option<i8>,
    pub appearance: Option<u16>,
    pub advertised_uuids: &'a UuidList,
    pub service_data_map: &'a ServiceDataMap,
    pub manufacturer_data_map: &'a ManufacturerDataMap,
}

/// `BluetoothAdapter::Observer`, with the methods that the adapter core sends.
/// The methods take `&self` so that observers can be called re-entrantly.
///
/// The C++ methods also receive the adapter pointer. That is not passed here,
/// because the adapter is borrowed mutably while it notifies.
///
/// Methods that the C++ declares only for ChromeOS and Linux are here too.
/// Each has a default that does nothing, as in C++.
pub trait Observer<D> {
    fn adapter_present_changed(&self, _present: bool) {}
    fn adapter_powered_changed(&self, _powered: bool) {}
    fn adapter_discoverable_changed(&self, _discoverable: bool) {}
    fn adapter_discovering_changed(&self, _discovering: bool) {}
    fn device_added(&self, _device: &D) {}
    fn discovery_change_completed_for_testing(&self) {}
    fn device_changed(&self, _device: &D) {}
    fn device_address_changed(&self, _device: &D, _old_address: &str) {}
    /// Only for ChromeOS and Linux: the advertisement from `device` with the
    /// given RSSI and extended inquiry response.
    fn device_advertisement_received(&self, _device: &D, _rssi: i16, _eir: &[u8]) {}
    /// `DeviceAdvertisementReceived()`, the form for all platforms. It gets the
    /// values that were parsed from the advertisement, and no device.
    fn device_advertisement_received_with_data(&self, _advertisement: &AdvertisementReceived<'_>) {}
    fn device_connected_state_changed(&self, _device: &D, _is_now_connected: bool) {}
    fn device_blocked_by_policy_changed(&self, _device: &D, _new_blocked_status: bool) {}
    fn device_bonded_changed(&self, _device: &D, _new_bonded_status: bool) {}
    fn device_paired_changed(&self, _device: &D, _new_paired_status: bool) {}
    fn device_mtu_changed(&self, _device: &D, _mtu: u16) {}
    fn device_battery_changed(&self, _device: &D, _battery_type: BatteryType) {}
    fn device_removed(&self, _device: &D) {}
    fn gatt_service_added(&self, _device: &D, _service: &dyn GattService<D>) {}
    fn gatt_service_removed(&self, _device: &D, _service: &dyn GattService<D>) {}
    fn gatt_services_discovered(&self, _device: &D) {}
    fn gatt_discovery_complete_for_service(&self, _service: &dyn GattService<D>) {}
    fn gatt_needs_discovery(&self, _device: &D) {}
    fn gatt_service_changed(&self, _service: &dyn GattService<D>) {}
    fn gatt_characteristic_added(&self, _characteristic: &dyn GattCharacteristic<D>) {}
    fn gatt_characteristic_removed(&self, _characteristic: &dyn GattCharacteristic<D>) {}
    fn gatt_descriptor_added(&self, _descriptor: &dyn GattDescriptor<D>) {}
    fn gatt_descriptor_removed(&self, _descriptor: &dyn GattDescriptor<D>) {}
    fn gatt_characteristic_value_changed(
        &self,
        _characteristic: &dyn GattCharacteristic<D>,
        _value: &[u8],
    ) {
    }
    fn gatt_descriptor_value_changed(&self, _descriptor: &dyn GattDescriptor<D>, _value: &[u8]) {}
    /// Only for ChromeOS.
    fn low_energy_scan_session_hardware_offloading_status_changed(
        &self,
        _status: LowEnergyScanSessionHardwareOffloadingStatus,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::testing::FakeDevice;

    /// An observer that keeps the addresses of the advertisements it gets.
    #[derive(Default)]
    struct AdvertisementLog {
        addresses: RefCell<Vec<String>>,
    }

    impl Observer<FakeDevice> for AdvertisementLog {
        fn device_advertisement_received_with_data(
            &self,
            advertisement: &AdvertisementReceived<'_>,
        ) {
            self.addresses
                .borrow_mut()
                .push(advertisement.device_address.to_string());
        }
    }

    #[test]
    fn advertisement_with_data_reaches_an_observer_that_overrides_it() {
        // DeviceAdvertisementReceived(), the form with the parsed values. The
        // observer gets the address and the optional values as they were given.
        let log = AdvertisementLog::default();
        let uuids: UuidList = Vec::new();
        let service_data = ServiceDataMap::new();
        let manufacturer_data = ManufacturerDataMap::new();
        let advertisement = AdvertisementReceived {
            device_address: "01:02:03:04:05:06",
            device_name: Some("name"),
            advertisement_name: None,
            rssi: Some(-40),
            tx_power: None,
            appearance: Some(0x03c1),
            advertised_uuids: &uuids,
            service_data_map: &service_data,
            manufacturer_data_map: &manufacturer_data,
        };
        log.device_advertisement_received_with_data(&advertisement);
        assert_eq!(
            *log.addresses.borrow(),
            vec!["01:02:03:04:05:06".to_string()]
        );
    }
}
