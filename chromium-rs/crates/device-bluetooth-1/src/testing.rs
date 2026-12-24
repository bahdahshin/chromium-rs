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
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, Time};

use crate::adapter::BluetoothAdapter;
use crate::discovery::SessionId;
use crate::filter::DiscoveryFilter;
use crate::platform::{AdapterDevice, DiscoverySessionOutcome, Observer, Platform};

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
}

impl Platform for FakePlatform {
    type Filter = FakeFilter;
    type Device = FakeDevice;
    type PairingDelegate = u32;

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
}

#[derive(Clone, Debug)]
pub struct FakeDevice {
    pub address: String,
    pub paired: bool,
    pub connected: bool,
    pub gatt_connected: bool,
    pub last_update: Time,
}

impl FakeDevice {
    pub fn new(address: &str, last_update: Time) -> Self {
        Self {
            address: address.to_string(),
            paired: false,
            connected: false,
            gatt_connected: false,
            last_update,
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
