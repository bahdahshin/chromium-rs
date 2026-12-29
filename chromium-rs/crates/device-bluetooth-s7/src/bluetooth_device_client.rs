// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_device_client.h` and `.cc`.
//!
//! The C++ `base::ObserverList` holds raw pointers. Here observers are held
//! through `Rc`, and the list holds `Weak` pointers, so a dropped observer is
//! skipped. Each D-Bus reply callback holds a `Weak` pointer to the client, and
//! does nothing once the client is dropped, as the C++ `WeakPtr` does.
//!
//! The metrics of the C++ `base::Time::Now()` and the global UMA histograms are
//! passed to [`create`] as a [`Clock`] and [`Histograms`], so tests can check
//! the samples.
//!
//! The interface, method and property names come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree, so they are not compared with that header. See [`names`].

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, Time};
use chromium_base::value::Value;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::object_manager::{Interface as ObjectManagerInterface, ObjectManager};
use dbus_s3::property::{Property, PropertyChangedCallback, PropertySet, PropertySetHolder};
use device_bluetooth_s1::bluez::service_attribute_value::{
    BluetoothServiceAttributeValueBlueZ, Sequence, Type as AttributeType,
};
use device_bluetooth_s1::bluez::service_record::BluetoothServiceRecordBlueZ;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;
use device_fido_s3::bluetooth_metrics_helper::{
    record_failure, record_success, DISCONNECT_PROFILE_METHOD, GET_SERVICE_RECORDS_METHOD,
};

/// The D-Bus names used by this client.
///
/// These are not compared with `service_constants.h`, which is not in the
/// source tree. See the module documentation.
pub mod names {
    /// `bluetooth_device::kBluetoothDeviceInterface`.
    pub const BLUETOOTH_DEVICE_INTERFACE: &str = "org.bluez.Device1";
    /// `bluetooth_adapter::kBluetoothAdapterInterface`.
    pub const BLUETOOTH_ADAPTER_INTERFACE: &str = "org.bluez.Adapter1";
    /// `bluetooth_plugin_device::kBluetoothPluginInterface`.
    pub const BLUETOOTH_PLUGIN_DEVICE_INTERFACE: &str = "org.chromium.bluetooth.Device";
    /// `bluetooth_object_manager::kBluetoothObjectManagerServicePath`.
    pub const BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH: &str = "/";

    /// `bluetooth_device::kConnect`.
    pub const CONNECT: &str = "Connect";
    /// `bluetooth_device::kConnectLE`.
    pub const CONNECT_LE: &str = "ConnectLE";
    /// `bluetooth_device::kDisconnect`.
    pub const DISCONNECT: &str = "Disconnect";
    /// `bluetooth_device::kDisconnectLE`.
    pub const DISCONNECT_LE: &str = "DisconnectLE";
    /// `bluetooth_device::kConnectProfile`.
    pub const CONNECT_PROFILE: &str = "ConnectProfile";
    /// `bluetooth_device::kDisconnectProfile`.
    pub const DISCONNECT_PROFILE: &str = "DisconnectProfile";
    /// `bluetooth_device::kPair`.
    pub const PAIR: &str = "Pair";
    /// `bluetooth_device::kCancelPairing`.
    pub const CANCEL_PAIRING: &str = "CancelPairing";
    /// `bluetooth_device::kGetServiceRecords`.
    pub const GET_SERVICE_RECORDS: &str = "GetServiceRecords";
    /// `bluetooth_device::kExecuteWrite`. `AbortWrite` calls it with `false`.
    pub const EXECUTE_WRITE: &str = "ExecuteWrite";
    /// `bluetooth_plugin_device::kGetConnInfo`.
    pub const GET_CONN_INFO: &str = "GetConnInfo";
    /// `bluetooth_plugin_device::kSetLEConnectionParameters`.
    pub const SET_LE_CONNECTION_PARAMETERS: &str = "SetLEConnectionParameters";
    /// `bluetooth_plugin_device::kLEConnectionParameterMinimumConnectionInterval`.
    pub const LE_CONNECTION_PARAMETER_MINIMUM_CONNECTION_INTERVAL: &str =
        "MinimumConnectionInterval";
    /// `bluetooth_plugin_device::kLEConnectionParameterMaximumConnectionInterval`.
    pub const LE_CONNECTION_PARAMETER_MAXIMUM_CONNECTION_INTERVAL: &str =
        "MaximumConnectionInterval";

