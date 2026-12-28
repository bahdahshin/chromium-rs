// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/dbus/bluetooth_adapter_client.h` and `.cc`: the
//! client of the BlueZ adapters (`org.bluez.Adapter1`).
//!
//! The constants of `bluetooth_adapter::`, `bluetooth_device::` and
//! `bluetooth_object_manager::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names of the same interface,
//! methods, properties and options. They are not compared with that header.
//!
//! The C++ `Create()` takes no arguments, because the metrics use the global
//! histograms and `base::Time::Now()`. Here the caller gives the histograms and
//! the clock, as `bluetooth_profile_manager_client` does.
//!
//! Each C++ `BindOnce` with a `WeakPtr` to the client is a reply closure that
//! does nothing once the client is dropped.
//!
//! # Panics
//!
//! The C++ `NOTREACHED()` and `CHECK()` calls end the process. They are
//! `panic!` here: an attribute with a size other than 1, 2 or 4 bytes, a
//! `NULLTYPE` attribute, a value that is not an int, and an attribute id that
//! the record does not hold.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, Time};
use chromium_base::value::{Dict, Value};
use dbus_s1::message::{
    ErrorResponse, Message, MessageReader, MessageWriter, MethodCall, Response,
};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{
    Property, PropertyChangedCallback, PropertySet, PropertySetHolder, PropertyValue,
};
use device_bluetooth_s1::bluez::service_attribute_value::{
    BluetoothServiceAttributeValueBlueZ, Type as AttributeType,
};
use device_bluetooth_s1::bluez::service_record::BluetoothServiceRecordBlueZ;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;
use device_fido_s3::bluetooth_metrics_helper::{
    record_failure, record_success, CONNECT_DEVICE_METHOD,
};
use net_base_s6::values_util::{append_value_data, append_value_data_as_variant};

/// `bluetooth_adapter::kBluetoothAdapterInterface`.
pub const BLUETOOTH_ADAPTER_INTERFACE: &str = "org.bluez.Adapter1";
/// `bluetooth_object_manager::kBluetoothObjectManagerServicePath`.
pub const BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH: &str = "/";

/// `bluetooth_adapter::kStartDiscovery`.
const START_DISCOVERY: &str = "StartDiscovery";
/// `bluetooth_adapter::kStopDiscovery`.
const STOP_DISCOVERY: &str = "StopDiscovery";
/// `bluetooth_adapter::kRemoveDevice`.
const REMOVE_DEVICE: &str = "RemoveDevice";
/// `bluetooth_adapter::kSetDiscoveryFilter`.
const SET_DISCOVERY_FILTER: &str = "SetDiscoveryFilter";
/// `bluetooth_adapter::kCreateServiceRecord`.
const CREATE_SERVICE_RECORD: &str = "AddRecord";
/// `bluetooth_adapter::kRemoveServiceRecord`.
const REMOVE_SERVICE_RECORD: &str = "RemoveRecord";
/// `bluetooth_adapter::kConnectDevice`.
const CONNECT_DEVICE: &str = "ConnectDevice";

/// `bluetooth_adapter::kAddressProperty` (of the adapter).
const ADDRESS_PROPERTY: &str = "Address";
/// `bluetooth_adapter::kNameProperty`.
const NAME_PROPERTY: &str = "Name";
/// `bluetooth_adapter::kAliasProperty`.
const ALIAS_PROPERTY: &str = "Alias";
/// `bluetooth_adapter::kClassProperty`.
const CLASS_PROPERTY: &str = "Class";
/// `bluetooth_adapter::kPoweredProperty`.
const POWERED_PROPERTY: &str = "Powered";
/// `bluetooth_adapter::kDiscoverableProperty`.
const DISCOVERABLE_PROPERTY: &str = "Discoverable";
/// `bluetooth_adapter::kPairableProperty`.
const PAIRABLE_PROPERTY: &str = "Pairable";
/// `bluetooth_adapter::kPairableTimeoutProperty`.
const PAIRABLE_TIMEOUT_PROPERTY: &str = "PairableTimeout";
/// `bluetooth_adapter::kDiscoverableTimeoutProperty`.
const DISCOVERABLE_TIMEOUT_PROPERTY: &str = "DiscoverableTimeout";
/// `bluetooth_adapter::kDiscoveringProperty`.
const DISCOVERING_PROPERTY: &str = "Discovering";
/// `bluetooth_adapter::kUUIDsProperty`.
const UUIDS_PROPERTY: &str = "UUIDs";
/// `bluetooth_adapter::kModaliasProperty`.
const MODALIAS_PROPERTY: &str = "Modalias";
/// `bluetooth_adapter::kRolesProperty`.
const ROLES_PROPERTY: &str = "Roles";

