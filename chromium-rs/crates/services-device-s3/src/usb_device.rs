// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/usb_device.h` and `usb_device.cc`.
//!
//! [`UsbDevice`] holds the state of a detected device: its information, its
//! open handles and its observers. The C++ virtual methods are the trait
//! [`UsbDeviceBehavior`]. Platform devices hold a `UsbDevice` and implement
//! the trait, as the C++ subclasses derive from the class.
//!
//! The C++ object is shared between threads. The Rust object is used from one
//! thread, and it is shared with `Rc`.
//!
//! Strings are stored in the `String` fields of the mojom `UsbDeviceInfo`. The
//! UTF-16 names of the C++ are converted with `String::from_utf16_lossy`, so an
//! unpaired surrogate becomes U+FFFD.

use std::cell::{Cell, RefCell, RefMut};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::token::Random;
use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbConfigurationInfo, UsbDeviceInfo,
};
use components_metrics_s2::base_uuid::generate_random_v4_lowercase;
use services_device_s2::usb_device_handle::{
    ResultCallback, UsbDevice as UsbDeviceMarker, UsbDeviceHandle,
};
use services_webnn_s1::usb_utils::{get_device_version, get_usb_version};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `UsbDevice::OpenCallback`: passes the handle, or `None` if it did not open.
pub type OpenCallback = Box<dyn FnOnce(Option<Rc<dyn UsbDeviceHandle>>)>;

/// `UsbDevice::Observer`: notified when the service that created the device
/// detects that it has been disconnected.
pub trait UsbDeviceObserver {
    /// `OnDeviceRemoved(device)`. The C++ passes a counted pointer to the
    /// device. Here the observer gets a reference, which it may clone into an
    /// `Rc` if it has one.
    fn on_device_removed(&self, _device: &UsbDevice) {}
}

/// The virtual methods of `UsbDevice`. Each has the default of the C++ base
/// class, except `open`, which is pure virtual.
pub trait UsbDeviceBehavior {
    /// `CheckUsbAccess(callback)`. On ChromeOS this asks permission_broker. On
    /// other platforms the access is allowed.
    fn check_usb_access(&self, callback: ResultCallback) {
        callback(true);
    }

    /// `RequestPermission(callback)`. On Android this asks the user. On other
    /// platforms the permission is allowed.
    fn request_permission(&self, callback: ResultCallback) {
        callback(true);
    }

    /// `permission_granted()`. On other platforms this is `true`.
    fn permission_granted(&self) -> bool {
        true
    }

    /// `Open(callback)`: creates a handle for further manipulation.
    fn open(&self, callback: OpenCallback);
}

/// `UsbDevice`: a detected USB device.
///
/// Other than the simple accessors, its methods must be called from the thread
/// that created the device. The handle for more manipulation comes from
/// [`UsbDeviceBehavior::open`].
#[derive(Default)]
pub struct UsbDevice {
    /// `device_info_`. The C++ allows subclasses to change it during
    /// enumeration, and it stays constant afterwards.
    device_info: UsbDeviceInfo,
    /// `handles_`: the open handles. `handle_closed` runs before each one is
    /// freed. The handles are owned by their platform code, so this list holds
    /// them weakly.
    handles: RefCell<Vec<Weak<dyn UsbDeviceHandle>>>,
    observer_list: ObserverList<dyn UsbDeviceObserver>,
    device_state_change_in_progress: Cell<bool>,
}

impl std::fmt::Debug for UsbDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsbDevice")
            .field("device_info", &self.device_info)
            .finish_non_exhaustive()
    }
}

impl UsbDeviceMarker for UsbDevice {}

impl UsbDevice {
    /// `UsbDevice(bus_number, port_number)`: a device with a new random guid.
    pub fn new_with_bus_and_port(random: &dyn Random, bus_number: u32, port_number: u32) -> Self {
        let device_info = UsbDeviceInfo {
            guid: generate_random_v4_lowercase(random),
            bus_number,
            port_number,
            ..UsbDeviceInfo::default()
        };
        Self {
            device_info,
            ..Self::default()
        }
    }

    /// `UsbDevice(device_info)`: a device from its information. The guid is
    /// replaced with a new random one.
    pub fn from_device_info(random: &dyn Random, mut device_info: UsbDeviceInfo) -> Self {
        device_info.guid = generate_random_v4_lowercase(random);
        let mut device = Self {
            device_info,
            ..Self::default()
        };
        let active = device.device_info.active_configuration;
        device.active_configuration_changed(i32::from(active));
        device
    }