    /// `bluetooth_device::kAddressProperty`.
    pub const ADDRESS_PROPERTY: &str = "Address";
    /// `bluetooth_device::kAddressTypeProperty`.
    pub const ADDRESS_TYPE_PROPERTY: &str = "AddressType";
    /// `bluetooth_device::kNameProperty`.
    pub const NAME_PROPERTY: &str = "Name";
    /// `bluetooth_device::kIconProperty`.
    pub const ICON_PROPERTY: &str = "Icon";
    /// `bluetooth_device::kClassProperty`.
    pub const CLASS_PROPERTY: &str = "Class";
    /// `bluetooth_device::kTypeProperty`.
    pub const TYPE_PROPERTY: &str = "Type";
    /// `bluetooth_device::kAppearanceProperty`.
    pub const APPEARANCE_PROPERTY: &str = "Appearance";
    /// `bluetooth_device::kUUIDsProperty`.
    pub const UUIDS_PROPERTY: &str = "UUIDs";
    /// `bluetooth_device::kPairedProperty`.
    pub const PAIRED_PROPERTY: &str = "Paired";
    /// `kBondedPropertyPlaceholder`, until `bluetooth_device::kBondedProperty`.
    pub const BONDED_PROPERTY_PLACEHOLDER: &str = "Bonded";
    /// `bluetooth_device::kConnectedProperty`.
    pub const CONNECTED_PROPERTY: &str = "Connected";
    /// `bluetooth_device::kConnectedLEProperty`.
    pub const CONNECTED_LE_PROPERTY: &str = "ConnectedLE";
    /// `bluetooth_device::kTrustedProperty`.
    pub const TRUSTED_PROPERTY: &str = "Trusted";
    /// `bluetooth_device::kBlockedProperty`.
    pub const BLOCKED_PROPERTY: &str = "Blocked";
    /// `bluetooth_device::kAliasProperty`.
    pub const ALIAS_PROPERTY: &str = "Alias";
    /// `bluetooth_device::kAdapterProperty`.
    pub const ADAPTER_PROPERTY: &str = "Adapter";
    /// `bluetooth_device::kLegacyPairingProperty`.
    pub const LEGACY_PAIRING_PROPERTY: &str = "LegacyPairing";
    /// `bluetooth_device::kModaliasProperty`.
    pub const MODALIAS_PROPERTY: &str = "Modalias";
    /// `bluetooth_device::kRSSIProperty`.
    pub const RSSI_PROPERTY: &str = "RSSI";
    /// `bluetooth_device::kTxPowerProperty`.
    pub const TX_POWER_PROPERTY: &str = "TxPower";
    /// `bluetooth_device::kManufacturerDataProperty`.
    pub const MANUFACTURER_DATA_PROPERTY: &str = "ManufacturerData";
    /// `bluetooth_device::kServiceDataProperty`.
    pub const SERVICE_DATA_PROPERTY: &str = "ServiceData";
    /// `bluetooth_device::kServicesResolvedProperty`.
    pub const SERVICES_RESOLVED_PROPERTY: &str = "ServicesResolved";
    /// `bluetooth_device::kAdvertisingDataFlagsProperty`.
    pub const ADVERTISING_DATA_FLAGS_PROPERTY: &str = "AdvertisingDataFlags";
    /// `bluetooth_device::kMTUProperty`.
    pub const MTU_PROPERTY: &str = "MTU";
    /// `bluetooth_device::kEIRProperty`.
    pub const EIR_PROPERTY: &str = "EIR";
}

/// `kNoResponseError`.
pub const NO_RESPONSE_ERROR: &str = "org.chromium.Error.NoResponse";
/// `kUnknownDeviceError`.
pub const UNKNOWN_DEVICE_ERROR: &str = "org.chromium.Error.UnknownDevice";
/// `kTypeBredr`.
pub const TYPE_BREDR: &str = "BR/EDR";
/// `kTypeLe`.
pub const TYPE_LE: &str = "LE";
/// `kTypeDual`.
pub const TYPE_DUAL: &str = "DUAL";

/// The value returned for the RSSI or TX power if it cannot be read.
const UNKNOWN_POWER: i16 = 127;

/// A list of service records, `BluetoothDeviceClient::ServiceRecordList`.
pub type ServiceRecordList = Vec<BluetoothServiceRecordBlueZ>;

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `BluetoothDeviceClient::ErrorCallback`: the error name and the message.
pub type ErrorCallback = Box<dyn FnOnce(&str, &str)>;

/// `BluetoothDeviceClient::ConnInfoCallback`: RSSI, TX power and maximum TX
/// power.
pub type ConnInfoCallback = Box<dyn FnOnce(i16, i16, i16)>;

/// `BluetoothDeviceClient::ServiceRecordsCallback`.
pub type ServiceRecordsCallback = Box<dyn FnOnce(&ServiceRecordList)>;

/// The reply callback of a method call on an object proxy.
type ReplyCallback<T> = Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>;

/// `BluetoothDeviceClient::ConnectionParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionParameters {
    /// The lower bound to request for the connection interval, in units of
    /// 1.25 ms.
    pub min_connection_interval: u16,
    /// The upper bound to request for the connection interval, in units of
    /// 1.25 ms.
    pub max_connection_interval: u16,
}

