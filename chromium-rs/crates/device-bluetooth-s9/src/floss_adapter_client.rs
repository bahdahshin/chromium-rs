// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_adapter_client.h` and
//! `device/bluetooth/floss/floss_adapter_client.cc`.
//!
//! The adapter client is the Floss D-Bus client of one adapter. It reads and
//! sets the adapter's properties, starts and stops discovery, creates and
//! removes bonds, and passes the callbacks of the adapter on to its observers.
//!
//! The C++ class calls `dbus::Bus`. Here the calls go through [`AdapterBus`]:
//! the object proxy check, the method call and the exported callbacks of
//! [`ExportCallbackBus`]. The `dbus_s2` bus does not export methods, so the
//! caller implements [`AdapterBus`] over the `dbus_s1` exported object and its
//! object proxies. The tests use a fake of it, see `tests.rs`.
//!
//! The C++ `FlossProperty` is [`AdapterProperty`]. It has the same logic over
//! [`AdapterBus`]: the one in `device_bluetooth_s3` is tied to
//! `dbus_s2::bus::Bus`.
//!
//! The C++ `WeakPtr`s in the bound callbacks are `Weak` pointers here, so a
//! callback does nothing once its client is dropped.
//!
//! The C++ `base::Version` is `components_update_client_s1::version::Version`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};

use chromium_base::observers::ObserverList;
use components_update_client_s1::version::Version;
use dbus_s1::exported_object::{MethodCallCallback, ResponseSender};
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s3::exported_callback_manager::{ExportCallbackBus, ExportMethodTarget};
pub use device_bluetooth_s3::floss_adapter_client::{
    BluetoothDeviceType, BtAdapterRole, BtAddressType, VendorProductInfo,
};
use device_bluetooth_s3::floss_dbus_client::{
    adapter, BluetoothTransport, BtifStatus, DBusRead, DBusReadAll, DBusResult, DBusWrite,
    DBusWriteAll, Error, FlossDBusClient, FlossDeviceId, ResponseCallback, Void, ADAPTER_INTERFACE,
    DBUS_TIMEOUT_MS,
};
use device_bluetooth_s4::bluetooth_device::UuidList;
use device_bluetooth_s5::floss_sdp_types::{BtSdpHeaderOverlay, BtSdpRecord};

/// `FlossAdapterClient::kErrorUnknownAdapter`.
pub const ERROR_UNKNOWN_ADAPTER: &str = "org.chromium.Error.UnknownAdapter";

/// `FlossAdapterClient::kExportedCallbacksPath`. The callback index is
/// appended to it.
pub const EXPORTED_CALLBACKS_PATH: &str = "/org/chromium/bluetooth/adapter/callback";

/// `callback_path_index_`. It is global in C++, so it is atomic here. Each
/// client takes the next value.
static CALLBACK_PATH_INDEX: AtomicU32 = AtomicU32::new(0);

/// `FlossAdapterClient::BtPropertyType`. The C++ enum is read from the wire
/// without a check, so the raw value is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BtPropertyType(pub u32);

impl BtPropertyType {
    /// `kBdName`.
    pub const BD_NAME: Self = Self(0x1);
    /// `kBdAddr`.
    pub const BD_ADDR: Self = Self(0x2);
    /// `kUuids`.
    pub const UUIDS: Self = Self(0x3);
    /// `kClassOfDevice`.
    pub const CLASS_OF_DEVICE: Self = Self(0x4);
    /// `kTypeOfDevice`.
    pub const TYPE_OF_DEVICE: Self = Self(0x5);
    /// `kServiceRecord`.
    pub const SERVICE_RECORD: Self = Self(0x6);
    /// `kAdapterScanMode`.
    pub const ADAPTER_SCAN_MODE: Self = Self(0x7);
    /// `kAdapterBondedDevices`.
    pub const ADAPTER_BONDED_DEVICES: Self = Self(0x8);
    /// `kAdapterDiscoverableTimeout`.
    pub const ADAPTER_DISCOVERABLE_TIMEOUT: Self = Self(0x9);
    /// `kRemoteFriendlyName`.
    pub const REMOTE_FRIENDLY_NAME: Self = Self(0xa);
    /// `kRemoteRssi`.
    pub const REMOTE_RSSI: Self = Self(0xb);
    /// `kRemoteVersionInfo`.
    pub const REMOTE_VERSION_INFO: Self = Self(0xc);
    /// `kLocalLeFeatures`.
    pub const LOCAL_LE_FEATURES: Self = Self(0xd);
    /// `kLocalIoCaps`.
    pub const LOCAL_IO_CAPS: Self = Self(0xe);
    /// `kLocalIoCapsBle`.
    pub const LOCAL_IO_CAPS_BLE: Self = Self(0xf);
    /// `kDynamicAudioBuffer`.
    pub const DYNAMIC_AUDIO_BUFFER: Self = Self(0x10);
    /// `kRemoteIsCoordinatedSetMember`.
    pub const REMOTE_IS_COORDINATED_SET_MEMBER: Self = Self(0x11);
    /// `kAppearance`.
    pub const APPEARANCE: Self = Self(0x12);
    /// `kVendorProductInfo`.
    pub const VENDOR_PRODUCT_INFO: Self = Self(0x13);
    /// `kRemoteAddrType`.
    pub const REMOTE_ADDR_TYPE: Self = Self(0x18);
    /// `kUnknown`.
    pub const UNKNOWN: Self = Self(0xfe);
    /// `kRemoteDeviceTimestamp`.
    pub const REMOTE_DEVICE_TIMESTAMP: Self = Self(0xff);
}

/// `FlossAdapterClient::BluetoothSspVariant`. The raw value is kept as read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BluetoothSspVariant(pub u32);

impl BluetoothSspVariant {
    /// `kPasskeyConfirmation`.
    pub const PASSKEY_CONFIRMATION: Self = Self(0);
    /// `kPasskeyEntry`.
    pub const PASSKEY_ENTRY: Self = Self(1);
    /// `kConsent`.
    pub const CONSENT: Self = Self(2);
    /// `kPasskeyNotification`.
    pub const PASSKEY_NOTIFICATION: Self = Self(3);
}

/// `FlossAdapterClient::BondState`. The raw value is kept as read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BondState(pub u32);

impl BondState {
    /// `kNotBonded`.
    pub const NOT_BONDED: Self = Self(0);
    /// `kBondingInProgress`.
    pub const BONDING_IN_PROGRESS: Self = Self(1);
    /// `kBonded`.
    pub const BONDED: Self = Self(2);
}

