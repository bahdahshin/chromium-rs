// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_dbus_client.h` and
//! `device/bluetooth/floss/floss_dbus_client.cc`.
//!
//! The C++ template functions become traits. [`DBusType`] is
//! `GetDBusTypeInfo`, [`DBusRead`] is `ReadDBusParam` and [`DBusWrite`] is
//! `WriteDBusParam`. The associated functions of [`FlossDBusClient`] call them.
//! Arguments of a method call are a tuple, read by [`DBusWriteAll`] and
//! [`DBusReadAll`], because Rust has no variadic templates.
//!
//! The D-Bus bus is `dbus_s2::bus::Bus`, and the calls on it are the ones
//! that [`FlossDBusClient::call_method`] and [`FlossProperty::init`] make.
//! Exporting a method is not on that bus, so it is done through
//! [`crate::exported_callback_manager::ExportCallbackBus`].

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicI32, Ordering};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_update_client_s1::version::Version;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::transport::Transport;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use crate::bluetooth_device::ConnectErrorCode;
use dbus_s1::exported_object::MethodCallCallback;

use crate::exported_callback_manager::ExportCallbackBus;
use crate::floss_adapter_client::{
    BluetoothDeviceType, BtAdapterRole, BtAddressType, VendorProductInfo,
};

/// `kDBusTimeoutMs`. The C++ variable is an `extern int`, so it is an atomic here.
/// All Floss D-Bus methods return immediately, so the timeout is short.
pub static DBUS_TIMEOUT_MS: AtomicI32 = AtomicI32::new(2000);

/// `kAdapterEnabledTimeoutMs`. Waiting for the HCI enabled change takes longer
/// when a device is connected.
pub static ADAPTER_ENABLED_TIMEOUT_MS: AtomicI32 = AtomicI32::new(5000);

/// `kAdapterService`.
pub const ADAPTER_SERVICE: &str = "org.chromium.bluetooth";
/// `kManagerService`.
pub const MANAGER_SERVICE: &str = "org.chromium.bluetooth.Manager";

/// `kAdapterLoggingObjectFormat`. `%d` is the adapter index.
pub const ADAPTER_LOGGING_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/logging";
/// `kAdapterObjectFormat`.
pub const ADAPTER_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/adapter";
/// `kAdminObjectFormat`.
pub const ADMIN_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/admin";
/// `kBatteryManagerObjectFormat`.
pub const BATTERY_MANAGER_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/battery_manager";
/// `kBluetoothTelephonyObjectFormat`.
pub const BLUETOOTH_TELEPHONY_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/telephony";
/// `kGattObjectFormat`.
pub const GATT_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/gatt";
/// `kManagerObject`.
pub const MANAGER_OBJECT: &str = "/org/chromium/bluetooth/Manager";
/// `kMediaObjectFormat`.
pub const MEDIA_OBJECT_FORMAT: &str = "/org/chromium/bluetooth/hci%d/media";

/// `kAdapterInterface`.
pub const ADAPTER_INTERFACE: &str = "org.chromium.bluetooth.Bluetooth";
/// `kAdapterLoggingInterface`.
pub const ADAPTER_LOGGING_INTERFACE: &str = "org.chromium.bluetooth.Logging";
/// `kAdminInterface`.
pub const ADMIN_INTERFACE: &str = "org.chromium.bluetooth.BluetoothAdmin";
/// `kBatteryManagerInterface`.
pub const BATTERY_MANAGER_INTERFACE: &str = "org.chromium.bluetooth.BatteryManager";
/// `kBluetoothTelephonyInterface`.
pub const BLUETOOTH_TELEPHONY_INTERFACE: &str = "org.chromium.bluetooth.BluetoothTelephony";
/// `kExperimentalInterface`.
pub const EXPERIMENTAL_INTERFACE: &str = "org.chromium.bluetooth.Experimental";
/// `kGattInterface`.
pub const GATT_INTERFACE: &str = "org.chromium.bluetooth.BluetoothGatt";
/// `kManagerInterface`.
pub const MANAGER_INTERFACE: &str = "org.chromium.bluetooth.Manager";
/// `kSocketManagerInterface`.
pub const SOCKET_MANAGER_INTERFACE: &str = "org.chromium.bluetooth.SocketManager";

/// Method and signal names of `floss::adapter`.
pub mod adapter {
    pub const GET_ADDRESS: &str = "GetAddress";
    pub const GET_NAME: &str = "GetName";
    pub const SET_NAME: &str = "SetName";
    pub const GET_DISCOVERABLE: &str = "GetDiscoverable";
    pub const GET_DISCOVERABLE_TIMEOUT: &str = "GetDiscoverableTimeout";
    pub const SET_DISCOVERABLE: &str = "SetDiscoverable";
    pub const IS_LE_EXTENDED_ADVERTISING_SUPPORTED: &str = "IsLeExtendedAdvertisingSupported";
    pub const START_DISCOVERY: &str = "StartDiscovery";
    pub const CANCEL_DISCOVERY: &str = "CancelDiscovery";
    pub const CREATE_BOND: &str = "CreateBond";
    pub const CANCEL_BOND_PROCESS: &str = "CancelBondProcess";
    pub const REMOVE_BOND: &str = "RemoveBond";
    pub const GET_REMOTE_TYPE: &str = "GetRemoteType";
    pub const GET_REMOTE_CLASS: &str = "GetRemoteClass";
    pub const GET_REMOTE_APPEARANCE: &str = "GetRemoteAppearance";
    pub const GET_REMOTE_VENDOR_PRODUCT_INFO: &str = "GetRemoteVendorProductInfo";
    pub const GET_REMOTE_ADDRESS_TYPE: &str = "GetRemoteAddressType";
    pub const GET_CONNECTION_STATE: &str = "GetConnectionState";
    pub const GET_REMOTE_UUIDS: &str = "GetRemoteUuids";
    pub const FETCH_REMOTE_UUIDS: &str = "FetchRemoteUuids";
    pub const GET_BOND_STATE: &str = "GetBondState";
    pub const CONNECT_ALL_ENABLED_PROFILES: &str = "ConnectAllEnabledProfiles";
    pub const DISCONNECT_ALL_ENABLED_PROFILES: &str = "DisconnectAllEnabledProfiles";
    pub const REGISTER_CALLBACK: &str = "RegisterCallback";
    pub const UNREGISTER_CALLBACK: &str = "UnregisterCallback";
    pub const REGISTER_CONNECTION_CALLBACK: &str = "RegisterConnectionCallback";
    pub const UNREGISTER_CONNECTION_CALLBACK: &str = "UnregisterConnectionCallback";
    pub const REGISTER_SCANNER: &str = "RegisterScanner";
    pub const UNREGISTER_SCANNER: &str = "UnregisterScanner";
    pub const REGISTER_SCANNER_CALLBACK: &str = "RegisterScannerCallback";
    pub const UNREGISTER_SCANNER_CALLBACK: &str = "UnregisterScannerCallback";
    pub const START_SCAN: &str = "StartScan";
    pub const STOP_SCAN: &str = "StopScan";
    pub const SET_PAIRING_CONFIRMATION: &str = "SetPairingConfirmation";
    pub const SET_PIN: &str = "SetPin";
    pub const SET_PASSKEY: &str = "SetPasskey";
    pub const GET_BONDED_DEVICES: &str = "GetBondedDevices";
    pub const GET_CONNECTED_DEVICES: &str = "GetConnectedDevices";
    pub const SDP_SEARCH: &str = "SdpSearch";
    pub const CREATE_SDP_RECORD: &str = "CreateSdpRecord";
    pub const REMOVE_SDP_RECORD: &str = "RemoveSdpRecord";
    pub const GET_SUPPORTED_ROLES: &str = "GetSupportedRoles";

    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.BluetoothCallback";
    /// `kConnectionCallbackInterface`.
    pub const CONNECTION_CALLBACK_INTERFACE: &str =
        "org.chromium.bluetooth.BluetoothConnectionCallback";