/// `bluetooth_adapter::kDiscoveryFilterParameterUUIDs`.
const DISCOVERY_FILTER_PARAMETER_UUIDS: &str = "UUIDs";
/// `bluetooth_adapter::kDiscoveryFilterParameterRSSI`.
const DISCOVERY_FILTER_PARAMETER_RSSI: &str = "RSSI";
/// `bluetooth_adapter::kDiscoveryFilterParameterPathloss`.
const DISCOVERY_FILTER_PARAMETER_PATHLOSS: &str = "Pathloss";
/// `bluetooth_adapter::kDiscoveryFilterParameterTransport`.
const DISCOVERY_FILTER_PARAMETER_TRANSPORT: &str = "Transport";

/// `bluetooth_device::kAddressProperty`.
const DEVICE_ADDRESS_PROPERTY: &str = "Address";
/// `bluetooth_device::kAddressTypeProperty`.
const DEVICE_ADDRESS_TYPE_PROPERTY: &str = "AddressType";

/// `kBluezAutoTransport`: the transport that `DiscoveryFilter::CopyFrom` uses
/// when the source has none.
const BLUEZ_AUTO_TRANSPORT: &str = "auto";
/// `kBluezAddressTypePublic`.
const BLUEZ_ADDRESS_TYPE_PUBLIC: &str = "public";
/// `kBluezAddressTypeRandom`.
const BLUEZ_ADDRESS_TYPE_RANDOM: &str = "random";

/// `BluetoothAdapterClient::kNoResponseError`.
pub const NO_RESPONSE_ERROR: &str = "org.chromium.Error.NoResponse";
/// `BluetoothAdapterClient::kUnknownAdapterError`.
pub const UNKNOWN_ADAPTER_ERROR: &str = "org.chromium.Error.UnknownAdapter";

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;
/// `BluetoothAdapterClient::ErrorCallback`: the error name and the message.
pub type ErrorCallback = Box<dyn FnOnce(&str, &str)>;
/// `BluetoothAdapterClient::ServiceRecordCallback`: the handle of the record.
pub type ServiceRecordCallback = Box<dyn FnOnce(u32)>;
/// `BluetoothAdapterClient::ConnectDeviceCallback`: the device path.
pub type ConnectDeviceCallback = Box<dyn FnOnce(&ObjectPath)>;
/// `BluetoothAdapterClient::ResponseCallback`: `None` on success, otherwise
/// the error. This is `const std::optional<Error>&` in C++.
pub type ResponseCallback = Box<dyn FnOnce(Option<&Error>)>;
/// The reply callback of a method call, as `CallMethodWithErrorResponse`
/// takes it.
type ReplyCallback<T> = Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>;

/// `BluetoothAdapterClient::AddressType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressType {
    Public,
    Random,
}

/// `BluetoothAdapterClient::DiscoveryFilter`. A field that the C++ holds in a
/// `unique_ptr` is `None` when the pointer is null.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DiscoveryFilter {
    pub uuids: Option<Vec<String>>,
    pub rssi: Option<i16>,
    pub pathloss: Option<u16>,
    pub transport: Option<String>,
}