/// `FlossAdapterClient::ConnectionState`. The raw value is kept as read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionState(pub u32);

impl ConnectionState {
    /// `kDisconnected`.
    pub const DISCONNECTED: Self = Self(0);
    /// `kConnectedOnly`.
    pub const CONNECTED_ONLY: Self = Self(1);
    /// `kPairedBREDROnly`.
    pub const PAIRED_BREDR_ONLY: Self = Self(3);
    /// `kPairedLEOnly`.
    pub const PAIRED_LE_ONLY: Self = Self(5);
    /// `kPairedBoth`.
    pub const PAIRED_BOTH: Self = Self(7);
}

/// `FlossAdapterClient::BtDiscoverableMode`. It is only written, as a `u32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtDiscoverableMode {
    /// `kNonDiscoverable`.
    NonDiscoverable = 0,
    /// `kLimitedDiscoverable`.
    LimitedDiscoverable = 1,
    /// `kGeneralDiscoverable`.
    GeneralDiscoverable = 2,
}

impl DBusWrite for BtDiscoverableMode {
    /// `FlossDBusClient::WriteDBusParam(writer, BtDiscoverableMode)`, defined in
    /// the C++ .cc file.
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_uint32(*data as u32);
    }
}

/// The `WriteDBusParam` of `BluetoothTransport`, which the C++ .cc file
/// defines. It is a wrapper here, because `BluetoothTransport` and
/// `DBusWrite` are both in `device_bluetooth_s3`.
#[derive(Clone, Copy, Debug)]
struct TransportArg(BluetoothTransport);

impl DBusWrite for TransportArg {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_uint32(data.0 as u32);
    }
}

/// One record of an array of SDP records. The C++ `std::vector` default
/// constructs each element, and the first alternative of the variant is the
/// header overlay, so the default is a header overlay.
#[derive(Clone, Debug, PartialEq)]
struct SdpRecordItem(BtSdpRecord);

impl Default for SdpRecordItem {
    fn default() -> Self {
        Self(BtSdpRecord::Header(BtSdpHeaderOverlay::default()))
    }
}

impl DBusRead for SdpRecordItem {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        <BtSdpRecord as DBusRead>::read(reader, &mut value.0)
    }
}

/// `FlossAdapterClient::Observer`. Each method has an empty default body, as
/// in C++.
pub trait Observer {
    /// `AdapterAddressChanged`: the address of the adapter changed.
    fn adapter_address_changed(&self, _address: &str) {}

    /// `DiscoverableChanged`: the discoverable state changed.
    fn discoverable_changed(&self, _discoverable: bool) {}

    /// `AdapterDiscoveringChanged`: the discovering state changed.
    fn adapter_discovering_changed(&self, _state: bool) {}

    /// `AdapterFoundDevice`: discovery found a device. The same device can be
    /// found more than once in one session.
    fn adapter_found_device(&self, _device_found: &FlossDeviceId) {}

    /// `AdapterClearedDevice`: a found device is stale and was cleared.
    fn adapter_cleared_device(&self, _device_cleared: &FlossDeviceId) {}

    /// `AdapterKeyMissingDevice`: a found device lost its keys.
    fn adapter_key_missing_device(&self, _device: &FlossDeviceId) {}

    /// `AdapterDevicePropertyChanged`: a property of a device changed.
    fn adapter_device_property_changed(&self, _prop_type: BtPropertyType, _device: &FlossDeviceId) {
    }

    /// `AdapterSspRequest`: Simple Secure Pairing request.
    fn adapter_ssp_request(
        &self,
        _remote_device: &FlossDeviceId,
        _cod: u32,
        _variant: BluetoothSspVariant,
        _passkey: u32,
    ) {
    }

    /// `AdapterPinDisplay`: legacy pairing shows an automatic PIN code.
    fn adapter_pin_display(&self, _remote_device: &FlossDeviceId, _pincode: &str) {}

    /// `AdapterPinRequest`: legacy pairing asks the user for a PIN code.
    fn adapter_pin_request(&self, _remote_device: &FlossDeviceId, _cod: u32, _min_16_digit: bool) {}

    /// `DeviceBondStateChanged`: the bond state of a remote device changed.
    fn device_bond_state_changed(
        &self,
        _remote_device: &FlossDeviceId,
        _status: u32,
        _bond_state: BondState,
    ) {
    }

    /// `AdapterDeviceConnected`: a remote device connected.
    fn adapter_device_connected(&self, _device: &FlossDeviceId) {}

    /// `AdapterDeviceDisconnected`: a remote device disconnected.
    fn adapter_device_disconnected(&self, _device: &FlossDeviceId) {}

    /// `AdapterDeviceConnectionFailed`: a remote device failed to connect.
    fn adapter_device_connection_failed(&self, _device: &FlossDeviceId, _status: u32) {}

    /// `SdpSearchComplete`: an SDP search finished.
    fn sdp_search_complete(
        &self,
        _device: &FlossDeviceId,
        _uuid: &BluetoothUuid,
        _records: &[BtSdpRecord],
    ) {
    }

    /// `SdpRecordCreated`: an SDP record was created and has a handle.
    fn sdp_record_created(&self, _record: &BtSdpRecord, _handle: i32) {}
}

/// The error response of a bus call: the callback of
/// `ObjectProxy::CallMethodWithErrorResponse`.
pub type ErrorResponseCallback<L> =
    Box<dyn FnOnce(Option<&Response<L>>, Option<&ErrorResponse<L>>)>;

/// The bus calls of the adapter client.
///
/// `has_object_proxy` and `call_method_with_error_response` are the
/// `dbus::Bus::GetObjectProxy` and `dbus::ObjectProxy::CallMethodWithErrorResponse`
/// calls. The exported callbacks are the [`ExportCallbackBus`] calls.
pub trait AdapterBus<L: LibDbus + 'static>: ExportCallbackBus<L> {
    /// `bus->GetObjectProxy(service_name, object_path)` is not null.
    fn has_object_proxy(&self, service_name: &str, object_path: &ObjectPath) -> bool;

    /// `object_proxy->CallMethodWithErrorResponse(method_call, timeout_ms,
    /// callback)` on the proxy of `service_name` and `object_path`.
    fn call_method_with_error_response(
        &self,
        service_name: &str,
        object_path: &ObjectPath,
        method_call: &mut MethodCall<L>,
        timeout_ms: i32,
        callback: ErrorResponseCallback<L>,
    );
}