    pub const ON_ADAPTER_PROPERTY_CHANGED: &str = "OnAdapterPropertyChanged";
    pub const ON_ADDRESS_CHANGED: &str = "OnAddressChanged";
    pub const ON_NAME_CHANGED: &str = "OnNameChanged";
    pub const ON_DISCOVERABLE_CHANGED: &str = "OnDiscoverableChanged";
    pub const ON_DEVICE_FOUND: &str = "OnDeviceFound";
    pub const ON_DEVICE_CLEARED: &str = "OnDeviceCleared";
    pub const ON_DEVICE_KEY_MISSING: &str = "OnDeviceKeyMissing";
    pub const ON_DEVICE_PROPERTIES_CHANGED: &str = "OnDevicePropertiesChanged";
    pub const ON_DISCOVERING_CHANGED: &str = "OnDiscoveringChanged";
    pub const ON_SSP_REQUEST: &str = "OnSspRequest";
    pub const ON_PIN_DISPLAY: &str = "OnPinDisplay";
    pub const ON_PIN_REQUEST: &str = "OnPinRequest";
    pub const ON_BOND_STATE_CHANGED: &str = "OnBondStateChanged";
    pub const ON_SDP_SEARCH_COMPLETE: &str = "OnSdpSearchComplete";
    pub const ON_SDP_RECORD_CREATED: &str = "OnSdpRecordCreated";
    pub const ON_DEVICE_CONNECTED: &str = "OnDeviceConnected";
    pub const ON_DEVICE_DISCONNECTED: &str = "OnDeviceDisconnected";
    pub const ON_DEVICE_CONNECTION_FAILED: &str = "OnDeviceConnectionFailed";
    pub const ON_SCANNER_REGISTERED: &str = "OnScannerRegistered";
    pub const ON_SCAN_RESULT: &str = "OnScanResult";
    pub const ON_ADVERTISEMENT_FOUND: &str = "OnAdvertisementFound";
    pub const ON_ADVERTISEMENT_LOST: &str = "OnAdvertisementLost";
}

/// Method and signal names of `floss::manager`.
pub mod manager {
    pub const START: &str = "Start";
    pub const STOP: &str = "Stop";
    pub const GET_ADAPTER_ENABLED: &str = "GetAdapterEnabled";
    pub const GET_FLOSS_ENABLED: &str = "GetFlossEnabled";
    pub const SET_FLOSS_ENABLED: &str = "SetFlossEnabled";
    pub const GET_STATE: &str = "GetState";
    pub const GET_AVAILABLE_ADAPTERS: &str = "GetAvailableAdapters";
    pub const GET_DEFAULT_ADAPTER: &str = "GetDefaultAdapter";
    pub const SET_DESIRED_DEFAULT_ADAPTER: &str = "SetDesiredDefaultAdapter";
    pub const GET_FLOSS_API_VERSION: &str = "GetFlossApiVersion";
    pub const REGISTER_CALLBACK: &str = "RegisterCallback";
    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.ManagerCallback";
    pub const ON_HCI_DEVICE_CHANGED: &str = "OnHciDeviceChanged";
    pub const ON_HCI_ENABLED_CHANGED: &str = "OnHciEnabledChanged";
    pub const ON_DEFAULT_ADAPTER_CHANGED: &str = "OnDefaultAdapterChanged";
}

/// Method and signal names of `floss::socket_manager`.
pub mod socket_manager {
    pub const REGISTER_CALLBACK: &str = "RegisterCallback";
    pub const UNREGISTER_CALLBACK: &str = "UnregisterCallback";
    pub const LISTEN_USING_INSECURE_L2CAP_CHANNEL: &str = "ListenUsingInsecureL2capChannel";
    pub const LISTEN_USING_INSECURE_L2CAP_LE_CHANNEL: &str = "ListenUsingInsecureL2capLeChannel";
    pub const LISTEN_USING_INSECURE_RFCOMM_WITH_SERVICE_RECORD: &str =
        "ListenUsingInsecureRfcommWithServiceRecord";
    pub const LISTEN_USING_L2CAP_CHANNEL: &str = "ListenUsingL2capChannel";
    pub const LISTEN_USING_L2CAP_LE_CHANNEL: &str = "ListenUsingL2capLeChannel";
    pub const LISTEN_USING_RFCOMM: &str = "ListenUsingRfcomm";
    pub const LISTEN_USING_RFCOMM_WITH_SERVICE_RECORD: &str = "ListenUsingRfcommWithServiceRecord";
    pub const CREATE_INSECURE_L2CAP_CHANNEL: &str = "CreateInsecureL2capChannel";
    pub const CREATE_INSECURE_L2CAP_LE_CHANNEL: &str = "CreateInsecureL2capLeChannel";
    pub const CREATE_INSECURE_RFCOMM_SOCKET_TO_SERVICE_RECORD: &str =
        "CreateInsecureRfcommSocketToServiceRecord";
    pub const CREATE_L2CAP_CHANNEL: &str = "CreateL2capChannel";
    pub const CREATE_L2CAP_LE_CHANNEL: &str = "CreateL2capLeChannel";
    pub const CREATE_RFCOMM_SOCKET_TO_SERVICE_RECORD: &str = "CreateRfcommSocketToServiceRecord";
    pub const ACCEPT: &str = "Accept";
    pub const CLOSE: &str = "Close";
    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.SocketManagerCallback";

    pub const ON_INCOMING_SOCKET_READY: &str = "OnIncomingSocketReady";
    pub const ON_INCOMING_SOCKET_CLOSED: &str = "OnIncomingSocketClosed";
    pub const ON_HANDLE_INCOMING_CONNECTION: &str = "OnHandleIncomingConnection";
    pub const ON_OUTGOING_CONNECTION_RESULT: &str = "OnOutgoingConnectionResult";
}

/// Method and signal names of `floss::gatt`.
pub mod gatt {
    pub const REGISTER_CLIENT: &str = "RegisterClient";
    pub const UNREGISTER_CLIENT: &str = "UnregisterClient";
    pub const CLIENT_CONNECT: &str = "ClientConnect";
    pub const CLIENT_DISCONNECT: &str = "ClientDisconnect";
    pub const REFRESH_DEVICE: &str = "RefreshDevice";
    pub const DISCOVER_SERVICES: &str = "DiscoverServices";
    pub const DISCOVER_SERVICE_BY_UUID: &str = "DiscoverServiceByUuid";
    pub const READ_CHARACTERISTIC: &str = "ReadCharacteristic";
    pub const READ_USING_CHARACTERISTIC_UUID: &str = "ReadUsingCharacteristicUuid";
    pub const WRITE_CHARACTERISTIC: &str = "WriteCharacteristic";
    pub const READ_DESCRIPTOR: &str = "ReadDescriptor";
    pub const WRITE_DESCRIPTOR: &str = "WriteDescriptor";
    pub const REGISTER_FOR_NOTIFICATION: &str = "RegisterForNotification";
    pub const BEGIN_RELIABLE_WRITE: &str = "BeginReliableWrite";
    pub const END_RELIABLE_WRITE: &str = "EndReliableWrite";
    pub const READ_REMOTE_RSSI: &str = "ReadRemoteRssi";
    pub const CONFIGURE_MTU: &str = "ConfigureMtu";
    pub const CONNECTION_PARAMETER_UPDATE: &str = "ConnectionParameterUpdate";
    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.BluetoothGattCallback";
    /// `kServerCallbackInterface`.
    pub const SERVER_CALLBACK_INTERFACE: &str =
        "org.chromium.bluetooth.BluetoothGattServerCallback";

