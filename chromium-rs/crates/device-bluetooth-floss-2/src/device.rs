// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `bluetooth_device_floss.{h,cc}`: the state of one remote device
//! under Floss, and how its connection, bond and property state change.
//!
//! The C++ class calls D-Bus clients and the adapter, and it stores callbacks
//! that run when a D-Bus reply arrives. This port does not call D-Bus itself.
//! The caller supplies a [`DeviceHost`] that issues each request. When a reply
//! arrives, the caller calls the matching `on_*` method with the reply. Where
//! the C++ runs a callback after a reply, the caller runs it, because the
//! method returns whether the callback should run. Callbacks that the device
//! stores itself (`Connect`'s callback, the property-read callback and the
//! latency and execute-write callbacks) are kept in this struct, as the C++ does.

use std::collections::BTreeSet;

use chromium_base::time::TimeDelta;

use crate::service::{gatt_status_to_service_error, GattErrorCode};
use crate::types::{
    AddressType, BluetoothTransport, BondState, BtifStatus, ConnectErrorCode, ConnectionInfo,
    ConnectionLatency, DbusResult, DeviceType, FlossAddressType, FlossDeviceId, FlossDeviceType,
    FlossTransport, GattStatus, VendorIdSource, VendorProductInfo, CONNECTION_STATE_CONNECTED_ONLY,
    CONNECTION_STATE_DISCONNECTED,
};

/// Lowest-latency connection interval, in units of 1.25 ms.
pub const MIN_CONNECTION_INTERVAL_LOW: i32 = 6;
pub const MAX_CONNECTION_INTERVAL_LOW: i32 = 6;
pub const MIN_CONNECTION_INTERVAL_MEDIUM: i32 = 40;
pub const MAX_CONNECTION_INTERVAL_MEDIUM: i32 = 56;
pub const MIN_CONNECTION_INTERVAL_HIGH: i32 = 80;
pub const MAX_CONNECTION_INTERVAL_HIGH: i32 = 100;

/// Default LE connection latency.
pub const DEFAULT_CONNECTION_LATENCY: i32 = 0;

/// Link supervision timeout for LE connections.
pub const DEFAULT_CONNECTION_TIMEOUT: i32 = 2000;

/// Largest MTU that Android asks for.
pub const MAX_MTU_SIZE: i32 = 517;

/// How long to wait for a connection to finish after `Connect()`.
pub const DEFAULT_CONNECT_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

/// A callback that takes the connect result. `None` means success.
pub type ConnectCallback = Box<dyn FnOnce(Option<ConnectErrorCode>)>;

/// A callback with no arguments.
pub type OnceClosure = Box<dyn FnOnce()>;

/// A callback that takes the GATT error of a failed write.
pub type ExecuteWriteErrorCallback = Box<dyn FnOnce(GattErrorCode)>;

/// The result of a connection request that depends on the Floss reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectingState {
    Idle,
    AclConnecting,
    ProfilesConnecting,
    ProfilesConnected,
}

/// The state of a GATT connection to this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattConnectingState {
    GattDisconnected,
    GattConnecting,
    GattConnected,
    /// No connection has been made yet. The first connection is direct.
    GattConnectionInit,
}

/// The sets of device properties that were read, as bit flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertiesState(u32);

impl PropertiesState {
    pub const NOT_READ: Self = Self(0);
    pub const TRIGGERED_BY_SCAN: Self = Self(1 << 1);
    pub const TRIGGERED_BY_INQUIRY: Self = Self(1 << 2);
    pub const TRIGGERED_BY_BOTH: Self =
        Self(Self::TRIGGERED_BY_SCAN.0 | Self::TRIGGERED_BY_INQUIRY.0);

    /// The raw bit flags.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// `a | b` in C++.
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// What the pairing object expects from the user. This mirrors
/// `BluetoothPairingFloss::PairingExpectation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairingExpectation {
    None,
    PinCode,
    Passkey,
    Confirmation,
}

/// The pairing in progress for this device. It is `BluetoothPairingFloss`
/// in the C++, which lives outside this slice.
pub trait FlossPairing {
    fn pairing_expectation(&self) -> PairingExpectation;
    /// `Cancel()`.
    fn cancel(&mut self);
    /// `active()`: true while the pairing is still running.
    fn active(&self) -> bool;
}

/// A remote property that is read after a device is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteProperty {
    Type,
    Class,
    Appearance,
    Uuids,
    VendorProductInfo,
    AddressType,
    BondState,
    ConnectionState,
}

impl RemoteProperty {
    /// The order in which `InitializeDeviceProperties` requests them.
    pub const ALL: [RemoteProperty; 8] = [
        RemoteProperty::Type,
        RemoteProperty::Class,
        RemoteProperty::Appearance,
        RemoteProperty::Uuids,
        RemoteProperty::VendorProductInfo,
        RemoteProperty::AddressType,
        RemoteProperty::BondState,
        RemoteProperty::ConnectionState,
    ];
}

/// The parameters sent with `UpdateConnectionParameters` for a latency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionParameters {
    pub min_interval: i32,
    pub max_interval: i32,
    pub latency: i32,
    pub timeout: i32,
    pub min_ce_len: i32,
    pub max_ce_len: i32,
}