/// `FlossDBusClient::CallMethod`: calls `method_name` on `bus` and passes the
/// reply to `callback`. Each argument of `args` is written in order.
fn call_method<L, R, A>(
    bus: Option<&Rc<dyn AdapterBus<L>>>,
    callback: ResponseCallback<R>,
    service_name: &str,
    interface_name: &str,
    object_path: &ObjectPath,
    method_name: &str,
    args: A,
) where
    L: LibDbus + 'static,
    R: DBusRead + Default + 'static,
    A: DBusWriteAll,
{
    let Some(bus) = bus else {
        callback(Err(Error::new(
            FlossDBusClient::ERROR_DBUS,
            "DBus not initialized",
        )));
        return;
    };
    if !bus.has_object_proxy(service_name, object_path) {
        callback(Err(Error::new(
            FlossDBusClient::ERROR_DBUS,
            "Invalid object proxy",
        )));
        return;
    }

    let mut method_call = MethodCall::<L>::new(interface_name, method_name);
    {
        let mut writer = MessageWriter::new(Some(&mut method_call));
        FlossDBusClient::write_all_dbus_params(&mut writer, &args);
    }
    bus.call_method_with_error_response(
        service_name,
        object_path,
        &mut method_call,
        DBUS_TIMEOUT_MS.load(Ordering::Relaxed),
        Box::new(
            move |response: Option<&Response<L>>, error_response: Option<&ErrorResponse<L>>| {
                FlossDBusClient::default_response_with_callback::<L, R>(
                    callback,
                    response,
                    error_response,
                );
            },
        ),
    );
}

/// Reads the arguments of an incoming method call. Returns false if they do
/// not match.
fn read_params<L: LibDbus, A: DBusReadAll>(method_call: &MethodCall<L>, params: &mut A) -> bool {
    let mut reader = MessageReader::new(Some(&**method_call));
    FlossDBusClient::read_all_dbus_params(&mut reader, params)
}

/// Replies to an incoming method call with `kErrorInvalidParameters`.
fn reply_invalid_parameters<L: LibDbus + 'static>(
    method_call: &MethodCall<L>,
    response_sender: ResponseSender<L>,
) {
    response_sender(Some(
        ErrorResponse::from_method_call(method_call, FlossDBusClient::ERROR_INVALID_PARAMETERS, "")
            .into_response(),
    ));
}

/// Replies to an incoming method call with a success.
fn reply_ok<L: LibDbus + 'static>(method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
    response_sender(Some(Response::from_method_call(method_call)));
}

/// `FlossAdapterClient::HandleExported`. Its only effect is a `DVLOG(1)` line,
/// which this crate does not write.
fn handle_exported(_method_name: &str, _interface_name: &str, _object_path: &str, _success: bool) {}

/// `FlossAdapterClient::OnUnregisterCallbacks`. Its only effect is a
/// `LOG(WARNING)` line on failure, which this crate does not write.
fn on_unregister_callbacks(_ret: DBusResult<bool>) {}

/// The callback that runs when a property value is updated.
type UpdateCallback<T> = Rc<dyn Fn(&T)>;

/// The state of a [`AdapterProperty`], which the callbacks share.
struct PropertyState<L: LibDbus + 'static, T: 'static> {
    /// The D-Bus interface of the getter.
    interface: &'static str,
    /// The D-Bus interface of the value update method.
    callback_interface: &'static str,
    /// The method name of the getter.
    getter: &'static str,
    /// The method name of the value update, or None if the value never changes.
    on_update: Option<&'static str>,
    /// The current value. It is shared, so a callback can read it.
    value: Rc<T>,
    /// The update callback, which `init` sets.
    update_callback: Option<UpdateCallback<T>>,
    /// Marks the bus type as used.
    _bus: std::marker::PhantomData<L>,
}

/// `floss::FlossProperty<T>`: a property of the adapter that is kept up to date.
/// It gets the initial value, and then the daemon calls back on each change.
struct AdapterProperty<L: LibDbus + 'static, T: 'static> {
    state: Rc<RefCell<PropertyState<L, T>>>,
}

impl<L: LibDbus + 'static, T: DBusRead + Default + 'static> AdapterProperty<L, T> {
    /// Makes a property. `interface` is the getter's D-Bus interface,
    /// `callback_interface` the interface of the update method, `getter` the
    /// getter's method name and `on_update` the update method's name.
    fn new(
        interface: &'static str,
        callback_interface: &'static str,
        getter: &'static str,
        on_update: Option<&'static str>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(PropertyState {
                interface,
                callback_interface,
                getter,
                on_update,
                value: Rc::new(T::default()),
                update_callback: None,
                _bus: std::marker::PhantomData,
            })),
        }
    }

    /// `FlossProperty::Init`: gets the initial value, and exports the update
    /// method when the property has one. `update_callback` runs on every update.
    fn init(
        &self,
        bus: &Rc<dyn AdapterBus<L>>,
        service_name: &str,
        path: &ObjectPath,
        callback_path: &ObjectPath,
        update_callback: Rc<dyn Fn(&T)>,
    ) {
        let (interface, getter) = {
            let mut state = self.state.borrow_mut();
            state.update_callback = Some(update_callback);
            (state.interface, state.getter)
        };

        // Get the initial value.
        let weak = Rc::downgrade(&self.state);
        call_method(
            Some(bus),
            Box::new(move |ret: DBusResult<T>| {
                if let Some(state) = weak.upgrade() {
                    on_get_initial_value(&state, ret);
                }
            }),
            service_name,
            interface,
            path,
            getter,
            (),
        );

        let Some(on_update) = self.state.borrow().on_update else {
            return;
        };

        // Listen for property updates.
        let Some(exported_object) = bus.get_exported_object(callback_path) else {
            // LOG(ERROR): the callback that listens for updates is not exported.
            return;
        };
        let callback_interface = self.state.borrow().callback_interface;
        let weak = Rc::downgrade(&self.state);
        exported_object.export_method(
            callback_interface,
            on_update,
            MethodCallCallback::new(move |method_call: &MethodCall<L>, response_sender| {
                if let Some(state) = weak.upgrade() {
                    on_value_updated(&state, method_call, response_sender);
                }
            }),
            Box::new(handle_exported_property),
        );
    }

    /// `FlossProperty::Get`: the current value. The C++ code returns a
    /// reference, and this returns a shared handle to the same value.
    fn get(&self) -> Rc<T> {
        Rc::clone(&self.state.borrow().value)
    }
}

/// The `OnExported` callback of a property. It only logs, and this crate does not
/// log.
fn handle_exported_property(_interface_name: &str, _method_name: &str, _success: bool) {}

