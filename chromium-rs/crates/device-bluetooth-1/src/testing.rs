// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test doubles for the platform, the filter, the device and the observer.
//!
//! Two filter doubles are used. `FakeFilter` models only what most adapter tests
//! need: a filter either places no restriction on the scan (`default`), or it
//! does. A merge is unrestricted when either side is unrestricted, and a session
//! without a filter is unrestricted.
//!
//! `ModelFilter` follows `device/bluetooth/bluetooth_discovery_filter.cc` for
//! RSSI, pathloss, transport and UUIDs. The merge tests use it, because they
//! check the merge rules themselves. It is test code only. The real filter is
//! not in this crate, and the device-name filters are not modelled.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;

use crate::adapter::{BluetoothAdapter, ServiceOptions};
use crate::advertisement::BluetoothAdvertisement;
use crate::devices::{AddressType, BatteryType};
use crate::discovery::SessionId;
use crate::filter::DiscoveryFilter;
use crate::gatt::LocalGattService;
use crate::gatt::{GattCharacteristic, GattDescriptor, GattService};
use crate::mojo_adapter::{AdvertisementDataBuilder, BluetoothSocketOps, MojoDevice};
use crate::platform::{
    AdapterDevice, BluetoothRole, DiscoverySessionOutcome,
    LowEnergyScanSessionHardwareOffloadingStatus, Observer, Platform,
};
use device_bluetooth_s1::bluetooth_low_energy_scan_session::{
    BluetoothLowEnergyScanSession, Delegate as LowEnergyScanSessionDelegate, ErrorCode,
};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::not_in_slice::BluetoothDevice as ScanDevice;
use device_bluetooth_s2::bluetooth_low_energy_scan_filter::BluetoothLowEnergyScanFilter;

/// A scan session that the fake platform starts. The session has no methods in
/// `device-bluetooth-s1`, so this is only a marker.
pub struct FakeLowEnergyScanSession;

impl BluetoothLowEnergyScanSession for FakeLowEnergyScanSession {}

/// What the fake platform saw in one `StartLowEnergyScanSession()` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LowEnergyScanStart {
    pub device_found_rssi_threshold: i16,
    /// Whether the delegate could still be upgraded from its weak pointer.
    pub delegate_alive: bool,
}

/// A scan delegate that counts the events it gets. It is not used for the
/// events yet, only to have a delegate for the session.
#[derive(Default)]
pub struct FakeLowEnergyDelegate {
    pub events: usize,
}

impl LowEnergyScanSessionDelegate for FakeLowEnergyDelegate {
    fn on_session_started(
        &mut self,
        _scan_session: &mut dyn BluetoothLowEnergyScanSession,
        _error_code: Option<ErrorCode>,
    ) {
        self.events += 1;
    }

    fn on_device_found(
        &mut self,
        _scan_session: &mut dyn BluetoothLowEnergyScanSession,
        _device: &mut dyn ScanDevice,
    ) {
        self.events += 1;
    }

    fn on_device_lost(
        &mut self,
        _scan_session: &mut dyn BluetoothLowEnergyScanSession,
        _device: &mut dyn ScanDevice,
    ) {
        self.events += 1;
    }

    fn on_session_invalidated(&mut self, _scan_session: &mut dyn BluetoothLowEnergyScanSession) {
        self.events += 1;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeFilter {
    pub default: bool,
    pub tag: u32,
}

impl FakeFilter {
    /// A filter that restricts the scan. Different tags are different filters.
    pub fn restricted(tag: u32) -> Self {
        Self {
            default: false,
            tag,
        }
    }
}

impl DiscoveryFilter for FakeFilter {
    fn new_default() -> Self {
        Self {
            default: true,
            tag: 0,
        }
    }

    fn new_dual_transport() -> Self {
        // The transport-only filter places no other restriction, so it is the
        // default filter.
        Self::new_default()
    }

    fn is_default(&self) -> bool {
        self.default
    }

    fn equals(&self, other: &Self) -> bool {
        self == other
    }

    fn copy_from(&mut self, other: &Self) {
        *self = other.clone();
    }

    fn merge(a: &Self, b: Option<&Self>) -> Self {
        match b {
            Some(b) if !a.default && !b.default => {
                Self::restricted(a.tag.wrapping_mul(31).wrapping_add(b.tag))
            }
            _ => Self::new_default(),
        }
    }
}

/// `BLUETOOTH_TRANSPORT_CLASSIC`.
pub const TRANSPORT_CLASSIC: u8 = 0x01;
/// `BLUETOOTH_TRANSPORT_LE`.
pub const TRANSPORT_LE: u8 = 0x02;
/// `BLUETOOTH_TRANSPORT_DUAL`, the two transports together.
pub const TRANSPORT_DUAL: u8 = TRANSPORT_CLASSIC | TRANSPORT_LE;

/// `BluetoothDiscoveryFilter`, as in `bluetooth_discovery_filter.cc`. A device
/// filter is a set of UUIDs, and the device filters are a set, as in C++. The
/// device-name part is not modelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFilter {
    rssi: Option<i16>,
    pathloss: Option<u16>,
    transport: u8,
    device_filters: BTreeSet<BTreeSet<String>>,
}

impl ModelFilter {
    /// `BluetoothDiscoveryFilter(transport)`.
    pub fn with_transport(transport: u8) -> Self {
        Self {
            rssi: None,
            pathloss: None,
            transport,
            device_filters: BTreeSet::new(),
        }
    }