/// The connection parameters for a latency setting. `Medium` is the
/// default, as in the C++.
pub fn connection_parameters(latency: ConnectionLatency) -> ConnectionParameters {
    let (min_interval, max_interval) = match latency {
        ConnectionLatency::Low => (MIN_CONNECTION_INTERVAL_LOW, MAX_CONNECTION_INTERVAL_LOW),
        ConnectionLatency::Medium => (
            MIN_CONNECTION_INTERVAL_MEDIUM,
            MAX_CONNECTION_INTERVAL_MEDIUM,
        ),
        ConnectionLatency::High => (MIN_CONNECTION_INTERVAL_HIGH, MAX_CONNECTION_INTERVAL_HIGH),
    };
    ConnectionParameters {
        min_interval,
        max_interval,
        latency: DEFAULT_CONNECTION_LATENCY,
        timeout: DEFAULT_CONNECTION_TIMEOUT,
        // The C++ sets the connection event length to twice the interval.
        min_ce_len: min_interval * 2,
        max_ce_len: max_interval * 2,
    }
}

/// The outcome of `GattSearchComplete` that the caller acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattSearchOutcome {
    /// The event was for another device.
    Ignored,
    /// Discovery failed. The services are left as they were.
    Failed,
    /// Discovery worked. The caller replaces the remote services. It then
    /// calls [`BluetoothDeviceFloss::gatt_services_replaced`].
    Resolved,
}

/// Everything that the device asks of the outside. See the module comment.
pub trait DeviceHost {
    /// `FlossAdapterClient::IsConnectionPaired`. The function is in
    /// `floss_adapter_client.cc`, which is not part of this slice.
    fn is_connection_paired(&self, connection_state: u32) -> bool;
    /// `FlossDBusClient::BtifStatusToConnectErrorCode`, in
    /// `floss_dbus_client.cc`, which is not part of this slice.
    fn btif_status_to_connect_error_code(&self, status: BtifStatus) -> ConnectErrorCode;
    /// Tells the adapter that this device's state changed (`NotifyDeviceChanged`).
    fn notify_device_changed(&mut self);
    /// Tells the adapter that the services are resolved (`NotifyGattServicesDiscovered`).
    fn notify_gatt_services_discovered(&mut self);
    /// Tells the adapter that the services must be read again (`NotifyGattNeedsDiscovery`).
    fn notify_gatt_needs_discovery(&mut self);
    /// Starts the connection timer, which then calls
    /// [`BluetoothDeviceFloss::on_connection_incomplete`].
    fn start_connection_timer(&mut self, timeout: TimeDelta);
    /// Stops the connection timer.
    fn stop_connection_timer(&mut self);
    /// Completes the GATT connect call of the base class (`DidConnectGatt`).
    fn did_connect_gatt(&mut self, error: Option<ConnectErrorCode>);
    /// Issues `CreateBond`. The caller delivers the reply to
    /// [`BluetoothDeviceFloss::on_create_bond_bool`] or
    /// [`BluetoothDeviceFloss::on_create_bond_status`], depending on the Floss version.
    fn create_bond(&mut self, transport: FlossTransport);
    /// Issues `ConnectAllEnabledProfiles`.
    fn connect_all_enabled_profiles(&mut self);
    /// Issues `DisconnectAllEnabledProfiles`.
    fn disconnect_all_enabled_profiles(&mut self);
    /// Issues `RemoveBond`.
    fn remove_bond(&mut self);
    /// Issues `CancelBondProcess`.
    fn cancel_bond_process(&mut self);
    /// Issues `SetPin` with the bytes of the PIN.
    fn set_pin(&mut self, pin: Vec<u8>);
    /// Issues `SetPairingConfirmation`.
    fn set_pairing_confirmation(&mut self, accept: bool);
    /// Issues `BeginReliableWrite`.
    fn begin_reliable_write(&mut self);
    /// Issues `EndReliableWrite`. `execute` is true to commit the writes.
    fn end_reliable_write(&mut self, execute: bool);
    /// Issues the GATT `Connect` over LE.
    fn connect_gatt(&mut self, is_direct: bool);
    /// Issues the GATT `Disconnect`.
    fn disconnect_gatt(&mut self);
    /// Issues `DiscoverAllServices`.
    fn discover_all_services(&mut self);
    /// Issues `DiscoverServiceByUuid`.
    fn discover_service_by_uuid(&mut self, uuid: &str);
    /// Issues `ConfigureMTU`.
    fn configure_mtu(&mut self, mtu: i32);
    /// Issues the D-Bus read for one property. The caller delivers the reply
    /// to the matching `on_get_remote_*` method.
    fn request_remote_property(&mut self, property: RemoteProperty);
    /// Records the result of a forget, for ChromeOS metrics.
    fn record_forget_result(&mut self, success: bool);
    /// Records the result of a user-initiated disconnect, for ChromeOS metrics.
    fn record_user_initiated_disconnect_result(
        &mut self,
        success: bool,
        transport: BluetoothTransport,
    );
}

/// The state of one remote device under Floss.
pub struct BluetoothDeviceFloss {
    host: Box<dyn DeviceHost>,