impl DiscoveryFilter {
    /// `CopyFrom(filter)`: copies the content of `filter` into this filter.
    /// When `filter` has no transport, this gets `"auto"`, as the C++ does.
    pub fn copy_from(&mut self, filter: &DiscoveryFilter) {
        self.rssi = filter.rssi;
        self.pathloss = filter.pathloss;
        self.transport = Some(
            filter
                .transport
                .clone()
                .unwrap_or_else(|| BLUEZ_AUTO_TRANSPORT.to_string()),
        );
        self.uuids = filter.uuids.clone();
    }
}

/// `BluetoothAdapterClient::Error`: an error that a D-Bus call returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub name: String,
    pub message: String,
}

impl Error {
    /// `Error(name, message)`.
    pub fn new(name: &str, message: &str) -> Self {
        Self {
            name: name.to_string(),
            message: message.to_string(),
        }
    }
}

/// Makes a property of this set and registers it under `name`.
fn new_registered<V: PropertyValue<T>, T: Transport + 'static>(
    property_set: &Rc<PropertySet<T>>,
    name: &str,
) -> Rc<Property<V, T>> {
    let property = Property::<V, T>::new();
    property_set.register_property(name, property.clone());
    property
}

/// `BluetoothAdapterClient::Properties`: the properties of one adapter.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// The Bluetooth device address of the adapter. Read-only.
    pub address: Rc<Property<String, T>>,
    /// The Bluetooth system name, generally derived from the hostname.
    pub name: Rc<Property<String, T>>,
    /// The Bluetooth friendly name of the adapter.
    pub alias: Rc<Property<String, T>>,
    /// The Bluetooth class of the adapter device. Read-only.
    pub bluetooth_class: Rc<Property<u32, T>>,
    /// Whether the adapter radio is powered.
    pub powered: Rc<Property<bool, T>>,
    /// Whether the adapter is discoverable by other Bluetooth devices.
    pub discoverable: Rc<Property<bool, T>>,
    /// Whether the adapter accepts incoming pairing requests.
    pub pairable: Rc<Property<bool, T>>,
    /// The timeout in seconds to cease accepting incoming pairing requests.
    pub pairable_timeout: Rc<Property<u32, T>>,
    /// The timeout in seconds to cease being discoverable.
    pub discoverable_timeout: Rc<Property<u32, T>>,
    /// Whether the adapter is discovering other Bluetooth devices. Read-only.
    pub discovering: Rc<Property<bool, T>>,
    /// The 128-bit UUIDs of the available local services. Read-only.
    pub uuids: Rc<Property<Vec<String>, T>>,
    /// Local Device ID information in Linux kernel modalias format. Read-only.
    pub modalias: Rc<Property<String, T>>,
    /// The roles that the adapter supports. Read-only.
    pub roles: Rc<Property<Vec<String>, T>>,
}

impl<T: Transport + 'static> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`: the property set,
    /// with all the adapter properties registered.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let address = new_registered(&property_set, ADDRESS_PROPERTY);
        let name = new_registered(&property_set, NAME_PROPERTY);
        let alias = new_registered(&property_set, ALIAS_PROPERTY);
        let bluetooth_class = new_registered(&property_set, CLASS_PROPERTY);
        let powered = new_registered(&property_set, POWERED_PROPERTY);
        let discoverable = new_registered(&property_set, DISCOVERABLE_PROPERTY);
        let pairable = new_registered(&property_set, PAIRABLE_PROPERTY);
        let pairable_timeout = new_registered(&property_set, PAIRABLE_TIMEOUT_PROPERTY);
        let discoverable_timeout = new_registered(&property_set, DISCOVERABLE_TIMEOUT_PROPERTY);
        let discovering = new_registered(&property_set, DISCOVERING_PROPERTY);
        let uuids = new_registered(&property_set, UUIDS_PROPERTY);
        let modalias = new_registered(&property_set, MODALIAS_PROPERTY);
        let roles = new_registered(&property_set, ROLES_PROPERTY);
        Self {
            property_set,
            address,
            name,
            alias,
            bluetooth_class,
            powered,
            discoverable,
            pairable,
            pairable_timeout,
            discoverable_timeout,
            discovering,
            uuids,
            modalias,
            roles,
        }
    }
}

