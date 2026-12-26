// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_advertisement.h` and `.cc`: the data of a
//! Bluetooth advertisement, and the interface of an advertisement that is
//! registered with the adapter.
//!
//! `BluetoothAdvertisement` is reference counted in C++. Here an advertisement
//! is held through `Rc`, and its implementation is the trait
//! [`BluetoothAdvertisement`]. Its destructor, which unregisters it in C++,
//! is the `Drop` of the implementation.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `BluetoothAdvertisement::ErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BluetoothAdvertisementErrorCode {
    /// `ERROR_UNSUPPORTED_PLATFORM`: not supported on the current platform.
    UnsupportedPlatform = 0,
    /// `ERROR_ADVERTISEMENT_ALREADY_EXISTS`: an advertisement is already
    /// registered.
    AdvertisementAlreadyExists = 1,
    /// `ERROR_ADVERTISEMENT_DOES_NOT_EXIST`: unregistering an advertisement
    /// that is not registered.
    AdvertisementDoesNotExist = 2,
    /// `ERROR_ADVERTISEMENT_INVALID_LENGTH`: the advertisement has an invalid
    /// length.
    AdvertisementInvalidLength = 3,
    /// `ERROR_STARTING_ADVERTISEMENT`: an error from the platform API.
    StartingAdvertisement = 4,
    /// `ERROR_RESET_ADVERTISING`: an error while resetting advertising.
    ResetAdvertising = 5,
    /// `ERROR_ADAPTER_POWERED_OFF`: the adapter is off.
    AdapterPoweredOff = 6,
    /// `ERROR_INVALID_ADVERTISEMENT_INTERVAL`: the interval is out of range.
    /// This value exists on Linux and ChromeOS only.
    InvalidAdvertisementInterval = 7,
    /// `INVALID_ADVERTISEMENT_ERROR_CODE`: the number of error codes, which is
    /// not an error.
    InvalidAdvertisementErrorCode = 8,
}

/// `BluetoothAdvertisement::AdvertisementType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvertisementType {
    /// `ADVERTISEMENT_TYPE_BROADCAST`: advertises ADV_NONCONN_IND, so the device
    /// is not connectable.
    Broadcast,
    /// `ADVERTISEMENT_TYPE_PERIPHERAL`: advertises ADV_IND or ADV_SCAN_IND, so
    /// the device is connectable.
    Peripheral,
}

/// `BluetoothAdvertisement::UUIDList`.
pub type UuidList = Vec<String>;
/// `BluetoothAdvertisement::ManufacturerData`.
pub type ManufacturerData = BTreeMap<u16, Vec<u8>>;
/// `BluetoothAdvertisement::ServiceData`.
pub type ServiceData = BTreeMap<String, Vec<u8>>;
/// `BluetoothAdvertisement::ScanResponseData`.
pub type ScanResponseData = BTreeMap<u8, Vec<u8>>;

/// `BluetoothAdvertisement::Data`: the data of an advertisement. Each getter
/// hands out its value and leaves nothing behind, so that a second call gives
/// `None` until the value is set again.
#[derive(Debug, PartialEq, Eq)]
pub struct BluetoothAdvertisementData {
    /// `type_`.
    advertisement_type: AdvertisementType,
    /// `service_uuids_`.
    service_uuids: Option<UuidList>,
    /// `manufacturer_data_`.
    manufacturer_data: Option<ManufacturerData>,
    /// `solicit_uuids_`.
    solicit_uuids: Option<UuidList>,
    /// `service_data_`.
    service_data: Option<ServiceData>,
    /// `scan_response_data_`.
    scan_response_data: Option<ScanResponseData>,
    /// `include_tx_power_`.
    include_tx_power: bool,
}

impl BluetoothAdvertisementData {
    /// `Data(AdvertisementType type)`.
    pub fn new(advertisement_type: AdvertisementType) -> Self {
        Self {
            advertisement_type,
            service_uuids: None,
            manufacturer_data: None,
            solicit_uuids: None,
            service_data: None,
            scan_response_data: None,
            include_tx_power: false,
        }
    }

    /// `pass_value`: moves the value out of `from`, and leaves `None` in it.
    fn pass_value<T>(from: &mut Option<T>) -> Option<T> {
        from.take()
    }

    /// `type()`.
    pub fn advertisement_type(&self) -> AdvertisementType {
        self.advertisement_type
    }

    /// `service_uuids()`.
    pub fn service_uuids(&mut self) -> Option<UuidList> {
        Self::pass_value(&mut self.service_uuids)
    }

    /// `manufacturer_data()`.
    pub fn manufacturer_data(&mut self) -> Option<ManufacturerData> {
        Self::pass_value(&mut self.manufacturer_data)
    }

    /// `solicit_uuids()`.
    pub fn solicit_uuids(&mut self) -> Option<UuidList> {
        Self::pass_value(&mut self.solicit_uuids)
    }

    /// `service_data()`.
    pub fn service_data(&mut self) -> Option<ServiceData> {
        Self::pass_value(&mut self.service_data)
    }

    /// `scan_response_data()`.
    pub fn scan_response_data(&mut self) -> Option<ScanResponseData> {
        Self::pass_value(&mut self.scan_response_data)
    }