    /// Address of this device. Changing it would need a new object.
    address: String,
    /// Name of this device. It is optional when the object is made.
    name: String,
    transport: BluetoothTransport,
    /// Class of device.
    cod: u32,
    appearance: u16,
    vpi: VendorProductInfo,
    address_type: AddressType,
    bond_state: BondState,
    /// Link-layer connection, from `SetIsConnected`.
    is_acl_connected: bool,
    /// Whether the services are resolved. See `is_gatt_services_discovery_complete`.
    svc_resolved: bool,
    property_reads_triggered: PropertiesState,
    property_reads_completed: PropertiesState,
    /// The UUID to search for after the GATT connection. `None` means full
    /// discovery. The UUID is kept in its canonical string form.
    search_uuid: Option<String>,
    /// The service UUIDs that Floss reported.
    uuids: BTreeSet<String>,
    /// The full connection state, including encryption, as a raw Floss value.
    connection_state: u32,
    connecting_state: ConnectingState,
    gatt_connecting_state: GattConnectingState,

    pending_callback_on_connect_profiles: Option<ConnectCallback>,
    pending_callback_on_init_props: Option<OnceClosure>,
    /// Properties still to be read. Each read counts down to zero.
    num_pending_properties: i32,
    /// Callbacks for a pending `SetConnectionLatency`.
    pending_set_connection_latency: Option<(OnceClosure, OnceClosure)>,
    /// Callbacks for a pending `ExecuteWrite` or `AbortWrite`.
    pending_execute_write: Option<(OnceClosure, ExecuteWriteErrorCallback)>,
    /// Whether writes are reliable.
    using_reliable_write: bool,
    /// The pairing in progress, if there is one.
    pairing: Option<Box<dyn FlossPairing>>,
}

impl BluetoothDeviceFloss {
    /// Creates the state for a device. The C++ constructor also adds this
    /// object as a GATT observer and enables service-specific discovery. The
    /// caller does both.
    pub fn new(host: Box<dyn DeviceHost>, device: FlossDeviceId) -> Self {
        Self {
            host,
            address: device.address,
            name: device.name,
            transport: BluetoothTransport::Classic,
            cod: 0,
            appearance: 0,
            vpi: VendorProductInfo::default(),
            address_type: AddressType::Unknown,
            bond_state: BondState::NotBonded,
            is_acl_connected: false,
            svc_resolved: false,
            property_reads_triggered: PropertiesState::NOT_READ,
            property_reads_completed: PropertiesState::NOT_READ,
            search_uuid: None,
            uuids: BTreeSet::new(),
            connection_state: 0,
            connecting_state: ConnectingState::Idle,
            gatt_connecting_state: GattConnectingState::GattConnectionInit,
            pending_callback_on_connect_profiles: None,
            pending_callback_on_init_props: None,
            num_pending_properties: 0,
            pending_set_connection_latency: None,
            pending_execute_write: None,
            using_reliable_write: false,
            pairing: None,
        }
    }

    /// `GetBluetoothClass()`.
    pub fn bluetooth_class(&self) -> u32 {
        self.cod
    }

    /// `UsingReliableWrite()`.
    pub fn using_reliable_write(&self) -> bool {
        self.using_reliable_write
    }

    /// `GetBondState()`.
    pub fn bond_state(&self) -> BondState {
        self.bond_state
    }

    /// `GetType()`.
    pub fn transport(&self) -> BluetoothTransport {
        self.transport
    }

    /// `GetAddress()`.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// `GetAddressType()`.
    pub fn address_type(&self) -> AddressType {
        self.address_type
    }

    /// `GetVendorIDSource()`.
    pub fn vendor_id_source(&self) -> VendorIdSource {
        VendorIdSource::from_u8(self.vpi.vendor_id_src)
    }

    /// `GetVendorID()`.
    pub fn vendor_id(&self) -> u16 {
        self.vpi.vendor_id
    }

    /// `GetProductID()`.
    pub fn product_id(&self) -> u16 {
        self.vpi.product_id
    }

    /// `GetDeviceID()`. Floss calls the version field the device ID.
    pub fn device_id(&self) -> u16 {
        self.vpi.version
    }

    /// `GetAppearance()`.
    pub fn appearance(&self) -> u16 {
        self.appearance
    }

    /// `GetName()`. An empty name gives `None`.
    pub fn name(&self) -> Option<&str> {
        if self.name.is_empty() {
            None
        } else {
            Some(&self.name)
        }
    }

    /// `GetUUIDs()`.
    pub fn uuids(&self) -> &BTreeSet<String> {
        &self.uuids
    }

    /// `AsFlossDeviceId()`.
    pub fn as_floss_device_id(&self) -> FlossDeviceId {
        FlossDeviceId {
            address: self.address.clone(),
            name: self.name.clone(),
        }
    }