    pub const ON_CLIENT_REGISTERED: &str = "OnClientRegistered";
    pub const ON_CLIENT_CONNECTION_STATE: &str = "OnClientConnectionState";
    pub const ON_PHY_UPDATE: &str = "OnPhyUpdate";
    pub const ON_PHY_READ: &str = "OnPhyRead";
    pub const ON_SEARCH_COMPLETE: &str = "OnSearchComplete";
    pub const ON_CHARACTERISTIC_READ: &str = "OnCharacteristicRead";
    pub const ON_CHARACTERISTIC_WRITE: &str = "OnCharacteristicWrite";
    pub const ON_EXECUTE_WRITE: &str = "OnExecuteWrite";
    pub const ON_DESCRIPTOR_READ: &str = "OnDescriptorRead";
    pub const ON_DESCRIPTOR_WRITE: &str = "OnDescriptorWrite";
    pub const ON_NOTIFY: &str = "OnNotify";
    pub const ON_READ_REMOTE_RSSI: &str = "OnReadRemoteRssi";
    pub const ON_CONFIGURE_MTU: &str = "OnConfigureMtu";
    pub const ON_CONNECTION_UPDATED: &str = "OnConnectionUpdated";
    pub const ON_SERVICE_CHANGED: &str = "OnServiceChanged";

    pub const REGISTER_SERVER: &str = "RegisterServer";
    pub const UNREGISTER_SERVER: &str = "UnregisterServer";
    pub const SERVER_CONNECT: &str = "ServerConnect";
    pub const SERVER_DISCONNECT: &str = "ServerDisconnect";
    pub const SERVER_SET_PREFERRED_PHY: &str = "ServerSetPreferredPhy";
    pub const SERVER_READ_PHY: &str = "ServerReadPhy";
    pub const ADD_SERVICE: &str = "AddService";
    pub const REMOVE_SERVICE: &str = "RemoveService";
    pub const CLEAR_SERVICES: &str = "ClearServices";
    pub const SEND_RESPONSE: &str = "SendResponse";
    pub const SERVER_SEND_NOTIFICATION: &str = "SendNotification";

    pub const ON_SERVER_REGISTERED: &str = "OnServerRegistered";
    pub const ON_SERVER_CONNECTION_STATE: &str = "OnServerConnectionState";
    pub const ON_SERVER_SERVICE_ADDED: &str = "OnServiceAdded";
    pub const ON_SERVER_SERVICE_REMOVED: &str = "OnServiceRemoved";
    pub const ON_SERVER_CHARACTERISTIC_READ_REQUEST: &str = "OnCharacteristicReadRequest";
    pub const ON_SERVER_DESCRIPTOR_READ_REQUEST: &str = "OnDescriptorReadRequest";
    pub const ON_SERVER_CHARACTERISTIC_WRITE_REQUEST: &str = "OnCharacteristicWriteRequest";
    pub const ON_SERVER_DESCRIPTOR_WRITE_REQUEST: &str = "OnDescriptorWriteRequest";
    pub const ON_SERVER_NOTIFICATION_SENT: &str = "OnNotificationSent";
    pub const ON_SERVER_MTU_CHANGED: &str = "OnMtuChanged";
    pub const ON_SERVER_SUBRATE_CHANGE: &str = "OnSubrateChange";
}

/// Method and signal names of `floss::advertiser`.
pub mod advertiser {
    pub const REGISTER_CALLBACK: &str = "RegisterAdvertiserCallback";
    pub const UNREGISTER_CALLBACK: &str = "UnregisterAdvertiserCallback";
    pub const START_ADVERTISING_SET: &str = "StartAdvertisingSet";
    pub const STOP_ADVERTISING_SET: &str = "StopAdvertisingSet";
    pub const GET_OWN_ADDRESS: &str = "GetOwnAddress";
    pub const ENABLE_ADVERTISING_SET: &str = "EnableAdvertisingSet";
    pub const SET_ADVERTISING_DATA: &str = "SetAdvertisingData";
    pub const SET_SCAN_RESPONSE_DATA: &str = "SetScanResponseData";
    pub const SET_ADVERTISING_PARAMETERS: &str = "SetAdvertisingParameters";
    pub const SET_PERIODIC_ADVERTISING_PARAMETERS: &str = "SetPeriodicAdvertisingParameters";
    pub const SET_PERIODIC_ADVERTISING_DATA: &str = "SetPeriodicAdvertisingData";
    pub const SET_PERIODIC_ADVERTISING_ENABLE: &str = "SetPeriodicAdvertisingEnable";

    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.AdvertisingSetCallback";
    pub const ON_ADVERTISING_SET_STARTED: &str = "OnAdvertisingSetStarted";
    pub const ON_OWN_ADDRESS_READ: &str = "OnOwnAddressRead";
    pub const ON_ADVERTISING_SET_STOPPED: &str = "OnAdvertisingSetStopped";
    pub const ON_ADVERTISING_ENABLED: &str = "OnAdvertisingEnabled";
    pub const ON_ADVERTISING_DATA_SET: &str = "OnAdvertisingDataSet";
    pub const ON_SCAN_RESPONSE_DATA_SET: &str = "OnScanResponseDataSet";
    pub const ON_ADVERTISING_PARAMETERS_UPDATED: &str = "OnAdvertisingParametersUpdated";
    pub const ON_PERIODIC_ADVERTISING_PARAMETERS_UPDATED: &str =
        "OnPeriodicAdvertisingParametersUpdated";
    pub const ON_PERIODIC_ADVERTISING_DATA_SET: &str = "OnPeriodicAdvertisingDataSet";
    pub const ON_PERIODIC_ADVERTISING_ENABLED: &str = "OnPeriodicAdvertisingEnabled";
}

/// Method and signal names of `floss::battery_manager`.
pub mod battery_manager {
    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.BatteryManagerCallback";
    pub const REGISTER_BATTERY_CALLBACK: &str = "RegisterBatteryCallback";
    pub const UNREGISTER_BATTERY_CALLBACK: &str = "UnregisterBatteryCallback";
    pub const GET_BATTERY_INFORMATION: &str = "GetBatteryInformation";

    pub const ON_BATTERY_INFO_UPDATED: &str = "OnBatteryInfoUpdated";
}

/// Method names of `floss::bluetooth_telephony`.
pub mod bluetooth_telephony {
    pub const SET_PHONE_OPS_ENABLED: &str = "SetPhoneOpsEnabled";
}

/// Method and signal names of `floss::admin`.
pub mod admin {
    pub const REGISTER_CALLBACK: &str = "RegisterAdminPolicyCallback";
    pub const UNREGISTER_CALLBACK: &str = "UnregisterAdminPolicyCallback";
    /// `kCallbackInterface`.
    pub const CALLBACK_INTERFACE: &str = "org.chromium.bluetooth.AdminPolicyCallback";
    pub const ON_SERVICE_ALLOWLIST_CHANGED: &str = "OnServiceAllowlistChanged";
    pub const ON_DEVICE_POLICY_EFFECT_CHANGED: &str = "OnDevicePolicyEffectChanged";
    pub const SET_ALLOWED_SERVICES: &str = "SetAllowedServices";
    pub const GET_ALLOWED_SERVICES: &str = "GetAllowedServices";
    pub const GET_DEVICE_POLICY_EFFECT: &str = "GetDevicePolicyEffect";
    pub const SET_SIMPLE_SECURE_PAIRING_ENABLED: &str = "SetAcceptSspRequest";
}

/// Method names of `floss::adapter_logging`.
pub mod adapter_logging {
    pub const IS_DEBUG_ENABLED: &str = "IsDebugEnabled";
    pub const SET_DEBUG_LOGGING: &str = "SetDebugLogging";
}

/// Method names of `floss::experimental`.
pub mod experimental {
    pub const SET_LL_PRIVACY: &str = "SetLLPrivacy";
}

/// `FlossDeviceId::kDeviceIdNameKey`.
pub const DEVICE_ID_NAME_KEY: &str = "name";
/// `FlossDeviceId::kDeviceIdAddressKey`.
pub const DEVICE_ID_ADDRESS_KEY: &str = "address";