/// `FlossProperty::OnGetInitialValue`.
fn on_get_initial_value<L: LibDbus + 'static, T: 'static>(
    state: &Rc<RefCell<PropertyState<L, T>>>,
    ret: DBusResult<T>,
) {
    // The error is logged in C++, and the value stays as it was.
    if let Ok(value) = ret {
        update_value(state, value);
    }
}

/// `FlossProperty::OnValueUpdated`: reads the new value from an update call and
/// replies to the caller.
fn on_value_updated<L: LibDbus + 'static, T: DBusRead + Default + 'static>(
    state: &Rc<RefCell<PropertyState<L, T>>>,
    method_call: &MethodCall<L>,
    response_sender: ResponseSender<L>,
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
    reply_ok(method_call, response_sender);
}

/// `FlossProperty::UpdateValue`: stores the value and runs the update callback.
fn update_value<L: LibDbus + 'static, T: 'static>(
    state: &Rc<RefCell<PropertyState<L, T>>>,
    val: T,
) {
    let value = Rc::new(val);
    let callback = {
        let mut inner = state.borrow_mut();
        inner.value = Rc::clone(&value);
        inner.update_callback.clone()
    };
    // The callback runs without a borrow of the state, so it may call `get`.
    // `init` sets it before any reply can arrive, so it is set here.
    if let Some(callback) = callback {
        callback(&*value);
    }
}

/// `floss::FlossAdapterClient`: the Floss client of one adapter.
///
/// The client is an `Rc`, because its callbacks hold a `Weak` pointer to it.
pub struct FlossAdapterClient<L: LibDbus + 'static> {
    /// The weak pointer to this client, for the bound callbacks.
    self_weak: Weak<Self>,
    /// `version_`: the version of the Floss API, set by [`Self::init`].
    version: RefCell<Version>,
    /// `observers_`.
    observers: ObserverList<dyn Observer>,
    /// `bus_`: the bus, set by [`Self::init`]. Its owner keeps it alive.
    bus: RefCell<Option<Rc<dyn AdapterBus<L>>>>,
    /// `adapter_path_`.
    adapter_path: RefCell<ObjectPath>,
    /// `service_name_`.
    service_name: RefCell<String>,
    /// `exported_callback_path_`.
    exported_callback_path: RefCell<String>,
    /// `discoverable_timeout_`: updated on init and on discoverable changes.
    discoverable_timeout: Cell<u32>,
    /// `property_address_`.
    property_address: AdapterProperty<L, String>,
    /// `property_name_`.
    property_name: AdapterProperty<L, String>,
    /// `property_discoverable_`.
    property_discoverable: AdapterProperty<L, bool>,
    /// `property_ext_adv_supported_`.
    property_ext_adv_supported: AdapterProperty<L, bool>,
    /// `property_roles_`.
    property_roles: AdapterProperty<L, Vec<BtAdapterRole>>,
    /// `on_ready_`: runs once both callbacks are registered.
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `pending_register_calls_`.
    pending_register_calls: Cell<i32>,
    /// `callback_id_`: the id of the registered callback.
    callback_id: Cell<Option<u32>>,
    /// `connection_callback_id_`: the id of the registered connection callback.
    connection_callback_id: Cell<Option<u32>>,
}