    /// `SetRSSI()`.
    pub fn set_rssi(&mut self, rssi: i16) {
        self.rssi = Some(rssi);
    }

    /// `GetRSSI()`: `None` when no RSSI is set.
    pub fn rssi(&self) -> Option<i16> {
        self.rssi
    }

    /// `SetPathloss()`.
    pub fn set_pathloss(&mut self, pathloss: u16) {
        self.pathloss = Some(pathloss);
    }

    /// `GetPathloss()`: `None` when no pathloss is set.
    pub fn pathloss(&self) -> Option<u16> {
        self.pathloss
    }

    /// `GetTransport()`.
    pub fn transport(&self) -> u8 {
        self.transport
    }

    /// `AddDeviceFilter()` with one UUID in the device filter.
    pub fn add_device_filter_with_uuid(&mut self, uuid: &str) {
        self.device_filters
            .insert(BTreeSet::from([uuid.to_string()]));
    }

    /// `GetUUIDs()`: every UUID in every device filter.
    pub fn uuids(&self) -> BTreeSet<String> {
        self.device_filters.iter().flatten().cloned().collect()
    }
}

impl DiscoveryFilter for ModelFilter {
    fn new_default() -> Self {
        // `BluetoothDiscoveryFilter()` sets the transport to dual.
        Self::with_transport(TRANSPORT_DUAL)
    }

    fn new_dual_transport() -> Self {
        Self::with_transport(TRANSPORT_DUAL)
    }

    /// `IsDefault()`.
    fn is_default(&self) -> bool {
        !(self.rssi.is_some()
            || self.pathloss.is_some()
            || !self.device_filters.is_empty()
            || self.transport != TRANSPORT_DUAL)
    }

    /// `Equals()`: the same RSSI, pathloss, transport and device filters.
    fn equals(&self, other: &Self) -> bool {
        self == other
    }

    fn copy_from(&mut self, other: &Self) {
        *self = other.clone();
    }

    /// `BluetoothDiscoveryFilter::Merge(filter_a, filter_b)`. `filter_a` is never
    /// absent here, as in the adapter.
    fn merge(a: &Self, b: Option<&Self>) -> Self {
        let mut result = Self::new_dual_transport();
        let Some(b) = b else {
            return result;
        };
        if a.is_default() || b.is_default() {
            return result;
        }

        // Both filters have a transport, so the result has the bits of both.
        result.transport = a.transport | b.transport;

        // The device filters are merged only when both filters have some.
        if !a.device_filters.is_empty() && !b.device_filters.is_empty() {
            result.device_filters = a.device_filters.union(&b.device_filters).cloned().collect();
        }

        // RSSI and pathloss cannot be compared, so neither is kept in that case.
        if (a.rssi.is_some() && b.pathloss.is_some()) || (a.pathloss.is_some() && b.rssi.is_some())
        {
            return result;
        }

        if let (Some(x), Some(y)) = (a.rssi, b.rssi) {
            result.rssi = Some(x.min(y));
        } else if let (Some(x), Some(y)) = (a.pathloss, b.pathloss) {
            result.pathloss = Some(x.max(y));
        }
        result
    }
}

/// A call that a test makes at a set point of a platform call.
pub type Hook = Box<dyn FnOnce()>;

/// The answers of a `connect_device()` or `ConnectToServiceInsecurely()` script.
pub type SocketAnswers = VecDeque<Result<Rc<FakeSocket>, String>>;

/// The answers of a `connect_device()` script: the device, or the error message.
pub type DeviceAnswers = VecDeque<Result<Rc<FakeDevice>, String>>;

/// The socket of the doubles. It counts its disconnects.
#[derive(Debug, Default)]
pub struct FakeSocket {
    pub disconnects: Cell<u32>,
}

impl BluetoothSocketOps for FakeSocket {
    fn disconnect(&self, callback: Box<dyn FnOnce()>) {
        self.disconnects.set(self.disconnects.get() + 1);
        callback();
    }
}

/// The advertisement of the platform doubles. They register none.
pub struct FakeAdvertisement;

impl BluetoothAdvertisement for FakeAdvertisement {
    type ErrorCode = String;