/// `floss::FlossDeviceId`: a BluetoothDevice structure for the D-Bus APIs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlossDeviceId {
    pub address: String,
    pub name: String,
}

impl fmt::Display for FlossDeviceId {
    /// `operator<<`: `FlossDeviceId(<address>, <name>)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FlossDeviceId({}, {})", self.address, self.name)
    }
}

/// `floss::Error`: an error sent through D-Bus, as a name and a message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Error {
    pub name: String,
    pub message: String,
}

impl Error {
    /// `Error(const std::string& name, const std::string& message)`.
    pub fn new(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    /// `operator<<` and `ToString`: `<error name>: <error message>`. An empty
    /// name is written as `<no error name>`, and an empty message is left out.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)?;
        if self.name.is_empty() {
            write!(f, "<no error name>")?;
        }
        if !self.message.is_empty() {
            write!(f, ": {}", self.message)?;
        }
        Ok(())
    }
}

/// `floss::Void`: the return type of a D-Bus method that returns nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Void;

/// `floss::DBusResult<T>`: the value, or the error of a D-Bus method call.
pub type DBusResult<T> = Result<T, Error>;

/// `floss::ResponseCallback<T>`.
pub type ResponseCallback<T> = Box<dyn FnOnce(DBusResult<T>)>;

/// A boxed `base::OnceCallback<void(T)>`.
pub type OnceFn<T> = Box<dyn FnOnce(T)>;

/// A shared `base::RepeatingCallback<void(const T&)>`.
pub type UpdateCallback<T> = Rc<dyn Fn(&T)>;

/// `floss::WeaklyOwnedCallback<T>`: a `base::OnceCallback<void(T)>` that is
/// owned by its creator, with a weak pointer for a posted task.
///
/// The C++ `unique_ptr` is an `Rc` here, because the weak pointer needs a
/// shared owner. Dropping the last `Rc` drops the callback without running it,
/// as deleting the C++ object does. The task that is posted with
/// [`WeaklyOwnedCallback::create_with_timeout`] runs only while the object is
/// alive.
pub struct WeaklyOwnedCallback<T: 'static> {
    cb: RefCell<Option<OnceFn<T>>>,
    weak_self: Weak<Self>,
}

impl<T: 'static> WeaklyOwnedCallback<T> {
    /// `WeaklyOwnedCallback::Create`.
    pub fn create(cb: OnceFn<T>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            cb: RefCell::new(Some(cb)),
            weak_self: weak.clone(),
        })
    }

    /// `WeaklyOwnedCallback::CreateWithTimeout`. Runs the callback with
    /// `error_ret` after `timeout_ms`, unless the object is deleted first. The
    /// C++ code posts to the current default task runner. Here the caller gives
    /// the queue.
    pub fn create_with_timeout(
        cb: OnceFn<T>,
        timeout_ms: i32,
        error_ret: T,
        queue: &TaskQueue,
    ) -> Rc<Self> {
        let this = Self::create(cb);
        this.post_delayed(queue, timeout_ms, error_ret);
        this
    }

    /// `WeaklyOwnedCallback::Run`: runs the callback if it has not run yet.
    /// The callback is taken out before it runs, so it can use this object.
    pub fn run(&self, ret: T) {
        let cb = self.cb.borrow_mut().take();
        if let Some(cb) = cb {
            cb(ret);
        }
    }

    /// `WeaklyOwnedCallback::GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    /// `WeaklyOwnedCallback::PostDelayed`.
    fn post_delayed(&self, queue: &TaskQueue, timeout_ms: i32, error_ret: T) {
        let weak = self.get_weak_ptr();
        let _ = queue.post_delayed(TimeDelta::from_millis(i64::from(timeout_ms)), move || {
            if let Some(this) = weak.upgrade() {
                this.run(error_ret);
            }
        });
    }
}

/// `floss::WeaklyOwnedResponseCallback<T>`.
pub type WeaklyOwnedResponseCallback<T> = WeaklyOwnedCallback<DBusResult<T>>;

/// `floss::DBusTypeInfo`: the D-Bus signature and the C++ type name of a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DBusTypeInfo {
    pub dbus_signature: String,
    pub type_name: String,
}

/// `GetDBusTypeInfo`: the signature and the type name for a Rust type.
///
/// The C++ function returns a reference to a static value. This returns the
/// value itself.
pub trait DBusType {
    /// Returns the type info of `Self`.
    fn dbus_type_info() -> DBusTypeInfo;
}

/// `GetDBusTypeInfo(const T*)`: the type info of `T`.
pub fn get_dbus_type_info<T: DBusType>() -> DBusTypeInfo {
    T::dbus_type_info()
}

fn type_info(dbus_signature: &str, type_name: &str) -> DBusTypeInfo {
    DBusTypeInfo {
        dbus_signature: dbus_signature.to_string(),
        type_name: type_name.to_string(),
    }
}

impl DBusType for bool {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("b", "bool")
    }
}

impl DBusType for u8 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("y", "uint8_t")
    }
}

impl DBusType for i8 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("n", "int8")
    }
}

impl DBusType for u16 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("q", "uint16")
    }
}

impl DBusType for i16 {
    fn dbus_type_info() -> DBusTypeInfo {
        // The C++ specialization uses "n" too, which is the signature of int8.
        type_info("n", "int16")
    }
}

impl DBusType for u32 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("u", "uint32")
    }
}

impl DBusType for i32 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("i", "int32")
    }
}

impl DBusType for u64 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("t", "uint64")
    }
}

impl DBusType for i64 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("x", "int64")
    }
}

impl DBusType for f64 {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("d", "double")
    }
}

impl DBusType for String {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("s", "string")
    }
}

impl DBusType for ObjectPath {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("o", "object_path")
    }
}

impl DBusType for ScopedFd {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("h", "FD")
    }
}

impl DBusType for FlossDeviceId {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("a{sv}", "FlossDeviceId")
    }
}

impl DBusType for VendorProductInfo {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("a{sv}", "VendorProductInfo")
    }
}

impl DBusType for BluetoothUuid {
    fn dbus_type_info() -> DBusTypeInfo {
        type_info("ay", "BluetoothUUID")
    }
}

impl<T: DBusType> DBusType for Vec<T> {
    fn dbus_type_info() -> DBusTypeInfo {
        let elem = T::dbus_type_info();
        DBusTypeInfo {
            dbus_signature: format!("a{}", elem.dbus_signature),
            type_name: format!("vector<{}>", elem.type_name),
        }
    }
}

impl<K: DBusType, V: DBusType> DBusType for BTreeMap<K, V> {
    fn dbus_type_info() -> DBusTypeInfo {
        let key = K::dbus_type_info();
        let val = V::dbus_type_info();
        DBusTypeInfo {
            dbus_signature: format!("a{{{}{}}}", key.dbus_signature, val.dbus_signature),
            type_name: format!("map<{}, {}>", key.type_name, val.type_name),
        }
    }
}

impl<T: DBusType> DBusType for Option<T> {
    fn dbus_type_info() -> DBusTypeInfo {
        let elem = T::dbus_type_info();
        DBusTypeInfo {
            dbus_signature: "a{sv}".to_string(),
            type_name: format!("optional<{}>", elem.type_name),
        }
    }
}

/// `ReadDBusParam(reader, T*)`: reads one value from a message.
pub trait DBusRead: Sized {
    /// Reads `Self` into `value`. Returns false if the message does not have
    /// the value. The value may be partly changed then, as in C++.
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool;
}

/// `WriteDBusParam(writer, const T&)`: writes one value into a message.
pub trait DBusWrite {
    /// Writes `data` to `writer`.
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self);
}

/// The variadic `WriteAllDBusParams`: writes each element of a tuple in order.
pub trait DBusWriteAll {
    /// Writes all elements.
    fn write_all<L: LibDbus>(&self, writer: &mut MessageWriter<L>);
}