impl<L: LibDbus + 'static> FlossAdapterClient<L> {
    /// `FlossAdapterClient::Create()`.
    pub fn create() -> Rc<Self> {
        Self::new()
    }

    /// The constructor. The client is not usable until [`Self::init`].
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            version: RefCell::new(Version::default()),
            observers: ObserverList::default(),
            bus: RefCell::new(None),
            adapter_path: RefCell::new(ObjectPath::default()),
            service_name: RefCell::new(String::new()),
            exported_callback_path: RefCell::new(String::new()),
            discoverable_timeout: Cell::new(0),
            property_address: AdapterProperty::new(
                ADAPTER_INTERFACE,
                adapter::CALLBACK_INTERFACE,
                adapter::GET_ADDRESS,
                Some(adapter::ON_ADDRESS_CHANGED),
            ),
            property_name: AdapterProperty::new(
                ADAPTER_INTERFACE,
                adapter::CALLBACK_INTERFACE,
                adapter::GET_NAME,
                Some(adapter::ON_NAME_CHANGED),
            ),
            property_discoverable: AdapterProperty::new(
                ADAPTER_INTERFACE,
                adapter::CALLBACK_INTERFACE,
                adapter::GET_DISCOVERABLE,
                Some(adapter::ON_DISCOVERABLE_CHANGED),
            ),
            property_ext_adv_supported: AdapterProperty::new(
                ADAPTER_INTERFACE,
                adapter::CALLBACK_INTERFACE,
                adapter::IS_LE_EXTENDED_ADVERTISING_SUPPORTED,
                None,
            ),
            property_roles: AdapterProperty::new(
                ADAPTER_INTERFACE,
                adapter::CALLBACK_INTERFACE,
                adapter::GET_SUPPORTED_ROLES,
                None,
            ),
            on_ready: RefCell::new(None),
            pending_register_calls: Cell::new(0),
            callback_id: Cell::new(None),
            connection_callback_id: Cell::new(None),
        })
    }

    /// `FlossAdapterClient::IsConnectionPaired`: whether a connection state is
    /// paired. Bit 0 says whether the device is connected, and bits 1 and 2
    /// whether it is paired.
    pub fn is_connection_paired(connection_state: u32) -> bool {
        let paired = connection_state & ConnectionState::PAIRED_BOTH.0;
        (paired >> 1) != 0
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `HasObserver`.
    pub fn has_observer(&self, observer: &Rc<dyn Observer>) -> bool {
        self.observers.has(observer)
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `GetAddress`: the address of this adapter.
    pub fn get_address(&self) -> Rc<String> {
        self.property_address.get()
    }

    /// `GetName`: the name of this adapter.
    pub fn get_name(&self) -> Rc<String> {
        self.property_name.get()
    }

    /// `SetName`.
    pub fn set_name(&self, callback: ResponseCallback<Void>, name: &str) {
        self.call_adapter_method(callback, adapter::SET_NAME, (name.to_string(),));
    }

    /// `GetDiscoverable`: whether the adapter is discoverable.
    pub fn get_discoverable(&self) -> bool {
        *self.property_discoverable.get()
    }

    /// `SetDiscoverable(callback, bool)`.
    pub fn set_discoverable(&self, callback: ResponseCallback<Void>, discoverable: bool) {
        let mode = if discoverable {
            BtDiscoverableMode::GeneralDiscoverable
        } else {
            BtDiscoverableMode::NonDiscoverable
        };
        self.set_discoverable_mode(callback, mode, 0);
    }

    /// `SetDiscoverable(callback, mode, duration)`.
    pub fn set_discoverable_mode(
        &self,
        callback: ResponseCallback<Void>,
        mode: BtDiscoverableMode,
        duration: u32,
    ) {
        self.call_adapter_method(callback, adapter::SET_DISCOVERABLE, (mode, duration));
    }

    /// `GetDiscoverableTimeout`: the discoverable timeout, from the last update.
    pub fn get_discoverable_timeout(&self) -> u32 {
        self.discoverable_timeout.get()
    }

    /// `IsExtAdvSupported`: whether LE extended advertising is supported.
    pub fn is_ext_adv_supported(&self) -> bool {
        *self.property_ext_adv_supported.get()
    }

    /// `StartDiscovery`: starts a discovery session.
    pub fn start_discovery(&self, callback: ResponseCallback<Void>) {
        self.call_adapter_method(callback, adapter::START_DISCOVERY, ());
    }

    /// `CancelDiscovery`: cancels the active discovery session.
    pub fn cancel_discovery(&self, callback: ResponseCallback<Void>) {
        self.call_adapter_method(callback, adapter::CANCEL_DISCOVERY, ());
    }

    /// `CreateBond(callback, device, transport)`.
    pub fn create_bond(
        &self,
        callback: ResponseCallback<bool>,
        device: FlossDeviceId,
        transport: BluetoothTransport,
    ) {
        self.call_adapter_method(
            callback,
            adapter::CREATE_BOND,
            (device, TransportArg(transport)),
        );
    }

    /// `CreateBond(callback, device, transport)` for the API version 0.4.0 and
    /// later, whose reply is a status.
    pub fn create_bond_with_status(
        &self,
        callback: ResponseCallback<BtifStatus>,
        device: FlossDeviceId,
        transport: BluetoothTransport,
    ) {
        self.call_adapter_method(
            callback,
            adapter::CREATE_BOND,
            (device, TransportArg(transport)),
        );
    }

    /// `CancelBondProcess`.
    pub fn cancel_bond_process(&self, callback: ResponseCallback<bool>, device: FlossDeviceId) {
        self.call_adapter_method(callback, adapter::CANCEL_BOND_PROCESS, (device,));
    }

    /// `RemoveBond`.
    pub fn remove_bond(&self, callback: ResponseCallback<bool>, device: FlossDeviceId) {
        self.call_adapter_method(callback, adapter::REMOVE_BOND, (device,));
    }

    /// `GetRemoteType`: the transport type of the device.
    pub fn get_remote_type(
        &self,
        callback: ResponseCallback<BluetoothDeviceType>,
        device: FlossDeviceId,
    ) {
        self.call_adapter_method(callback, adapter::GET_REMOTE_TYPE, (device,));
    }

    /// `GetRemoteClass`: the class of the device.
    pub fn get_remote_class(&self, callback: ResponseCallback<u32>, device: FlossDeviceId) {
        self.call_adapter_method(callback, adapter::GET_REMOTE_CLASS, (device,));
    }

    /// `GetRemoteAppearance`: the appearance of the device.
    pub fn get_remote_appearance(&self, callback: ResponseCallback<u16>, device: FlossDeviceId) {
        self.call_adapter_method(callback, adapter::GET_REMOTE_APPEARANCE, (device,));
    }

    /// `GetConnectionState`: the connection state of the device.
    pub fn get_connection_state(&self, callback: ResponseCallback<u32>, device: &FlossDeviceId) {
        self.call_adapter_method(callback, adapter::GET_CONNECTION_STATE, (device.clone(),));
    }

    /// `GetRemoteUuids`: the UUIDs of the device.
    pub fn get_remote_uuids(&self, callback: ResponseCallback<UuidList>, device: FlossDeviceId) {
        self.call_adapter_method(callback, adapter::GET_REMOTE_UUIDS, (device,));
    }

    /// `FetchRemoteUuids`: triggers SDP to fetch the UUIDs of the device.
    pub fn fetch_remote_uuids(&self, callback: ResponseCallback<bool>, device: FlossDeviceId) {
        self.call_adapter_method(callback, adapter::FETCH_REMOTE_UUIDS, (device,));
    }

    /// `GetRemoteVendorProductInfo`.
    pub fn get_remote_vendor_product_info(
        &self,
        callback: ResponseCallback<VendorProductInfo>,
        device: FlossDeviceId,
    ) {
        self.call_adapter_method(callback, adapter::GET_REMOTE_VENDOR_PRODUCT_INFO, (device,));
    }

    /// `GetRemoteAddressType`: the address type of the device.
    pub fn get_remote_address_type(
        &self,
        callback: ResponseCallback<BtAddressType>,
        device: FlossDeviceId,
    ) {
        self.call_adapter_method(callback, adapter::GET_REMOTE_ADDRESS_TYPE, (device,));
    }

    /// `GetBondState`: the bond state of the device.
    pub fn get_bond_state(&self, callback: ResponseCallback<u32>, device: &FlossDeviceId) {
        self.call_adapter_method(callback, adapter::GET_BOND_STATE, (device.clone(),));
    }

    /// `ConnectAllEnabledProfiles(callback, device)`.
    pub fn connect_all_enabled_profiles(
        &self,
        callback: ResponseCallback<Void>,
        device: &FlossDeviceId,
    ) {
        self.call_adapter_method(
            callback,
            adapter::CONNECT_ALL_ENABLED_PROFILES,
            (device.clone(),),
        );
    }

    /// `ConnectAllEnabledProfiles(callback, device)` for the API version 0.4.0
    /// and later, whose reply is a status.
    pub fn connect_all_enabled_profiles_with_status(
        &self,
        callback: ResponseCallback<BtifStatus>,
        device: &FlossDeviceId,
    ) {
        self.call_adapter_method(
            callback,
            adapter::CONNECT_ALL_ENABLED_PROFILES,
            (device.clone(),),
        );
    }

    /// `DisconnectAllEnabledProfiles`.
    pub fn disconnect_all_enabled_profiles(
        &self,
        callback: ResponseCallback<Void>,
        device: &FlossDeviceId,
    ) {
        self.call_adapter_method(
            callback,
            adapter::DISCONNECT_ALL_ENABLED_PROFILES,
            (device.clone(),),
        );
    }

    /// `SetPairingConfirmation`: whether the user approves the pairing.
    pub fn set_pairing_confirmation(
        &self,
        callback: ResponseCallback<Void>,
        device: &FlossDeviceId,
        accept: bool,
    ) {
        self.call_adapter_method(
            callback,
            adapter::SET_PAIRING_CONFIRMATION,
            (device.clone(), accept),
        );
    }

    /// `SetPin`: whether the user approves the pairing with the PIN.
    pub fn set_pin(
        &self,
        callback: ResponseCallback<Void>,
        device: &FlossDeviceId,
        accept: bool,
        pin: &[u8],
    ) {
        self.call_adapter_method(
            callback,
            adapter::SET_PIN,
            (device.clone(), accept, pin.to_vec()),
        );
    }

    /// `SetPasskey`: whether the user approves the pairing with the passkey.
    pub fn set_passkey(
        &self,
        callback: ResponseCallback<Void>,
        device: &FlossDeviceId,
        accept: bool,
        passkey: &[u8],
    ) {
        self.call_adapter_method(
            callback,
            adapter::SET_PASSKEY,
            (device.clone(), accept, passkey.to_vec()),
        );
    }

    /// `GetBondedDevices`: the bonded devices are passed to the observers.
    pub fn get_bonded_devices(&self) {
        let weak = self.self_weak.clone();
        self.call_adapter_method(
            Box::new(move |ret: DBusResult<Vec<FlossDeviceId>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get_bonded_devices(ret);
                }
            }),
            adapter::GET_BONDED_DEVICES,
            (),
        );
    }

    /// `GetConnectedDevices`: the connected devices are passed to the observers.
    pub fn get_connected_devices(&self) {
        let weak = self.self_weak.clone();
        self.call_adapter_method(
            Box::new(move |ret: DBusResult<Vec<FlossDeviceId>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get_connected_devices(ret);
                }
            }),
            adapter::GET_CONNECTED_DEVICES,
            (),
        );
    }

    /// `SdpSearch`: starts an SDP search on the device for `uuid`. The results
    /// are passed to the observers.
    pub fn sdp_search(
        &self,
        callback: ResponseCallback<bool>,
        device: &FlossDeviceId,
        uuid: BluetoothUuid,
    ) {
        self.call_adapter_method(callback, adapter::SDP_SEARCH, (device.clone(), uuid));
    }

    /// `CreateSdpRecord`. The handle is passed to the observers.
    pub fn create_sdp_record(&self, callback: ResponseCallback<bool>, record: &BtSdpRecord) {
        self.call_adapter_method(callback, adapter::CREATE_SDP_RECORD, (record.clone(),));
    }

    /// `RemoveSdpRecord`.
    pub fn remove_sdp_record(&self, callback: ResponseCallback<bool>, handle: i32) {
        self.call_adapter_method(callback, adapter::REMOVE_SDP_RECORD, (handle,));
    }

    /// `GetSupportedRoles`: the roles of the adapter.
    pub fn get_supported_roles(&self) -> Vec<BtAdapterRole> {
        self.property_roles.get().to_vec()
    }

    /// `GetObjectPath`: the object path of this adapter.
    pub fn get_object_path(&self) -> ObjectPath {
        self.adapter_path.borrow().clone()
    }

    /// `FlossAdapterClient::Init`: starts the client on `adapter_index`.
    /// `on_ready` runs once both callbacks are registered.
    pub fn init(
        &self,
        bus: Rc<dyn AdapterBus<L>>,
        service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        *self.bus.borrow_mut() = Some(Rc::clone(&bus));
        let adapter_path = FlossDBusClient::generate_adapter_path(adapter_index);
        *self.adapter_path.borrow_mut() = adapter_path.clone();
        *self.service_name.borrow_mut() = service_name.to_string();
        let callback_index = CALLBACK_PATH_INDEX.fetch_add(1, Ordering::Relaxed);
        let exported_callback_path = format!("{EXPORTED_CALLBACKS_PATH}{callback_index}");
        *self.exported_callback_path.borrow_mut() = exported_callback_path.clone();
        *self.version.borrow_mut() = version;
        let callback_path = ObjectPath::new(&exported_callback_path);

        if !bus.has_object_proxy(service_name, &adapter_path) {
            // LOG(ERROR): the object proxy is null.
            return;
        }
        let Some(callbacks) = bus.get_exported_object(&callback_path) else {
            // LOG(ERROR): the client callbacks cannot be exported.
            return;
        };

        // Register the callbacks of the adapter.
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_ADAPTER_PROPERTY_CHANGED,
            Self::on_adapter_property_changed,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DEVICE_FOUND,
            Self::on_device_found,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DEVICE_CLEARED,
            Self::on_device_cleared,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DEVICE_KEY_MISSING,
            Self::on_device_key_missing,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DEVICE_PROPERTIES_CHANGED,
            Self::on_device_properties_changed,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_DISCOVERING_CHANGED,
            Self::on_discovering_changed,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_SSP_REQUEST,
            Self::on_ssp_request,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_PIN_DISPLAY,
            Self::on_pin_display,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_PIN_REQUEST,
            Self::on_pin_request,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_BOND_STATE_CHANGED,
            Self::on_bond_state_changed,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_SDP_SEARCH_COMPLETE,
            Self::on_sdp_search_complete,
        );
        self.export_method(
            &callbacks,
            adapter::CALLBACK_INTERFACE,
            adapter::ON_SDP_RECORD_CREATED,
            Self::on_sdp_record_created,
        );
        self.export_method(
            &callbacks,
            adapter::CONNECTION_CALLBACK_INTERFACE,
            adapter::ON_DEVICE_CONNECTED,
            Self::on_device_connected,
        );
        self.export_method(
            &callbacks,
            adapter::CONNECTION_CALLBACK_INTERFACE,
            adapter::ON_DEVICE_DISCONNECTED,
            Self::on_device_disconnected,
        );
        self.export_method(
            &callbacks,
            adapter::CONNECTION_CALLBACK_INTERFACE,
            adapter::ON_DEVICE_CONNECTION_FAILED,
            Self::on_device_connection_failed,
        );

        let service_name = service_name.to_string();
        self.property_address.init(
            &bus,
            &service_name,
            &adapter_path,
            &callback_path,
            self.update_callback(|this, address: &String| this.on_address_changed(address)),
        );
        self.property_name.init(
            &bus,
            &service_name,
            &adapter_path,
            &callback_path,
            self.update_callback(|this, name: &String| this.on_name_changed(name)),
        );
        self.property_discoverable.init(
            &bus,
            &service_name,
            &adapter_path,
            &callback_path,
            self.update_callback(|this, discoverable: &bool| {
                this.on_discoverable_changed(*discoverable)
            }),
        );
        self.property_ext_adv_supported.init(
            &bus,
            &service_name,
            &adapter_path,
            &callback_path,
            Rc::new(|_: &bool| {}),
        );
        self.property_roles.init(
            &bus,
            &service_name,
            &adapter_path,
            &callback_path,
            Rc::new(|_: &Vec<BtAdapterRole>| {}),
        );

        self.update_discoverable_timeout();

        self.pending_register_calls.set(2);

        let weak = self.self_weak.clone();
        self.call_adapter_method(
            Box::new(move |ret: DBusResult<u32>| {
                if let Some(this) = weak.upgrade() {
                    this.on_register_callback(ret);
                }
            }),
            adapter::REGISTER_CALLBACK,
            (callback_path.clone(),),
        );

        let weak = self.self_weak.clone();
        self.call_adapter_method(
            Box::new(move |ret: DBusResult<u32>| {
                if let Some(this) = weak.upgrade() {
                    this.on_register_connection_callback(ret);
                }
            }),
            adapter::REGISTER_CONNECTION_CALLBACK,
            (callback_path,),
        );

        *self.on_ready.borrow_mut() = Some(on_ready);
    }

    /// `CallAdapterMethod`: calls `member` on the adapter with `args`.
    fn call_adapter_method<R: DBusRead + Default + 'static, A: DBusWriteAll>(
        &self,
        callback: ResponseCallback<R>,
        member: &str,
        args: A,
    ) {
        let bus = self.bus.borrow().clone();
        let service_name = self.service_name.borrow().clone();
        let adapter_path = self.adapter_path.borrow().clone();
        call_method(
            bus.as_ref(),
            callback,
            &service_name,
            ADAPTER_INTERFACE,
            &adapter_path,
            member,
            args,
        );
    }

    /// Exports `handler` as `method` on `interface` of `callbacks`. The
    /// handler runs while this client is alive, and a call after that gets no
    /// reply.
    fn export_method(
        &self,
        callbacks: &Rc<dyn ExportMethodTarget<L>>,
        interface: &'static str,
        method: &'static str,
        handler: fn(&Self, &MethodCall<L>, ResponseSender<L>),
    ) {
        let weak = self.self_weak.clone();
        let run = MethodCallCallback::new(
            move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                if let Some(this) = weak.upgrade() {
                    handler(&*this, method_call, response_sender);
                }
            },
        );
        callbacks.clone().export_method(
            interface,
            method,
            run,
            Box::new(
                move |interface_name: &str, method_name: &str, success: bool| {
                    handle_exported(method, interface_name, method_name, success);
                },
            ),
        );
    }

    /// The update callback of a property, which calls `handler` on this client
    /// while it is alive.
    fn update_callback<T: 'static>(&self, handler: impl Fn(&Self, &T) + 'static) -> Rc<dyn Fn(&T)> {
        let weak = self.self_weak.clone();
        Rc::new(move |value: &T| {
            if let Some(this) = weak.upgrade() {
                handler(&*this, value);
            }
        })
    }

    /// `OnAdapterPropertyChanged`: a bonded device list changed, and the list
    /// is read again.
    fn on_adapter_property_changed(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut prop: u32 = 0;
        let mut reader = MessageReader::new(Some(&**method_call));
        if !reader.pop_uint32(&mut prop) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }

        if BtPropertyType(prop) == BtPropertyType::ADAPTER_BONDED_DEVICES {
            self.get_bonded_devices();
        }

        reply_ok(method_call, response_sender);
    }

    /// `OnAddressChanged`.
    fn on_address_changed(&self, address: &str) {
        // VLOG(1) in C++, which this crate does not write.
        self.observers
            .notify(|observer| observer.adapter_address_changed(address));
    }

    /// `OnNameChanged`. Its only effect is a `VLOG(1)` line.
    fn on_name_changed(&self, _name: &str) {}

    /// `OnDiscoverableChanged`. The discoverable timeout is updated after the
    /// observers are told.
    fn on_discoverable_changed(&self, discoverable: bool) {
        self.observers
            .notify(|observer| observer.discoverable_changed(discoverable));

        // Also update the discoverable timeout.
        self.update_discoverable_timeout();
    }

    /// `OnDiscoveringChanged`.
    fn on_discovering_changed(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (false,);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let state = params.0;

        self.observers
            .notify(|observer| observer.adapter_discovering_changed(state));

        reply_ok(method_call, response_sender);
    }

    /// `OnDeviceFound`.
    fn on_device_found(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        let mut params = (FlossDeviceId::default(),);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let device = params.0;

        self.observers
            .notify(|observer| observer.adapter_found_device(&device));

        reply_ok(method_call, response_sender);
    }

    /// `OnDeviceCleared`.
    fn on_device_cleared(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        let mut params = (FlossDeviceId::default(),);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let device = params.0;

        self.observers
            .notify(|observer| observer.adapter_cleared_device(&device));

        reply_ok(method_call, response_sender);
    }

    /// `OnDeviceKeyMissing`.
    fn on_device_key_missing(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (FlossDeviceId::default(),);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let device = params.0;

        self.observers
            .notify(|observer| observer.adapter_key_missing_device(&device));

        reply_ok(method_call, response_sender);
    }

    /// `OnDevicePropertiesChanged`: each changed property is passed on in order.
    fn on_device_properties_changed(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (FlossDeviceId::default(), Vec::<u32>::new());
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (device, props) = params;

        for prop in props {
            let prop_type = BtPropertyType(prop);
            self.observers
                .notify(|observer| observer.adapter_device_property_changed(prop_type, &device));
        }

        reply_ok(method_call, response_sender);
    }

    /// `OnSspRequest`.
    fn on_ssp_request(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        let mut params = (FlossDeviceId::default(), 0u32, 0u32, 0u32);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (device, cod, variant, passkey) = params;

        // Redesign note (b/274706838): the message should only go to one client.
        self.observers.notify(|observer| {
            observer.adapter_ssp_request(&device, cod, BluetoothSspVariant(variant), passkey)
        });

        reply_ok(method_call, response_sender);
    }

    /// `OnPinDisplay`.
    fn on_pin_display(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        let mut params = (FlossDeviceId::default(), String::new());
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (device, pincode) = params;

        // Redesign note (b/274706838): the message should only go to one client.
        self.observers
            .notify(|observer| observer.adapter_pin_display(&device, &pincode));

        reply_ok(method_call, response_sender);
    }

    /// `OnPinRequest`.
    fn on_pin_request(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        let mut params = (FlossDeviceId::default(), 0u32, false);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (device, cod, min_16_digit) = params;

        // Redesign note (b/274706838): the message should only go to one client.
        self.observers
            .notify(|observer| observer.adapter_pin_request(&device, cod, min_16_digit));

        reply_ok(method_call, response_sender);
    }

    /// `OnGetBondedDevices`: each bonded device is passed to the observers as
    /// found.
    fn on_get_bonded_devices(&self, ret: DBusResult<Vec<FlossDeviceId>>) {
        // LOG(ERROR) in C++ on an error, which this crate does not write.
        let Ok(devices) = ret else {
            return;
        };

        for device_id in &devices {
            self.observers
                .notify(|observer| observer.adapter_found_device(device_id));
        }
    }

    /// `OnGetConnectedDevices`. A connected device is passed to the observers as
    /// found, and then as connected, because this usually runs at start-up.
    fn on_get_connected_devices(&self, ret: DBusResult<Vec<FlossDeviceId>>) {
        // LOG(ERROR) in C++ on an error, which this crate does not write.
        let Ok(devices) = ret else {
            return;
        };

        for device_id in &devices {
            self.observers.notify(|observer| {
                observer.adapter_found_device(device_id);
                observer.adapter_device_connected(device_id);
            });
        }
    }

    /// `OnBondStateChanged`.
    fn on_bond_state_changed(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (0u32, String::new(), 0u32);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (status, address, bond_state) = params;
        let device = FlossDeviceId {
            address,
            name: String::new(),
        };

        self.observers.notify(|observer| {
            observer.device_bond_state_changed(&device, status, BondState(bond_state))
        });

        reply_ok(method_call, response_sender);
    }

    /// `OnSdpSearchComplete`.
    fn on_sdp_search_complete(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (
            FlossDeviceId::default(),
            BluetoothUuid::default(),
            Vec::<SdpRecordItem>::new(),
        );
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (device, uuid, sdp_records) = params;
        let records: Vec<BtSdpRecord> = sdp_records.into_iter().map(|item| item.0).collect();

        self.observers
            .notify(|observer| observer.sdp_search_complete(&device, &uuid, &records));

        reply_ok(method_call, response_sender);
    }

    /// `OnSdpRecordCreated`.
    fn on_sdp_record_created(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (SdpRecordItem::default(), 0i32);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (sdp_record, handle) = params;

        self.observers
            .notify(|observer| observer.sdp_record_created(&sdp_record.0, handle));

        reply_ok(method_call, response_sender);
    }

    /// `OnDeviceConnected`.
    fn on_device_connected(&self, method_call: &MethodCall<L>, response_sender: ResponseSender<L>) {
        let mut params = (FlossDeviceId::default(),);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let device = params.0;

        self.observers
            .notify(|observer| observer.adapter_device_connected(&device));

        reply_ok(method_call, response_sender);
    }

    /// `OnDeviceDisconnected`.
    fn on_device_disconnected(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (FlossDeviceId::default(),);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let device = params.0;

        self.observers
            .notify(|observer| observer.adapter_device_disconnected(&device));

        reply_ok(method_call, response_sender);
    }

    /// `OnDeviceConnectionFailed`.
    fn on_device_connection_failed(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut params = (FlossDeviceId::default(), 0u32);
        if !read_params(method_call, &mut params) {
            reply_invalid_parameters(method_call, response_sender);
            return;
        }
        let (device, status) = params;

        self.observers
            .notify(|observer| observer.adapter_device_connection_failed(&device, status));

        reply_ok(method_call, response_sender);
    }

    /// `UpdateDiscoverableTimeout`: asks the adapter for the timeout.
    fn update_discoverable_timeout(&self) {
        let weak = self.self_weak.clone();
        self.call_adapter_method(
            Box::new(move |ret: DBusResult<u32>| {
                if let Some(this) = weak.upgrade() {
                    this.on_discoverable_timeout(ret);
                }
            }),
            adapter::GET_DISCOVERABLE_TIMEOUT,
            (),
        );
    }

    /// `OnDiscoverableTimeout`: caches the returned timeout.
    fn on_discoverable_timeout(&self, ret: DBusResult<u32>) {
        if let Ok(timeout) = ret {
            self.discoverable_timeout.set(timeout);
        }
    }

    /// `OnRegisterCallback`: stores the callback id, and runs `on_ready` once
    /// both registrations are done.
    fn on_register_callback(&self, ret: DBusResult<u32>) {
        let Ok(id) = ret else {
            return;
        };
        self.callback_id.set(Some(id));
        self.finish_register_call();
    }

    /// `OnRegisterConnectionCallback`: stores the connection callback id, and
    /// runs `on_ready` once both registrations are done.
    fn on_register_connection_callback(&self, ret: DBusResult<u32>) {
        let Ok(id) = ret else {
            return;
        };
        self.connection_callback_id.set(Some(id));
        self.finish_register_call();
    }

    /// Counts a finished registration, and runs `on_ready` after the last one.
    fn finish_register_call(&self) {
        let pending = self.pending_register_calls.get();
        if pending > 0 {
            self.pending_register_calls.set(pending - 1);
            if pending - 1 == 0 {
                let on_ready = self.on_ready.borrow_mut().take();
                if let Some(on_ready) = on_ready {
                    on_ready();
                }
            }
        }
    }
}