/// `BluetoothDeviceClient::Properties`: the properties of one device.
pub struct Properties<T: Transport> {
    property_set: Rc<PropertySet<T>>,
    /// `address`. Read-only.
    pub address: Rc<Property<String, T>>,
    /// `address_type`. Read-only.
    pub address_type: Rc<Property<String, T>>,
    /// `name`. Read-only.
    pub name: Rc<Property<String, T>>,
    /// `icon`. Read-only.
    pub icon: Rc<Property<String, T>>,
    /// `bluetooth_class`. Read-only.
    pub bluetooth_class: Rc<Property<u32, T>>,
    /// `type`. Read-only.
    pub r#type: Rc<Property<String, T>>,
    /// `appearance`. Read-only.
    pub appearance: Rc<Property<u16, T>>,
    /// `vendor`. Read-only. This property is not registered, as in the C++
    /// code, so it never changes.
    pub vendor: Rc<Property<u16, T>>,
    /// `uuids`. Read-only.
    pub uuids: Rc<Property<Vec<String>, T>>,
    /// `tx_power`. Read-only.
    pub tx_power: Rc<Property<i16, T>>,
    /// `paired`. Read-only.
    pub paired: Rc<Property<bool, T>>,
    /// `bonded`. Read-only.
    pub bonded: Rc<Property<bool, T>>,
    /// `connected`. Read-only.
    pub connected: Rc<Property<bool, T>>,
    /// `connected_le`. Read-only.
    pub connected_le: Rc<Property<bool, T>>,
    /// `trusted`.
    pub trusted: Rc<Property<bool, T>>,
    /// `blocked`.
    pub blocked: Rc<Property<bool, T>>,
    /// `alias`.
    pub alias: Rc<Property<String, T>>,
    /// `adapter`. Read-only.
    pub adapter: Rc<Property<ObjectPath, T>>,
    /// `legacy_pairing`. Read-only.
    pub legacy_pairing: Rc<Property<bool, T>>,
    /// `modalias`. Read-only.
    pub modalias: Rc<Property<String, T>>,
    /// `rssi`. Read-only.
    pub rssi: Rc<Property<i16, T>>,
    /// `manufacturer_data`. Read-only.
    pub manufacturer_data: Rc<Property<BTreeMap<u16, Vec<u8>>, T>>,
    /// `service_data`. Read-only.
    pub service_data: Rc<Property<BTreeMap<String, Vec<u8>>, T>>,
    /// `services_resolved`. Read-only.
    pub services_resolved: Rc<Property<bool, T>>,
    /// `advertising_data_flags`. Read-only.
    pub advertising_data_flags: Rc<Property<Vec<u8>, T>>,
    /// `mtu`. Read-only.
    pub mtu: Rc<Property<u16, T>>,
    /// `eir`. Read-only.
    pub eir: Rc<Property<Vec<u8>, T>>,
}