impl<T: Transport + 'static> PropertySetHolder<T> for Properties<T> {
    fn property_set(&self) -> &Rc<PropertySet<T>> {
        &self.property_set
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `BluetoothAdapterClient::Observer`. All methods have empty defaults.
pub trait BluetoothAdapterClientObserver {
    /// `AdapterAdded(object_path)`.
    fn adapter_added(&self, _object_path: &ObjectPath) {}

    /// `AdapterRemoved(object_path)`.
    fn adapter_removed(&self, _object_path: &ObjectPath) {}

    /// `AdapterPropertyChanged(object_path, property_name)`.
    fn adapter_property_changed(&self, _object_path: &ObjectPath, _property_name: &str) {}
}

/// `BluetoothAdapterClient`.
pub trait BluetoothAdapterClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdapterClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdapterClientObserver>);

    /// `GetAdapters()`: the adapter object paths known to the system.
    fn get_adapters(&self) -> Vec<ObjectPath>;

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;

    /// `StartDiscovery(object_path, callback)`.
    fn start_discovery(&self, object_path: &ObjectPath, callback: ResponseCallback);

    /// The deprecated `StartDiscovery(object_path, callback, error_callback)`.
    fn start_discovery_with_closure(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.start_discovery(object_path, on_response_adapter(callback, error_callback));
    }

    /// `StopDiscovery(object_path, callback)`.
    fn stop_discovery(&self, object_path: &ObjectPath, callback: ResponseCallback);

    /// The deprecated `StopDiscovery(object_path, callback, error_callback)`.
    fn stop_discovery_with_closure(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.stop_discovery(object_path, on_response_adapter(callback, error_callback));
    }

    /// `RemoveDevice(object_path, device_path, callback, error_callback)`.
    fn remove_device(
        &self,
        object_path: &ObjectPath,
        device_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `SetDiscoveryFilter(object_path, discovery_filter, callback,
    /// error_callback)`.
    fn set_discovery_filter(
        &self,
        object_path: &ObjectPath,
        discovery_filter: &DiscoveryFilter,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `CreateServiceRecord(object_path, record, callback, error_callback)`.
    fn create_service_record(
        &self,
        object_path: &ObjectPath,
        record: &BluetoothServiceRecordBlueZ,
        callback: ServiceRecordCallback,
        error_callback: ErrorCallback,
    );

    /// `RemoveServiceRecord(object_path, handle, callback, error_callback)`.
    fn remove_service_record(
        &self,
        object_path: &ObjectPath,
        handle: u32,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `ConnectDevice(object_path, address, address_type, callback,
    /// error_callback)`. `None` as `address_type` makes a BR/EDR device.
    fn connect_device(
        &self,
        object_path: &ObjectPath,
        address: &str,
        address_type: Option<AddressType>,
        callback: ConnectDeviceCallback,
        error_callback: ErrorCallback,
    );
}

/// `OnResponseAdapter`: runs `callback` on success, else `error_callback` with
/// the name and the message of the error.
fn on_response_adapter(callback: OnceClosure, error_callback: ErrorCallback) -> ResponseCallback {
    Box::new(move |error: Option<&Error>| match error {
        None => callback(),
        Some(error) => error_callback(&error.name, &error.message),
    })
}

/// `ErrorResponseToError(response)`. Without an error reply the name is
/// `NO_RESPONSE_ERROR` and the message is empty.
fn error_response_to_error<T: Transport>(error_response: Option<&ErrorResponse<T>>) -> Error {
    let Some(error_response) = error_response else {
        return Error::new(NO_RESPONSE_ERROR, "");
    };
    // `ErrorResponse` derefs to `Message`, which holds the error name.
    let message: &Message<T> = error_response;
    let mut reader = MessageReader::new(Some(message));
    let mut error_message = String::new();
    reader.pop_string(&mut error_message);
    Error {
        name: message.get_error_name(),
        message: error_message,
    }
}

/// `WriteNumberAttribute(writer, attribute, is_signed)`.
fn write_number_attribute<T: Transport>(
    writer: &mut MessageWriter<T>,
    attribute: &BluetoothServiceAttributeValueBlueZ,
    is_signed: bool,
) {
    let value = attribute_int(attribute);
    match attribute.size() {
        1 => writer.append_variant_of_byte(value as u8),
        2 => {
            if is_signed {
                writer.append_variant_of_int16(value as i16);
            } else {
                writer.append_variant_of_uint16(value as u16);
            }
        }
        4 => {
            if is_signed {
                writer.append_variant_of_int32(value);
            } else {
                writer.append_variant_of_uint32(value as u32);
            }
        }
        _ => panic!("NOTREACHED: number attribute of another size"),
    }
}

/// `attribute.value().GetInt()`. The C++ `GetInt` is a `CHECK`.
fn attribute_int(attribute: &BluetoothServiceAttributeValueBlueZ) -> i32 {
    attribute
        .value()
        .as_int()
        .unwrap_or_else(|| panic!("CHECK: the value of the attribute is not an int"))
}

/// `WriteAttribute(writer, attribute)`: one `(yuv)` struct of a service record.
fn write_attribute<T: Transport>(
    writer: &mut MessageWriter<T>,
    attribute: &BluetoothServiceAttributeValueBlueZ,
) {
    let mut struct_writer = MessageWriter::<T>::new(None);
    writer.open_struct(&mut struct_writer);
    struct_writer.append_byte(attribute.type_() as u8);
    struct_writer.append_uint32(attribute.size() as u32);

    match attribute.type_() {
        AttributeType::Uint => write_number_attribute(&mut struct_writer, attribute, false),
        AttributeType::Int => write_number_attribute(&mut struct_writer, attribute, true),
        AttributeType::Bool | AttributeType::Uuid | AttributeType::String | AttributeType::Url => {
            append_value_data_as_variant(&mut struct_writer, attribute.value());
        }
        AttributeType::Sequence => {
            let mut variant_writer = MessageWriter::<T>::new(None);
            let mut array_writer = MessageWriter::<T>::new(None);
            struct_writer.open_variant("a(yuv)", &mut variant_writer);
            variant_writer.open_array("(yuv)", &mut array_writer);
            for value in attribute.sequence() {
                write_attribute(&mut array_writer, value);
            }
            variant_writer.close_container(&mut array_writer);
            struct_writer.close_container(&mut variant_writer);
        }
        AttributeType::Null => panic!("NOTREACHED: attribute of type NULLTYPE"),
    }
    writer.close_container(&mut struct_writer);
}

/// `OnError(error_callback, response)`: the name and the message of the error,
/// as `error_callback` gets them.
fn run_error_callback<T: Transport>(
    error_callback: ErrorCallback,
    error_response: Option<&ErrorResponse<T>>,
) {
    let error = error_response_to_error(error_response);
    error_callback(&error.name, &error.message);
}

/// `BluetoothAdapterClientImpl`: the client that uses the D-Bus object manager.
pub struct BluetoothAdapterClientImpl<T: Transport> {
    /// The weak handle to this client, for the object manager and the replies.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothAdapterClientObserver>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

impl<T: Transport + 'static> BluetoothAdapterClientImpl<T> {
    /// `BluetoothAdapterClientImpl()`.
    fn new(histograms: Histograms, clock: Rc<dyn Clock>) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
            histograms,
            clock,
        })
    }

    /// `object_manager_->GetObjectProxy(object_path)`. Without an object manager
    /// (before `init`) this returns `None`, and the caller reports the unknown
    /// adapter.
    fn object_proxy(&self, object_path: &ObjectPath) -> Option<Rc<ObjectProxy<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_object_proxy(object_path)
    }

    /// A reply callback that runs `on_reply` while this client is alive, as the
    /// C++ `BindOnce` with a `WeakPtr` does.
    fn reply(
        &self,
        on_reply: impl FnOnce(&Self, Option<&Response<T>>, Option<&ErrorResponse<T>>) + 'static,
    ) -> ReplyCallback<T> {
        let alive = self.self_weak.clone();
        Box::new(move |response, error_response| {
            if let Some(this) = alive.upgrade() {
                on_reply(&this, response, error_response);
            }
        })
    }

    /// `OnResponse(callback, response, error_response)`.
    fn on_response_reply(
        callback: ResponseCallback,
        response: Option<&Response<T>>,
        error_response: Option<&ErrorResponse<T>>,
    ) {
        if response.is_some() {
            callback(None);
            return;
        }
        let error = error_response_to_error(error_response);
        callback(Some(&error));
    }

    /// `OnMethodResponse(callback, error_callback, response, error_response)`.
    fn on_method_reply(
        callback: OnceClosure,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
        error_response: Option<&ErrorResponse<T>>,
    ) {
        if response.is_some() {
            callback();
        } else {
            run_error_callback(error_callback, error_response);
        }
    }

    /// `OnCreateServiceRecordResponse(callback, error_callback, response,
    /// error_response)`. A reply without a valid handle gives the handle 0,
    /// as the C++ code does.
    fn on_create_service_record_reply(
        callback: ServiceRecordCallback,
        error_callback: ErrorCallback,
        response: Option<&Response<T>>,
        error_response: Option<&ErrorResponse<T>>,
    ) {
        let Some(response) = response else {
            run_error_callback(error_callback, error_response);
            return;
        };
        let message: &Message<T> = response;
        let mut reader = MessageReader::new(Some(message));
        let mut handle: u32 = 0;
        // LOG(ERROR) of the C++ code: "Invalid response from CreateServiceRecord."
        reader.pop_uint32(&mut handle);
        callback(handle);
    }

    /// `OnConnectDeviceResponse(callback, error_callback, start_time, response,
    /// error_response)`.
    fn on_connect_device_reply(
        &self,
        callback: ConnectDeviceCallback,
        error_callback: ErrorCallback,
        start_time: Time,
        response: Option<&Response<T>>,
        error_response: Option<&ErrorResponse<T>>,
    ) {
        let Some(response) = response else {
            let error_name = error_response.map(|error| error.get_error_name());
            record_failure(
                &self.histograms,
                CONNECT_DEVICE_METHOD,
                error_name.as_deref(),
            );
            run_error_callback(error_callback, error_response);
            return;
        };
        let message: &Message<T> = response;
        let mut reader = MessageReader::new(Some(message));
        let mut device_path = ObjectPath::default();
        // LOG(ERROR) of the C++ code: "Invalid response from ConnectDevice."
        reader.pop_object_path(&mut device_path);

        let clock: &dyn Clock = self.clock.as_ref();
        record_success(&self.histograms, clock, CONNECT_DEVICE_METHOD, start_time);
        callback(&device_path);
    }

    /// `OnPropertyChanged(object_path, property_name)`.
    fn on_property_changed(&self, object_path: &ObjectPath, property_name: &str) {
        self.observers.notify(|observer| {
            observer.adapter_property_changed(object_path, property_name);
        });
    }
}