/// The variadic `ReadAllDBusParams`: reads each element of a tuple in order,
/// and stops at the first one that fails.
pub trait DBusReadAll {
    /// Reads all elements.
    fn read_all<L: LibDbus>(&mut self, reader: &mut MessageReader<L>) -> bool;
}

impl DBusWriteAll for () {
    fn write_all<L: LibDbus>(&self, _writer: &mut MessageWriter<L>) {}
}

impl DBusReadAll for () {
    fn read_all<L: LibDbus>(&mut self, _reader: &mut MessageReader<L>) -> bool {
        true
    }
}

macro_rules! impl_dbus_all_for_tuple {
    ($($name:ident $idx:tt),+) => {
        impl<$($name: DBusWrite),+> DBusWriteAll for ($($name,)+) {
            fn write_all<L: LibDbus>(&self, writer: &mut MessageWriter<L>) {
                $( FlossDBusClient::write_dbus_param(writer, &self.$idx); )+
            }
        }

        impl<$($name: DBusRead),+> DBusReadAll for ($($name,)+) {
            fn read_all<L: LibDbus>(&mut self, reader: &mut MessageReader<L>) -> bool {
                $( FlossDBusClient::read_dbus_param(reader, &mut self.$idx) && )+ true
            }
        }
    };
}

impl_dbus_all_for_tuple!(A 0);
impl_dbus_all_for_tuple!(A 0, B 1);
impl_dbus_all_for_tuple!(A 0, B 1, C 2);
impl_dbus_all_for_tuple!(A 0, B 1, C 2, D 3);
impl_dbus_all_for_tuple!(A 0, B 1, C 2, D 3, E 4);
impl_dbus_all_for_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
impl_dbus_all_for_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_dbus_all_for_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

/// `floss::FlossDBusClient::ScopedFD`: a file descriptor that a message has.
///
/// The C++ `base::ScopedFD` closes the descriptor when it is destroyed. Closing
/// it needs `LibDbus::close_fd`, which this type cannot call, so the owner must
/// close the descriptor with [`ScopedFd::release`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedFd {
    fd: Option<i32>,
}

impl ScopedFd {
    /// Owns `fd`.
    pub fn new(fd: i32) -> Self {
        Self { fd: Some(fd) }
    }

    /// An empty value, with no descriptor.
    pub fn empty() -> Self {
        Self { fd: None }
    }

    /// `get()`: the descriptor, or -1 when there is none.
    pub fn get(&self) -> i32 {
        self.fd.unwrap_or(-1)
    }

    /// Gives up the descriptor, which the caller must close.
    pub fn release(&mut self) -> Option<i32> {
        self.fd.take()
    }
}

impl Default for ScopedFd {
    fn default() -> Self {
        Self::empty()
    }
}

/// `floss::FlossDBusClient::BtifStatus`, adopted from `bt_status_t`. The raw
/// value is kept as read, and the constants are the C++ enumerators.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BtifStatus(pub u32);

impl BtifStatus {
    pub const SUCCESS: Self = Self(0);
    pub const FAIL: Self = Self(1);
    pub const NOT_READY: Self = Self(2);
    pub const NOMEM: Self = Self(3);
    pub const BUSY: Self = Self(4);
    pub const DONE: Self = Self(5);
    pub const UNSUPPORTED: Self = Self(6);
    pub const PARM_INVALID: Self = Self(7);
    pub const UNHANDLED: Self = Self(8);
    pub const AUTH_FAILURE: Self = Self(9);
    pub const RMT_DEV_DOWN: Self = Self(10);
    pub const AUTH_REJECTED: Self = Self(11);
    pub const JNI_ENVIRONMENT_ERROR: Self = Self(12);
    pub const JNI_THREAD_ATTACH_ERROR: Self = Self(13);
    pub const WAKELOCK_ERROR: Self = Self(14);
    pub const TIMEOUT: Self = Self(15);
    pub const DEVICE_NOT_FOUND: Self = Self(16);
    pub const UNEXPECTED_STATE: Self = Self(17);
    pub const SOCKET_ERROR: Self = Self(18);
}

/// `FlossDBusClient::BluetoothTransport`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluetoothTransport {
    Auto = 0,
    BrEdr = 1,
    Le = 2,
}

/// `FlossDBusClient::StructReader::FieldReader<T>`: reads one field of a struct
/// from a variant. The `'a` is the lifetime of what the closure captures.
pub type FieldReader<'a, L, T> = Box<dyn Fn(&mut MessageReader<L>, &mut T) -> bool + 'a>;

/// `FlossDBusClient::StructReader<T>`: reads a D-Bus `a{sv}` into a struct,
/// with a reader for each field name. All fields are required, and each one
/// may appear only once.
pub struct StructReader<'a, L: LibDbus, T> {
    fields: HashMap<String, FieldReader<'a, L, T>>,
}

impl<'a, L: LibDbus, T> StructReader<'a, L, T> {
    /// The constructor. A name that is given twice keeps its first reader, as
    /// the C++ `insert` does.
    pub fn new(fields: Vec<(String, FieldReader<'a, L, T>)>) -> Self {
        let mut map = HashMap::new();
        for (name, reader) in fields {
            map.entry(name).or_insert(reader);
        }
        Self { fields: map }
    }

    /// `StructReader::ReadDBusParam`.
    pub fn read_dbus_param(&self, reader: &mut MessageReader<L>, data: &mut T) -> bool {
        // Keep track of parsed fields to detect missing and duplicate fields.
        let mut parsed_fields: HashSet<String> = HashSet::new();

        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return false;
        }

        // For each dictionary entry.
        while array_reader.has_more_data() {
            let mut entry_reader = MessageReader::new(None);
            if !array_reader.pop_dict_entry(&mut entry_reader) {
                return false;
            }

            let mut key = String::new();
            if !entry_reader.pop_string(&mut key) {
                return false;
            }

            if let Some(field_reader) = self.fields.get(&key) {
                let mut variant_reader = MessageReader::new(None);
                let _ = entry_reader.pop_variant(&mut variant_reader);

                if !field_reader(&mut variant_reader, data) {
                    return false;
                }

                if parsed_fields.contains(&key) {
                    return false;
                }
                parsed_fields.insert(key);
            }
            // A field that is not known is skipped. The C++ code logs it at
            // VLOG(3), which is left out.
        }

        // All defined fields are required.
        parsed_fields.len() == self.fields.len()
    }
}

/// The FlossDBusClient base class. Its constructor is protected in C++, and its
/// subclasses implement [`FlossDBusClientInit`]. The version is kept for them.
#[derive(Debug, Default)]
pub struct FlossDBusClient {
    /// `version_`: the API version.
    pub version: Version,
}

/// The virtual `Init` of `FlossDBusClient`. Each client implements it.
pub trait FlossDBusClientInit<T: Transport> {
    /// The common init for all clients. `on_ready` runs once the client can be
    /// used.
    fn init(
        &mut self,
        bus: Option<&Rc<Bus<T>>>,
        bluetooth_service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    );
}

impl FlossDBusClient {
    /// `FlossDBusClient::kErrorDBus`.
    pub const ERROR_DBUS: &'static str = "org.chromium.Error.DBus";
    /// `FlossDBusClient::kErrorNoResponse`.
    pub const ERROR_NO_RESPONSE: &'static str = "org.chromium.Error.NoResponse";
    /// `FlossDBusClient::kErrorInvalidParameters`.
    pub const ERROR_INVALID_PARAMETERS: &'static str = "org.chromium.Error.InvalidParameters";
    /// `FlossDBusClient::kErrorInvalidReturn`.
    pub const ERROR_INVALID_RETURN: &'static str = "org.chromium.Error.InvalidReturn";
    /// `FlossDBusClient::kErrorDoesNotExist`.
    pub const ERROR_DOES_NOT_EXIST: &'static str = "org.chromium.Error.DoesNotExist";
    /// `FlossDBusClient::kOptionalValueKey`.
    pub const OPTIONAL_VALUE_KEY: &'static str = "optional_value";