    /// `SetName()`.
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_owned();
    }

    /// `IsBondedImpl()`, which `IsBonded()` also returns on ChromeOS.
    pub fn is_bonded(&self) -> bool {
        self.bond_state == BondState::Bonded
    }

    /// `IsPaired()`. Floss treats a device as paired when it is bonded, or
    /// when the connection state says so.
    pub fn is_paired(&self) -> bool {
        self.is_bonded() || self.host.is_connection_paired(self.connection_state)
    }

    /// `IsConnected()`: the link is up.
    pub fn is_connected(&self) -> bool {
        self.is_acl_connected
    }

    /// `IsGattConnected()`.
    pub fn is_gatt_connected(&self) -> bool {
        self.gatt_connecting_state == GattConnectingState::GattConnected
    }

    /// `IsConnectable()`. As in BlueZ, every device type is connectable except
    /// the human-interface types. The caller supplies the device type, which
    /// the base class computes from the class of device.
    pub fn is_connectable(&self, device_type: DeviceType) -> bool {
        !matches!(
            device_type,
            DeviceType::Peripheral
                | DeviceType::Joystick
                | DeviceType::Keyboard
                | DeviceType::Mouse
                | DeviceType::KeyboardMouseCombo
        )
    }

    /// `IsConnecting()`.
    pub fn is_connecting(&self) -> bool {
        self.connecting_state == ConnectingState::AclConnecting
            || self.connecting_state == ConnectingState::ProfilesConnecting
            || self.gatt_connecting_state == GattConnectingState::GattConnecting
    }

    /// `GetInquiryTxPower()`. Floss does not provide it, so this is always `None`.
    pub fn inquiry_tx_power(&self) -> Option<i8> {
        None
    }

    /// `ExpectingPinCode()`.
    pub fn expecting_pin_code(&self) -> bool {
        self.pairing_expectation() == PairingExpectation::PinCode
    }

    /// `ExpectingPasskey()`.
    pub fn expecting_passkey(&self) -> bool {
        self.pairing_expectation() == PairingExpectation::Passkey
    }

    /// `ExpectingConfirmation()`.
    pub fn expecting_confirmation(&self) -> bool {
        self.pairing_expectation() == PairingExpectation::Confirmation
    }

    fn pairing_expectation(&self) -> PairingExpectation {
        match &self.pairing {
            Some(pairing) => pairing.pairing_expectation(),
            None => PairingExpectation::None,
        }
    }

    /// `GetConnectionInfo()`. The RSSI and transmit power come from the base
    /// class's inquiry data, so the caller passes them in. A missing value is 0.
    /// Floss does not give the maximum transmit power, so it is 0.
    pub fn connection_info(
        &self,
        inquiry_rssi: Option<i32>,
        inquiry_tx_power: Option<i32>,
    ) -> ConnectionInfo {
        ConnectionInfo {
            rssi: inquiry_rssi.unwrap_or(0),
            transmit_power: inquiry_tx_power.unwrap_or(0),
            max_transmit_power: 0,
        }
    }

    /// `IsGattServicesDiscoveryComplete()`. The services count as resolved
    /// only if the connection used full discovery, or was upgraded to it.
    pub fn is_gatt_services_discovery_complete(&self) -> bool {
        self.svc_resolved && self.search_uuid.is_none()
    }

    /// `SetGattServicesDiscoveryComplete()`. The C++ method covers all
    /// services, not only GATT ones, because an open socket implies SDP is done.
    pub fn set_gatt_services_discovery_complete(&mut self, complete: bool) {
        if complete && !self.svc_resolved {
            self.svc_resolved = true;
            self.host.notify_gatt_services_discovered();
        } else if !complete {
            self.svc_resolved = false;
        }
    }

    /// `SetBondState()`: applies a new bond state. A bond state change can
    /// finish or start a connection.
    pub fn set_bond_state(&mut self, bond_state: BondState, error_code: Option<ConnectErrorCode>) {
        self.bond_state = bond_state;
        match self.bond_state {
            BondState::NotBonded => self.update_connecting_state(ConnectingState::Idle, error_code),
            BondState::BondingInProgress => {
                self.update_connecting_state(ConnectingState::AclConnecting, None)
            }
            BondState::Bonded => {
                if self.connecting_state == ConnectingState::AclConnecting {
                    self.connect_all_enabled_profiles();
                }
            }
        }
    }

    /// `SetIsConnected()`: applies the link-layer connection state.
    pub fn set_is_connected(&mut self, is_connected: bool) {
        self.is_acl_connected = is_connected;

        // The connection state moves to "connected only" when the link comes
        // up, and to "disconnected" when it goes down.
        if self.is_acl_connected && self.connection_state == CONNECTION_STATE_DISCONNECTED {
            self.connection_state = CONNECTION_STATE_CONNECTED_ONLY;
        } else if !self.is_acl_connected {
            self.connection_state = CONNECTION_STATE_DISCONNECTED;
        }

        if !is_connected {
            self.update_connecting_state(
                ConnectingState::Idle,
                Some(ConnectErrorCode::DeviceUnconnected),
            );
        } else if self.connecting_state == ConnectingState::ProfilesConnecting {
            self.update_connecting_state(ConnectingState::ProfilesConnected, None);
        }
    }

    /// `SetConnectionState()`: stores the full connection state.
    pub fn set_connection_state(&mut self, connection_state: u32) {
        self.connection_state = connection_state;
    }

    /// `ResetPairing()`.
    pub fn reset_pairing(&mut self) {
        self.pairing = None;
    }

    /// `BeginPairing()`. The caller builds the pairing object for the delegate.
    pub fn begin_pairing(&mut self, pairing: Box<dyn FlossPairing>) {
        self.pairing = Some(pairing);
    }

    /// `pairing()`: the pairing in progress, if there is one.
    pub fn pairing(&self) -> Option<&dyn FlossPairing> {
        self.pairing.as_deref()
    }

    /// `Connect()`. `Pair()` is the same call in the C++.
    ///
    /// `pairing` is `Some` when the caller has a pairing delegate. Without
    /// one, the connection goes straight to the profiles.
    pub fn connect(&mut self, pairing: Option<Box<dyn FlossPairing>>, callback: ConnectCallback) {
        self.connect_with_transport(pairing, callback, FlossTransport::Auto);
    }

    /// `ConnectClassic()`, which connects over BR/EDR only.
    pub fn connect_classic(
        &mut self,
        pairing: Option<Box<dyn FlossPairing>>,
        callback: ConnectCallback,
    ) {
        self.connect_with_transport(pairing, callback, FlossTransport::BrEdr);
    }

    /// `ConnectWithTransport()`.
    fn connect_with_transport(
        &mut self,
        pairing: Option<Box<dyn FlossPairing>>,
        callback: ConnectCallback,
        transport: FlossTransport,
    ) {
        if self.connecting_state == ConnectingState::AclConnecting
            || self.connecting_state == ConnectingState::ProfilesConnecting
            || self.pending_callback_on_connect_profiles.is_some()
        {
            callback(Some(ConnectErrorCode::InProgress));
            return;
        } else if self.connecting_state == ConnectingState::ProfilesConnected {
            callback(Some(ConnectErrorCode::AlreadyConnected));
            return;
        }

        // Floss's CreateBond can succeed at once, but BlueZ only calls back
        // after pairing and the profiles are connected. So the callback is
        // kept until then. An immediate failure is reported by on_create_bond.
        self.pending_callback_on_connect_profiles = Some(callback);

        if self.is_paired() {
            // No pairing is needed. Connect straight to the profiles.
            self.connect_all_enabled_profiles();
            return;
        }
        match pairing {
            // No delegate, so pairing cannot happen. Connect anyway.
            None => self.connect_all_enabled_profiles(),
            Some(pairing) => {
                self.pairing = Some(pairing);
                self.host.create_bond(transport);
            }
        }
    }

    /// `OnCreateBond` for a Floss API that replies with a boolean.
    pub fn on_create_bond_bool(&mut self, reply: DbusResult<bool>) {
        match reply {
            Ok(false) | Err(_) => self.trigger_connect_callback(Some(ConnectErrorCode::Failed)),
            Ok(true) => {}
        }
    }

    /// `OnCreateBond` for a Floss API that replies with a status.
    pub fn on_create_bond_status(&mut self, reply: DbusResult<BtifStatus>) {
        match reply {
            Err(_) => self.trigger_connect_callback(Some(ConnectErrorCode::Unknown)),
            Ok(status) if status != BtifStatus::Success => {
                let error = self.host.btif_status_to_connect_error_code(status);
                self.trigger_connect_callback(Some(error));
            }
            Ok(_) => {}
        }
    }

    /// `ConnectionIncomplete()`: the connection timer fired before the
    /// connection was complete.
    pub fn on_connection_incomplete(&mut self) {
        self.update_connecting_state(
            ConnectingState::Idle,
            Some(ConnectErrorCode::NonAuthTimeout),
        );
    }

    /// `SetPinCode()`. The PIN is sent as the bytes of the string.
    pub fn set_pin_code(&mut self, pincode: &str) {
        self.host.set_pin(pincode.as_bytes().to_vec());
    }

    /// `SetPasskey()`. Chrome OS has no use for this, so it does nothing.
    pub fn set_passkey(&mut self, _passkey: u32) {}

    /// `ConfirmPairing()`.
    pub fn confirm_pairing(&mut self) {
        self.host.set_pairing_confirmation(true);
    }

    /// `RejectPairing()`.
    pub fn reject_pairing(&mut self) {
        self.host.set_pairing_confirmation(false);
    }

    /// `CancelPairing()`.
    pub fn cancel_pairing(&mut self) {
        if let Some(pairing) = self.pairing.as_mut() {
            pairing.cancel();
        }
        self.host.cancel_bond_process();
    }

    /// `OnCancelBondProcess()`. The reply only affects the log, so this takes
    /// no reply. The pairing is reset once it is no longer active.
    pub fn on_cancel_bond_process(&mut self) {
        let inactive = self.pairing.as_ref().is_some_and(|p| !p.active());
        if inactive {
            self.reset_pairing();
        }
    }

    /// `Disconnect()`. The caller holds the callbacks, and passes the reply to
    /// [`BluetoothDeviceFloss::on_disconnect_all_enabled_profiles`].
    pub fn disconnect(&mut self) {
        self.host.disconnect_all_enabled_profiles();
    }

    /// `OnDisconnectAllEnabledProfiles()`. Records the result and returns
    /// whether it succeeded. The caller runs the callback on success and the
    /// error callback otherwise.
    pub fn on_disconnect_all_enabled_profiles(&mut self, reply: DbusResult<()>) -> bool {
        let success = reply.is_ok();
        let transport = self.transport;
        self.host
            .record_user_initiated_disconnect_result(success, transport);
        success
    }

    /// `Forget()`. The caller holds the callback, and passes the reply to
    /// [`BluetoothDeviceFloss::on_remove_bond`].
    pub fn forget(&mut self) {
        self.host.remove_bond();
    }

    /// `OnRemoveBond()`. Records the result. The caller runs its callback
    /// afterwards, whether or not the removal worked.
    pub fn on_remove_bond(&mut self, reply: DbusResult<bool>) {
        let success = matches!(reply, Ok(true));
        self.host.record_forget_result(success);
    }

    /// `SetConnectionLatency()`: computes the parameters that the caller sends
    /// with `UpdateConnectionParameters`. The caller holds the callbacks and
    /// passes the reply to [`BluetoothDeviceFloss::on_set_connection_latency`].
    pub fn set_connection_latency_parameters(
        &self,
        latency: ConnectionLatency,
    ) -> ConnectionParameters {
        connection_parameters(latency)
    }

    /// `OnSetConnectionLatency()`. A failed request runs the error callback at
    /// once. A successful one waits for [`BluetoothDeviceFloss::gatt_connection_updated`].
    /// A newer request replaces an older one, and the older one's error
    /// callback runs.
    pub fn on_set_connection_latency(
        &mut self,
        reply: DbusResult<()>,
        callback: OnceClosure,
        error_callback: OnceClosure,
    ) {
        if reply.is_err() {
            error_callback();
            return;
        }
        if let Some((_, pending_error_callback)) = self.pending_set_connection_latency.take() {
            pending_error_callback();
        }
        self.pending_set_connection_latency = Some((callback, error_callback));
    }

    /// `GattConnectionUpdated()`. This completes a pending
    /// `SetConnectionLatency`, by success or by error.
    pub fn gatt_connection_updated(&mut self, address: &str, success: bool) {
        if address != self.address {
            return;
        }
        if let Some((callback, error_callback)) = self.pending_set_connection_latency.take() {
            if success {
                callback();
            } else {
                error_callback();
            }
        }
    }

    /// `CreateGattConnectionImpl()`. Starts a GATT connection. The first
    /// connection is direct, and later ones to a bonded device are not.
    pub fn create_gatt_connection(&mut self, service_uuid: Option<String>) {
        let is_direct = self.gatt_connecting_state == GattConnectingState::GattConnectionInit
            || !self.is_bonded();

        self.update_gatt_connecting_state(GattConnectingState::GattConnecting);

        // The UUID is kept so that service discovery can run after connecting.
        self.search_uuid = service_uuid;

        self.host.connect_gatt(is_direct);
    }

    /// `OnConnectGatt()`. A failed connect leaves the GATT state disconnected.
    pub fn on_connect_gatt(&mut self, reply: DbusResult<()>) {
        if reply.is_err() {
            self.update_gatt_connecting_state(GattConnectingState::GattDisconnected);
        }
    }

    /// `UpgradeToFullDiscovery()`. Clears the search UUID and discovers all services.
    pub fn upgrade_to_full_discovery(&mut self) {
        if self.search_uuid.is_none() {
            // The C++ logs an error and stops here.
            return;
        }
        self.search_uuid = None;
        self.svc_resolved = false;
        self.host.discover_all_services();
    }

    /// `DisconnectGatt()`.
    pub fn disconnect_gatt(&mut self) {
        self.svc_resolved = false;
        self.host.disconnect_gatt();
    }

    /// `GattClientConnectionState()`. An event for another address is
    /// ignored. A connection asks for the MTU. A disconnect ends the connect
    /// call, and any failure in `status` is reported as an error.
    pub fn gatt_client_connection_state(
        &mut self,
        status: GattStatus,
        connected: bool,
        address: &str,
    ) {
        if address != self.address {
            return;
        }

        let error = if status != GattStatus::Success {
            Some(ConnectErrorCode::Unknown)
        } else {
            None
        };

        if connected {
            self.update_gatt_connecting_state(GattConnectingState::GattConnected);
            // The MTU is asked for only after a connection.
            self.host.configure_mtu(MAX_MTU_SIZE);
            return;
        }

        self.update_gatt_connecting_state(GattConnectingState::GattDisconnected);
        self.host.did_connect_gatt(error);
    }

    /// `GattSearchComplete()`, for the status and address checks and for the
    /// resolved flag. The caller builds the remote services for a `Resolved`
    /// outcome, then calls [`BluetoothDeviceFloss::gatt_services_replaced`].
    pub fn gatt_search_complete(&mut self, address: &str, success: bool) -> GattSearchOutcome {
        if address != self.address {
            return GattSearchOutcome::Ignored;
        }
        if !success {
            return GattSearchOutcome::Failed;
        }
        self.svc_resolved = true;
        GattSearchOutcome::Resolved
    }

    /// Finishes a `Resolved` search. This tells the adapter that the services
    /// were discovered.
    pub fn gatt_services_replaced(&mut self) {
        self.host.notify_gatt_services_discovered();
    }

    /// `GattConfigureMtu()`. Once the MTU is set, service discovery starts.
    /// Discovery runs even if setting the MTU failed.
    pub fn gatt_configure_mtu(&mut self, address: &str) {
        if address != self.address {
            return;
        }
        if let Some(uuid) = self.search_uuid.clone() {
            self.host.discover_service_by_uuid(&uuid);
        } else if !self.is_gatt_services_discovery_complete() {
            self.host.discover_all_services();
        }
        self.host.did_connect_gatt(None);
    }

    /// `GattServiceChanged()`. The services must be read again.
    pub fn gatt_service_changed(&mut self, address: &str) {
        if address != self.address {
            return;
        }
        self.host.notify_gatt_needs_discovery();
    }

    /// `BeginReliableWrite()`. A second call does nothing.
    pub fn begin_reliable_write(&mut self) {
        if !self.using_reliable_write {
            self.using_reliable_write = true;
            self.host.begin_reliable_write();
        }
    }

    /// The checks that `ExecuteWrite()` and `AbortWrite()` make before they
    /// call Floss. `execute` is true for `ExecuteWrite` and false for
    /// `AbortWrite`. On `Err`, the caller runs its error callback with the
    /// error. On `Ok`, the request has been sent. The caller holds its
    /// callbacks and passes the reply to
    /// [`BluetoothDeviceFloss::on_execute_write`].
    pub fn begin_execute_write(&mut self, execute: bool) -> Result<(), GattErrorCode> {
        // Only one pending execute at a time.
        if self.pending_execute_write.is_some() {
            return Err(GattErrorCode::InProgress);
        }
        if !self.using_reliable_write {
            return Err(GattErrorCode::Failed);
        }
        self.host.end_reliable_write(execute);
        Ok(())
    }

    /// `OnExecuteWrite()`. A failed reply runs the error callback with
    /// `Failed`. A successful one keeps the callbacks until
    /// [`BluetoothDeviceFloss::gatt_execute_write`] reports the write.
    pub fn on_execute_write(
        &mut self,
        reply: DbusResult<()>,
        callback: OnceClosure,
        error_callback: ExecuteWriteErrorCallback,
    ) {
        if reply.is_err() {
            error_callback(GattErrorCode::Failed);
            return;
        }
        self.pending_execute_write = Some((callback, error_callback));
    }

    /// `GattExecuteWrite()`. Completes the pending execute or abort. A status
    /// other than success becomes the error passed to the error callback.
    pub fn gatt_execute_write(&mut self, address: &str, status: GattStatus) {
        if address != self.address {
            return;
        }
        let Some((callback, error_callback)) = self.pending_execute_write.take() else {
            return;
        };
        if status != GattStatus::Success {
            error_callback(gatt_status_to_service_error(status));
        } else {
            callback();
        }
    }

    /// `FetchRemote*` for the property `property`. The method only asks the
    /// host. The reply goes to the matching `on_get_remote_*` method.
    pub fn fetch_remote_property(&mut self, property: RemoteProperty) {
        self.host.request_remote_property(property);
    }

    /// `OnGetRemoteType()`. Maps the Floss type to a transport. An unknown or
    /// BR/EDR type is classic. Returns true: the callback runs.
    pub fn on_get_remote_type(&mut self, reply: DbusResult<FlossDeviceType>) -> bool {
        if let Ok(device_type) = reply {
            self.transport = match device_type {
                FlossDeviceType::Ble => BluetoothTransport::Le,
                FlossDeviceType::Dual => BluetoothTransport::Dual,
                FlossDeviceType::Bredr | FlossDeviceType::Unknown => BluetoothTransport::Classic,
            };
        }
        true
    }

    /// `OnGetRemoteClass()`.
    pub fn on_get_remote_class(&mut self, reply: DbusResult<u32>) -> bool {
        if let Ok(cod) = reply {
            self.cod = cod;
        }
        true
    }

    /// `OnGetRemoteAppearance()`.
    pub fn on_get_remote_appearance(&mut self, reply: DbusResult<u16>) -> bool {
        if let Ok(appearance) = reply {
            self.appearance = appearance;
        }
        true
    }

    /// `OnGetRemoteUuids()`. The reply replaces the set of service UUIDs.
    pub fn on_get_remote_uuids(&mut self, reply: DbusResult<Vec<String>>) -> bool {
        if let Ok(uuids) = reply {
            self.uuids = uuids.into_iter().collect();
        }
        true
    }

    /// `OnGetRemoteVendorProductInfo()`. A vendor ID source above the
    /// maximum is replaced by unknown.
    pub fn on_get_remote_vendor_product_info(
        &mut self,
        reply: DbusResult<VendorProductInfo>,
    ) -> bool {
        if let Ok(vpi) = reply {
            self.vpi = vpi;
            if self.vpi.vendor_id_src > VendorIdSource::MAX_VALUE {
                self.vpi.vendor_id_src = VendorIdSource::Unknown as u8;
            }
        }
        true
    }

    /// `OnGetRemoteAddressType()`. Public and random ID types count as public
    /// and random. Anything else is unknown.
    pub fn on_get_remote_address_type(&mut self, reply: DbusResult<FlossAddressType>) -> bool {
        if let Ok(address_type) = reply {
            self.address_type = match address_type {
                FlossAddressType::Public | FlossAddressType::PublicId => AddressType::Public,
                FlossAddressType::Random | FlossAddressType::RandomId => AddressType::Random,
                _ => AddressType::Unknown,
            };
        }
        true
    }

    /// `OnGetRemoteBondState()`. An error returns false, so the caller does
    /// not run the callback. The C++ does the same. An unknown raw state is
    /// ignored, which the C++ does not do exactly. See the crate docs.
    pub fn on_get_remote_bond_state(&mut self, reply: DbusResult<u32>) -> bool {
        match reply {
            Err(_) => false,
            Ok(raw) => {
                if let Some(bond_state) = BondState::from_raw(raw) {
                    self.set_bond_state(bond_state, None);
                }
                true
            }
        }
    }

    /// `OnGetRemoteConnectionState()`. An error returns false, so the caller
    /// does not run the callback. A connection state of 1 or more means the
    /// link is up.
    pub fn on_get_remote_connection_state(&mut self, reply: DbusResult<u32>) -> bool {
        match reply {
            Err(_) => false,
            Ok(state) => {
                self.set_connection_state(state);
                if (state >= 1) != self.is_connected() {
                    self.set_is_connected(state >= 1);
                }
                true
            }
        }
    }

    /// `InitializeDeviceProperties()`. Starts reading all properties. A read
    /// already in progress is kept, and the new callback is dropped. The
    /// caller delivers each reply to its `on_get_remote_*` method, then calls
    /// [`BluetoothDeviceFloss::trigger_init_device_properties_callback`].
    pub fn initialize_device_properties(&mut self, state: PropertiesState, callback: OnceClosure) {
        if self.is_reading_properties() {
            return;
        }

        self.property_reads_triggered = state;
        self.pending_callback_on_init_props = Some(callback);
        // Add to this count when a property is added below, and call
        // trigger_init_device_properties_callback once for each reply.
        self.num_pending_properties += RemoteProperty::ALL.len() as i32;
        for property in RemoteProperty::ALL {
            self.host.request_remote_property(property);
        }
    }

    /// `TriggerInitDevicePropertiesCallback()`. Counts one property reply.
    /// When the last one arrives, the initialization callback runs.
    pub fn trigger_init_device_properties_callback(&mut self) {
        self.num_pending_properties -= 1;
        if self.num_pending_properties == 0 {
            if let Some(callback) = self.pending_callback_on_init_props.take() {
                self.property_reads_completed = self
                    .property_reads_completed
                    .union(self.property_reads_triggered);
                self.property_reads_triggered = PropertiesState::NOT_READ;
                callback();
            }
        }
    }

    /// `IsReadingProperties()`.
    pub fn is_reading_properties(&self) -> bool {
        self.property_reads_triggered != PropertiesState::NOT_READ
    }

    /// `HasReadProperties()`.
    pub fn has_read_properties(&self) -> bool {
        self.property_reads_completed != PropertiesState::NOT_READ
    }

    /// `GetPropertiesState()`: the sets of properties that have been read.
    pub fn properties_state(&self) -> PropertiesState {
        self.property_reads_completed
    }

    /// `OnConnectAllEnabledProfiles()` for a Floss API that replies with
    /// `void`. A failed reply ends the connect with an error. A successful one
    /// completes it only when the link is already up. Floss sends no event for
    /// that case.
    pub fn on_connect_all_enabled_profiles_void(&mut self, reply: DbusResult<()>) {
        if reply.is_err() {
            self.update_connecting_state(ConnectingState::Idle, Some(ConnectErrorCode::Unknown));
            return;
        }
        if self.is_acl_connected {
            self.update_connecting_state(ConnectingState::ProfilesConnected, None);
        }
    }

    /// `OnConnectAllEnabledProfiles()` for a Floss API that replies with a
    /// status. A failure or a non-success status ends the connect with an error.
    pub fn on_connect_all_enabled_profiles_status(&mut self, reply: DbusResult<BtifStatus>) {
        match reply {
            Err(_) => {
                self.update_connecting_state(
                    ConnectingState::Idle,
                    Some(ConnectErrorCode::Unknown),
                );
                return;
            }
            Ok(status) if status != BtifStatus::Success => {
                let error = self.host.btif_status_to_connect_error_code(status);
                self.update_connecting_state(ConnectingState::Idle, Some(error));
                return;
            }
            Ok(_) => {}
        }
        if self.is_acl_connected {
            self.update_connecting_state(ConnectingState::ProfilesConnected, None);
        }
    }

    /// `OnDeviceConnectionFailed()`. A timeout leaves the state alone, so the
    /// upper layers can retry. A later success or the connection timer will
    /// report the result.
    pub fn on_device_connection_failed(&mut self, status: BtifStatus) {
        if status == BtifStatus::Timeout {
            return;
        }
        let error = self.host.btif_status_to_connect_error_code(status);
        self.update_connecting_state(ConnectingState::Idle, Some(error));
    }

    /// `ConnectAllEnabledProfiles()`. The timer starts before the request.
    fn connect_all_enabled_profiles(&mut self) {
        self.update_connecting_state(ConnectingState::ProfilesConnecting, None);
        self.host.start_connection_timer(DEFAULT_CONNECT_TIMEOUT);
        self.host.connect_all_enabled_profiles();
    }

    /// `UpdateConnectingState()`. Leaving a connecting state with idle, or
    /// reaching profiles-connected from profiles-connecting, completes the
    /// pending connect callback.
    fn update_connecting_state(&mut self, state: ConnectingState, error: Option<ConnectErrorCode>) {
        if state == ConnectingState::Idle
            && (self.connecting_state == ConnectingState::AclConnecting
                || self.connecting_state == ConnectingState::ProfilesConnecting)
        {
            // Something failed while connecting.
            self.trigger_connect_callback(error);
        } else if state == ConnectingState::ProfilesConnected
            && self.connecting_state == ConnectingState::ProfilesConnecting
        {
            // The profiles connected.
            self.trigger_connect_callback(None);
        }

        if self.connecting_state != state {
            self.connecting_state = state;
            self.host.notify_device_changed();
        }
    }

    /// `UpdateGattConnectingState()`.
    fn update_gatt_connecting_state(&mut self, state: GattConnectingState) {
        if self.gatt_connecting_state != state {
            self.gatt_connecting_state = state;
            self.host.notify_device_changed();
        }
    }

    /// `TriggerConnectCallback()`. Stops the timer, runs the pending connect
    /// callback, and drops the pairing. The C++ clears the callback before it
    /// runs, so a callback that reaches back in does not run it twice. This
    /// port takes the callback out first, which gives the same result.
    fn trigger_connect_callback(&mut self, error_code: Option<ConnectErrorCode>) {
        self.host.stop_connection_timer();

        if let Some(callback) = self.pending_callback_on_connect_profiles.take() {
            callback(error_code);
        }

        self.pairing = None;
    }
}

#[cfg(test)]
mod tests;