impl<L: LibDbus + 'static> Drop for FlossAdapterClient<L> {
    /// `~FlossAdapterClient`: unregisters the callbacks and the exported object.
    fn drop(&mut self) {
        let bus = self.bus.get_mut().clone();
        let service_name = self.service_name.get_mut().clone();
        let adapter_path = self.adapter_path.get_mut().clone();
        let callback_path = self.exported_callback_path.get_mut().clone();

        if let Some(callback_id) = self.callback_id.get() {
            call_method(
                bus.as_ref(),
                Box::new(|ret: DBusResult<bool>| on_unregister_callbacks(ret)),
                &service_name,
                ADAPTER_INTERFACE,
                &adapter_path,
                adapter::UNREGISTER_CALLBACK,
                (callback_id,),
            );
        }
        if let Some(connection_callback_id) = self.connection_callback_id.get() {
            call_method(
                bus.as_ref(),
                Box::new(|ret: DBusResult<bool>| on_unregister_callbacks(ret)),
                &service_name,
                ADAPTER_INTERFACE,
                &adapter_path,
                adapter::UNREGISTER_CONNECTION_CALLBACK,
                (connection_callback_id,),
            );
        }
        if let Some(bus) = bus {
            bus.unregister_exported_object(&ObjectPath::new(&callback_path));
        }
    }
}

#[cfg(test)]
mod tests;