    /// The constructor. The version starts empty, as `base::Version()` does.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GenerateAdapterPath`: the object path for an adapter index.
    pub fn generate_adapter_path(adapter_index: i32) -> ObjectPath {
        ObjectPath::new(&format_index(ADAPTER_OBJECT_FORMAT, adapter_index))
    }

    /// `GenerateGattPath`.
    pub fn generate_gatt_path(adapter_index: i32) -> ObjectPath {
        ObjectPath::new(&format_index(GATT_OBJECT_FORMAT, adapter_index))
    }

    /// `GenerateBatteryManagerPath`.
    pub fn generate_battery_manager_path(adapter_index: i32) -> ObjectPath {
        ObjectPath::new(&format_index(BATTERY_MANAGER_OBJECT_FORMAT, adapter_index))
    }

    /// `GenerateBluetoothTelephonyPath`.
    pub fn generate_bluetooth_telephony_path(adapter_index: i32) -> ObjectPath {
        ObjectPath::new(&format_index(
            BLUETOOTH_TELEPHONY_OBJECT_FORMAT,
            adapter_index,
        ))
    }

    /// `GenerateAdminPath`.
    pub fn generate_admin_path(adapter_index: i32) -> ObjectPath {
        ObjectPath::new(&format_index(ADMIN_OBJECT_FORMAT, adapter_index))
    }

    /// `GenerateLoggingPath`.
    pub fn generate_logging_path(adapter_index: i32) -> ObjectPath {
        ObjectPath::new(&format_index(ADAPTER_LOGGING_OBJECT_FORMAT, adapter_index))
    }

    /// `BtifStatusToConnectErrorCode`.
    ///
    /// # Panics
    ///
    /// Panics on [`BtifStatus::SUCCESS`], which is `NOTREACHED()` in C++.
    pub fn btif_status_to_connect_error_code(status: BtifStatus) -> ConnectErrorCode {
        match status {
            BtifStatus::SUCCESS => panic!("NOTREACHED: kSuccess has no connect error code"),
            BtifStatus::FAIL => ConnectErrorCode::Failed,
            BtifStatus::NOT_READY => ConnectErrorCode::DeviceNotReady,
            BtifStatus::AUTH_FAILURE => ConnectErrorCode::AuthFailed,
            BtifStatus::AUTH_REJECTED => ConnectErrorCode::AuthRejected,
            BtifStatus::DONE | BtifStatus::BUSY => ConnectErrorCode::InProgress,
            BtifStatus::UNSUPPORTED => ConnectErrorCode::UnsupportedDevice,
            BtifStatus::NOMEM => ConnectErrorCode::NoMemory,
            BtifStatus::PARM_INVALID => ConnectErrorCode::InvalidArgs,
            BtifStatus::UNHANDLED => ConnectErrorCode::Unknown,
            BtifStatus::RMT_DEV_DOWN => ConnectErrorCode::DoesNotExist,
            BtifStatus::JNI_ENVIRONMENT_ERROR => ConnectErrorCode::JniEnvironment,
            BtifStatus::JNI_THREAD_ATTACH_ERROR => ConnectErrorCode::JniThreadAttach,
            BtifStatus::WAKELOCK_ERROR => ConnectErrorCode::Wakelock,
            BtifStatus::TIMEOUT => ConnectErrorCode::NonAuthTimeout,
            BtifStatus::DEVICE_NOT_FOUND => ConnectErrorCode::DoesNotExist,
            BtifStatus::UNEXPECTED_STATE => ConnectErrorCode::UnexpectedState,
            BtifStatus::SOCKET_ERROR => ConnectErrorCode::Socket,
            // The C++ `default:` case.
            _ => ConnectErrorCode::Failed,
        }
    }

    /// `WriteDBusParam(writer, data)`.
    pub fn write_dbus_param<L: LibDbus, T: DBusWrite + ?Sized>(
        writer: &mut MessageWriter<L>,
        data: &T,
    ) {
        T::write(writer, data);
    }

    /// `ReadDBusParam(reader, value)`.
    pub fn read_dbus_param<L: LibDbus, T: DBusRead>(
        reader: &mut MessageReader<L>,
        value: &mut T,
    ) -> bool {
        T::read(reader, value)
    }

    /// `WriteDBusParamIntoVariant(writer, data)`: writes `data` in a variant
    /// with its own signature. The C++ overload for `std::optional` gives the
    /// same signature, `a{sv}`, so one version serves both.
    pub fn write_dbus_param_into_variant<L: LibDbus, T: DBusWrite + DBusType>(
        writer: &mut MessageWriter<L>,
        data: &T,
    ) {
        let mut variant = MessageWriter::new(None);
        writer.open_variant(&T::dbus_type_info().dbus_signature, &mut variant);
        T::write(&mut variant, data);
        writer.close_container(&mut variant);
    }

    /// `WriteAllDBusParams(writer, args...)`.
    pub fn write_all_dbus_params<L: LibDbus, A: DBusWriteAll>(
        writer: &mut MessageWriter<L>,
        args: &A,
    ) {
        args.write_all(writer);
    }

    /// `WriteDictEntry(writer, key, value)`: a `{sv}` entry with a variant.
    pub fn write_dict_entry<L: LibDbus, T: DBusWrite + DBusType>(
        writer: &mut MessageWriter<L>,
        key: &str,
        value: &T,
    ) {
        let mut dict = MessageWriter::new(None);
        writer.open_dict_entry(&mut dict);
        dict.append_string(key);
        Self::write_dbus_param_into_variant(&mut dict, value);
        writer.close_container(&mut dict);
    }