impl<T: Transport + 'static> Properties<T> {
    /// `Properties(object_proxy, interface_name, callback)`: registers each
    /// property that the C++ code registers. `vendor` is not registered.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface_name: &str,
        callback: PropertyChangedCallback,
    ) -> Self {
        let property_set = PropertySet::new(object_proxy, interface_name, Some(callback));
        let this = Self {
            address: Property::new(),
            address_type: Property::new(),
            name: Property::new(),
            icon: Property::new(),
            bluetooth_class: Property::new(),
            r#type: Property::new(),
            appearance: Property::new(),
            vendor: Property::new(),
            uuids: Property::new(),
            tx_power: Property::new(),
            paired: Property::new(),
            bonded: Property::new(),
            connected: Property::new(),
            connected_le: Property::new(),
            trusted: Property::new(),
            blocked: Property::new(),
            alias: Property::new(),
            adapter: Property::new(),
            legacy_pairing: Property::new(),
            modalias: Property::new(),
            rssi: Property::new(),
            manufacturer_data: Property::new(),
            service_data: Property::new(),
            services_resolved: Property::new(),
            advertising_data_flags: Property::new(),
            mtu: Property::new(),
            eir: Property::new(),
            property_set,
        };
        let set = &this.property_set;
        set.register_property(names::ADDRESS_PROPERTY, this.address.clone());
        set.register_property(names::ADDRESS_TYPE_PROPERTY, this.address_type.clone());
        set.register_property(names::NAME_PROPERTY, this.name.clone());
        set.register_property(names::ICON_PROPERTY, this.icon.clone());
        set.register_property(names::CLASS_PROPERTY, this.bluetooth_class.clone());
        set.register_property(names::TYPE_PROPERTY, this.r#type.clone());
        set.register_property(names::APPEARANCE_PROPERTY, this.appearance.clone());
        set.register_property(names::UUIDS_PROPERTY, this.uuids.clone());
        set.register_property(names::PAIRED_PROPERTY, this.paired.clone());
        set.register_property(names::BONDED_PROPERTY_PLACEHOLDER, this.bonded.clone());
        set.register_property(names::CONNECTED_PROPERTY, this.connected.clone());
        set.register_property(names::CONNECTED_LE_PROPERTY, this.connected_le.clone());
        set.register_property(names::TRUSTED_PROPERTY, this.trusted.clone());
        set.register_property(names::BLOCKED_PROPERTY, this.blocked.clone());
        set.register_property(names::ALIAS_PROPERTY, this.alias.clone());
        set.register_property(names::ADAPTER_PROPERTY, this.adapter.clone());
        set.register_property(names::LEGACY_PAIRING_PROPERTY, this.legacy_pairing.clone());
        set.register_property(names::MODALIAS_PROPERTY, this.modalias.clone());
        set.register_property(names::RSSI_PROPERTY, this.rssi.clone());
        set.register_property(names::TX_POWER_PROPERTY, this.tx_power.clone());
        set.register_property(
            names::MANUFACTURER_DATA_PROPERTY,
            this.manufacturer_data.clone(),
        );
        set.register_property(names::SERVICE_DATA_PROPERTY, this.service_data.clone());
        set.register_property(
            names::SERVICES_RESOLVED_PROPERTY,
            this.services_resolved.clone(),
        );
        set.register_property(
            names::ADVERTISING_DATA_FLAGS_PROPERTY,
            this.advertising_data_flags.clone(),
        );
        set.register_property(names::MTU_PROPERTY, this.mtu.clone());
        set.register_property(names::EIR_PROPERTY, this.eir.clone());
        this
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

/// `BluetoothDeviceClient::Observer`. All methods have empty defaults.
pub trait BluetoothDeviceClientObserver {
    /// `DeviceAdded(object_path)`.
    fn device_added(&self, _object_path: &ObjectPath) {}

    /// `DeviceRemoved(object_path)`.
    fn device_removed(&self, _object_path: &ObjectPath) {}

    /// `DevicePropertyChanged(object_path, property_name)`.
    fn device_property_changed(&self, _object_path: &ObjectPath, _property_name: &str) {}
}

/// `BluetoothDeviceClient`.
pub trait BluetoothDeviceClient<T: Transport>: BluezDBusClient<T> {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn BluetoothDeviceClientObserver>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn BluetoothDeviceClientObserver>);

    /// `GetDevicesForAdapter(adapter_path)`.
    fn get_devices_for_adapter(&self, adapter_path: &ObjectPath) -> Vec<ObjectPath>;

    /// `GetProperties(object_path)`. The C++ returns a `Properties*`. This
    /// returns the holder, which the caller can downcast with `as_any`.
    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>>;

    /// `Connect(object_path, callback, error_callback)`.
    fn connect(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `ConnectClassic(object_path, callback, error_callback)`.
    fn connect_classic(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `ConnectLE(object_path, callback, error_callback)`.
    fn connect_le(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `Disconnect(object_path, callback, error_callback)`.
    fn disconnect(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `DisconnectLE(object_path, callback, error_callback)`.
    fn disconnect_le(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `ConnectProfile(object_path, uuid, callback, error_callback)`.
    fn connect_profile(
        &self,
        object_path: &ObjectPath,
        uuid: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `DisconnectProfile(object_path, uuid, callback, error_callback)`.
    fn disconnect_profile(
        &self,
        object_path: &ObjectPath,
        uuid: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `Pair(object_path, callback, error_callback)`.
    fn pair(&self, object_path: &ObjectPath, callback: OnceClosure, error_callback: ErrorCallback);

    /// `CancelPairing(object_path, callback, error_callback)`.
    fn cancel_pairing(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `GetConnInfo(object_path, callback, error_callback)`.
    fn get_conn_info(
        &self,
        object_path: &ObjectPath,
        callback: ConnInfoCallback,
        error_callback: ErrorCallback,
    );

    /// `SetLEConnectionParameters(object_path, conn_params, callback,
    /// error_callback)`.
    fn set_le_connection_parameters(
        &self,
        object_path: &ObjectPath,
        conn_params: &ConnectionParameters,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `GetServiceRecords(object_path, callback, error_callback)`.
    fn get_service_records(
        &self,
        object_path: &ObjectPath,
        callback: ServiceRecordsCallback,
        error_callback: ErrorCallback,
    );

    /// `ExecuteWrite(object_path, callback, error_callback)`.
    fn execute_write(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `AbortWrite(object_path, callback, error_callback)`.
    fn abort_write(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

impl<T: Transport + 'static> ObjectManagerInterface<T> for BluetoothDeviceClientImpl<T> {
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
            .notify(|observer| observer.device_added(object_path));
    }

    /// `ObjectRemoved(object_path, interface_name)`.
    fn object_removed(&self, object_path: &ObjectPath, _interface_name: &str) {
        self.observers
            .notify(|observer| observer.device_removed(object_path));
    }
}

/// `ReadAttributeValue(struct_reader)`. Returns `None` where the C++ code
/// returns `nullptr`.
///
/// A type byte that is not an attribute type makes the result `None`. The C++
/// enum keeps the byte, which this port cannot represent.
fn read_attribute_value<T: Transport>(
    struct_reader: &mut MessageReader<T>,
) -> Option<BluetoothServiceAttributeValueBlueZ> {
    let mut type_val: u8 = 0;
    if !struct_reader.pop_byte(&mut type_val) {
        return None;
    }
    let type_ = attribute_type_from_byte(type_val)?;
    let mut size: u32 = 0;
    if !struct_reader.pop_uint32(&mut size) {
        return None;
    }
    let size = size as usize;
    let mut value: Option<Value> = None;
    match type_ {
        AttributeType::Null => {}
        AttributeType::Uint | AttributeType::Int => match size {
            // The sign does not matter here, only the size.
            1 => {
                let mut byte: u8 = 0;
                if !struct_reader.pop_variant_of_byte(&mut byte) {
                    return None;
                }
                value = Some(Value::Int(i32::from(byte)));
            }
            2 => {
                let mut short_val: u16 = 0;
                if !struct_reader.pop_variant_of_uint16(&mut short_val) {
                    return None;
                }
                value = Some(Value::Int(i32::from(short_val)));
            }
            4 => {
                let mut val: u32 = 0;
                if !struct_reader.pop_variant_of_uint32(&mut val) {
                    return None;
                }
                value = Some(Value::Int(val as i32));
            }
            // Size 8, and any other size, is DUMP_WILL_BE_NOTREACHED in C++. The
            // value stays empty, and no error is returned.
            _ => {}
        },
        AttributeType::Uuid | AttributeType::String | AttributeType::Url => {
            let mut s = String::new();
            if !struct_reader.pop_variant_of_string(&mut s) {
                return None;
            }
            value = Some(Value::String(s));
        }
        AttributeType::Bool => {
            let mut b = false;
            if !struct_reader.pop_variant_of_bool(&mut b) {
                return None;
            }
            value = Some(Value::Bool(b));
        }
        AttributeType::Sequence => {
            let mut variant_reader = MessageReader::new(None);
            if !struct_reader.pop_variant(&mut variant_reader) {
                return None;
            }
            let mut array_reader = MessageReader::new(None);
            if !variant_reader.pop_array(&mut array_reader) {
                return None;
            }
            let mut sequence: Sequence = Vec::new();
            while array_reader.has_more_data() {
                let mut element_reader = MessageReader::new(None);
                if !array_reader.pop_struct(&mut element_reader) {
                    return None;
                }
                let attribute_value = read_attribute_value(&mut element_reader)?;
                sequence.push(attribute_value);
            }
            return Some(BluetoothServiceAttributeValueBlueZ::from_sequence(
                Box::new(sequence),
            ));
        }
    }
    BluetoothServiceAttributeValueBlueZ::new(type_, size, value)
}

/// The attribute type of `value`, or `None` for a value outside the enum.
fn attribute_type_from_byte(value: u8) -> Option<AttributeType> {
    Some(match value {
        0 => AttributeType::Null,
        1 => AttributeType::Uint,
        2 => AttributeType::Int,
        3 => AttributeType::Uuid,
        4 => AttributeType::String,
        5 => AttributeType::Bool,
        6 => AttributeType::Sequence,
        7 => AttributeType::Url,
        _ => return None,
    })
}

/// `ReadRecord(array_reader)`: one service record, or `None`.
fn read_record<T: Transport>(
    array_reader: &mut MessageReader<T>,
) -> Option<BluetoothServiceRecordBlueZ> {
    let mut record = BluetoothServiceRecordBlueZ::default();
    while array_reader.has_more_data() {
        let mut dict_entry_reader = MessageReader::new(None);
        if !array_reader.pop_dict_entry(&mut dict_entry_reader) {
            return None;
        }
        let mut id: u16 = 0;
        if !dict_entry_reader.pop_uint16(&mut id) {
            return None;
        }
        let mut struct_reader = MessageReader::new(None);
        if !dict_entry_reader.pop_struct(&mut struct_reader) {
            return None;
        }
        let attribute_value = read_attribute_value(&mut struct_reader)?;
        record.add_record_entry(id, attribute_value);
    }
    Some(record)
}

/// `ReadRecordsFromMessage(reader, records)`. Appends the records of `reader`
/// to `records`, and returns false if the message is not valid.
fn read_records_from_message<T: Transport>(
    reader: &mut MessageReader<T>,
    records: &mut ServiceRecordList,
) -> bool {
    let mut array_reader = MessageReader::new(None);
    if !reader.pop_array(&mut array_reader) {
        return false;
    }
    while array_reader.has_more_data() {
        let mut nested_array_reader = MessageReader::new(None);
        if !array_reader.pop_array(&mut nested_array_reader) {
            return false;
        }
        let Some(record) = read_record(&mut nested_array_reader) else {
            return false;
        };
        records.push(record);
    }
    true
}

/// `BluetoothDeviceClientImpl`.
pub struct BluetoothDeviceClientImpl<T: Transport> {
    /// The weak pointer to this client, for the object manager and callbacks.
    self_weak: Weak<Self>,
    /// `object_manager_`: set by `init`.
    object_manager: RefCell<Option<Rc<ObjectManager<T>>>>,
    /// `observers_`.
    observers: ObserverList<dyn BluetoothDeviceClientObserver>,
    /// The histograms of the D-Bus call metrics.
    histograms: Histograms,
    /// The clock of the D-Bus call metrics, `base::Time::Now()`.
    clock: Rc<dyn Clock>,
}

impl<T: Transport + 'static> BluetoothDeviceClientImpl<T> {
    fn new(histograms: Histograms, clock: Rc<dyn Clock>) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            object_manager: RefCell::new(None),
            observers: ObserverList::default(),
            histograms,
            clock,
        })
    }

    /// `object_manager_->GetObjectProxy(object_path)`. Returns `None` when
    /// there is no proxy, or when the client is not initialized.
    fn object_proxy(&self, object_path: &ObjectPath) -> Option<Rc<ObjectProxy<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_object_proxy(object_path)
    }

    /// Wraps a reply handler so that it runs only while the client is alive,
    /// as the C++ `WeakPtr` does.
    fn guarded<F>(&self, handler: F) -> ReplyCallback<T>
    where
        F: FnOnce(&Self, Option<&Response<T>>, Option<&ErrorResponse<T>>) + 'static,
    {
        let weak = self.self_weak.clone();
        Box::new(
            move |response: Option<&Response<T>>, error_response: Option<&ErrorResponse<T>>| {
                if let Some(this) = weak.upgrade() {
                    handler(&this, response, error_response);
                }
            },
        )
    }

    /// Builds a method call on `interface` with the arguments that
    /// `write_args` writes, in order.
    fn build_method_call(
        interface: &str,
        member: &str,
        write_args: impl FnOnce(&mut MessageWriter<T>),
    ) -> MethodCall<T> {
        let mut method_call = MethodCall::<T>::new(interface, member);
        {
            let mut writer = MessageWriter::<T>::new(Some(&mut method_call));
            write_args(&mut writer);
        }
        method_call
    }

    /// A call on the device interface.
    fn new_method_call(
        &self,
        member: &str,
        write_args: impl FnOnce(&mut MessageWriter<T>),
    ) -> MethodCall<T> {
        Self::build_method_call(names::BLUETOOTH_DEVICE_INTERFACE, member, write_args)
    }

    /// A call on the plugin interface of the device.
    fn new_plugin_method_call(
        &self,
        member: &str,
        write_args: impl FnOnce(&mut MessageWriter<T>),
    ) -> MethodCall<T> {
        Self::build_method_call(names::BLUETOOTH_PLUGIN_DEVICE_INTERFACE, member, write_args)
    }

    /// Calls a device method whose reply only needs `callback` on success, and
    /// `OnError` on failure.
    fn call_method_on_device(
        &self,
        object_path: &ObjectPath,
        member: &str,
        write_args: impl FnOnce(&mut MessageWriter<T>),
        timeout_ms: i32,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.new_method_call(member, write_args);
        let Some(proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DEVICE_ERROR, "");
            return;
        };
        proxy.call_method_with_error_response(
            &mut method_call,
            timeout_ms,
            self.guarded(move |_this, response, error_response| {
                on_method_response(callback, error_callback, response, error_response)
            }),
        );
    }

    /// `OnPropertyChanged(object_path, property_name)`.
    fn on_property_changed(&self, object_path: &ObjectPath, property_name: &str) {
        self.observers.notify(|observer| {
            observer.device_property_changed(object_path, property_name);
        });
    }
}

/// `OnMethodResponse`: runs `callback` on a reply, or `OnError` on an error.
fn on_method_response<T: Transport>(
    callback: OnceClosure,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    if response.is_some() {
        callback();
    } else {
        on_error(error_callback, error_response);
    }
}

/// `OnError(error_callback, response)`: the error name and message, or
/// `NO_RESPONSE_ERROR` when there is no error reply.
fn on_error<T: Transport>(error_callback: ErrorCallback, response: Option<&ErrorResponse<T>>) {
    let (error_name, error_message) = match response {
        Some(response) => {
            let mut reader = MessageReader::new(Some(&***response));
            let mut message = String::new();
            let name = response.get_error_name();
            reader.pop_string(&mut message);
            (name, message)
        }
        None => (NO_RESPONSE_ERROR.to_string(), String::new()),
    };
    error_callback(&error_name, &error_message);
}

impl<T: Transport + 'static> Drop for BluetoothDeviceClientImpl<T> {
    /// `~BluetoothDeviceClientImpl`. Unregisters the adapter interface, as the
    /// C++ code does. That name is the adapter's, not the device's. See the
    /// module documentation.
    fn drop(&mut self) {
        if let Some(object_manager) = self.object_manager.get_mut().take() {
            object_manager.unregister_interface(names::BLUETOOTH_ADAPTER_INTERFACE);
        }
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothDeviceClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_manager = ObjectManager::create(
            bus,
            bluetooth_service_name,
            &ObjectPath::new(names::BLUETOOTH_OBJECT_MANAGER_SERVICE_PATH),
        );
        let interface: Weak<dyn ObjectManagerInterface<T>> = self.self_weak.clone();
        object_manager.register_interface(names::BLUETOOTH_DEVICE_INTERFACE, interface);
        *self.object_manager.borrow_mut() = Some(object_manager);
    }
}

impl<T: Transport + 'static> BluetoothDeviceClient<T> for BluetoothDeviceClientImpl<T> {
    fn add_observer(&self, observer: &Rc<dyn BluetoothDeviceClientObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothDeviceClientObserver>) {
        self.observers.remove(observer);
    }

    fn get_devices_for_adapter(&self, adapter_path: &ObjectPath) -> Vec<ObjectPath> {
        let Some(object_manager) = self.object_manager.borrow().clone() else {
            return Vec::new();
        };
        let mut object_paths = Vec::new();
        for device_path in
            object_manager.get_objects_with_interface(names::BLUETOOTH_DEVICE_INTERFACE)
        {
            // A device without properties is skipped here.
            let Some(holder) =
                object_manager.get_properties(&device_path, names::BLUETOOTH_DEVICE_INTERFACE)
            else {
                continue;
            };
            let Some(properties) = holder.as_any().downcast_ref::<Properties<T>>() else {
                continue;
            };
            if *properties.adapter.value() == *adapter_path {
                object_paths.push(device_path);
            }
        }
        object_paths
    }

    fn get_properties(&self, object_path: &ObjectPath) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_manager
            .borrow()
            .as_ref()?
            .get_properties(object_path, names::BLUETOOTH_DEVICE_INTERFACE)
    }

    fn connect(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        // Connect may take an arbitrary length of time, so use the max timeout.
        self.call_method_on_device(
            object_path,
            names::CONNECT,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_MAX,
            callback,
            error_callback,
        );
    }

    fn connect_classic(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        // ConnectClassic may take an arbitrary length of time, so use the max
        // timeout.
        self.call_method_on_device(
            object_path,
            CONNECT_CLASSIC_PLACEHOLDER,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_MAX,
            callback,
            error_callback,
        );
    }

    fn connect_le(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        // ConnectLE may take an arbitrary length of time, so use the max timeout.
        self.call_method_on_device(
            object_path,
            names::CONNECT_LE,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_MAX,
            callback,
            error_callback,
        );
    }

    fn disconnect(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.call_method_on_device(
            object_path,
            names::DISCONNECT,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            callback,
            error_callback,
        );
    }

    fn disconnect_le(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.call_method_on_device(
            object_path,
            names::DISCONNECT_LE,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            callback,
            error_callback,
        );
    }

    fn connect_profile(
        &self,
        object_path: &ObjectPath,
        uuid: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.call_method_on_device(
            object_path,
            names::CONNECT_PROFILE,
            |writer| writer.append_string(uuid),
            ObjectProxy::<T>::TIMEOUT_MAX,
            callback,
            error_callback,
        );
    }

    fn disconnect_profile(
        &self,
        object_path: &ObjectPath,
        uuid: &str,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let method_call = self.new_method_call(names::DISCONNECT_PROFILE, |writer| {
            writer.append_string(uuid)
        });
        let Some(proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DEVICE_ERROR, "");
            return;
        };
        // The C++ code reads base::Time::Now() after the proxy check.
        let start_time = self.clock.now();
        let mut method_call = method_call;
        proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            self.guarded(move |this, response, error_response| {
                on_disconnect_profile_response(
                    this,
                    callback,
                    error_callback,
                    start_time,
                    response,
                    error_response,
                )
            }),
        );
    }

    fn pair(&self, object_path: &ObjectPath, callback: OnceClosure, error_callback: ErrorCallback) {
        self.call_method_on_device(
            object_path,
            names::PAIR,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_MAX,
            callback,
            error_callback,
        );
    }

    fn cancel_pairing(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.call_method_on_device(
            object_path,
            names::CANCEL_PAIRING,
            |_| {},
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            callback,
            error_callback,
        );
    }

    fn get_conn_info(
        &self,
        object_path: &ObjectPath,
        callback: ConnInfoCallback,
        error_callback: ErrorCallback,
    ) {
        let method_call = self.new_plugin_method_call(names::GET_CONN_INFO, |_| {});
        let Some(proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DEVICE_ERROR, "");
            return;
        };
        let mut method_call = method_call;
        proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            self.guarded(move |_this, response, error_response| {
                on_get_conn_info_response(callback, error_callback, response, error_response)
            }),
        );
    }

    fn set_le_connection_parameters(
        &self,
        object_path: &ObjectPath,
        conn_params: &ConnectionParameters,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let Some(proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DEVICE_ERROR, "");
            return;
        };
        let mut method_call =
            self.new_plugin_method_call(names::SET_LE_CONNECTION_PARAMETERS, |writer| {
                let mut dict_writer = MessageWriter::<T>::new(None);
                writer.open_array("{sq}", &mut dict_writer);
                {
                    let mut entry = MessageWriter::<T>::new(None);
                    dict_writer.open_dict_entry(&mut entry);
                    entry.append_string(names::LE_CONNECTION_PARAMETER_MINIMUM_CONNECTION_INTERVAL);
                    entry.append_uint16(conn_params.min_connection_interval);
                    dict_writer.close_container(&mut entry);
                }
                {
                    let mut entry = MessageWriter::<T>::new(None);
                    dict_writer.open_dict_entry(&mut entry);
                    entry.append_string(names::LE_CONNECTION_PARAMETER_MAXIMUM_CONNECTION_INTERVAL);
                    entry.append_uint16(conn_params.max_connection_interval);
                    dict_writer.close_container(&mut entry);
                }
                writer.close_container(&mut dict_writer);
            });
        proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            self.guarded(move |_this, response, error_response| {
                on_method_response(callback, error_callback, response, error_response)
            }),
        );
    }

    fn get_service_records(
        &self,
        object_path: &ObjectPath,
        callback: ServiceRecordsCallback,
        error_callback: ErrorCallback,
    ) {
        let mut method_call = self.new_method_call(names::GET_SERVICE_RECORDS, |_| {});
        let Some(proxy) = self.object_proxy(object_path) else {
            error_callback(UNKNOWN_DEVICE_ERROR, "");
            return;
        };
        // The C++ code reads base::Time::Now() after the proxy check.
        let start_time = self.clock.now();
        proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            self.guarded(move |this, response, error_response| {
                on_get_service_records_response(
                    this,
                    callback,
                    error_callback,
                    start_time,
                    response,
                    error_response,
                )
            }),
        );
    }

    fn execute_write(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        self.call_method_on_device(
            object_path,
            names::EXECUTE_WRITE,
            |writer| writer.append_bool(true),
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            callback,
            error_callback,
        );
    }

    fn abort_write(
        &self,
        object_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        // The C++ code calls ExecuteWrite with `false`.
        self.call_method_on_device(
            object_path,
            names::EXECUTE_WRITE,
            |writer| writer.append_bool(false),
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            callback,
            error_callback,
        );
    }
}