impl<T: Transport + 'static> Drop for BluetoothAdapterClientImpl<T> {
    /// `~BluetoothAdapterClientImpl`: unregisters the interface, if `init` ran.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(BLUETOOTH_ADAPTER_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothAdapterClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`: gets the object manager of the
    /// service and registers this client for the adapter interface.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(BLUETOOTH_ADAPTER_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothAdapterClient<T> for BluetoothAdapterClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothAdapterClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdapterClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_adapters(&self) -> Vec<ObjectPath> {
        // Without an object manager (before `init`) this returns no adapters.
        match self.object_manager.borrow().as_ref() {
            Some(object_manager) => {
                object_manager.get_objects_with_interface(BLUETOOTH_ADAPTER_INTERFACE)
            }
            None => Vec::new(),
        }
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, BLUETOOTH_ADAPTER_INTERFACE)
    }

    fn start_discovery(&self, object_path: &ObjectPath, callback: ResponseCallback) {
        let mut method_call = MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, START_DISCOVERY);
        let Some(object_proxy) = self.object_proxy(object_path) else {
            callback(Some(&Error::new(UNKNOWN_ADAPTER_ERROR, "")));
            return;
        };
        let reply = self.reply(move |_this, response, error_response| {
            Self::on_response_reply(callback, response, error_response);
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn stop_discovery(&self, object_path: &ObjectPath, callback: ResponseCallback) {
        let mut method_call = MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, STOP_DISCOVERY);
        let Some(object_proxy) = self.object_proxy(object_path) else {
            callback(Some(&Error::new(UNKNOWN_ADAPTER_ERROR, "")));
            return;
        };
        let reply = self.reply(move |_this, response, error_response| {
            Self::on_response_reply(callback, response, error_response);
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn remove_device(
        &self,
        object_path: &ObjectPath,
        device_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, REMOVE_DEVICE);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(device_path);
        }
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_ADAPTER_ERROR, "");
            return;
        };
        let reply = self.reply(move |_this, response, error_response| {
            Self::on_method_reply(callback, error_callback, response, error_response);
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn set_discovery_filter(
        &self,
        object_path: &ObjectPath,
        discovery_filter: &DiscoveryFilter,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, SET_DISCOVERY_FILTER);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            let mut dict_writer = MessageWriter::<T>::new(None);
            writer.open_array("{sv}", &mut dict_writer);

            if let Some(uuids) = &discovery_filter.uuids {
                let mut entry_writer = MessageWriter::<T>::new(None);
                dict_writer.open_dict_entry(&mut entry_writer);
                entry_writer.append_string(DISCOVERY_FILTER_PARAMETER_UUIDS);
                let mut uuids_variant = MessageWriter::<T>::new(None);
                entry_writer.open_variant("as", &mut uuids_variant);
                let mut uuids_array = MessageWriter::<T>::new(None);
                uuids_variant.open_array("s", &mut uuids_array);
                for uuid in uuids {
                    uuids_array.append_string(uuid);
                }
                uuids_variant.close_container(&mut uuids_array);
                entry_writer.close_container(&mut uuids_variant);
                dict_writer.close_container(&mut entry_writer);
            }

            if let Some(rssi) = discovery_filter.rssi {
                let mut entry_writer = MessageWriter::<T>::new(None);
                dict_writer.open_dict_entry(&mut entry_writer);
                entry_writer.append_string(DISCOVERY_FILTER_PARAMETER_RSSI);
                entry_writer.append_variant_of_int16(rssi);
                dict_writer.close_container(&mut entry_writer);
            }

            if let Some(pathloss) = discovery_filter.pathloss {
                let mut entry_writer = MessageWriter::<T>::new(None);
                dict_writer.open_dict_entry(&mut entry_writer);
                entry_writer.append_string(DISCOVERY_FILTER_PARAMETER_PATHLOSS);
                entry_writer.append_variant_of_uint16(pathloss);
                dict_writer.close_container(&mut entry_writer);
            }

            if let Some(transport) = &discovery_filter.transport {
                let mut entry_writer = MessageWriter::<T>::new(None);
                dict_writer.open_dict_entry(&mut entry_writer);
                entry_writer.append_string(DISCOVERY_FILTER_PARAMETER_TRANSPORT);
                entry_writer.append_variant_of_string(transport);
                dict_writer.close_container(&mut entry_writer);
            }

            writer.close_container(&mut dict_writer);
        }

        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_ADAPTER_ERROR, "");
            return;
        };
        let reply = self.reply(move |_this, response, error_response| {
            Self::on_method_reply(callback, error_callback, response, error_response);
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn create_service_record(
        &self,
        object_path: &ObjectPath,
        record: &BluetoothServiceRecordBlueZ,
        callback: ServiceRecordCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, CREATE_SERVICE_RECORD);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            let mut array_writer = MessageWriter::<T>::new(None);
            writer.open_array("{q(yuv)}", &mut array_writer);
            for attribute_id in record.get_attribute_ids() {
                let mut dict_entry_writer = MessageWriter::<T>::new(None);
                array_writer.open_dict_entry(&mut dict_entry_writer);
                dict_entry_writer.append_uint16(attribute_id);
                let Some(attribute_value) = record.get_attribute_value(attribute_id) else {
                    panic!("CHECK: the record has no value for an attribute id that it lists");
                };
                write_attribute(&mut dict_entry_writer, attribute_value);
                array_writer.close_container(&mut dict_entry_writer);
            }
            writer.close_container(&mut array_writer);
        }

        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_ADAPTER_ERROR, "");
            return;
        };
        let reply = self.reply(move |_this, response, error_response| {
            Self::on_create_service_record_reply(
                callback,
                error_callback,
                response,
                error_response,
            );
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn remove_service_record(
        &self,
        object_path: &ObjectPath,
        handle: u32,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, REMOVE_SERVICE_RECORD);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_uint32(handle);
        }
        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_ADAPTER_ERROR, "");
            return;
        };
        let reply = self.reply(move |_this, response, error_response| {
            Self::on_method_reply(callback, error_callback, response, error_response);
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn connect_device(
        &self,
        object_path: &ObjectPath,
        address: &str,
        address_type: Option<AddressType>,
        callback: ConnectDeviceCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = MethodCall::<T>::new(BLUETOOTH_ADAPTER_INTERFACE, CONNECT_DEVICE);
        {
            let mut dict = Dict::new();
            dict.insert(
                DEVICE_ADDRESS_PROPERTY.to_string(),
                Value::String(address.to_string()),
            );
            if let Some(address_type) = address_type {
                let address_type_value = match address_type {
                    AddressType::Public => BLUEZ_ADDRESS_TYPE_PUBLIC,
                    AddressType::Random => BLUEZ_ADDRESS_TYPE_RANDOM,
                };
                dict.insert(
                    DEVICE_ADDRESS_TYPE_PROPERTY.to_string(),
                    Value::String(address_type_value.to_string()),
                );
            }
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            append_value_data(&mut writer, &Value::Dict(dict));
        }

        let Some(object_proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_ADAPTER_ERROR, "");
            return;
        };
        let start_time = self.clock.now();
        let reply = self.reply(move |this, response, error_response| {
            this.on_connect_device_reply(
                callback,
                error_callback,
                start_time,
                response,
                error_response,
            );
        });
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothAdapterClientImpl<T> {
    /// `CreateProperties(object_proxy, object_path, interface_name)`.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>> {
        let weak = self.self_weak.clone();
        let object_path = object_path.clone();
        let callback: PropertyChangedCallback = Rc::new(move |property_name: &str| {
            if let Some(client) = weak.upgrade() {
                client.on_property_changed(&object_path, property_name);
            }
        });
        Rc::new(Properties::new(object_proxy, interface_name, callback))
    }

    /// `ObjectAdded(object_path, interface_name)`.
    fn object_added(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.adapter_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.adapter_removed(object_path));
    }
}

/// `BluetoothAdapterClient::Create()`. The metrics go to `histograms`, and the
/// start of each `ConnectDevice` call is read from `clock`.
pub fn create<T: Transport + 'static>(
    histograms: Histograms,
    clock: Rc<dyn Clock>,
) -> Rc<dyn BluetoothAdapterClient<T>> {
    BluetoothAdapterClientImpl::<T>::new(histograms, clock)
}