    fn unregister(&self, on_success: Box<dyn FnOnce()>, _on_error: Box<dyn FnOnce(String)>) {
        on_success();
    }
}

/// The advertisement data of the platform doubles. It keeps what the Mojo adapter
/// set, so that a test can check it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FakeAdvertisementData {
    pub connectable: bool,
    pub service_uuids: Vec<String>,
    pub service_data: BTreeMap<String, Vec<u8>>,
    pub scan_response_data: BTreeMap<u8, Vec<u8>>,
}

impl AdvertisementDataBuilder for FakeAdvertisementData {
    fn new_for_type(connectable: bool) -> Self {
        Self {
            connectable,
            ..Self::default()
        }
    }

    fn set_service_uuids(&mut self, uuids: Vec<String>) {
        self.service_uuids = uuids;
    }

    fn set_service_data(&mut self, data: BTreeMap<String, Vec<u8>>) {
        self.service_data = data;
    }

    fn set_scan_response_data(&mut self, data: BTreeMap<u8, Vec<u8>>) {
        self.scan_response_data = data;
    }
}

/// The platform double for the merge tests. It counts the requests it has been
/// given, and `complete_next_model` completes them.
#[derive(Default)]
pub struct ModelPlatform {
    pub pending_requests: Rc<Cell<u32>>,
}

impl Platform for ModelPlatform {
    type Filter = ModelFilter;
    type Device = FakeDevice;
    type PairingDelegate = u32;
    type Socket = FakeSocket;
    type Advertisement = FakeAdvertisement;
    type AdvertisementData = FakeAdvertisementData;

    fn canonicalize_address(address: &str) -> String {
        FakePlatform::canonicalize_address(address)
    }

    fn is_present(&self) -> bool {
        true
    }

    fn is_powered(&self) -> bool {
        false
    }

    fn set_powered_impl(&mut self, _powered: bool) -> bool {
        false
    }

    fn start_scan_with_filter(&mut self, _filter: ModelFilter) {
        self.pending_requests.set(self.pending_requests.get() + 1);
    }

    fn update_filter(&mut self, _filter: ModelFilter) {
        self.pending_requests.set(self.pending_requests.get() + 1);
    }

    fn stop_scan(&mut self) {
        self.pending_requests.set(self.pending_requests.get() + 1);
    }

    fn remove_pairing_delegate_internal(&mut self, _delegate: u32) {}