/// `kConnectClassicPlaceholder`, until
/// `bluetooth_device::kConnectClassic` is in the service constants.
const CONNECT_CLASSIC_PLACEHOLDER: &str = "ConnectClassic";

/// `OnDisconnectProfileResponse`.
fn on_disconnect_profile_response<T: Transport>(
    this: &BluetoothDeviceClientImpl<T>,
    callback: OnceClosure,
    error_callback: ErrorCallback,
    start_time: Time,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    if response.is_some() {
        record_success(
            &this.histograms,
            &*this.clock,
            DISCONNECT_PROFILE_METHOD,
            start_time,
        );
        callback();
    } else {
        let name = error_response.map(|e| e.get_error_name());
        record_failure(&this.histograms, DISCONNECT_PROFILE_METHOD, name.as_deref());
        on_error(error_callback, error_response);
    }
}

/// `OnGetConnInfoResponse`.
fn on_get_conn_info_response<T: Transport>(
    callback: ConnInfoCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut rssi: i16 = UNKNOWN_POWER;
    let mut transmit_power: i16 = UNKNOWN_POWER;
    let mut max_transmit_power: i16 = UNKNOWN_POWER;
    let mut reader = MessageReader::<T>::new(Some(&**response));
    // The C++ code logs a bad reply and still runs the callback with the values
    // that were read, so the reads stop at the first failure.
    if !(reader.pop_int16(&mut rssi)
        && reader.pop_int16(&mut transmit_power)
        && reader.pop_int16(&mut max_transmit_power))
    {
        // LOG(ERROR): "Arguments for GetConnInfo invalid."
    }
    callback(rssi, transmit_power, max_transmit_power);
}