    /// `set_service_uuids`.
    pub fn set_service_uuids(&mut self, service_uuids: Option<UuidList>) {
        self.service_uuids = service_uuids;
    }

    /// `set_manufacturer_data`.
    pub fn set_manufacturer_data(&mut self, manufacturer_data: Option<ManufacturerData>) {
        self.manufacturer_data = manufacturer_data;
    }

    /// `set_solicit_uuids`.
    pub fn set_solicit_uuids(&mut self, solicit_uuids: Option<UuidList>) {
        self.solicit_uuids = solicit_uuids;
    }

    /// `set_service_data`.
    pub fn set_service_data(&mut self, service_data: Option<ServiceData>) {
        self.service_data = service_data;
    }

    /// `set_scan_response_data`.
    pub fn set_scan_response_data(&mut self, scan_response_data: Option<ScanResponseData>) {
        self.scan_response_data = scan_response_data;
    }

    /// `set_include_tx_power`.
    pub fn set_include_tx_power(&mut self, include_tx_power: bool) {
        self.include_tx_power = include_tx_power;
    }
}

impl Default for BluetoothAdvertisementData {
    /// The private default constructor `Data()`: a broadcast advertisement with
    /// no values, and no transmit power. The C++ keeps it private, and nothing
    /// in the C++ calls it. Here it is public, so that the type can be built
    /// with `Default`.
    fn default() -> Self {
        Self::new(AdvertisementType::Broadcast)
    }
}

/// `BluetoothAdvertisement::Observer`.
pub trait BluetoothAdvertisementObserver {
    /// `AdvertisementReleased`: the advertisement is released and no longer
    /// advertising.
    fn advertisement_released(&self, advertisement: &dyn BluetoothAdvertisement);
}

/// `device::BluetoothAdvertisement`: a registered advertisement. The
/// implementation keeps the observers, and unregisters the advertisement when
/// it is dropped.
pub trait BluetoothAdvertisement {
    /// The observers of this advertisement: `observers_`.
    fn observers(&self) -> &ObserverList<dyn BluetoothAdvertisementObserver>;

    /// `Unregister(success_callback, error_callback)`: unregisters the
    /// advertisement, and calls one of the callbacks.
    fn unregister(
        &mut self,
        success_callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(BluetoothAdvertisementErrorCode)>,
    );

    /// `AddObserver`. The observer is kept by weak reference, as C++ keeps a
    /// raw pointer that the observer must outlive.
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdvertisementObserver>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdvertisementObserver>) {
        self.observers().remove(observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_members_are_assigned_correctly() {
        // Sample manufacturer data.
        let mut manufacturer_data = ManufacturerData::new();
        manufacturer_data.insert(0, vec![0; 5]);
        // Sample UUID list.
        let uuids: UuidList = vec!["1234".to_owned()];
        // Sample service data.
        let mut service_data = ServiceData::new();
        service_data.insert("1234".to_owned(), vec![0; 5]);
        // Sample scan response data.
        let mut scan_response_data = ScanResponseData::new();
        scan_response_data.insert(0x16, vec![0; 5]);

        let mut data = BluetoothAdvertisementData::new(AdvertisementType::Broadcast);
        assert_eq!(data.advertisement_type(), AdvertisementType::Broadcast);

        // Try without assigning service UUIDs.
        assert!(data.service_uuids().is_none());
        // Assign service UUIDs.
        data.set_service_uuids(Some(uuids.clone()));
        // Retrieve service UUIDs.
        assert_eq!(data.service_uuids(), Some(uuids.clone()));
        // Retrieve again.
        assert!(data.service_uuids().is_none());

        // Try without assigning manufacturer data.
        assert!(data.manufacturer_data().is_none());
        // Assign manufacturer data.
        data.set_manufacturer_data(Some(manufacturer_data.clone()));
        // Retrieve manufacturer data.
        assert_eq!(data.manufacturer_data(), Some(manufacturer_data));
        // Retrieve again.
        assert!(data.manufacturer_data().is_none());

        // Try without assigning solicit UUIDs.
        assert!(data.solicit_uuids().is_none());
        // Assign solicit UUIDs.
        data.set_solicit_uuids(Some(uuids.clone()));
        // Retrieve solicit UUIDs.
        assert_eq!(data.solicit_uuids(), Some(uuids));
        // Retrieve again.
        assert!(data.solicit_uuids().is_none());

        // Try without assigning service data.
        assert!(data.service_data().is_none());
        // Assign service data.
        data.set_service_data(Some(service_data.clone()));
        // Retrieve service data.
        assert_eq!(data.service_data(), Some(service_data));
        // Retrieve again.
        assert!(data.service_data().is_none());

        // Try without assigning scan response data.
        assert!(data.scan_response_data().is_none());
        // Assign scan response data.
        data.set_scan_response_data(Some(scan_response_data.clone()));
        // Retrieve scan response data.
        assert_eq!(data.scan_response_data(), Some(scan_response_data));
        // Retrieve again.
        assert!(data.scan_response_data().is_none());
    }

    #[test]
    fn default_is_a_broadcast_without_values() {
        let mut data = BluetoothAdvertisementData::default();
        assert_eq!(data.advertisement_type(), AdvertisementType::Broadcast);
        assert!(data.service_uuids().is_none());
        assert!(!data.include_tx_power);
    }
}