    fn create_rfcomm_service(
        &mut self,
        _uuid: &str,
        _options: &ServiceOptions,
        _callback: Box<dyn FnOnce(Rc<FakeSocket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        error_callback("the fake platform creates no sockets");
    }

    fn create_l2cap_service(
        &mut self,
        _uuid: &str,
        _options: &ServiceOptions,
        _callback: Box<dyn FnOnce(Rc<FakeSocket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        error_callback("the fake platform creates no sockets");
    }

    fn register_advertisement(
        &mut self,
        _advertisement_data: FakeAdvertisementData,
        _callback: Box<dyn FnOnce(Rc<FakeAdvertisement>)>,
        error_callback: Box<dyn FnOnce(String)>,
    ) {
        error_callback(String::from(
            "the fake platform registers no advertisements",
        ));
    }

    fn set_advertising_interval(
        &mut self,
        _min: TimeDelta,
        _max: TimeDelta,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce(String)>,
    ) {
        callback();
    }

    fn reset_advertising(
        &mut self,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce(String)>,
    ) {
        callback();
    }

    fn connect_device(
        &mut self,
        _address: &str,
        _address_type: Option<AddressType>,
        _callback: Box<dyn FnOnce(&FakeDevice)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        error_callback("the fake platform connects to no devices");
    }

    // The model does not model the adapter's own settings. Each of these
    // answers as an adapter with no name, no address, no UUIDs and no GATT
    // service would, and completes requests at once.
    fn get_address(&self) -> String {
        String::new()
    }

    fn get_name(&self) -> String {
        String::new()
    }

    fn set_name(&mut self, _name: &str, callback: Box<dyn FnOnce()>, _error: Box<dyn FnOnce()>) {
        callback();
    }

    fn is_discoverable(&self) -> bool {
        false
    }

    fn set_discoverable(
        &mut self,
        _discoverable: bool,
        callback: Box<dyn FnOnce()>,
        _error: Box<dyn FnOnce()>,
    ) {
        callback();
    }

    fn get_discoverable_timeout(&self) -> TimeDelta {
        TimeDelta::ZERO
    }

    fn is_discovering(&self) -> bool {
        false
    }

    fn get_uuids(&self) -> Vec<String> {
        Vec::new()
    }

    fn set_service_allow_list(
        &mut self,
        _uuids: &[String],
        callback: Box<dyn FnOnce()>,
        _error: Box<dyn FnOnce()>,
    ) {
        callback();
    }

    fn set_simple_secure_pairing_enabled(
        &mut self,
        _enabled: bool,
        callback: Box<dyn FnOnce()>,
        _error: Box<dyn FnOnce()>,
    ) {
        callback();
    }

    fn get_supported_roles(&mut self) -> Vec<BluetoothRole> {
        Vec::new()
    }

    fn set_standard_chromeos_adapter_name(&mut self) {}

    fn get_gatt_service(&self, _identifier: &str) -> Option<Rc<dyn LocalGattService>> {
        None
    }

    fn get_low_energy_scan_session_hardware_offloading_status(
        &mut self,
    ) -> LowEnergyScanSessionHardwareOffloadingStatus {
        LowEnergyScanSessionHardwareOffloadingStatus::Undetermined
    }

    fn start_low_energy_scan_session(
        &mut self,
        _filter: Box<BluetoothLowEnergyScanFilter>,
        _delegate: Weak<RefCell<dyn LowEnergyScanSessionDelegate>>,
    ) -> Box<dyn BluetoothLowEnergyScanSession> {
        Box::new(FakeLowEnergyScanSession)
    }
}

/// An adapter over `ModelPlatform`.
pub struct ModelHarness {
    pub adapter: BluetoothAdapter<ModelPlatform>,
}

pub fn model_harness() -> ModelHarness {
    let clock = TestClock::default();
    let adapter = BluetoothAdapter::new(
        ModelPlatform::default(),
        Rc::new(clock) as Rc<dyn Clock>,
        TaskQueue::default(),
    );
    ModelHarness { adapter }
}

/// Completes one request that the `ModelPlatform` was given, as a success.
/// Returns `false` if no request is pending.
pub fn complete_next_model(adapter: &mut BluetoothAdapter<ModelPlatform>) -> bool {
    let pending = adapter.platform().pending_requests.get();
    if pending == 0 {
        return false;
    }
    adapter.platform().pending_requests.set(pending - 1);
    adapter.on_discovery_change_complete(false, DiscoverySessionOutcome::Success);
    true
}

/// One request the adapter made to the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Start(FakeFilter),
    Update(FakeFilter),
    Stop,
}

/// The platform double. The requests it receives are kept in `requests`, which
/// the test shares, so that the test can complete them in order.
#[derive(Default)]
pub struct FakePlatform {
    pub requests: Rc<RefCell<VecDeque<Request>>>,
    pub powered: bool,
    pub present: bool,
    /// The answer that `set_powered_impl` gives.
    pub set_powered_accepts: bool,
    pub set_powered_requests: Rc<RefCell<Vec<bool>>>,
    pub removed_delegates: Rc<RefCell<Vec<u32>>>,
    /// When set, the platform is not initialized until the test runs the
    /// callbacks in `pending_initialize`.
    pub not_initialized: bool,
    pub pending_initialize: PendingInitialize,
    pub address: String,
    pub name: String,
    pub discoverable: bool,
    pub discovering: bool,
    pub uuids: Vec<String>,
    pub discoverable_timeout: TimeDelta,
    pub simple_secure_pairing: bool,
    pub service_allow_list: Vec<String>,
    /// The scans that `start_low_energy_scan_session` was asked for.
    pub low_energy_scans: Rc<RefCell<Vec<LowEnergyScanStart>>>,
    /// Whether `register_advertisement` succeeds. The data of every call is kept
    /// in `advertisement_registrations`, also when the registration fails.
    pub advertisement_accepts: bool,
    pub advertisement_registrations: Rc<RefCell<Vec<FakeAdvertisementData>>>,
    /// The roles that `get_supported_roles` gives. When unset, the roles are
    /// central and peripheral.
    pub supported_roles: Option<Vec<BluetoothRole>>,
    /// The local GATT services that `create_local_gatt_service` has made. When
    /// unset, the platform has no GATT server and creates no service, as the
    /// base class does.
    pub local_gatt_services: Option<LocalGattServices>,
    /// The answers of `connect_device()`, one per call: the device, or the error
    /// message. The test keeps its own `Rc` to a device that it gives.
    pub connect_device_answers: Rc<RefCell<DeviceAnswers>>,
    /// The addresses that `connect_device()` was called with.
    pub connect_device_requests: Rc<RefCell<Vec<String>>>,
    /// The answers of `create_rfcomm_service()`, one per call: the socket, or the
    /// error message.
    pub rfcomm_answers: Rc<RefCell<SocketAnswers>>,
    /// The UUIDs and options that `create_rfcomm_service()` was called with.
    pub rfcomm_requests: Rc<RefCell<Vec<(String, ServiceOptions)>>>,
    /// Runs once at the start of the next `connect_device()`, before its answer,
    /// as a mock device that changes during the call would.
    pub connect_device_hook: Rc<RefCell<Option<Hook>>>,
}

/// The local GATT services that a [`FakePlatform`] has made, in creation order.
pub type LocalGattServices = Rc<RefCell<Vec<Rc<FakeLocalGattService>>>>;

impl Platform for FakePlatform {
    type Filter = FakeFilter;
    type Device = FakeDevice;
    type PairingDelegate = u32;
    type Socket = FakeSocket;
    type Advertisement = FakeAdvertisement;
    type AdvertisementData = FakeAdvertisementData;