/// `OnGetServiceRecordsResponse`.
fn on_get_service_records_response<T: Transport>(
    this: &BluetoothDeviceClientImpl<T>,
    callback: ServiceRecordsCallback,
    error_callback: ErrorCallback,
    start_time: Time,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        let name = error_response.map(|e| e.get_error_name());
        record_failure(
            &this.histograms,
            GET_SERVICE_RECORDS_METHOD,
            name.as_deref(),
        );
        on_error(error_callback, error_response);
        return;
    };
    record_success(
        &this.histograms,
        &*this.clock,
        GET_SERVICE_RECORDS_METHOD,
        start_time,
    );
    let mut records = ServiceRecordList::new();
    let mut reader = MessageReader::<T>::new(Some(&**response));
    if !read_records_from_message(&mut reader, &mut records) {
        callback(&ServiceRecordList::new());
        return;
    }
    callback(&records);
}

/// `BluetoothDeviceClient::Create()`. The histograms and the clock are the
/// ones of the D-Bus metrics. See the module documentation.
pub fn create<T: Transport + 'static>(
    histograms: Histograms,
    clock: Rc<dyn Clock>,
) -> Rc<dyn BluetoothDeviceClient<T>> {
    BluetoothDeviceClientImpl::<T>::new(histograms, clock)
}

#[cfg(test)]
mod tests;
