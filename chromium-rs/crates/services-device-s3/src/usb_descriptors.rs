// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/usb_descriptors.h` and `usb_descriptors.cc`.
//!
//! Descriptors are read with control transfers. Each transfer reports through
//! a callback, and the callbacks run where the C++ runs them: inside the
//! handle's transfer call, or later when the transfer completes.
//!
//! The mojom `Ptr` types of the C++ are owned values here. The `device_info`
//! of a [`UsbDeviceDescriptor`] is a [`UsbDeviceInfo`] field, and the
//! configurations, interfaces and endpoints are `Vec`s.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbAlternateInterfaceInfo, UsbConfigurationInfo, UsbControlTransferRecipient,
    UsbControlTransferType, UsbDeviceInfo, UsbEndpointInfo, UsbInterfaceInfo,
    UsbSynchronizationType, UsbTransferDirection, UsbTransferStatus, UsbTransferType, UsbUsageType,
};
use services_device_s2::usb_device_handle::{RefCountedBytes, UsbDeviceHandle};
use services_webnn_s1::usb_utils::convert_endpoint_address_to_number;

/// `IndexMap` in the C++: the string index to its string.
pub type IndexMap = BTreeMap<u8, U16String>;

/// `std::u16string`: UTF-16 code units, which the USB string descriptors use.
pub type U16String = Vec<u16>;

// Standard USB requests and descriptor types.
const GET_DESCRIPTOR_REQUEST: u8 = 0x06;

const DEVICE_DESCRIPTOR_TYPE: u8 = 0x01;
const CONFIGURATION_DESCRIPTOR_TYPE: u8 = 0x02;
const STRING_DESCRIPTOR_TYPE: u8 = 0x03;
const INTERFACE_DESCRIPTOR_TYPE: u8 = 0x04;
const ENDPOINT_DESCRIPTOR_TYPE: u8 = 0x05;
const INTERFACE_ASSOCIATION_DESCRIPTOR_TYPE: u8 = 11;

const DEVICE_DESCRIPTOR_LENGTH: usize = 18;
const CONFIGURATION_DESCRIPTOR_LENGTH: usize = 9;
const INTERFACE_DESCRIPTOR_LENGTH: usize = 9;
const ENDPOINT_DESCRIPTOR_LENGTH: usize = 7;
const INTERFACE_ASSOCIATION_DESCRIPTOR_LENGTH: usize = 8;

const CONTROL_TRANSFER_TIMEOUT_MS: u32 = 2000; // 2 seconds

/// `kUsbDeviceTypeDescriptorKey` is not in this file. The C++ string index
/// value 0x0409 is the English (United States) language id.
const DEFAULT_LANGUAGE_ID: u16 = 0x0409;

/// `UsbInterfaceAssociationDescriptor`: one function, as the interface
/// association descriptor gives it. The C++ orders them by `first_interface`
/// only, and so do `PartialEq` and `Ord` here.
#[derive(Clone, Copy, Debug)]
struct UsbInterfaceAssociationDescriptor {
    first_interface: u8,
    interface_count: u8,
}

impl PartialEq for UsbInterfaceAssociationDescriptor {
    fn eq(&self, other: &Self) -> bool {
        self.first_interface == other.first_interface
    }
}

impl Eq for UsbInterfaceAssociationDescriptor {}

/// `UsbInterfaceAssociationDescriptor::operator<`: orders by `first_interface`.
impl PartialOrd for UsbInterfaceAssociationDescriptor {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for UsbInterfaceAssociationDescriptor {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.first_interface.cmp(&other.first_interface)
    }
}

/// `CombinedInterfaceInfo`: an interface and one of its alternate settings.
#[derive(Clone, Copy, Debug, Default)]
pub struct CombinedInterfaceInfo<'a> {
    /// `interface`: the interface, or `None`.
    pub interface: Option<&'a UsbInterfaceInfo>,
    /// `alternate`: the alternate setting, or `None`.
    pub alternate: Option<&'a UsbAlternateInterfaceInfo>,
}

impl<'a> CombinedInterfaceInfo<'a> {
    /// `CombinedInterfaceInfo(interface, alternate)`.
    pub fn new(
        interface: Option<&'a UsbInterfaceInfo>,
        alternate: Option<&'a UsbAlternateInterfaceInfo>,
    ) -> Self {
        Self {
            interface,
            alternate,
        }
    }

    /// `IsValid()`: both parts are set.
    pub fn is_valid(&self) -> bool {
        self.interface.is_some() && self.alternate.is_some()
    }
}

/// `UsbDeviceDescriptor`: the device descriptor, and the device information
/// that the configuration descriptors add to it.
#[derive(Debug, Default)]
pub struct UsbDeviceDescriptor {
    pub i_manufacturer: u8,
    pub i_product: u8,
    pub i_serial_number: u8,
    pub num_configurations: u8,
    pub device_info: UsbDeviceInfo,
}

/// The shared slot for a [`UsbDeviceDescriptor`] that the configuration reads
/// fill in. The C++ passes a raw pointer to it, which is valid until the
/// barrier closure runs. The slot is empty after that.
type DescriptorSlot = Rc<RefCell<Option<Box<UsbDeviceDescriptor>>>>;