    /// `ReadDBusParamFromVariant(reader, value)`.
    pub fn read_dbus_param_from_variant<L: LibDbus, T: DBusRead>(
        reader: &mut MessageReader<L>,
        value: &mut T,
    ) -> bool {
        let mut variant_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) {
            return false;
        }
        Self::read_dbus_param(&mut variant_reader, value)
    }

    /// `ReadAllDBusParams(reader, values...)`.
    pub fn read_all_dbus_params<L: LibDbus, A: DBusReadAll>(
        reader: &mut MessageReader<L>,
        values: &mut A,
    ) -> bool {
        values.read_all(reader)
    }

    /// `CreateFieldReader(T S::*field)`: a field reader for the field that
    /// `accessor` returns.
    pub fn create_field_reader<'a, L: LibDbus, S: 'a, T: DBusRead + 'a>(
        accessor: fn(&mut S) -> &mut T,
    ) -> FieldReader<'a, L, S> {
        Box::new(move |reader: &mut MessageReader<L>, container: &mut S| {
            Self::read_dbus_param(reader, accessor(container))
        })
    }

    /// `CallMethod`: calls `method_name` on `object_path` and passes the reply
    /// to `callback`. The arguments are written in order.
    ///
    /// The object proxy of the bus is never null here, so the "Invalid object
    /// proxy" error of the C++ code is not reached.
    #[allow(clippy::too_many_arguments)]
    pub fn call_method<Tr: Transport, R: DBusRead + Default + 'static, A: DBusWriteAll>(
        &self,
        callback: ResponseCallback<R>,
        bus: Option<&Rc<Bus<Tr>>>,
        service_name: &str,
        interface_name: &str,
        object_path: &ObjectPath,
        method_name: &str,
        args: A,
    ) {
        let Some(bus) = bus else {
            callback(Err(Error::new(Self::ERROR_DBUS, "DBus not initialized")));
            return;
        };

        let object_proxy = bus.get_object_proxy(service_name, object_path);

        let mut method_call = MethodCall::<Tr>::new(interface_name, method_name);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            Self::write_all_dbus_params(&mut writer, &args);
        }

        object_proxy.call_method_with_error_response(
            &mut method_call,
            DBUS_TIMEOUT_MS.load(Ordering::Relaxed),
            Box::new(
                move |response: Option<&Response<Tr>>,
                      error_response: Option<&ErrorResponse<Tr>>| {
                    Self::default_response_with_callback::<Tr, R>(
                        callback,
                        response,
                        error_response,
                    );
                },
            ),
        );
    }

    /// `DefaultResponseWithCallback`: reads the reply and passes it to
    /// `callback`, or passes the error of the reply.
    pub fn default_response_with_callback<L: LibDbus, T: DBusRead + Default>(
        callback: ResponseCallback<T>,
        response: Option<&Response<L>>,
        error_response: Option<&ErrorResponse<L>>,
    ) {
        if let Some(response) = response {
            let mut ret = T::default();
            let mut reader = MessageReader::new(Some(&**response));
            if !Self::read_dbus_param(&mut reader, &mut ret) {
                // LOG(ERROR): failed reading return from response.
                callback(Err(Error::new(Self::ERROR_INVALID_RETURN, "")));
                return;
            }

            callback(Ok(ret));
            return;
        }

        callback(Err(Self::error_response_to_error(
            Self::ERROR_NO_RESPONSE,
            "",
            error_response,
        )));
    }

    /// `DefaultResponse`. Returns the line that the C++ code logs: the error
    /// for an error reply, or `<caller>::OnResponse` for a reply.
    pub fn default_response<L: LibDbus>(
        caller: &str,
        _response: Option<&Response<L>>,
        error_response: Option<&ErrorResponse<L>>,
    ) -> String {
        if error_response.is_some() {
            Self::log_error_response(caller, error_response).unwrap_or_default()
        } else {
            format!("{caller}::OnResponse")
        }
    }

    /// `LogErrorResponse`. Returns the line that the C++ code logs, or None
    /// when there is no error.
    pub fn log_error_response<L: LibDbus>(
        message: &str,
        error: Option<&ErrorResponse<L>>,
    ) -> Option<String> {
        let error = error?;
        let error_name = error.get_error_name();
        let mut reader = MessageReader::new(Some(&***error));
        let mut error_message = String::new();
        let _ = reader.pop_string(&mut error_message);
        Some(format!("{message}: {error_name}: {error_message}"))
    }

    /// `ErrorResponseToError`: the error name and message of a reply, or the
    /// defaults when there is no reply error.
    pub fn error_response_to_error<L: LibDbus>(
        default_name: &str,
        default_message: &str,
        error: Option<&ErrorResponse<L>>,
    ) -> Error {
        let mut result = Error::new(default_name, default_message);
        if let Some(error) = error {
            result.name = error.get_error_name();
            let mut reader = MessageReader::new(Some(&***error));
            let _ = reader.pop_string(&mut result.message);
        }
        result
    }
}

/// Formats `%d` in an object path format with an adapter index, as `StringPrintf`.
fn format_index(format: &str, adapter_index: i32) -> String {
    format.replacen("%d", &adapter_index.to_string(), 1)
}

// --- Reads and writes of the basic types. ---

impl DBusRead for Void {
    fn read<L: LibDbus>(_reader: &mut MessageReader<L>, _value: &mut Self) -> bool {
        true
    }
}

impl DBusRead for bool {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_bool(value)
    }
}

impl DBusRead for u8 {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_byte(value)
    }
}

impl DBusRead for i8 {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        // The C++ code reads an int16 and casts it, and keeps the cast value
        // even when the read fails.
        let mut val: i16 = 0;
        let success = reader.pop_int16(&mut val);
        *value = val as i8;
        success
    }
}

impl DBusRead for u16 {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_uint16(value)
    }
}

impl DBusRead for u32 {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_uint32(value)
    }
}

impl DBusRead for u64 {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_uint64(value)
    }
}

impl DBusRead for i32 {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_int32(value)
    }
}

impl DBusRead for String {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        reader.pop_string(value)
    }
}

impl DBusRead for BluetoothDeviceType {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut val: u32 = 0;
        let success = reader.pop_uint32(&mut val);
        *value = BluetoothDeviceType(val);
        success
    }
}

impl DBusRead for BtAddressType {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut val: u32 = 0;
        let success = reader.pop_uint32(&mut val);
        *value = BtAddressType(val);
        success
    }
}

impl DBusRead for BtAdapterRole {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut val: u32 = 0;
        let success = reader.pop_uint32(&mut val);
        *value = BtAdapterRole(val);
        success
    }
}

impl DBusRead for BluetoothUuid {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut bytes = Vec::new();
        if !reader.pop_array_of_bytes(&mut bytes) {
            return false;
        }
        if bytes.len() != 16 {
            return false;
        }
        *value = BluetoothUuid::from_uuid_bytes(&bytes);
        debug_assert!(value.is_valid());
        true
    }
}

impl DBusRead for BtifStatus {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut raw_type: u32 = 0;
        let read = u32::read(reader, &mut raw_type);
        if read {
            *value = BtifStatus(raw_type);
        }
        read
    }
}

impl DBusRead for ScopedFd {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        match reader.pop_file_descriptor() {
            Some(fd) => {
                *value = ScopedFd::new(fd);
                true
            }
            None => false,
        }
    }
}

impl DBusRead for FlossDeviceId {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let struct_reader = StructReader::<L, Self>::new(vec![
            (
                "address".to_string(),
                FlossDBusClient::create_field_reader(|d: &mut Self| &mut d.address),
            ),
            (
                "name".to_string(),
                FlossDBusClient::create_field_reader(|d: &mut Self| &mut d.name),
            ),
        ]);
        struct_reader.read_dbus_param(reader, value)
    }
}

impl DBusRead for VendorProductInfo {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let struct_reader = StructReader::<L, Self>::new(vec![
            (
                "vendor_id_src".to_string(),
                FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.vendor_id_src),
            ),
            (
                "vendor_id".to_string(),
                FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.vendor_id),
            ),
            (
                "product_id".to_string(),
                FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.product_id),
            ),
            (
                "version".to_string(),
                FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.version),
            ),
        ]);
        struct_reader.read_dbus_param(reader, value)
    }
}

impl<T: DBusRead + Default> DBusRead for Vec<T> {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut subreader = MessageReader::new(None);
        if !reader.pop_array(&mut subreader) {
            return false;
        }

        while subreader.has_more_data() {
            let mut element = T::default();
            if !T::read(&mut subreader, &mut element) {
                return false;
            }
            value.push(element);
        }

        true
    }
}

impl<K: DBusRead + Default + Ord, V: DBusRead + Default> DBusRead for BTreeMap<K, V> {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return false;
        }

        while array_reader.has_more_data() {
            let mut dict_entry_reader = MessageReader::new(None);
            if !array_reader.pop_dict_entry(&mut dict_entry_reader) {
                return false;
            }

            let mut key = K::default();
            let mut val = V::default();
            if !K::read(&mut dict_entry_reader, &mut key)
                || !V::read(&mut dict_entry_reader, &mut val)
            {
                return false;
            }

            // std::map::insert keeps the first value for a key.
            value.entry(key).or_insert(val);
        }

        true
    }
}

impl<T: DBusRead + Default> DBusRead for Option<T> {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut array = MessageReader::new(None);
        let mut dict = MessageReader::new(None);

        let mut inner = T::default();

        if !reader.pop_array(&mut array) {
            return false;
        }

        while array.pop_dict_entry(&mut dict) {
            let mut key = String::new();
            let _ = dict.pop_string(&mut key);

            if key == FlossDBusClient::OPTIONAL_VALUE_KEY {
                if !FlossDBusClient::read_dbus_param_from_variant(&mut dict, &mut inner) {
                    return false;
                }

                *value = Some(std::mem::take(&mut inner));
            }
        }

        true
    }
}

impl DBusWrite for bool {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_bool(*data);
    }
}

impl DBusWrite for u8 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_byte(*data);
    }
}

impl DBusWrite for i8 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_int16(i16::from(*data));
    }
}

impl DBusWrite for u16 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_uint16(*data);
    }
}

impl DBusWrite for i16 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_int16(*data);
    }
}