    /// `UsbDevice(usb_version, device_class, device_subclass,
    /// device_protocol, vendor_id, product_id, device_version,
    /// manufacturer_string, product_string, serial_number, bus_number,
    /// port_number)`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_descriptor_fields(
        random: &dyn Random,
        usb_version: u16,
        device_class: u8,
        device_subclass: u8,
        device_protocol: u8,
        vendor_id: u16,
        product_id: u16,
        device_version: u16,
        manufacturer_string: &[u16],
        product_string: &[u16],
        serial_number: &[u16],
        bus_number: u32,
        port_number: u32,
    ) -> Self {
        let device_info = UsbDeviceInfo {
            guid: generate_random_v4_lowercase(random),
            usb_version_major: (usb_version >> 8) as u8,
            usb_version_minor: (usb_version >> 4 & 0xf) as u8,
            usb_version_subminor: (usb_version & 0xf) as u8,
            class_code: device_class,
            subclass_code: device_subclass,
            protocol_code: device_protocol,
            vendor_id,
            product_id,
            device_version_major: (device_version >> 8) as u8,
            device_version_minor: (device_version >> 4 & 0xf) as u8,
            device_version_subminor: (device_version & 0xf) as u8,
            manufacturer_name: Some(String::from_utf16_lossy(manufacturer_string)),
            product_name: Some(String::from_utf16_lossy(product_string)),
            serial_number: Some(String::from_utf16_lossy(serial_number)),
            bus_number,
            port_number,
            ..UsbDeviceInfo::default()
        };
        Self {
            device_info,
            ..Self::default()
        }
    }

    /// `device_info()`.
    pub fn device_info(&self) -> &UsbDeviceInfo {
        &self.device_info
    }

    /// `guid()`: a unique identifier, which stays the same for the lifetime of
    /// this device object.
    pub fn guid(&self) -> &str {
        &self.device_info.guid
    }

    /// `bus_number()`.
    pub fn bus_number(&self) -> u32 {
        self.device_info.bus_number
    }

    /// `port_number()`.
    pub fn port_number(&self) -> u32 {
        self.device_info.port_number
    }

    /// `device_class()`.
    pub fn device_class(&self) -> u8 {
        self.device_info.class_code
    }

    /// `device_subclass()`.
    pub fn device_subclass(&self) -> u8 {
        self.device_info.subclass_code
    }

    /// `device_protocol()`.
    pub fn device_protocol(&self) -> u8 {
        self.device_info.protocol_code
    }

    /// `vendor_id()`.
    pub fn vendor_id(&self) -> u16 {
        self.device_info.vendor_id
    }

    /// `product_id()`.
    pub fn product_id(&self) -> u16 {
        self.device_info.product_id
    }

    /// `usb_version()`: the version as `major << 8 | minor << 4 | subminor`.
    pub fn usb_version(&self) -> u16 {
        get_usb_version(&self.device_info)
    }

    /// `device_version()`: the version as `major << 8 | minor << 4 | subminor`.
    pub fn device_version(&self) -> u16 {
        get_device_version(&self.device_info)
    }

    /// `manufacturer_string()`, or the empty string if there is none.
    pub fn manufacturer_string(&self) -> &str {
        self.device_info
            .manufacturer_name
            .as_deref()
            .unwrap_or_default()
    }

    /// `product_string()`, or the empty string if there is none.
    pub fn product_string(&self) -> &str {
        self.device_info.product_name.as_deref().unwrap_or_default()
    }

    /// `serial_number()`, or the empty string if there is none.
    pub fn serial_number(&self) -> &str {
        self.device_info
            .serial_number
            .as_deref()
            .unwrap_or_default()
    }

    /// `webusb_landing_page()`: the landing page of the WebUSB URL. Empty if
    /// there is none.
    pub fn webusb_landing_page(&self) -> GURL {
        match &self.device_info.webusb_landing_page {
            Some(url) => GURL::from_bytes(&Url::default(), url.url.as_bytes()),
            None => GURL::default(),
        }
    }

    /// `configurations()`.
    pub fn configurations(&self) -> &[UsbConfigurationInfo] {
        &self.device_info.configurations
    }

    /// `GetActiveConfiguration()`: the configuration whose value is the active
    /// one, or `None`.
    pub fn get_active_configuration(&self) -> Option<&UsbConfigurationInfo> {
        self.configurations()
            .iter()
            .find(|config| config.configuration_value == self.device_info.active_configuration)
    }

    /// `device_state_change_in_progress()`: whether a device-wide state change,
    /// such as `SetConfiguration` or `Reset`, is in progress.
    pub fn device_state_change_in_progress(&self) -> bool {
        self.device_state_change_in_progress.get()
    }

    /// `set_device_state_change_in_progress(in_progress)`.
    pub fn set_device_state_change_in_progress(&self, in_progress: bool) {
        self.device_state_change_in_progress.set(in_progress);
    }

    /// `AddObserver(observer)`. Adding the same observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn UsbDeviceObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<dyn UsbDeviceObserver>) {
        self.observer_list.remove(observer);
    }

    /// `handles()`: the open handles, for the subclasses to change.
    pub fn handles(&self) -> RefMut<'_, Vec<Weak<dyn UsbDeviceHandle>>> {
        self.handles.borrow_mut()
    }

    /// `ActiveConfigurationChanged(configuration_value)`. The value is stored
    /// as the `uint8` of the mojom field, so a larger value keeps only its low
    /// eight bits, as in the C++.
    pub fn active_configuration_changed(&mut self, configuration_value: i32) {
        self.device_info.active_configuration = configuration_value as u8;
    }

    /// `NotifyDeviceRemoved()`: tells every observer that the device is gone.
    pub fn notify_device_removed(&self) {
        self.observer_list
            .notify(|observer| observer.on_device_removed(self));
    }

    /// `OnDisconnect()`: closes every open handle. The list is taken out first,
    /// since `handle_closed` changes it.
    pub fn on_disconnect(&self) {
        let handles = std::mem::take(&mut *self.handles.borrow_mut());
        for handle in handles {
            if let Some(handle) = handle.upgrade() {
                handle.close();
            }
        }
    }

    /// `HandleClosed(handle)`: removes the handle from the open list.
    pub fn handle_closed(&self, handle: &dyn UsbDeviceHandle) {
        // The handle may be in the middle of being freed, so it is found by its
        // address, and not by its `Rc`.
        self.handles
            .borrow_mut()
            .retain(|open| !std::ptr::addr_eq(open.as_ptr(), handle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;

    #[test]
    fn device_from_bus_and_port_has_a_guid_and_the_numbers() {
        let device = UsbDevice::new_with_bus_and_port(&SystemRandom, 3, 7);
        assert_eq!(device.bus_number(), 3);
        assert_eq!(device.port_number(), 7);
        assert_eq!(device.guid().len(), 36);
        assert_eq!(device.manufacturer_string(), "");
        assert!(device.webusb_landing_page().spec().is_empty());
    }
}