    /// Accepts `AA:BB:CC:DD:EE:FF` in any letter case, and returns it in upper
    /// case. Anything else is empty.
    fn canonicalize_address(address: &str) -> String {
        let parts: Vec<&str> = address.split(':').collect();
        let valid = parts.len() == 6
            && parts
                .iter()
                .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()));
        if valid {
            address.to_ascii_uppercase()
        } else {
            String::new()
        }
    }

    fn is_present(&self) -> bool {
        self.present
    }

    fn is_powered(&self) -> bool {
        self.powered
    }

    fn set_powered_impl(&mut self, powered: bool) -> bool {
        self.set_powered_requests.borrow_mut().push(powered);
        self.set_powered_accepts
    }

    fn start_scan_with_filter(&mut self, filter: FakeFilter) {
        self.requests.borrow_mut().push_back(Request::Start(filter));
    }

    fn update_filter(&mut self, filter: FakeFilter) {
        self.requests
            .borrow_mut()
            .push_back(Request::Update(filter));
    }

    fn stop_scan(&mut self) {
        self.requests.borrow_mut().push_back(Request::Stop);
    }

    fn remove_pairing_delegate_internal(&mut self, delegate: u32) {
        self.removed_delegates.borrow_mut().push(delegate);
    }

    fn create_rfcomm_service(
        &mut self,
        uuid: &str,
        options: &ServiceOptions,
        callback: Box<dyn FnOnce(Rc<FakeSocket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        self.rfcomm_requests
            .borrow_mut()
            .push((uuid.to_string(), options.clone()));
        let answer = self.rfcomm_answers.borrow_mut().pop_front();
        match answer {
            Some(Ok(socket)) => callback(socket),
            Some(Err(message)) => error_callback(&message),
            None => error_callback("the fake platform creates no sockets"),
        }
    }

    fn create_l2cap_service(
        &mut self,
        _uuid: &str,
        _options: &ServiceOptions,
        _callback: Box<dyn FnOnce(Rc<FakeSocket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        error_callback("the fake platform creates no sockets");
    }

    fn register_advertisement(
        &mut self,
        advertisement_data: FakeAdvertisementData,
        callback: Box<dyn FnOnce(Rc<FakeAdvertisement>)>,
        error_callback: Box<dyn FnOnce(String)>,
    ) {
        // The data is recorded before the outcome is known, as the C++ mock does
        // with `last_advertisement_data_`.
        self.advertisement_registrations
            .borrow_mut()
            .push(advertisement_data);
        if self.advertisement_accepts {
            callback(Rc::new(FakeAdvertisement));
        } else {
            error_callback(String::from(
                "the fake platform registers no advertisements",
            ));
        }
    }

    fn set_advertising_interval(
        &mut self,
        _min: TimeDelta,
        _max: TimeDelta,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce(String)>,
    ) {
        callback();
    }

    fn reset_advertising(
        &mut self,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce(String)>,
    ) {
        callback();
    }

    fn connect_device(
        &mut self,
        address: &str,
        _address_type: Option<AddressType>,
        callback: Box<dyn FnOnce(&FakeDevice)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        self.connect_device_requests
            .borrow_mut()
            .push(address.to_string());
        let hook = self.connect_device_hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        let answer = self.connect_device_answers.borrow_mut().pop_front();
        match answer {
            Some(Ok(device)) => callback(&device),
            Some(Err(message)) => error_callback(&message),
            None => error_callback("the fake platform connects to no devices"),
        }
    }

    fn get_address(&self) -> String {
        self.address.clone()
    }

    fn get_name(&self) -> String {
        self.name.clone()
    }

    fn set_name(
        &mut self,
        name: &str,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce()>,
    ) {
        self.name = name.to_string();
        callback();
    }

    fn is_discoverable(&self) -> bool {
        self.discoverable
    }

    fn set_discoverable(
        &mut self,
        discoverable: bool,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce()>,
    ) {
        self.discoverable = discoverable;
        callback();
    }

    fn get_discoverable_timeout(&self) -> TimeDelta {
        self.discoverable_timeout
    }

    fn is_discovering(&self) -> bool {
        self.discovering
    }

    fn get_uuids(&self) -> Vec<String> {
        self.uuids.clone()
    }

    fn set_service_allow_list(
        &mut self,
        uuids: &[String],
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce()>,
    ) {
        self.service_allow_list = uuids.to_vec();
        callback();
    }

    fn set_simple_secure_pairing_enabled(
        &mut self,
        enabled: bool,
        callback: Box<dyn FnOnce()>,
        _error_callback: Box<dyn FnOnce()>,
    ) {
        self.simple_secure_pairing = enabled;
        callback();
    }

    fn get_supported_roles(&mut self) -> Vec<BluetoothRole> {
        self.supported_roles
            .clone()
            .unwrap_or_else(|| vec![BluetoothRole::Central, BluetoothRole::Peripheral])
    }

    fn set_standard_chromeos_adapter_name(&mut self) {}

    fn get_gatt_service(&self, identifier: &str) -> Option<Rc<dyn LocalGattService>> {
        // The service is found by its identifier, which is its UUID. A deleted
        // service is no longer found, as `GetGattService()` gives nullptr then.
        let services = self.local_gatt_services.as_ref()?;
        let services = services.borrow();
        services
            .iter()
            .find(|service| service.identifier() == identifier && !service.is_deleted())
            .map(|service| service.clone() as Rc<dyn LocalGattService>)
    }

    fn get_low_energy_scan_session_hardware_offloading_status(
        &mut self,
    ) -> LowEnergyScanSessionHardwareOffloadingStatus {
        LowEnergyScanSessionHardwareOffloadingStatus::Undetermined
    }

    fn start_low_energy_scan_session(
        &mut self,
        filter: Box<BluetoothLowEnergyScanFilter>,
        delegate: Weak<RefCell<dyn LowEnergyScanSessionDelegate>>,
    ) -> Box<dyn BluetoothLowEnergyScanSession> {
        self.low_energy_scans.borrow_mut().push(LowEnergyScanStart {
            device_found_rssi_threshold: filter.device_found_rssi_threshold(),
            delegate_alive: delegate.upgrade().is_some(),
        });
        Box::new(FakeLowEnergyScanSession)
    }

    fn create_local_gatt_service(
        &self,
        uuid: &str,
        is_primary: bool,
    ) -> Option<Rc<dyn LocalGattService>> {
        let services = self.local_gatt_services.as_ref()?;
        let mut services = services.borrow_mut();
        let service = Rc::new(FakeLocalGattService {
            id: services.len(),
            uuid: uuid.to_string(),
            primary: is_primary,
            registered: Cell::new(false),
            deleted: Cell::new(false),
        });
        services.push(service.clone());
        Some(service)
    }

    fn is_initialized(&self) -> bool {
        !self.not_initialized
    }

    fn initialize(&mut self, callback: Box<dyn FnOnce()>) {
        if self.not_initialized {
            self.pending_initialize.borrow_mut().push(callback);
        } else {
            callback();
        }
    }
}

/// The initialization callbacks that a `FakePlatform` holds.
pub type PendingInitialize = Rc<RefCell<Vec<Box<dyn FnOnce()>>>>;

/// `FakeGattService`: a service that belongs to `device`.
#[derive(Clone, Debug)]
pub struct FakeGattService {
    pub device: FakeDevice,
}

impl GattService<FakeDevice> for FakeGattService {
    fn device(&self) -> &FakeDevice {
        &self.device
    }
}

/// `FakeGattCharacteristic`: a characteristic of `service`.
#[derive(Clone, Debug)]
pub struct FakeGattCharacteristic {
    pub service: FakeGattService,
}

impl GattCharacteristic<FakeDevice> for FakeGattCharacteristic {
    fn service(&self) -> &dyn GattService<FakeDevice> {
        &self.service
    }
}

/// `FakeGattDescriptor`: a descriptor of `characteristic`.
#[derive(Clone, Debug)]
pub struct FakeGattDescriptor {
    pub characteristic: FakeGattCharacteristic,
}

impl GattDescriptor<FakeDevice> for FakeGattDescriptor {
    fn characteristic(&self) -> &dyn GattCharacteristic<FakeDevice> {
        &self.characteristic
    }
}

/// A local GATT service of the fake platform. Its registration state is kept
/// in the service, so the list of a [`FakePlatform`] and the handle that the
/// adapter returns see the same state. The platform's registry is the set of
/// registered services in the list.
pub struct FakeLocalGattService {
    /// The position of the service in the list of its platform.
    pub id: usize,
    pub uuid: String,
    pub primary: bool,
    registered: Cell<bool>,
    deleted: Cell<bool>,
}

impl FakeLocalGattService {
    /// Whether `Register` has succeeded and the service is not deleted.
    pub fn is_registered(&self) -> bool {
        self.registered.get()
    }

    /// Whether `Delete` has been called on the service.
    pub fn is_deleted(&self) -> bool {
        self.deleted.get()
    }
}

impl LocalGattService for FakeLocalGattService {
    fn uuid(&self) -> String {
        self.uuid.clone()
    }

    fn is_primary(&self) -> bool {
        self.primary
    }

    fn register(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>) {
        // A service that is already registered, or deleted, cannot register.
        if self.registered.get() || self.deleted.get() {
            error_callback();
            return;
        }
        self.registered.set(true);
        callback();
    }

    fn unregister(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>) {
        if !self.registered.get() || self.deleted.get() {
            error_callback();
            return;
        }
        self.registered.set(false);
        callback();
    }

    fn delete(&self) {
        self.registered.set(false);
        self.deleted.set(true);
    }
}

/// The ids of the services in `services` that are registered.
pub fn registered_gatt_service_ids(services: &LocalGattServices) -> BTreeSet<usize> {
    services
        .borrow()
        .iter()
        .filter(|service| service.is_registered())
        .map(|service| service.id)
        .collect()
}

/// A device double. Its service calls follow scripts that a test sets: the
/// answers of `IsGattServicesDiscoveryComplete()` and of
/// `ConnectToServiceInsecurely()`. The calls that are not scripted give the
/// defaults of a gmock `NiceMock`: `false` for the first, and no callback for the
/// second.
#[derive(Clone, Debug)]
pub struct FakeDevice {
    pub address: String,
    pub paired: bool,
    pub connected: bool,
    pub gatt_connected: bool,
    pub last_update: Time,
    /// `GetInquiryRSSI()`.
    pub rssi: Cell<Option<i16>>,
    /// The answers of `IsGattServicesDiscoveryComplete()`, one per call.
    pub discovery_answers: RefCell<VecDeque<bool>>,
    /// The answer of `IsGattServicesDiscoveryComplete()` once the answers run out.
    pub discovery_default: Cell<bool>,
    /// The answers of `ConnectToServiceInsecurely()`, one per call: a socket, or
    /// the error message.
    pub connect_answers: RefCell<SocketAnswers>,
    /// The canonical UUIDs that `ConnectToServiceInsecurely()` was called with.
    pub connect_requests: RefCell<Vec<String>>,
}

impl FakeDevice {
    pub fn new(address: &str, last_update: Time) -> Self {
        Self {
            address: address.to_string(),
            paired: false,
            connected: false,
            gatt_connected: false,
            last_update,
            rssi: Cell::new(None),
            discovery_answers: RefCell::new(VecDeque::new()),
            discovery_default: Cell::new(false),
            connect_answers: RefCell::new(VecDeque::new()),
            connect_requests: RefCell::new(Vec::new()),
        }
    }
}

impl MojoDevice for FakeDevice {
    fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            name: None,
            name_for_display: self.address.clone(),
            address: self.address.clone(),
            is_gatt_connected: self.gatt_connected,
            ..DeviceInfo::default()
        }
    }

    fn inquiry_rssi(&self) -> Option<i16> {
        self.rssi.get()
    }

    fn is_gatt_services_discovery_complete(&self) -> bool {
        let answer = self.discovery_answers.borrow_mut().pop_front();
        answer.unwrap_or_else(|| self.discovery_default.get())
    }

    fn connect_to_service_insecurely(
        &self,
        service_uuid: &BluetoothUuid,
        on_socket: Box<dyn FnOnce(Rc<dyn BluetoothSocketOps>)>,
        on_error: Box<dyn FnOnce(String)>,
    ) {
        self.connect_requests
            .borrow_mut()
            .push(service_uuid.canonical_value().to_string());
        let answer = self.connect_answers.borrow_mut().pop_front();
        match answer {
            Some(Ok(socket)) => {
                let socket: Rc<dyn BluetoothSocketOps> = socket;
                on_socket(socket);
            }
            Some(Err(message)) => on_error(message),
            None => {}
        }
    }
}