impl DBusWrite for u32 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_uint32(*data);
    }
}

impl DBusWrite for i32 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_int32(*data);
    }
}

impl DBusWrite for u64 {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_uint64(*data);
    }
}

impl DBusWrite for String {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_string(data);
    }
}

impl DBusWrite for ObjectPath {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_object_path(data);
    }
}

impl DBusWrite for ScopedFd {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_file_descriptor(data.get());
    }
}

impl DBusWrite for BtifStatus {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        u32::write(writer, &data.0);
    }
}

impl DBusWrite for BluetoothUuid {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        // The C++ code writes the bytes as a span, which is AppendArrayOfBytes.
        <[u8]>::write(writer, &data.get_bytes());
    }
}

/// `WriteDBusParam(writer, base::span<const uint8_t>)`: the bytes as an array.
impl DBusWrite for [u8] {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_array_of_bytes(data);
    }
}

impl<T: DBusWrite + DBusType> DBusWrite for Vec<T> {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        let mut array = MessageWriter::new(None);
        writer.open_array(&T::dbus_type_info().dbus_signature, &mut array);
        for entry in data {
            T::write(&mut array, entry);
        }
        writer.close_container(&mut array);
    }
}

impl<K: DBusWrite + DBusType, V: DBusWrite + DBusType> DBusWrite for BTreeMap<K, V> {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        let signature = format!(
            "{{{}{}}}",
            K::dbus_type_info().dbus_signature,
            V::dbus_type_info().dbus_signature
        );
        let mut array = MessageWriter::new(None);
        writer.open_array(&signature, &mut array);
        for (key, val) in data {
            let mut dict = MessageWriter::new(None);
            array.open_dict_entry(&mut dict);
            K::write(&mut dict, key);
            V::write(&mut dict, val);
            array.close_container(&mut dict);
        }
        writer.close_container(&mut array);
    }
}

impl<T: DBusWrite + DBusType> DBusWrite for Option<T> {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        let mut array = MessageWriter::new(None);

        writer.open_array("{sv}", &mut array);

        // Only serialize the optional value if it exists.
        if let Some(inner) = data {
            let mut dict = MessageWriter::new(None);
            array.open_dict_entry(&mut dict);
            dict.append_string(FlossDBusClient::OPTIONAL_VALUE_KEY);
            FlossDBusClient::write_dbus_param_into_variant(&mut dict, inner);
            array.close_container(&mut dict);
        }
        writer.close_container(&mut array);
    }
}

impl DBusWrite for FlossDeviceId {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        let mut array = MessageWriter::new(None);

        writer.open_array("{sv}", &mut array);

        FlossDBusClient::write_dict_entry(&mut array, DEVICE_ID_NAME_KEY, &data.name);
        FlossDBusClient::write_dict_entry(&mut array, DEVICE_ID_ADDRESS_KEY, &data.address);

        writer.close_container(&mut array);
    }
}

/// `FlossProperty<T>`: a property that gets its initial value, keeps it up to
/// date from the daemon's update calls, and tells the caller about each change.
///
/// The C++ weak pointers of the callbacks are `Weak` pointers to the shared
/// state here, so a callback does nothing after the property is dropped.
pub struct FlossProperty<T: 'static> {
    state: Rc<RefCell<FlossPropertyState<T>>>,
}

struct FlossPropertyState<T> {
    interface: &'static str,
    callback_interface: &'static str,
    getter: &'static str,
    // None means the value never changes.
    on_update: Option<&'static str>,
    // The current value. It is shared, so a callback can read it while an
    // update runs.
    value: Rc<T>,
    update_callback: Option<UpdateCallback<T>>,
}

impl<T: DBusRead + Default + 'static> FlossProperty<T> {
    /// Makes a property. `interface` is the getter's D-Bus interface,
    /// `callback_interface` the interface of the update method, `getter` the
    /// getter's method name and `on_update` the update method's name.
    pub fn new(
        interface: &'static str,
        callback_interface: &'static str,
        getter: &'static str,
        on_update: Option<&'static str>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(FlossPropertyState {
                interface,
                callback_interface,
                getter,
                on_update,
                value: Rc::new(T::default()),
                update_callback: None,
            })),
        }
    }

    /// `Init`: gets the initial value, and exports the update method when the
    /// property has one. `update_callback` runs on every update.
    #[allow(clippy::too_many_arguments)]
    pub fn init<Tr: Transport>(
        &self,
        client: &FlossDBusClient,
        bus: Option<&Rc<Bus<Tr>>>,
        service_name: &str,
        path: &ObjectPath,
        callback_path: &ObjectPath,
        update_callback: UpdateCallback<T>,
        exporter: &dyn ExportCallbackBus<Tr>,
    ) {
        let (interface, getter) = {
            let mut state = self.state.borrow_mut();
            state.update_callback = Some(update_callback);
            (state.interface, state.getter)
        };

        // Get the initial value.
        let weak = Rc::downgrade(&self.state);
        client.call_method(
            Box::new(move |ret: DBusResult<T>| {
                if let Some(state) = weak.upgrade() {
                    on_get_initial_value(&state, ret);
                }
            }),
            bus,
            service_name,
            interface,
            path,
            getter,
            (),
        );

        let on_update = self.state.borrow().on_update;
        let Some(on_update) = on_update else {
            return;
        };

        // Listen for property updates.
        let Some(exported_object) = exporter.get_exported_object(callback_path) else {
            // LOG(ERROR): could not export the callback that listens for updates.
            return;
        };

        let callback_interface = self.state.borrow().callback_interface;
        let weak = Rc::downgrade(&self.state);
        exported_object.export_method(
            callback_interface,
            on_update,
            MethodCallCallback::new(move |method_call, response_sender| {
                if let Some(state) = weak.upgrade() {
                    on_value_updated(&state, method_call, response_sender);
                }
            }),
            Box::new(|_: &str, _: &str, _: bool| {}),
        );
    }

    /// `Get`: the current value. The C++ code returns a reference, and this
    /// returns a shared handle to the same value.
    pub fn get(&self) -> Rc<T> {
        Rc::clone(&self.state.borrow().value)
    }
}

/// `FlossProperty::OnGetInitialValue`.
fn on_get_initial_value<T: 'static>(
    state: &Rc<RefCell<FlossPropertyState<T>>>,
    ret: DBusResult<T>,
) {
    // An error is LOG(ERROR)ed in C++, and then the value stays as it was.
    if let Ok(value) = ret {
        update_value(state, value);
    }
}

/// `FlossProperty::OnValueUpdated`: reads the new value from an update call and
/// replies to the caller.
fn on_value_updated<L: LibDbus, T: DBusRead + Default + 'static>(
    state: &Rc<RefCell<FlossPropertyState<T>>>,
    method_call: &MethodCall<L>,
    response_sender: dbus_s1::exported_object::ResponseSender<L>,
) {
    let mut data = T::default();
    let mut reader = MessageReader::new(Some(&**method_call));
    if !FlossDBusClient::read_dbus_param(&mut reader, &mut data) {
        response_sender(Some(
            ErrorResponse::from_method_call(
                method_call,
                FlossDBusClient::ERROR_INVALID_PARAMETERS,
                "Error parsing property value",
            )
            .into_response(),
        ));
        return;
    }

    update_value(state, data);

    response_sender(Some(Response::from_method_call(method_call)));
}

/// `FlossProperty::UpdateValue`: stores the value and runs the update callback.
fn update_value<T: 'static>(state: &Rc<RefCell<FlossPropertyState<T>>>, val: T) {
    let value = Rc::new(val);
    let callback = {
        let mut inner = state.borrow_mut();
        inner.value = Rc::clone(&value);
        inner.update_callback.clone()
    };
    // The callback runs without a borrow of the state, so it may call `get`.
    let Some(callback) = callback else {
        panic!("FlossProperty: the update callback is set by init before any update");
    };
    callback(&*value);
}

#[cfg(test)]
mod tests;