impl UsbDeviceDescriptor {
    /// `UsbDeviceDescriptor()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Parse(buffer)`. Parses the USB descriptors in `buffer`. Any
    /// configuration descriptors found are added to the `device_info`. A
    /// device descriptor populates the fields of this struct. This may be
    /// called more than once, for buffers that each contain a configuration
    /// descriptor.
    ///
    /// Returns `false` at the first descriptor that is malformed. The
    /// descriptors before it stay in this struct.
    pub fn parse(&mut self, mut buffer: &[u8]) -> bool {
        // The index of the last configuration in `device_info.configurations`.
        let mut last_config: Option<usize> = None;
        // The index of the last interface in that configuration.
        let mut last_interface: Option<usize> = None;
        // The index of the last endpoint in that interface's first alternate.
        let mut last_endpoint: Option<usize> = None;

        while !buffer.is_empty() {
            if buffer.len() < 2 {
                return false;
            }
            let length = usize::from(at(buffer, 0));
            if length < 2 || length > buffer.len() {
                return false;
            }
            let data = &buffer[..length];
            buffer = &buffer[length..];

            match at(data, 1) /* bDescriptorType */ {
                DEVICE_DESCRIPTOR_TYPE => {
                    if !self.device_info.configurations.is_empty()
                        || length < DEVICE_DESCRIPTOR_LENGTH
                    {
                        return false;
                    }
                    let info = &mut self.device_info;
                    info.usb_version_minor = at(data, 2) >> 4 & 0xf;
                    info.usb_version_subminor = at(data, 2) & 0xf;
                    info.usb_version_major = at(data, 3);
                    info.class_code = at(data, 4);
                    info.subclass_code = at(data, 5);
                    info.protocol_code = at(data, 6);
                    info.vendor_id = u16_le(data, 8);
                    info.product_id = u16_le(data, 10);
                    info.device_version_minor = at(data, 12) >> 4 & 0xf;
                    info.device_version_subminor = at(data, 12) & 0xf;
                    info.device_version_major = at(data, 13);
                    self.i_manufacturer = at(data, 14);
                    self.i_product = at(data, 15);
                    self.i_serial_number = at(data, 16);
                    self.num_configurations = at(data, 17);
                }
                CONFIGURATION_DESCRIPTOR_TYPE => {
                    if length < CONFIGURATION_DESCRIPTOR_LENGTH {
                        return false;
                    }
                    if let Some(config) = last_config {
                        if let Some(config) = self.device_info.configurations.get_mut(config) {
                            assign_first_interface_numbers(config);
                            aggregate_interfaces_for_config(config);
                        }
                    }
                    self.device_info
                        .configurations
                        .push(build_usb_configuration_info_from_descriptor(data));
                    last_config = self.device_info.configurations.len().checked_sub(1);
                    last_interface = None;
                    last_endpoint = None;
                }
                INTERFACE_DESCRIPTOR_TYPE => {
                    let Some(config) = last_config.and_then(|c| {
                        self.device_info.configurations.get_mut(c)
                    }) else {
                        return false;
                    };
                    if length < INTERFACE_DESCRIPTOR_LENGTH {
                        return false;
                    }
                    config
                        .interfaces
                        .push(build_usb_interface_info_from_descriptor(data));
                    last_interface = config.interfaces.len().checked_sub(1);
                    last_endpoint = None;
                }
                ENDPOINT_DESCRIPTOR_TYPE => {
                    let Some(interface) = last_interface.and_then(|i| {
                        last_config
                            .and_then(|c| self.device_info.configurations.get_mut(c))
                            .and_then(|config| config.interfaces.get_mut(i))
                    }) else {
                        return false;
                    };
                    if length < ENDPOINT_DESCRIPTOR_LENGTH {
                        return false;
                    }
                    let Some(alternate) = interface.alternates.first_mut() else {
                        return false;
                    };
                    alternate
                        .endpoints
                        .push(build_usb_endpoint_info_from_descriptor(data));
                    last_endpoint = alternate.endpoints.len().checked_sub(1);
                }
                _ => {
                    // Append unknown descriptor types to the `extra_data` field
                    // of the last endpoint, else of the last interface, else of
                    // the last configuration.
                    if let Some(config) =
                        last_config.and_then(|c| self.device_info.configurations.get_mut(c))
                    {
                        match last_interface {
                            None => config.extra_data.extend_from_slice(data),
                            Some(interface_index) => {
                                let interface = config.interfaces.get_mut(interface_index);
                                if let Some(alternate) =
                                    interface.and_then(|i| i.alternates.first_mut())
                                {
                                    match last_endpoint {
                                        Some(endpoint_index) => {
                                            if let Some(endpoint) =
                                                alternate.endpoints.get_mut(endpoint_index)
                                            {
                                                endpoint.extra_data.extend_from_slice(data);
                                            }
                                        }
                                        None => alternate.extra_data.extend_from_slice(data),
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(config) = last_config {
            if let Some(config) = self.device_info.configurations.get_mut(config) {
                assign_first_interface_numbers(config);
                aggregate_interfaces_for_config(config);
            }
        }

        true
    }
}

/// `ParseInterfaceAssociationDescriptors(buffer, functions)`: appends the
/// interface association descriptors in `buffer` to `functions`.
fn parse_interface_association_descriptors(
    buffer: &[u8],
    functions: &mut Vec<UsbInterfaceAssociationDescriptor>,
) {
    let mut pos = 0usize;
    while pos < buffer.len() {
        // All descriptors must be at least 2 bytes, so that the length and the
        // type can be read.
        let remaining = &buffer[pos..];
        if remaining.len() < 2 {
            return;
        }
        let length = usize::from(at(remaining, 0));
        if length > remaining.len() {
            return;
        }
        // A descriptor of length 0 ends the parsing.
        if length == 0 {
            return;
        }
        if at(remaining, 1) == INTERFACE_ASSOCIATION_DESCRIPTOR_TYPE
            && length == INTERFACE_ASSOCIATION_DESCRIPTOR_LENGTH
        {
            functions.push(UsbInterfaceAssociationDescriptor {
                first_interface: at(remaining, 2),
                interface_count: at(remaining, 3),
            });
        }
        pos += length;
    }
}

/// `base::BarrierClosure(count, done)`: `done` runs when the returned closure
/// has been run `count` times.
fn barrier_closure(count: usize, done: Box<dyn FnOnce()>) -> Rc<dyn Fn()> {
    let left = Cell::new(count);
    let done = RefCell::new(Some(done));
    Rc::new(move || {
        let remaining = left.get().saturating_sub(1);
        left.set(remaining);
        if remaining == 0 {
            let done = done.borrow_mut().take();
            if let Some(done) = done {
                done();
            }
        }
    })
}

/// Allocates a zeroed transfer buffer, `base::MakeRefCounted<RefCountedBytes>(n)`.
fn new_bytes(size: usize) -> RefCountedBytes {
    Rc::new(RefCell::new(vec![0u8; size]))
}

/// `(descriptor_type << 8) | index`, the `wValue` of a `GET_DESCRIPTOR`.
fn descriptor_value(descriptor_type: u8, index: u8) -> u16 {
    (u16::from(descriptor_type) << 8) | u16::from(index)
}

/// Copies the first `length` bytes of a transfer buffer. A `length` larger
/// than the buffer is cut to the buffer, where the C++ `first()` would CHECK.
fn with_first_bytes<R>(buffer: &RefCountedBytes, length: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    let bytes = buffer.borrow();
    let end = length.min(bytes.len());
    f(&bytes[..end])
}

/// Reads one byte of `data`, or 0 past its end. The C++ reads these bytes
/// under DCHECKs that the caller's length checks ensure.
fn at(data: &[u8], index: usize) -> u8 {
    data.get(index).copied().unwrap_or(0)
}

/// `base::U16FromLittleEndian(data.subspan<index, 2>())`. Zero past the end.
fn u16_le(data: &[u8], index: usize) -> u16 {
    u16::from_le_bytes([at(data, index), at(data, index + 1)])
}

/// `OnDoneReadingConfigDescriptors`: passes on the device descriptor if every
/// configuration was read.
fn on_done_reading_config_descriptors(
    desc: DescriptorSlot,
    callback: Box<dyn FnOnce(Option<Box<UsbDeviceDescriptor>>)>,
) {
    let desc = desc.borrow_mut().take();
    match desc {
        Some(desc)
            if usize::from(desc.num_configurations) == desc.device_info.configurations.len() =>
        {
            callback(Some(desc));
        }
        _ => {
            // The C++ logs "Failed to read all configuration descriptors".
            callback(None);
        }
    }
}

/// `OnReadConfigDescriptor`: parses one whole configuration descriptor.
fn on_read_config_descriptor(
    desc: DescriptorSlot,
    closure: Rc<dyn Fn()>,
    status: UsbTransferStatus,
    buffer: RefCountedBytes,
    length: usize,
) {
    if status == UsbTransferStatus::COMPLETED {
        with_first_bytes(&buffer, length, |data| {
            if let Some(desc) = desc.borrow_mut().as_mut() {
                // A parse error is logged in the C++ and the device goes on.
                let _ = desc.parse(data);
            }
        });
    }
    // The C++ logs "Failed to read configuration descriptor" on error.
    closure();
}

/// `OnReadConfigDescriptorHeader`: reads the length of a configuration, and
/// then reads the whole configuration descriptor.
fn on_read_config_descriptor_header(
    device_handle: Rc<dyn UsbDeviceHandle>,
    desc: DescriptorSlot,
    index: u8,
    closure: Rc<dyn Fn()>,
    status: UsbTransferStatus,
    header: RefCountedBytes,
    length: usize,
) {
    if status == UsbTransferStatus::COMPLETED && length == CONFIGURATION_DESCRIPTOR_LENGTH {
        let total_length = u16_le(&header.borrow(), 2);
        let buffer = new_bytes(usize::from(total_length));
        device_handle.control_transfer(
            UsbTransferDirection::INBOUND,
            UsbControlTransferType::STANDARD,
            UsbControlTransferRecipient::DEVICE,
            GET_DESCRIPTOR_REQUEST,
            descriptor_value(CONFIGURATION_DESCRIPTOR_TYPE, index),
            0,
            buffer,
            CONTROL_TRANSFER_TIMEOUT_MS,
            Box::new(move |status, buffer, length| {
                on_read_config_descriptor(desc, closure, status, buffer, length)
            }),
        );
    } else {
        // The C++ logs "Failed to read length for configuration".
        closure();
    }
}

/// `OnReadDeviceDescriptor`: parses the device descriptor, and then reads the
/// configurations that it lists.
fn on_read_device_descriptor(
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(Option<Box<UsbDeviceDescriptor>>)>,
    status: UsbTransferStatus,
    buffer: RefCountedBytes,
    length: usize,
) {
    if status != UsbTransferStatus::COMPLETED {
        // The C++ logs "Failed to read device descriptor".
        callback(None);
        return;
    }

    let mut desc = Box::new(UsbDeviceDescriptor::new());
    let parsed = with_first_bytes(&buffer, length, |data| desc.parse(data));
    if !parsed {
        // The C++ logs "Device descriptor parsing error".
        callback(None);
        return;
    }

    if desc.num_configurations == 0 {
        callback(Some(desc));
        return;
    }

    let num_configurations = desc.num_configurations;
    let slot: DescriptorSlot = Rc::new(RefCell::new(Some(desc)));
    let done_slot = slot.clone();
    let closure = barrier_closure(
        usize::from(num_configurations),
        Box::new(move || on_done_reading_config_descriptors(done_slot, callback)),
    );
    for i in 0..num_configurations {
        let header = new_bytes(CONFIGURATION_DESCRIPTOR_LENGTH);
        let device = device_handle.clone();
        let slot = slot.clone();
        let closure = closure.clone();
        device_handle.control_transfer(
            UsbTransferDirection::INBOUND,
            UsbControlTransferType::STANDARD,
            UsbControlTransferRecipient::DEVICE,
            GET_DESCRIPTOR_REQUEST,
            descriptor_value(CONFIGURATION_DESCRIPTOR_TYPE, i),
            0,
            header,
            CONTROL_TRANSFER_TIMEOUT_MS,
            Box::new(move |status, header, length| {
                on_read_config_descriptor_header(device, slot, i, closure, status, header, length)
            }),
        );
    }
}

/// `StoreStringDescriptor`: stores a string in the entry for `key`.
fn store_string_descriptor(
    index_map: Rc<RefCell<IndexMap>>,
    key: u8,
    callback: Rc<dyn Fn()>,
    string: U16String,
) {
    if let Some(value) = index_map.borrow_mut().get_mut(&key) {
        *value = string;
    }
    callback();
}

/// `OnReadStringDescriptor`: parses the string, or gives an empty string when
/// the transfer failed or the descriptor is malformed.
fn on_read_string_descriptor(
    callback: Box<dyn FnOnce(U16String)>,
    status: UsbTransferStatus,
    buffer: RefCountedBytes,
    length: usize,
) {
    if status == UsbTransferStatus::COMPLETED {
        let mut string = U16String::new();
        let ok = with_first_bytes(&buffer, length, |data| {
            parse_usb_string_descriptor(data, &mut string)
        });
        if ok {
            callback(string);
            return;
        }
    }
    callback(U16String::new());
}

/// `ReadStringDescriptor`: reads the string with `index` in `language_id`.
fn read_string_descriptor(
    device_handle: Rc<dyn UsbDeviceHandle>,
    index: u8,
    language_id: u16,
    callback: Box<dyn FnOnce(U16String)>,
) {
    let buffer = new_bytes(255);
    device_handle.control_transfer(
        UsbTransferDirection::INBOUND,
        UsbControlTransferType::STANDARD,
        UsbControlTransferRecipient::DEVICE,
        GET_DESCRIPTOR_REQUEST,
        descriptor_value(STRING_DESCRIPTOR_TYPE, index),
        language_id,
        buffer,
        CONTROL_TRANSFER_TIMEOUT_MS,
        Box::new(move |status, buffer, length| {
            on_read_string_descriptor(callback, status, buffer, length)
        }),
    );
}

/// `OnReadLanguageIds`: reads each string in the first language that the
/// device lists. English is the default.
fn on_read_language_ids(
    device_handle: Rc<dyn UsbDeviceHandle>,
    index_map: IndexMap,
    callback: Box<dyn FnOnce(IndexMap)>,
    languages: U16String,
) {
    // Default to English unless the device provides a language, and then pick
    // the first one.
    let language_id = languages.first().copied().unwrap_or(DEFAULT_LANGUAGE_ID);

    let keys: Vec<u8> = index_map.keys().copied().collect();
    let index_map = Rc::new(RefCell::new(index_map));
    let done_map = index_map.clone();
    let barrier = barrier_closure(
        keys.len(),
        Box::new(move || {
            let map = std::mem::take(&mut *done_map.borrow_mut());
            callback(map);
        }),
    );
    for key in keys {
        let store_map = index_map.clone();
        let store_barrier = barrier.clone();
        read_string_descriptor(
            device_handle.clone(),
            key,
            language_id,
            Box::new(move |string| store_string_descriptor(store_map, key, store_barrier, string)),
        );
    }
}

/// `ParseUsbStringDescriptor(descriptor, output)`: parses a USB string
/// descriptor into `output`. Returns `false` if the descriptor is malformed.
pub fn parse_usb_string_descriptor(descriptor: &[u8], output: &mut U16String) -> bool {
    let Some((header, body)) = descriptor.split_at_checked(2) else {
        return false;
    };
    let [length, descriptor_type] = header else {
        return false;
    };
    if *descriptor_type != STRING_DESCRIPTOR_TYPE {
        return false;
    }

    // Let the device return a buffer larger than the actual string, but prefer
    // the length that the descriptor reports.
    let length_bytes = usize::from(*length).min(header.len() + body.len());
    // The header's size is included in the length. If not, it is malformed.
    if length_bytes < header.len() {
        return false;
    }
    let body_bytes = length_bytes - header.len();
    let body_chars = body_bytes / 2;

    // The string is returned by the device in UTF-16LE.
    let usable = body.get(..body_chars * 2).unwrap_or(&[]);
    *output = usable
        .chunks_exact(2)
        .map(|pair| match pair {
            [low, high] => u16::from_le_bytes([*low, *high]),
            _ => 0,
        })
        .collect();
    true
}

/// `ReadUsbStringDescriptors`: fills in each string of `index_map` that is
/// listed in it, then passes the map to `callback`.
pub fn read_usb_string_descriptors(
    device_handle: Rc<dyn UsbDeviceHandle>,
    index_map: IndexMap,
    callback: Box<dyn FnOnce(IndexMap)>,
) {
    if index_map.is_empty() {
        callback(index_map);
        return;
    }

    read_string_descriptor(
        device_handle.clone(),
        0,
        0,
        Box::new(move |languages| {
            on_read_language_ids(device_handle, index_map, callback, languages)
        }),
    );
}

/// `ReadUsbDescriptors(device_handle, callback)`: reads the device descriptor,
/// and then each configuration. The callback gets `None` if anything fails.
pub fn read_usb_descriptors(
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(Option<Box<UsbDeviceDescriptor>>)>,
) {
    let buffer = new_bytes(DEVICE_DESCRIPTOR_LENGTH);
    let device = device_handle.clone();
    device_handle.control_transfer(
        UsbTransferDirection::INBOUND,
        UsbControlTransferType::STANDARD,
        UsbControlTransferRecipient::DEVICE,
        GET_DESCRIPTOR_REQUEST,
        descriptor_value(DEVICE_DESCRIPTOR_TYPE, 0),
        0,
        buffer,
        CONTROL_TRANSFER_TIMEOUT_MS,
        Box::new(move |status, buffer, length| {
            on_read_device_descriptor(device, callback, status, buffer, length)
        }),
    );
}

/// `BuildUsbEndpointInfoPtr(data)`: the endpoint of an endpoint descriptor.
pub fn build_usb_endpoint_info_from_descriptor(data: &[u8]) -> UsbEndpointInfo {
    build_usb_endpoint_info(
        at(data, 2),     // bEndpointAddress
        at(data, 3),     // bmAttributes
        u16_le(data, 4), // wMaxPacketSize
        at(data, 6),     // bInterval
    )
}

/// `BuildUsbEndpointInfoPtr(address, attributes, maximum_packet_size,
/// polling_interval)`. The fields are defined in Table 9-24 of the USB 3.1
/// Specification.
pub fn build_usb_endpoint_info(
    address: u8,
    attributes: u8,
    maximum_packet_size: u16,
    polling_interval: u8,
) -> UsbEndpointInfo {
    let mut endpoint = UsbEndpointInfo {
        endpoint_number: convert_endpoint_address_to_number(address),
        ..UsbEndpointInfo::default()
    };

    endpoint.direction = match address & 0x80 {
        0x80 => UsbTransferDirection::INBOUND,
        _ => UsbTransferDirection::OUTBOUND,
    };

    endpoint.r#type = match attributes & 0x03 {
        0x00 => UsbTransferType::CONTROL,
        0x01 => UsbTransferType::ISOCHRONOUS,
        0x02 => UsbTransferType::BULK,
        _ => UsbTransferType::INTERRUPT,
    };

    endpoint.synchronization_type = match attributes & 0x0F {
        // Isochronous endpoints only.
        0x05 => UsbSynchronizationType::ASYNCHRONOUS,
        0x09 => UsbSynchronizationType::ADAPTIVE,
        0x0D => UsbSynchronizationType::SYNCHRONOUS,
        _ => UsbSynchronizationType::NONE,
    };

    endpoint.usage_type = match attributes & 0x33 {
        // Isochronous endpoint usages.
        0x01 => UsbUsageType::DATA,
        0x11 => UsbUsageType::FEEDBACK,
        0x21 => UsbUsageType::EXPLICIT_FEEDBACK,
        // Interrupt endpoint usages.
        0x03 => UsbUsageType::PERIODIC,
        0x13 => UsbUsageType::NOTIFICATION,
        _ => UsbUsageType::RESERVED,
    };

    endpoint.packet_size = u32::from(maximum_packet_size);
    endpoint.polling_interval = polling_interval;

    endpoint
}

/// `BuildUsbInterfaceInfoPtr(data)`: the interface of an interface descriptor.
pub fn build_usb_interface_info_from_descriptor(data: &[u8]) -> UsbInterfaceInfo {
    build_usb_interface_info(
        at(data, 2), // bInterfaceNumber
        at(data, 3), // bAlternateSetting
        at(data, 5), // bInterfaceClass
        at(data, 6), // bInterfaceSubClass
        at(data, 7), // bInterfaceProtocol
    )
}

/// `BuildUsbInterfaceInfoPtr(interface_number, alternate_setting, class,
/// subclass, protocol)`.
pub fn build_usb_interface_info(
    interface_number: u8,
    alternate_setting: u8,
    interface_class: u8,
    interface_subclass: u8,
    interface_protocol: u8,
) -> UsbInterfaceInfo {
    let alternate = UsbAlternateInterfaceInfo {
        alternate_setting,
        class_code: interface_class,
        subclass_code: interface_subclass,
        protocol_code: interface_protocol,
        ..UsbAlternateInterfaceInfo::default()
    };
    UsbInterfaceInfo {
        interface_number,
        first_interface: interface_number,
        alternates: vec![alternate],
    }
}

/// `AggregateInterfacesForConfig`: merges the interfaces that share an
/// interface number, so that each interface lists its alternate settings.
pub fn aggregate_interfaces_for_config(config: &mut UsbConfigurationInfo) {
    let interfaces = std::mem::take(&mut config.interfaces);
    // The index in `config.interfaces` of the interface for each number.
    let mut interface_map: BTreeMap<u8, usize> = BTreeMap::new();

    for iface in interfaces {
        match interface_map.get(&iface.interface_number).copied() {
            None => {
                // The first time this interface number is seen, so add a new
                // interface and map the number.
                interface_map.insert(iface.interface_number, config.interfaces.len());
                config.interfaces.push(iface);
            }
            Some(index) => {
                // Only the first alternate of a later interface is moved, as in
                // the C++. The other alternates are dropped with the interface.
                if let Some(alternate) = iface.alternates.into_iter().next() {
                    if let Some(existing) = config.interfaces.get_mut(index) {
                        existing.alternates.push(alternate);
                    }
                }
            }
        }
    }
}

/// `FindInterfaceInfoFromConfig`: the interface with `interface_number`, and
/// its alternate setting `alternate_setting`.
pub fn find_interface_info_from_config(
    config: Option<&UsbConfigurationInfo>,
    interface_number: u8,
    alternate_setting: u8,
) -> CombinedInterfaceInfo<'_> {
    let mut interface_info = CombinedInterfaceInfo::default();
    let Some(config) = config else {
        return interface_info;
    };

    for iface in &config.interfaces {
        if iface.interface_number == interface_number {
            interface_info.interface = Some(iface);

            for alternate in &iface.alternates {
                if alternate.alternate_setting == alternate_setting {
                    interface_info.alternate = Some(alternate);
                    break;
                }
            }
        }
    }
    interface_info
}

/// `BuildUsbConfigurationInfoPtr(data)`: the configuration of a configuration
/// descriptor.
pub fn build_usb_configuration_info_from_descriptor(data: &[u8]) -> UsbConfigurationInfo {
    build_usb_configuration_info(
        at(data, 5),             // bConfigurationValue
        at(data, 7) & 0x02 != 0, // bmAttributes: self powered
        at(data, 7) & 0x04 != 0, // bmAttributes: remote wakeup
        at(data, 8),             // bMaxPower
    )
}

/// `BuildUsbConfigurationInfoPtr(configuration_value, self_powered,
/// remote_wakeup, maximum_power)`.
pub fn build_usb_configuration_info(
    configuration_value: u8,
    self_powered: bool,
    remote_wakeup: bool,
    maximum_power: u8,
) -> UsbConfigurationInfo {
    UsbConfigurationInfo {
        configuration_value,
        self_powered,
        remote_wakeup,
        maximum_power,
        ..UsbConfigurationInfo::default()
    }
}

/// `AssignFirstInterfaceNumbers`: sets `first_interface` of each interface to
/// the first interface of its function, from the interface association
/// descriptors of the configuration.
pub fn assign_first_interface_numbers(config: &mut UsbConfigurationInfo) {
    let mut functions: Vec<UsbInterfaceAssociationDescriptor> = Vec::new();
    parse_interface_association_descriptors(&config.extra_data, &mut functions);
    for interface in &config.interfaces {
        if let Some(alternate) = interface.alternates.first() {
            parse_interface_association_descriptors(&alternate.extra_data, &mut functions);
            for endpoint in &alternate.endpoints {
                parse_interface_association_descriptors(&endpoint.extra_data, &mut functions);
            }
        }
    }

    // libusb has collected interface association descriptors in the
    // `extra_data` fields of other descriptor types. This may have disturbed
    // their order, but sorting by `first_interface` should fix it. The C++
    // `std::sort` does not keep equal elements in order. This keeps them in
    // the order in which they were found.
    functions.sort();

    let mut remaining_interfaces: u8 = 0;
    let mut function_index = 0usize;
    let mut interface_index = 0usize;
    while interface_index < config.interfaces.len() {
        if remaining_interfaces > 0 {
            // Continuation of a previous function. Tag all alternate interfaces,
            // which are guaranteed to be contiguous.
            let Some(function) = functions.get(function_index).copied() else {
                return;
            };
            let Some(interface_number) = config
                .interfaces
                .get(interface_index)
                .map(|iface| iface.interface_number)
            else {
                return;
            };
            while let Some(iface) = config.interfaces.get_mut(interface_index) {
                if iface.interface_number != interface_number {
                    break;
                }
                iface.first_interface = function.first_interface;
                interface_index += 1;
            }
            remaining_interfaces -= 1;
            if remaining_interfaces == 0 {
                function_index += 1;
            }
        } else if let Some(function) = functions.get(function_index).copied().filter(|function| {
            config
                .interfaces
                .get(interface_index)
                .is_some_and(|iface| iface.interface_number == function.first_interface)
        }) {
            // Start of a new function.
            if let Some(iface) = config.interfaces.get_mut(interface_index) {
                iface.first_interface = function.first_interface;
            }
            if function.interface_count > 1 {
                remaining_interfaces = function.interface_count - 1;
            } else {
                function_index += 1;
            }
            interface_index += 1;
        } else {
            // Unassociated interfaces already have `first_interface` set to
            // `interface_number`.
            interface_index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_handle::{ControlKey, FakeHandle};
    use chromium_mojom::services::device::public::mojom::usb_device::{
        UsbControlTransferRecipient, UsbControlTransferType, UsbSynchronizationType,
        UsbTransferDirection, UsbTransferType, UsbUsageType,
    };
    use std::cell::RefCell;

    // clang-format off
    const DEVICE_DESCRIPTOR: [u8; 18] = [
        0x12, 0x01, 0x10, 0x03, 0xFF, 0xFF, 0xFF, 0x09, 0x34, 0x12, 0x78, 0x56, 0x00, 0x01, 0x01,
        0x02, 0x03, 0x02,
    ];

    const CONFIG1_DESCRIPTOR: [u8; 56] = [
        // Config 1
        0x09, 0x02, 0x38, 0x00, 0x02, 0x01, 0x01, 0x01, 0x10,
        // Interface Association (0 + 1)
        0x08, 0x0B, 0x00, 0x02, 0xFF, 0xFF, 0xFF, 0x00, // Interface 0
        0x09, 0x04, 0x00, 0x00, 0x03, 0x12, 0x34, 0x56, 0x02, // Endpoint 1 IN
        0x07, 0x05, 0x81, 0x02, 0x00, 0x02, 0x00, // Endpoint 2 IN
        0x07, 0x05, 0x82, 0x03, 0x00, 0x02, 0x04, // Endpoint 3 OUT
        0x07, 0x05, 0x03, 0x13, 0x00, 0x02, 0x04, // Interface 1
        0x09, 0x04, 0x01, 0x00, 0x00, 0x78, 0x9A, 0xAB, 0x03,
    ];

    const CONFIG2_DESCRIPTOR: [u8; 41] = [
        // Config 2
        0x09, 0x02, 0x29, 0x00, 0x01, 0x02, 0x04, 0x03, 0x20,
        // Interface 0 (alternate 0)
        0x09, 0x04, 0x00, 0x00, 0x00, 0xCD, 0xEF, 0x01, 0x04,
        // Interface 0 (alternate 1)
        0x09, 0x04, 0x00, 0x01, 0x02, 0xCD, 0xEF, 0x01, 0x05, // Endpoint 1 IN
        0x07, 0x05, 0x81, 0x01, 0x00, 0x04, 0x08, // Endpoint 2 OUT
        0x07, 0x05, 0x02, 0x11, 0x00, 0x04, 0x08,
    ];
    // clang-format on

    fn expect_config1_info(config: &UsbConfigurationInfo) {
        // Config 1
        assert_eq!(config.configuration_value, 1);
        assert!(!config.self_powered);
        assert!(!config.remote_wakeup);
        assert_eq!(config.maximum_power, 16);
        assert_eq!(config.interfaces.len(), 2);
        assert_eq!(config.extra_data.len(), 8);
        // Interface 0
        assert_eq!(config.interfaces[0].interface_number, 0);
        assert_eq!(config.interfaces[0].first_interface, 0);
        let alternate = &config.interfaces[0].alternates[0];
        assert_eq!(alternate.alternate_setting, 0);
        assert_eq!(alternate.class_code, 0x12);
        assert_eq!(alternate.subclass_code, 0x34);
        assert_eq!(alternate.protocol_code, 0x56);
        assert_eq!(alternate.endpoints.len(), 3);
        assert_eq!(alternate.extra_data.len(), 0);

        // Endpoint 1 IN
        let endpoint = &alternate.endpoints[0];
        assert_eq!(endpoint.endpoint_number, 0x01);
        assert_eq!(endpoint.direction, UsbTransferDirection::INBOUND);
        assert_eq!(endpoint.packet_size, 512);
        assert_eq!(endpoint.synchronization_type, UsbSynchronizationType::NONE);
        assert_eq!(endpoint.r#type, UsbTransferType::BULK);
        assert_eq!(endpoint.usage_type, UsbUsageType::RESERVED);
        assert_eq!(endpoint.polling_interval, 0);
        assert_eq!(endpoint.extra_data.len(), 0);
        // Endpoint 2 IN
        let endpoint = &alternate.endpoints[1];
        assert_eq!(endpoint.endpoint_number, 0x02);
        assert_eq!(endpoint.direction, UsbTransferDirection::INBOUND);
        assert_eq!(endpoint.packet_size, 512);
        assert_eq!(endpoint.synchronization_type, UsbSynchronizationType::NONE);
        assert_eq!(endpoint.r#type, UsbTransferType::INTERRUPT);
        assert_eq!(endpoint.usage_type, UsbUsageType::PERIODIC);
        assert_eq!(endpoint.polling_interval, 4);
        assert_eq!(endpoint.extra_data.len(), 0);
        // Endpoint 3 OUT
        let endpoint = &alternate.endpoints[2];
        assert_eq!(endpoint.endpoint_number, 0x03);
        assert_eq!(endpoint.direction, UsbTransferDirection::OUTBOUND);
        assert_eq!(
            config.interfaces[0].alternates[0].endpoints[2].packet_size,
            512
        );
        assert_eq!(endpoint.synchronization_type, UsbSynchronizationType::NONE);
        assert_eq!(endpoint.r#type, UsbTransferType::INTERRUPT);
        assert_eq!(endpoint.usage_type, UsbUsageType::NOTIFICATION);
        assert_eq!(endpoint.polling_interval, 4);
        assert_eq!(endpoint.extra_data.len(), 0);
        // Interface 1
        assert_eq!(config.interfaces[1].interface_number, 1);
        assert_eq!(config.interfaces[1].first_interface, 0);
        assert_eq!(config.interfaces[1].alternates[0].alternate_setting, 0);
        assert_eq!(config.interfaces[1].alternates[0].class_code, 0x78);
        assert_eq!(config.interfaces[1].alternates[0].subclass_code, 0x9A);
        assert_eq!(config.interfaces[1].alternates[0].protocol_code, 0xAB);
        assert_eq!(config.interfaces[1].alternates[0].endpoints.len(), 0);
        assert_eq!(config.interfaces[1].alternates[0].extra_data.len(), 0);
    }

    fn expect_config2_info(config: &UsbConfigurationInfo) {
        // Config 2
        assert_eq!(config.configuration_value, 2);
        assert!(config.self_powered);
        assert!(!config.remote_wakeup);
        assert_eq!(config.maximum_power, 32);
        assert_eq!(config.interfaces.len(), 1);
        assert_eq!(config.interfaces[0].alternates.len(), 2);
        assert_eq!(config.extra_data.len(), 0);
        // Interface 0
        assert_eq!(config.interfaces[0].interface_number, 0);
        assert_eq!(config.interfaces[0].alternates[0].alternate_setting, 0);
        assert_eq!(config.interfaces[0].alternates[0].class_code, 0xCD);
        assert_eq!(config.interfaces[0].alternates[0].subclass_code, 0xEF);
        assert_eq!(config.interfaces[0].alternates[0].protocol_code, 0x01);
        assert_eq!(config.interfaces[0].alternates[0].endpoints.len(), 0);
        assert_eq!(config.interfaces[0].alternates[0].extra_data.len(), 0);
        assert_eq!(config.interfaces[0].first_interface, 0);
        // Interface 0 (alternate 1)
        let alternate = &config.interfaces[0].alternates[1];
        assert_eq!(alternate.alternate_setting, 1);
        assert_eq!(alternate.class_code, 0xCD);
        assert_eq!(alternate.subclass_code, 0xEF);
        assert_eq!(alternate.protocol_code, 0x01);
        assert_eq!(alternate.endpoints.len(), 2);
        assert_eq!(alternate.extra_data.len(), 0);
        // Endpoint 1 IN
        let endpoint = &alternate.endpoints[0];
        assert_eq!(endpoint.endpoint_number, 0x01);
        assert_eq!(endpoint.direction, UsbTransferDirection::INBOUND);
        assert_eq!(endpoint.packet_size, 1024);
        assert_eq!(endpoint.synchronization_type, UsbSynchronizationType::NONE);
        assert_eq!(endpoint.r#type, UsbTransferType::ISOCHRONOUS);
        assert_eq!(endpoint.usage_type, UsbUsageType::DATA);
        assert_eq!(endpoint.polling_interval, 8);
        assert_eq!(endpoint.extra_data.len(), 0);
        // Endpoint 2 OUT
        let endpoint = &alternate.endpoints[1];
        assert_eq!(endpoint.endpoint_number, 0x02);
        assert_eq!(endpoint.direction, UsbTransferDirection::OUTBOUND);
        assert_eq!(endpoint.packet_size, 1024);
        assert_eq!(endpoint.synchronization_type, UsbSynchronizationType::NONE);
        assert_eq!(endpoint.r#type, UsbTransferType::ISOCHRONOUS);
        assert_eq!(endpoint.usage_type, UsbUsageType::FEEDBACK);
        assert_eq!(endpoint.polling_interval, 8);
        assert_eq!(endpoint.extra_data.len(), 0);
    }

    fn expect_device_descriptor(descriptor: &UsbDeviceDescriptor) {
        // Device
        assert_eq!(descriptor.device_info.usb_version_major, 0x03);
        assert_eq!(descriptor.device_info.usb_version_minor, 0x01);
        assert_eq!(descriptor.device_info.usb_version_subminor, 0x00);
        assert_eq!(descriptor.device_info.class_code, 0xFF);
        assert_eq!(descriptor.device_info.subclass_code, 0xFF);
        assert_eq!(descriptor.device_info.protocol_code, 0xFF);
        assert_eq!(descriptor.device_info.vendor_id, 0x1234);
        assert_eq!(descriptor.device_info.product_id, 0x5678);
        assert_eq!(descriptor.device_info.device_version_major, 0x01);
        assert_eq!(descriptor.device_info.device_version_minor, 0x00);
        assert_eq!(descriptor.device_info.device_version_subminor, 0x00);
        assert_eq!(descriptor.device_info.configurations.len(), 2);
        expect_config1_info(&descriptor.device_info.configurations[0]);
        expect_config2_info(&descriptor.device_info.configurations[1]);
    }

    fn std_get(value: u16, index: u16) -> ControlKey {
        ControlKey {
            direction: UsbTransferDirection::INBOUND,
            request_type: UsbControlTransferType::STANDARD,
            recipient: UsbControlTransferRecipient::DEVICE,
            request: 0x06,
            value,
            index,
        }
    }

    #[test]
    fn parse_descriptor() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&DEVICE_DESCRIPTOR);
        buffer.extend_from_slice(&CONFIG1_DESCRIPTOR);
        buffer.extend_from_slice(&CONFIG2_DESCRIPTOR);

        let mut descriptor = UsbDeviceDescriptor::new();
        assert!(descriptor.parse(&buffer));
        expect_device_descriptor(&descriptor);
    }

    #[test]
    fn read_descriptors() {
        let handle = FakeHandle::new();
        // The configuration is read twice: its header, and then the whole.
        handle.expect_control(std_get(0x0100, 0x0000), &DEVICE_DESCRIPTOR, 1);
        handle.expect_control(std_get(0x0200, 0x0000), &CONFIG1_DESCRIPTOR, 2);
        handle.expect_control(std_get(0x0201, 0x0000), &CONFIG2_DESCRIPTOR, 2);

        let result: Rc<RefCell<Option<Box<UsbDeviceDescriptor>>>> = Rc::new(RefCell::new(None));
        let out = result.clone();
        read_usb_descriptors(
            handle.clone(),
            Box::new(move |descriptor| *out.borrow_mut() = descriptor),
        );
        handle.assert_satisfied();
        let descriptor = result.borrow_mut().take();
        let Some(descriptor) = descriptor else {
            panic!("the descriptors were not read");
        };
        expect_device_descriptor(&descriptor);
    }

    #[test]
    fn no_interface_associations() {
        let mut config = build_usb_configuration_info(1, false, false, 0);
        config
            .interfaces
            .push(build_usb_interface_info(0, 0, 255, 255, 255));
        config
            .interfaces
            .push(build_usb_interface_info(0, 1, 255, 255, 255));
        config
            .interfaces
            .push(build_usb_interface_info(1, 0, 255, 255, 255));
        assign_first_interface_numbers(&mut config);

        assert_eq!(config.interfaces[0].first_interface, 0);
        assert_eq!(config.interfaces[1].first_interface, 0);
        assert_eq!(config.interfaces[2].first_interface, 1);
    }

    #[test]
    fn interface_associations() {
        // Links interfaces 0 and 1 into a single function.
        const IAD1: [u8; 8] = [0x08, 0x0b, 0x00, 0x02, 0xff, 0xff, 0xff, 0x00];
        // Only references a single interface, 2.
        const IAD2: [u8; 8] = [0x08, 0x0b, 0x02, 0x01, 0xff, 0xff, 0xff, 0x00];
        // Malformed. References interface 3 but bInterfaceCount is 0.
        const IAD3: [u8; 8] = [0x08, 0x0b, 0x03, 0x00, 0xff, 0xff, 0xff, 0x00];
        // Links interfaces 4 and 5 into a single function.
        const IAD4: [u8; 8] = [0x08, 0x0b, 0x04, 0x02, 0xff, 0xff, 0xff, 0x00];

        let mut config = build_usb_configuration_info(1, false, false, 0);
        config.extra_data.extend_from_slice(&IAD1);
        config.extra_data.extend_from_slice(&IAD2);
        config
            .interfaces
            .push(build_usb_interface_info(0, 0, 255, 255, 255));
        config
            .interfaces
            .push(build_usb_interface_info(1, 0, 255, 255, 255));
        let mut iface1a = build_usb_interface_info(1, 1, 255, 255, 255);
        iface1a.alternates[0].extra_data.extend_from_slice(&IAD3);
        config.interfaces.push(iface1a);
        config
            .interfaces
            .push(build_usb_interface_info(2, 0, 255, 255, 255));
        config
            .interfaces
            .push(build_usb_interface_info(3, 0, 255, 255, 255));
        let mut iface4 = build_usb_interface_info(4, 0, 255, 255, 255);
        iface4.alternates[0].extra_data.extend_from_slice(&IAD4);
        config.interfaces.push(iface4);
        config
            .interfaces
            .push(build_usb_interface_info(5, 0, 255, 255, 255));
        assign_first_interface_numbers(&mut config);

        // Interfaces 0 and 1 (plus 1's alternate) are a single function.
        assert_eq!(config.interfaces[0].interface_number, 0);
        assert_eq!(config.interfaces[0].first_interface, 0);
        assert_eq!(config.interfaces[1].interface_number, 1);
        assert_eq!(config.interfaces[1].first_interface, 0);
        assert_eq!(config.interfaces[2].interface_number, 1);
        assert_eq!(config.interfaces[2].first_interface, 0);

        // Interfaces 2 and 3 are their own functions.
        assert_eq!(config.interfaces[3].interface_number, 2);
        assert_eq!(config.interfaces[3].first_interface, 2);
        assert_eq!(config.interfaces[4].interface_number, 3);
        assert_eq!(config.interfaces[4].first_interface, 3);

        // Interfaces 4 and 5 are a single function.
        assert_eq!(config.interfaces[5].interface_number, 4);
        assert_eq!(config.interfaces[5].first_interface, 4);
        assert_eq!(config.interfaces[6].interface_number, 5);
        assert_eq!(config.interfaces[6].first_interface, 4);
    }

    #[test]
    fn corrupt_interface_associations() {
        {
            // Descriptor is too short.
            let mut config = build_usb_configuration_info(1, false, false, 0);
            config.extra_data = vec![0x01];
            assign_first_interface_numbers(&mut config);
        }
        {
            // Descriptor is too long.
            let mut config = build_usb_configuration_info(1, false, false, 0);
            config.extra_data = vec![0x09, 0x0b, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
            assign_first_interface_numbers(&mut config);
        }
        {
            // References an undefined interface.
            let mut config = build_usb_configuration_info(1, false, false, 0);
            config
                .interfaces
                .push(build_usb_interface_info(0, 0, 255, 255, 255));
            config.extra_data = vec![0x08, 0x0b, 0x07, 0x00, 0xff, 0xff, 0xff, 0x00];
            assign_first_interface_numbers(&mut config);

            assert_eq!(config.interfaces[0].interface_number, 0);
            assert_eq!(config.interfaces[0].first_interface, 0);
        }
    }

    #[test]
    fn string_descriptor() {
        const BUFFER: [u8; 26] = [
            0x1a, 0x03, b'H', 0, b'e', 0, b'l', 0, b'l', 0, b'o', 0, b' ', 0, b'w', 0, b'o', 0,
            b'r', 0, b'l', 0, b'd', 0, b'!', 0,
        ];
        let mut string = U16String::new();
        assert!(parse_usb_string_descriptor(&BUFFER, &mut string));
        assert_eq!(string, "Hello world!".encode_utf16().collect::<Vec<u16>>());
    }

    #[test]
    fn short_string_descriptor_header() {
        // The buffer is just too darn short.
        let mut string = U16String::new();
        assert!(!parse_usb_string_descriptor(&[0x01], &mut string));
    }

    #[test]
    fn short_string_descriptor() {
        // The buffer is just too darn short.
        let mut string = U16String::new();
        assert!(!parse_usb_string_descriptor(&[0x01, 0x03], &mut string));
    }

    #[test]
    fn odd_length_string_descriptor() {
        // There's an extra byte at the end of the string.
        const BUFFER: [u8; 13] = [
            0x0d, 0x03, b'H', 0, b'e', 0, b'l', 0, b'l', 0, b'o', 0, b'!',
        ];
        let mut string = U16String::new();
        assert!(parse_usb_string_descriptor(&BUFFER, &mut string));
        assert_eq!(string, "Hello".encode_utf16().collect::<Vec<u16>>());
    }

    #[test]
    fn empty_string_descriptor() {
        // The string is empty.
        let mut string = U16String::new();
        assert!(parse_usb_string_descriptor(&[0x02, 0x03], &mut string));
        assert!(string.is_empty());
    }

    #[test]
    fn one_byte_string_descriptor() {
        // The string is only one byte.
        let mut string = U16String::new();
        assert!(parse_usb_string_descriptor(
            &[0x03, 0x03, b'?'],
            &mut string
        ));
        assert!(string.is_empty());
    }

    #[test]
    fn read_string_descriptors() {
        let mut string_map: IndexMap = BTreeMap::new();
        string_map.insert(1, U16String::new());
        string_map.insert(2, U16String::new());
        string_map.insert(3, U16String::new());

        let handle = FakeHandle::new();
        const STRING_DESCRIPTOR0: [u8; 4] = [0x04, 0x03, 0x21, 0x43];
        handle.expect_control(std_get(0x0300, 0x0000), &STRING_DESCRIPTOR0, 1);
        const STRING_DESCRIPTOR1: [u8; 18] = [
            0x12, 0x03, b'S', 0, b't', 0, b'r', 0, b'i', 0, b'n', 0, b'g', 0, b' ', 0, b'1', 0,
        ];
        handle.expect_control(std_get(0x0301, 0x4321), &STRING_DESCRIPTOR1, 1);
        const STRING_DESCRIPTOR2: [u8; 18] = [
            0x12, 0x03, b'S', 0, b't', 0, b'r', 0, b'i', 0, b'n', 0, b'g', 0, b' ', 0, b'2', 0,
        ];
        handle.expect_control(std_get(0x0302, 0x4321), &STRING_DESCRIPTOR2, 1);
        const STRING_DESCRIPTOR3: [u8; 18] = [
            0x12, 0x03, b'S', 0, b't', 0, b'r', 0, b'i', 0, b'n', 0, b'g', 0, b' ', 0, b'3', 0,
        ];
        handle.expect_control(std_get(0x0303, 0x4321), &STRING_DESCRIPTOR3, 1);

        let result: Rc<RefCell<Option<IndexMap>>> = Rc::new(RefCell::new(None));
        let out = result.clone();
        read_usb_string_descriptors(
            handle.clone(),
            string_map,
            Box::new(move |map| *out.borrow_mut() = Some(map)),
        );
        handle.assert_satisfied();
        let map = result.borrow_mut().take().unwrap_or_default();

        assert_eq!(map.len(), 3);
        assert_eq!(map[&1], "String 1".encode_utf16().collect::<Vec<u16>>());
        assert_eq!(map[&2], "String 2".encode_utf16().collect::<Vec<u16>>());
        assert_eq!(map[&3], "String 3".encode_utf16().collect::<Vec<u16>>());
    }
}