impl AdapterDevice for FakeDevice {
    fn address(&self) -> &str {
        &self.address
    }
    fn is_paired(&self) -> bool {
        self.paired
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    fn is_gatt_connected(&self) -> bool {
        self.gatt_connected
    }
    fn last_update_time(&self) -> Time {
        self.last_update
    }
}

/// Records every notification it gets, as text.
#[derive(Default)]
pub struct FakeObserver {
    pub events: RefCell<Vec<String>>,
    pub discovery_completed: Cell<u32>,
}

impl Observer<FakeDevice> for FakeObserver {
    fn adapter_present_changed(&self, present: bool) {
        self.events.borrow_mut().push(format!("present:{present}"));
    }
    fn adapter_powered_changed(&self, powered: bool) {
        self.events.borrow_mut().push(format!("powered:{powered}"));
    }
    fn device_changed(&self, device: &FakeDevice) {
        self.events
            .borrow_mut()
            .push(format!("changed:{}", device.address));
    }
    fn device_removed(&self, device: &FakeDevice) {
        self.events
            .borrow_mut()
            .push(format!("removed:{}", device.address));
    }
    fn discovery_change_completed_for_testing(&self) {
        self.discovery_completed
            .set(self.discovery_completed.get() + 1);
    }
    fn device_paired_changed(&self, device: &FakeDevice, new_paired_status: bool) {
        self.events
            .borrow_mut()
            .push(format!("paired:{}:{new_paired_status}", device.address));
    }
    fn device_connected_state_changed(&self, device: &FakeDevice, is_now_connected: bool) {
        self.events
            .borrow_mut()
            .push(format!("connected:{}:{is_now_connected}", device.address));
    }
    fn device_battery_changed(&self, device: &FakeDevice, battery_type: BatteryType) {
        self.events
            .borrow_mut()
            .push(format!("battery:{}:{battery_type:?}", device.address));
    }
    fn device_mtu_changed(&self, device: &FakeDevice, mtu: u16) {
        self.events
            .borrow_mut()
            .push(format!("mtu:{}:{mtu}", device.address));
    }
    fn gatt_services_discovered(&self, device: &FakeDevice) {
        self.events
            .borrow_mut()
            .push(format!("services_discovered:{}", device.address));
    }
    fn gatt_service_added(&self, device: &FakeDevice, _service: &dyn GattService<FakeDevice>) {
        self.events
            .borrow_mut()
            .push(format!("service_added:{}", device.address));
    }
    fn gatt_characteristic_value_changed(
        &self,
        characteristic: &dyn GattCharacteristic<FakeDevice>,
        value: &[u8],
    ) {
        self.events.borrow_mut().push(format!(
            "characteristic_value:{}:{value:?}",
            characteristic.service().device().address
        ));
    }
    fn gatt_descriptor_value_changed(
        &self,
        descriptor: &dyn GattDescriptor<FakeDevice>,
        value: &[u8],
    ) {
        self.events.borrow_mut().push(format!(
            "descriptor_value:{}:{value:?}",
            descriptor.characteristic().service().device().address
        ));
    }
}

pub struct Harness {
    pub adapter: BluetoothAdapter<FakePlatform>,
    pub clock: TestClock,
    pub ui: TaskQueue,
}

/// An adapter over the fake platform, with a clock and task queue that the test
/// controls.
pub fn harness() -> Harness {
    let clock = TestClock::default();
    let ui = TaskQueue::default();
    let adapter = BluetoothAdapter::new(
        FakePlatform {
            present: true,
            set_powered_accepts: true,
            ..FakePlatform::default()
        },
        Rc::new(clock.clone()) as Rc<dyn Clock>,
        ui.clone(),
    );
    Harness { adapter, clock, ui }
}

/// Completes the request that the platform has been given, as a success. Returns
/// the request, or `None` if the platform has none.
pub fn complete_next(adapter: &mut BluetoothAdapter<FakePlatform>) -> Option<Request> {
    let request = adapter.platform().requests.borrow_mut().pop_front();
    if request.is_some() {
        adapter.on_discovery_change_complete(false, DiscoverySessionOutcome::Success);
    }
    request
}

/// Completes the next request as a failure.
pub fn fail_next(adapter: &mut BluetoothAdapter<FakePlatform>) -> Option<Request> {
    let request = adapter.platform().requests.borrow_mut().pop_front();
    if request.is_some() {
        adapter.on_discovery_change_complete(true, DiscoverySessionOutcome::Failed);
    }
    request
}

/// A callback that records how many times it ran.
pub fn counter() -> (Rc<Cell<u32>>, Box<dyn FnOnce()>) {
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    (count, Box::new(move || c.set(c.get() + 1)))
}

/// A session callback that stores the session it gets.
/// The sessions that a `session_sink` has received.
pub type SessionLog = Rc<RefCell<Vec<SessionId>>>;

/// A session callback that records the session in a `SessionLog`.
pub fn session_sink() -> (SessionLog, Box<dyn FnOnce(SessionId)>) {
    let sessions: SessionLog = Rc::new(RefCell::new(Vec::new()));
    let s = sessions.clone();
    (sessions, Box::new(move |id| s.borrow_mut().push(id)))
}
