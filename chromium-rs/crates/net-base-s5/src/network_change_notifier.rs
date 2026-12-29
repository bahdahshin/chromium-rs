// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_change_notifier.h` and
//! `net/base/network_change_notifier.cc`.
//!
//! The C++ class has one process-wide instance and a set of observer lists. Here
//! the instance is a [`NetworkChangeNotifier`] behind an `Rc`, and the
//! platform-specific virtual methods are the [`NetworkChangeNotifierBackend`]
//! trait. A platform subclass of the C++ class is a backend in Rust. The
//! observer lists and the instance are per thread, since the port runs on one
//! thread. Observers are notified at once, not on their own task runners.
//!
//! The classes that are used from other files are traits or are supplied by the
//! caller:
//!
//! - [`SystemDnsConfigChangeNotifier`], from `net/dns`. Its observers are
//!   [`SystemDnsConfigChangeObserver`]. The `DnsConfig` argument of the C++
//!   observer is left out, since the only observer here ignores it.
//! - [`NetworkChangeNotifierFactory`], from
//!   `net/base/network_change_notifier_factory.h`, which is in no slice.
//! - The platform default notifiers of [`NetworkChangeNotifier::create_if_needed`]
//!   and [`NetworkChangeNotifier::create_mock_if_needed`] are supplied by the
//!   caller.
//! - The timers of the calculator run on a [`TaskQueue`] that the caller passes
//!   to [`NetworkChangeNotifier::new`].
//!
//! Tracing and the `NOTREACHED` cases of the enum conversions are left out. A
//! Rust enum has no values outside its variants, so the checks against the range
//! are not needed.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::{Mutex, MutexGuard};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_base_s2::address_map_linux::AddressMapOwnerLinux;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};

use crate::network_interfaces::{
    HostAddressSelectionPolicy, NetworkInterface, NetworkInterfaceSource,
};

/// The kind of connection. The values are the same as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ConnectionType {
    /// A connection exists, but its type is unknown.
    Unknown = 0,
    Ethernet = 1,
    Wifi = 2,
    Cellular2G = 3,
    Cellular3G = 4,
    Cellular4G = 5,
    /// No connection.
    None = 6,
    Bluetooth = 7,
    Cellular5G = 8,
}

impl ConnectionType {
    /// The last value, `CONNECTION_LAST`.
    pub const LAST: ConnectionType = ConnectionType::Cellular5G;
}

/// The subtype of a connection, which says more about its speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ConnectionSubtype {
    Unknown = 0,
    None,
    Other,
    Gsm,
    Iden,
    Cdma,
    OneXRtt,
    Gprs,
    Edge,
    Umts,
    EvdoRev0,
    EvdoRevA,
    Hspa,
    EvdoRevB,
    Hsdpa,
    Hsupa,
    Ehrpd,
    Hspap,
    Lte,
    LteAdvanced,
    Bluetooth12,
    Bluetooth21,
    Bluetooth30,
    Bluetooth40,
    Ethernet,
    FastEthernet,
    GigabitEthernet,
    TenGigabitEthernet,
    WifiB,
    WifiG,
    WifiN,
    WifiAc,
    WifiAd,
}

impl ConnectionSubtype {
    /// The last value, `SUBTYPE_LAST`.
    pub const LAST: ConnectionSubtype = ConnectionSubtype::WifiAd;
}

/// The cost of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ConnectionCost {
    Unknown = 0,
    Unmetered = 1,
    Metered = 2,
}

impl ConnectionCost {
    /// The last value, `CONNECTION_COST_LAST`, plus one: the number of values.
    pub const COUNT: i64 = 3;
}

/// How an IP address changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum IPAddressChangeType {
    None = 0,
    Normal = 1,
    Ipv6Tempaddr = 2,
}

/// The kind of a change to one network, for [`NetworkObserver`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkChangeType {
    Connected,
    Disconnected,
    SoonToDisconnect,
    MadeDefault,
}

/// The networks of [`NetworkChangeNotifier::get_connected_networks`].
pub type NetworkList = Vec<NetworkHandle>;

/// Observes changes to the IP addresses of the host.
pub trait IPAddressObserver {
    fn on_ip_address_changed(&self, change_type: IPAddressChangeType);
}

/// Observes changes to the connection type.
pub trait ConnectionTypeObserver {
    fn on_connection_type_changed(&self, connection_type: ConnectionType);
}

/// Observes changes to the DNS configuration.
pub trait DNSObserver {
    fn on_dns_changed(&self);
}

/// Observes changes to the network, which may be a change of the connection
/// type.
pub trait NetworkChangeObserver {
    fn on_network_changed(&self, connection_type: ConnectionType);
}

/// Observes changes that should be acted on at once.
pub trait LowLatencyNetworkChangeObserver {
    fn on_low_latency_network_changed(&self);
}

/// Observes changes to the maximum bandwidth of the connection.
pub trait MaxBandwidthObserver {
    fn on_max_bandwidth_changed(&self, max_bandwidth_mbps: f64, connection_type: ConnectionType);
}

/// Observes changes to the cost of the connection.
pub trait ConnectionCostObserver {
    fn on_connection_cost_changed(&self, cost: ConnectionCost);
}

/// Observes changes to individual networks, if network handles are supported.
pub trait NetworkObserver {
    fn on_network_connected(&self, network: NetworkHandle);
    fn on_network_disconnected(&self, network: NetworkHandle);
    fn on_network_soon_to_disconnect(&self, network: NetworkHandle);
    fn on_network_made_default(&self, network: NetworkHandle);
}

/// Observes when there is an active default network.
pub trait DefaultNetworkActiveObserver {
    fn on_default_network_active(&self);
}

/// Observes changes to the system DNS configuration. The C++ observer also
/// gets the new `DnsConfig`, which is left out here.
pub trait SystemDnsConfigChangeObserver {
    fn on_system_dns_config_changed(&self);
}

/// The notifier of changes to the system DNS configuration, from `net/dns`.
pub trait SystemDnsConfigChangeNotifier {
    /// Adds `observer`, which is called on each change.
    fn add_observer(&self, observer: &Rc<dyn SystemDnsConfigChangeObserver>);

    /// Removes `observer`.
    fn remove_observer(&self, observer: &Rc<dyn SystemDnsConfigChangeObserver>);
}

/// Makes the [`NetworkChangeNotifier`] of a process. This is the
/// `net/base/network_change_notifier_factory.h` interface, which is defined here
/// since no slice has it.
pub trait NetworkChangeNotifierFactory {
    /// Makes a notifier that starts with the given connection type and subtype.
    fn create_instance_with_initial_types(
        &self,
        initial_type: ConnectionType,
        initial_subtype: ConnectionSubtype,
    ) -> Rc<NetworkChangeNotifier>;
}

/// The parameters of the calculator, which delays the change notifications.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkChangeCalculatorParams {
    pub ip_address_offline_delay: TimeDelta,
    pub ip_address_online_delay: TimeDelta,
    pub connection_type_offline_delay: TimeDelta,
    pub connection_type_online_delay: TimeDelta,
}

/// The virtual methods of [`NetworkChangeNotifier`]. A platform implements
/// [`Self::current_connection_type`] and overrides the others when it knows more.
pub trait NetworkChangeNotifierBackend {
    /// `GetCurrentConnectionType`.
    fn current_connection_type(&self) -> ConnectionType;

    /// `GetCurrentConnectionCost`: by default, the fallback cost of the type.
    fn current_connection_cost(&self) -> ConnectionCost {
        NetworkChangeNotifier::get_fallback_connection_cost(self.current_connection_type())
    }

    /// `GetCurrentConnectionSubtype`: by default, unknown.
    fn current_connection_subtype(&self) -> ConnectionSubtype {
        ConnectionSubtype::Unknown
    }

    /// `GetCurrentMaxBandwidthAndConnectionType`: returns the maximum bandwidth
    /// in Mbps and the connection type. By default, the bandwidth is zero without
    /// a connection and unknown with one.
    fn current_max_bandwidth_and_connection_type(&self) -> (f64, ConnectionType) {
        let connection_type = self.current_connection_type();
        let max_bandwidth_mbps = if connection_type == ConnectionType::None {
            NetworkChangeNotifier::get_max_bandwidth_mbps_for_connection_subtype(
                ConnectionSubtype::None,
            )
        } else {
            NetworkChangeNotifier::get_max_bandwidth_mbps_for_connection_subtype(
                ConnectionSubtype::Unknown,
            )
        };
        (max_bandwidth_mbps, connection_type)
    }

    /// `AreNetworkHandlesCurrentlySupported`: by default, false.
    fn are_network_handles_currently_supported(&self) -> bool {
        false
    }

    /// `GetCurrentConnectedNetworks`: by default, none.
    fn current_connected_networks(&self) -> NetworkList {
        Vec::new()
    }

    /// `GetCurrentNetworkConnectionType`: by default, unknown.
    fn current_network_connection_type(&self, network: NetworkHandle) -> ConnectionType {
        let _ = network;
        ConnectionType::Unknown
    }

    /// `GetCurrentDefaultNetwork`: by default, none.
    fn current_default_network(&self) -> NetworkHandle {
        INVALID_NETWORK_HANDLE
    }

    /// `IsDefaultNetworkActiveInternal`: by default, true.
    fn is_default_network_active_internal(&self) -> bool {
        true
    }

    /// `GetAddressMapOwnerInternal`: the address map on Linux and ChromeOS. By
    /// default, none.
    fn address_map_owner_internal(&self) -> Option<Rc<dyn AddressMapOwnerLinux>> {
        None
    }

    /// `DefaultNetworkActiveObserverAdded`: called after an observer is added.
    fn default_network_active_observer_added(&self) {}

    /// `DefaultNetworkActiveObserverRemoved`: called after an observer is removed.
    fn default_network_active_observer_removed(&self) {}
}

/// The process-wide notifier of network changes. Use it through the associated
/// functions, which read the current instance.
pub struct NetworkChangeNotifier {
    /// Identifies this instance in the global pointer.
    id: u64,
    backend: Box<dyn NetworkChangeNotifierBackend>,
    system_dns_config_notifier: RefCell<Option<Rc<dyn SystemDnsConfigChangeNotifier>>>,
    system_dns_config_observer: RefCell<Option<Rc<SystemDnsConfigObserver>>>,
    network_change_calculator: RefCell<Option<Rc<NetworkChangeCalculator>>>,
    cleared_global_pointer: Cell<bool>,
}

/// The `DNS` observer that the notifier registers with the system DNS notifier.
struct SystemDnsConfigObserver;

impl SystemDnsConfigChangeObserver for SystemDnsConfigObserver {
    fn on_system_dns_config_changed(&self) {
        NetworkChangeNotifier::notify_observers_of_dns_change();
    }
}

/// The global pointer: the current notifier, with its id.
struct CurrentNotifier {
    id: u64,
    notifier: Weak<NetworkChangeNotifier>,
}

/// The observer lists, one per kind of observer.
struct ObserverLists {
    ip_address: ObserverList<dyn IPAddressObserver>,
    connection_type: ObserverList<dyn ConnectionTypeObserver>,
    resolver_state: ObserverList<dyn DNSObserver>,
    network_change: ObserverList<dyn NetworkChangeObserver>,
    low_latency_network_change: ObserverList<dyn LowLatencyNetworkChangeObserver>,
    max_bandwidth: ObserverList<dyn MaxBandwidthObserver>,
    network: ObserverList<dyn NetworkObserver>,
    connection_cost: ObserverList<dyn ConnectionCostObserver>,
    default_network_active: ObserverList<dyn DefaultNetworkActiveObserver>,
}

/// `MakeObserverListThreadSafe` made an observer list. The lists here are used on
/// one thread, so this is the default list.
fn make_observer_list_thread_safe<T: ?Sized>() -> ObserverList<T> {
    ObserverList::default()
}

impl ObserverLists {
    /// `ObserverList::ObserverList`: makes the empty lists.
    fn new() -> Self {
        Self {
            ip_address: make_observer_list_thread_safe(),
            connection_type: make_observer_list_thread_safe(),
            resolver_state: make_observer_list_thread_safe(),
            network_change: make_observer_list_thread_safe(),
            low_latency_network_change: make_observer_list_thread_safe(),
            max_bandwidth: make_observer_list_thread_safe(),
            network: make_observer_list_thread_safe(),
            connection_cost: make_observer_list_thread_safe(),
            default_network_active: make_observer_list_thread_safe(),
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<CurrentNotifier>> = const { RefCell::new(None) };
    static FACTORY: RefCell<Option<Rc<dyn NetworkChangeNotifierFactory>>> =
        const { RefCell::new(None) };
    static TEST_NOTIFICATIONS_ONLY: Cell<bool> = const { Cell::new(false) };
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static OBSERVERS: ObserverLists = ObserverLists::new();
    static HISTOGRAMS: Histograms = Histograms::default();
}

static CREATION_LOCK: Mutex<()> = Mutex::new(());

/// `NetworkChangeNotifierCreationLock`: guards the creation and the
/// registration of notifiers.
fn network_change_notifier_creation_lock() -> MutexGuard<'static, ()> {
    CREATION_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The current notifier, if there is one.
fn current() -> Option<Rc<NetworkChangeNotifier>> {
    CURRENT.with(|current| current.borrow().as_ref().and_then(|c| c.notifier.upgrade()))
}

/// Runs `f` with the observer lists.
fn with_observer_lists<R>(f: impl FnOnce(&ObserverLists) -> R) -> R {
    OBSERVERS.with(f)
}

/// Records a UMA sample.
fn record_histogram(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.record(name, sample));
}

/// The calculator. It waits for the connection to settle, and then tells the
/// observers of the network change. Its delays come from the parameters.
struct NetworkChangeCalculator {
    params: NetworkChangeCalculatorParams,
    self_weak: Weak<NetworkChangeCalculator>,
    queue: TaskQueue,
    timer: Cell<Option<TaskId>>,
    have_announced: Cell<bool>,
    last_announced_connection_type: Cell<ConnectionType>,
    pending_connection_type: Cell<ConnectionType>,
}

impl NetworkChangeCalculator {
    /// Makes the calculator, and adds it to the observer lists.
    fn new(params: NetworkChangeCalculatorParams, queue: TaskQueue) -> Rc<Self> {
        debug_assert!(current().is_some());
        let calculator = Rc::new_cyclic(|weak| Self {
            params,
            self_weak: weak.clone(),
            queue,
            timer: Cell::new(None),
            have_announced: Cell::new(false),
            last_announced_connection_type: Cell::new(ConnectionType::None),
            pending_connection_type: Cell::new(ConnectionType::None),
        });
        let as_connection_type: Rc<dyn ConnectionTypeObserver> = calculator.clone();
        NetworkChangeNotifier::add_connection_type_observer(&as_connection_type);
        let as_connection_cost: Rc<dyn ConnectionCostObserver> = calculator.clone();
        NetworkChangeNotifier::add_connection_cost_observer(&as_connection_cost);
        let as_ip_address: Rc<dyn IPAddressObserver> = calculator.clone();
        NetworkChangeNotifier::add_ip_address_observer(&as_ip_address);
        calculator
    }

    /// Removes the calculator from the observer lists, and stops its timer.
    /// This is the destructor of the C++ class.
    fn unregister(self: &Rc<Self>) {
        let as_connection_type: Rc<dyn ConnectionTypeObserver> = self.clone();
        NetworkChangeNotifier::remove_connection_type_observer(&as_connection_type);
        let as_connection_cost: Rc<dyn ConnectionCostObserver> = self.clone();
        NetworkChangeNotifier::remove_connection_cost_observer(&as_connection_cost);
        let as_ip_address: Rc<dyn IPAddressObserver> = self.clone();
        NetworkChangeNotifier::remove_ip_address_observer(&as_ip_address);
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }

    /// Starts the timer again, so that `notify` runs after `delay`.
    fn start_timer(&self, delay: TimeDelta) {
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
        let weak = self.self_weak.clone();
        let id = self.queue.post_delayed(delay, move || {
            if let Some(calculator) = weak.upgrade() {
                calculator.timer.set(None);
                calculator.notify();
            }
        });
        self.timer.set(Some(id));
    }

    /// Tells the observers of the change, if it is not the same as the last one.
    fn notify(&self) {
        let pending = self.pending_connection_type.get();
        if self.have_announced.get()
            && self.last_announced_connection_type.get() == ConnectionType::None
            && pending == ConnectionType::None
        {
            return;
        }
        record_histogram(
            "Net.NetworkChangeNotifier.NewConnectionType",
            pending as i64,
        );
        self.have_announced.set(true);
        self.last_announced_connection_type.set(pending);
        if pending != ConnectionType::None {
            NetworkChangeNotifier::notify_observers_of_network_change(ConnectionType::None);
        }
        NetworkChangeNotifier::notify_observers_of_network_change(pending);
    }
}

impl IPAddressObserver for NetworkChangeCalculator {
    fn on_ip_address_changed(&self, _change_type: IPAddressChangeType) {
        self.pending_connection_type
            .set(NetworkChangeNotifier::get_connection_type());
        let delay = if self.last_announced_connection_type.get() == ConnectionType::None {
            self.params.ip_address_offline_delay
        } else {
            self.params.ip_address_online_delay
        };
        self.start_timer(delay);
    }
}

impl ConnectionTypeObserver for NetworkChangeCalculator {
    fn on_connection_type_changed(&self, connection_type: ConnectionType) {
        self.pending_connection_type.set(connection_type);
        let delay = if self.last_announced_connection_type.get() == ConnectionType::None {
            self.params.connection_type_offline_delay
        } else {
            self.params.connection_type_online_delay
        };
        self.start_timer(delay);
    }
}

impl ConnectionCostObserver for NetworkChangeCalculator {
    fn on_connection_cost_changed(&self, cost: ConnectionCost) {
        record_histogram("Net.NetworkChangeNotifier.NewConnectionCost", cost as i64);
    }
}

impl NetworkChangeNotifier {
    /// Makes the notifier with `backend` and sets it as the current one. Unless
    /// `omit_observers_in_constructor_for_testing` is set, it also starts the
    /// calculator, whose timers run on `timer_queue`.
    ///
    /// The C++ constructor uses a process-wide DNS notifier when it is given
    /// none. Here the caller always supplies one.
    pub fn new(
        backend: Box<dyn NetworkChangeNotifierBackend>,
        params: NetworkChangeCalculatorParams,
        system_dns_config_notifier: Rc<dyn SystemDnsConfigChangeNotifier>,
        omit_observers_in_constructor_for_testing: bool,
        timer_queue: TaskQueue,
    ) -> Rc<Self> {
        let id = NEXT_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        let notifier = Rc::new(Self {
            id,
            backend,
            system_dns_config_notifier: RefCell::new(Some(system_dns_config_notifier.clone())),
            system_dns_config_observer: RefCell::new(None),
            network_change_calculator: RefCell::new(None),
            cleared_global_pointer: Cell::new(false),
        });
        {
            let _lock = network_change_notifier_creation_lock();
            debug_assert!(current().is_none());
            CURRENT.with(|current| {
                *current.borrow_mut() = Some(CurrentNotifier {
                    id,
                    notifier: Rc::downgrade(&notifier),
                });
            });
            let observer = Rc::new(SystemDnsConfigObserver);
            let as_dyn: Rc<dyn SystemDnsConfigChangeObserver> = observer.clone();
            system_dns_config_notifier.add_observer(&as_dyn);
            *notifier.system_dns_config_observer.borrow_mut() = Some(observer);
        }
        if !omit_observers_in_constructor_for_testing {
            let calculator = NetworkChangeCalculator::new(params, timer_queue);
            *notifier.network_change_calculator.borrow_mut() = Some(calculator);
        }
        notifier
    }

    /// `GetFactory`: the factory, if one is set.
    pub fn get_factory() -> Option<Rc<dyn NetworkChangeNotifierFactory>> {
        FACTORY.with(|factory| factory.borrow().clone())
    }

    /// `SetFactory`: sets the factory. C++ checks that no factory is set, and
    /// here a second factory is not set. Returns whether `factory` was set.
    pub fn set_factory(factory: Rc<dyn NetworkChangeNotifierFactory>) -> bool {
        FACTORY.with(|current| {
            let mut current = current.borrow_mut();
            if current.is_some() {
                return false;
            }
            *current = Some(factory);
            true
        })
    }

    /// `CreateIfNeeded`: makes a notifier unless one exists. The factory makes
    /// it if one is set, and otherwise `platform_default` makes the default for
    /// the platform.
    pub fn create_if_needed(
        initial_type: ConnectionType,
        initial_subtype: ConnectionSubtype,
        platform_default: impl FnOnce(ConnectionType, ConnectionSubtype) -> Option<Rc<Self>>,
    ) -> Option<Rc<Self>> {
        {
            let _lock = network_change_notifier_creation_lock();
            if current().is_some() {
                return None;
            }
        }
        if let Some(factory) = Self::get_factory() {
            return Some(factory.create_instance_with_initial_types(initial_type, initial_subtype));
        }
        platform_default(initial_type, initial_subtype)
    }

    /// `GetAddressMapOwner`: the address map of the current notifier, if it has
    /// one. Only Linux and ChromeOS have one.
    pub fn get_address_map_owner() -> Option<Rc<dyn AddressMapOwnerLinux>> {
        current().and_then(|n| n.backend.address_map_owner_internal())
    }

    /// `GetConnectionCost`: the cost of the current connection, or unknown.
    pub fn get_connection_cost() -> ConnectionCost {
        current().map_or(ConnectionCost::Unknown, |n| {
            n.backend.current_connection_cost()
        })
    }

    /// `GetConnectionType`: the type of the current connection, or unknown.
    pub fn get_connection_type() -> ConnectionType {
        current().map_or(ConnectionType::Unknown, |n| {
            n.backend.current_connection_type()
        })
    }

    /// `GetConnectionSubtype`: the subtype of the current connection, or unknown.
    pub fn get_connection_subtype() -> ConnectionSubtype {
        current().map_or(ConnectionSubtype::Unknown, |n| {
            n.backend.current_connection_subtype()
        })
    }

    /// `GetMaxBandwidthAndConnectionType`: returns the maximum bandwidth in Mbps
    /// and the type. Without a notifier, the type is unknown and the bandwidth is
    /// that of an unknown subtype.
    pub fn get_max_bandwidth_and_connection_type() -> (f64, ConnectionType) {
        match current() {
            Some(notifier) => notifier.backend.current_max_bandwidth_and_connection_type(),
            None => (
                Self::get_max_bandwidth_mbps_for_connection_subtype(ConnectionSubtype::Unknown),
                ConnectionType::Unknown,
            ),
        }
    }

    /// `GetMaxBandwidthMbpsForConnectionSubtype`: the typical bandwidth of the
    /// subtype, in Mbps.
    pub fn get_max_bandwidth_mbps_for_connection_subtype(subtype: ConnectionSubtype) -> f64 {
        match subtype {
            ConnectionSubtype::Gsm => 0.01,
            ConnectionSubtype::Iden => 0.064,
            ConnectionSubtype::Cdma => 0.115,
            ConnectionSubtype::OneXRtt => 0.153,
            ConnectionSubtype::Gprs => 0.237,
            ConnectionSubtype::Edge => 0.384,
            ConnectionSubtype::Umts => 2.0,
            ConnectionSubtype::EvdoRev0 => 2.46,
            ConnectionSubtype::EvdoRevA => 3.1,
            ConnectionSubtype::Hspa => 3.6,
            ConnectionSubtype::EvdoRevB => 14.7,
            ConnectionSubtype::Hsdpa => 14.3,
            ConnectionSubtype::Hsupa => 14.4,
            ConnectionSubtype::Ehrpd => 21.0,
            ConnectionSubtype::Hspap => 42.0,
            ConnectionSubtype::Lte => 100.0,
            ConnectionSubtype::LteAdvanced => 100.0,
            ConnectionSubtype::Bluetooth12 => 1.0,
            ConnectionSubtype::Bluetooth21 => 3.0,
            ConnectionSubtype::Bluetooth30 => 24.0,
            ConnectionSubtype::Bluetooth40 => 1.0,
            ConnectionSubtype::Ethernet => 10.0,
            ConnectionSubtype::FastEthernet => 100.0,
            ConnectionSubtype::GigabitEthernet => 1000.0,
            ConnectionSubtype::TenGigabitEthernet => 10000.0,
            ConnectionSubtype::WifiB => 11.0,
            ConnectionSubtype::WifiG => 54.0,
            ConnectionSubtype::WifiN => 600.0,
            ConnectionSubtype::WifiAc => 1300.0,
            ConnectionSubtype::WifiAd => 7000.0,
            ConnectionSubtype::Unknown => f64::INFINITY,
            ConnectionSubtype::None => 0.0,
            ConnectionSubtype::Other => f64::INFINITY,
        }
    }

    /// `AreNetworkHandlesSupported`: whether the current notifier supports them.
    pub fn are_network_handles_supported() -> bool {
        current().is_some_and(|n| n.backend.are_network_handles_currently_supported())
    }

    /// `GetConnectedNetworks`: the networks that are connected. Without a
    /// notifier, there are none. Network handles must be supported.
    pub fn get_connected_networks() -> NetworkList {
        debug_assert!(Self::are_network_handles_supported());
        current().map_or_else(Vec::new, |n| n.backend.current_connected_networks())
    }

    /// `GetNetworkConnectionType`: the type of `network`, or unknown. Network
    /// handles must be supported.
    pub fn get_network_connection_type(network: NetworkHandle) -> ConnectionType {
        debug_assert!(Self::are_network_handles_supported());
        current().map_or(ConnectionType::Unknown, |n| {
            n.backend.current_network_connection_type(network)
        })
    }

    /// `GetDefaultNetwork`: the default network, or the invalid handle. Network
    /// handles must be supported.
    pub fn get_default_network() -> NetworkHandle {
        debug_assert!(Self::are_network_handles_supported());
        current().map_or(INVALID_NETWORK_HANDLE, |n| {
            n.backend.current_default_network()
        })
    }

    /// `GetSystemDnsConfigNotifier`: the DNS notifier of the current notifier.
    pub fn get_system_dns_config_notifier() -> Option<Rc<dyn SystemDnsConfigChangeNotifier>> {
        current().and_then(|n| n.get_current_system_dns_config_notifier())
    }

    /// `IsDefaultNetworkActive`: true if there is no notifier.
    pub fn is_default_network_active() -> bool {
        current().is_none_or(|n| n.backend.is_default_network_active_internal())
    }

    /// `IsOffline`: whether the connection type is none.
    pub fn is_offline() -> bool {
        Self::get_connection_type() == ConnectionType::None
    }

    /// `IsConnectionCellular`: whether the type is a cellular one.
    pub fn is_connection_cellular(connection_type: ConnectionType) -> bool {
        matches!(
            connection_type,
            ConnectionType::Cellular2G
                | ConnectionType::Cellular3G
                | ConnectionType::Cellular4G
                | ConnectionType::Cellular5G
        )
    }

    /// `GetFallbackConnectionCost`: metered for a cellular type, otherwise
    /// unmetered.
    pub fn get_fallback_connection_cost(connection_type: ConnectionType) -> ConnectionCost {
        if Self::is_connection_cellular(connection_type) {
            ConnectionCost::Metered
        } else {
            ConnectionCost::Unmetered
        }
    }

    /// `ConnectionTypeFromInterfaces`: the type of the connection, from the
    /// interfaces that `source` lists without virtual interfaces. Unknown if
    /// the list cannot be read.
    pub fn connection_type_from_interfaces(source: &dyn NetworkInterfaceSource) -> ConnectionType {
        match source.get_network_list(HostAddressSelectionPolicy::ExcludeHostScopeVirtualInterfaces)
        {
            None => ConnectionType::Unknown,
            Some(interfaces) => Self::connection_type_from_interface_list(&interfaces),
        }
    }

    /// `ConnectionTypeFromInterfaceList`: the type that all of `interfaces`
    /// share. Interfaces whose friendly name contains "vmnet" are left out.
    /// Returns none if there are no interfaces, and unknown if their types differ.
    pub fn connection_type_from_interface_list(interfaces: &[NetworkInterface]) -> ConnectionType {
        let mut first = true;
        let mut result = ConnectionType::None;
        for network_interface in interfaces {
            if network_interface
                .friendly_name
                .to_ascii_lowercase()
                .contains("vmnet")
            {
                continue;
            }
            if first {
                first = false;
                result = network_interface.connection_type;
            } else if result != network_interface.connection_type {
                return ConnectionType::Unknown;
            }
        }
        result
    }

    /// `CreateMockIfNeeded`: makes a mock notifier unless one exists. Its DNS
    /// notifier is made by `make_dns_config_notifier`, which is called only if
    /// the mock is made.
    pub fn create_mock_if_needed(
        make_dns_config_notifier: impl FnOnce() -> Rc<dyn SystemDnsConfigChangeNotifier>,
    ) -> Option<Rc<Self>> {
        {
            let _lock = network_change_notifier_creation_lock();
            if current().is_some() {
                return None;
            }
        }
        Some(Self::new(
            Box::new(MockNetworkChangeNotifier),
            NetworkChangeCalculatorParams::default(),
            make_dns_config_notifier(),
            true,
            TaskQueue::default(),
        ))
    }

    /// `AddIPAddressObserver`.
    pub fn add_ip_address_observer(observer: &Rc<dyn IPAddressObserver>) {
        with_observer_lists(|lists| lists.ip_address.add(observer));
    }

    /// `AddConnectionTypeObserver`.
    pub fn add_connection_type_observer(observer: &Rc<dyn ConnectionTypeObserver>) {
        with_observer_lists(|lists| lists.connection_type.add(observer));
    }

    /// `AddDNSObserver`.
    pub fn add_dns_observer(observer: &Rc<dyn DNSObserver>) {
        with_observer_lists(|lists| lists.resolver_state.add(observer));
    }

    /// `AddNetworkChangeObserver`.
    pub fn add_network_change_observer(observer: &Rc<dyn NetworkChangeObserver>) {
        with_observer_lists(|lists| lists.network_change.add(observer));
    }

    /// `AddLowLatencyNetworkChangeObserver`.
    pub fn add_low_latency_network_change_observer(
        observer: &Rc<dyn LowLatencyNetworkChangeObserver>,
    ) {
        with_observer_lists(|lists| lists.low_latency_network_change.add(observer));
    }

    /// `AddMaxBandwidthObserver`.
    pub fn add_max_bandwidth_observer(observer: &Rc<dyn MaxBandwidthObserver>) {
        with_observer_lists(|lists| lists.max_bandwidth.add(observer));
    }

    /// `AddNetworkObserver`. Network handles must be supported.
    pub fn add_network_observer(observer: &Rc<dyn NetworkObserver>) {
        let _lock = network_change_notifier_creation_lock();
        debug_assert!(Self::are_network_handles_supported());
        with_observer_lists(|lists| lists.network.add(observer));
    }

    /// `AddConnectionCostObserver`.
    pub fn add_connection_cost_observer(observer: &Rc<dyn ConnectionCostObserver>) {
        with_observer_lists(|lists| lists.connection_cost.add(observer));
    }

    /// `AddDefaultNetworkActiveObserver`. The current notifier, if there is one,
    /// is told that an observer was added.
    pub fn add_default_network_active_observer(observer: &Rc<dyn DefaultNetworkActiveObserver>) {
        with_observer_lists(|lists| lists.default_network_active.add(observer));
        let _lock = network_change_notifier_creation_lock();
        if let Some(notifier) = current() {
            notifier.backend.default_network_active_observer_added();
        }
    }

    /// `RemoveIPAddressObserver`.
    pub fn remove_ip_address_observer(observer: &Rc<dyn IPAddressObserver>) {
        with_observer_lists(|lists| lists.ip_address.remove(observer));
    }

    /// `RemoveConnectionTypeObserver`.
    pub fn remove_connection_type_observer(observer: &Rc<dyn ConnectionTypeObserver>) {
        with_observer_lists(|lists| lists.connection_type.remove(observer));
    }

    /// `RemoveDNSObserver`.
    pub fn remove_dns_observer(observer: &Rc<dyn DNSObserver>) {
        with_observer_lists(|lists| lists.resolver_state.remove(observer));
    }

    /// `RemoveNetworkChangeObserver`.
    pub fn remove_network_change_observer(observer: &Rc<dyn NetworkChangeObserver>) {
        with_observer_lists(|lists| lists.network_change.remove(observer));
    }

    /// `RemoveLowLatencyNetworkChangeObserver`.
    pub fn remove_low_latency_network_change_observer(
        observer: &Rc<dyn LowLatencyNetworkChangeObserver>,
    ) {
        with_observer_lists(|lists| lists.low_latency_network_change.remove(observer));
    }

    /// `RemoveMaxBandwidthObserver`.
    pub fn remove_max_bandwidth_observer(observer: &Rc<dyn MaxBandwidthObserver>) {
        with_observer_lists(|lists| lists.max_bandwidth.remove(observer));
    }

    /// `RemoveNetworkObserver`.
    pub fn remove_network_observer(observer: &Rc<dyn NetworkObserver>) {
        with_observer_lists(|lists| lists.network.remove(observer));
    }

    /// `RemoveConnectionCostObserver`.
    pub fn remove_connection_cost_observer(observer: &Rc<dyn ConnectionCostObserver>) {
        with_observer_lists(|lists| lists.connection_cost.remove(observer));
    }

    /// `RemoveDefaultNetworkActiveObserver`. If the observer was registered, the
    /// current notifier is told that one was removed.
    pub fn remove_default_network_active_observer(observer: &Rc<dyn DefaultNetworkActiveObserver>) {
        let was_registered = with_observer_lists(|lists| {
            let registered = lists.default_network_active.has(observer);
            lists.default_network_active.remove(observer);
            registered
        });
        if was_registered {
            if let Some(notifier) = current() {
                notifier.backend.default_network_active_observer_removed();
            }
        }
    }

    /// `TriggerNonSystemDnsChange`: tells the DNS observers of a change.
    pub fn trigger_non_system_dns_change() {
        Self::notify_observers_of_dns_change();
    }

    /// `NotifyObserversOfIPAddressChangeForTests`.
    pub fn notify_observers_of_ip_address_change_for_tests(change_type: IPAddressChangeType) {
        if current().is_some() {
            notify_observers_of_ip_address_change_impl(change_type);
        }
    }

    /// `NotifyObserversOfConnectionTypeChangeForTests`.
    pub fn notify_observers_of_connection_type_change_for_tests(connection_type: ConnectionType) {
        if current().is_some() {
            notify_observers_of_connection_type_change_impl(connection_type);
        }
    }

    /// `NotifyObserversOfDNSChangeForTests`.
    pub fn notify_observers_of_dns_change_for_tests() {
        if current().is_some() {
            notify_observers_of_dns_change_impl();
        }
    }

    /// `NotifyObserversOfNetworkChangeForTests`.
    pub fn notify_observers_of_network_change_for_tests(connection_type: ConnectionType) {
        if current().is_some() {
            notify_observers_of_network_change_impl(connection_type);
        }
    }

    /// `NotifyObserversOfLowLatencyNetworkChangeForTests`.
    pub fn notify_observers_of_low_latency_network_change_for_tests() {
        if current().is_some() {
            notify_observers_of_low_latency_network_change_impl();
        }
    }

    /// `NotifyObserversOfMaxBandwidthChangeForTests`.
    pub fn notify_observers_of_max_bandwidth_change_for_tests(
        max_bandwidth_mbps: f64,
        connection_type: ConnectionType,
    ) {
        if current().is_some() {
            notify_observers_of_max_bandwidth_change_impl(max_bandwidth_mbps, connection_type);
        }
    }

    /// `NotifyObserversOfConnectionCostChangeForTests`.
    pub fn notify_observers_of_connection_cost_change_for_tests(cost: ConnectionCost) {
        if current().is_some() {
            notify_observers_of_connection_cost_change_impl(cost);
        }
    }

    /// `NotifyObserversOfDefaultNetworkActiveForTests`.
    pub fn notify_observers_of_default_network_active_for_tests() {
        if current().is_some() {
            notify_observers_of_default_network_active_impl();
        }
    }

    /// `SetTestNotificationsOnly`: only the test notifications are sent. Must be
    /// set before a notifier exists.
    pub fn set_test_notifications_only(test_only: bool) {
        debug_assert!(current().is_none());
        TEST_NOTIFICATIONS_ONLY.with(|flag| flag.set(test_only));
    }

    /// `IsTestNotificationsOnly`.
    pub fn is_test_notifications_only() -> bool {
        TEST_NOTIFICATIONS_ONLY.with(Cell::get)
    }

    /// `ConnectionTypeToString`: the name of the type, as in C++.
    pub fn connection_type_to_string(connection_type: ConnectionType) -> &'static str {
        match connection_type {
            ConnectionType::Unknown => "CONNECTION_UNKNOWN",
            ConnectionType::Ethernet => "CONNECTION_ETHERNET",
            ConnectionType::Wifi => "CONNECTION_WIFI",
            ConnectionType::Cellular2G => "CONNECTION_2G",
            ConnectionType::Cellular3G => "CONNECTION_3G",
            ConnectionType::Cellular4G => "CONNECTION_4G",
            ConnectionType::None => "CONNECTION_NONE",
            ConnectionType::Bluetooth => "CONNECTION_BLUETOOTH",
            ConnectionType::Cellular5G => "CONNECTION_5G",
        }
    }

    /// `IPAddressChangeTypeToString`: the name of the change type, as in C++.
    pub fn ip_address_change_type_to_string(change_type: IPAddressChangeType) -> &'static str {
        match change_type {
            IPAddressChangeType::None => "IP_ADDRESS_CHANGE_NONE",
            IPAddressChangeType::Normal => "IP_ADDRESS_CHANGE_NORMAL",
            IPAddressChangeType::Ipv6Tempaddr => "IP_ADDRESS_CHANGE_IPV6_TEMPADDR",
        }
    }

    /// `GetCurrentSystemDnsConfigNotifier`: the DNS notifier of this notifier.
    pub fn get_current_system_dns_config_notifier(
        &self,
    ) -> Option<Rc<dyn SystemDnsConfigChangeNotifier>> {
        self.system_dns_config_notifier.borrow().clone()
    }

    /// `StopSystemDnsConfigNotifier`: removes the observer from the DNS notifier.
    pub fn stop_system_dns_config_notifier(&self) {
        let Some(notifier) = self.system_dns_config_notifier.borrow_mut().take() else {
            return;
        };
        let observer = self.system_dns_config_observer.borrow_mut().take();
        if let Some(observer) = observer {
            let as_dyn: Rc<dyn SystemDnsConfigChangeObserver> = observer;
            notifier.remove_observer(&as_dyn);
        }
    }

    /// `ClearGlobalPointer`: if this notifier is the current one, the global
    /// pointer is cleared. It is done once.
    pub fn clear_global_pointer(&self) {
        if self.cleared_global_pointer.get() {
            return;
        }
        self.cleared_global_pointer.set(true);
        CURRENT.with(|current| {
            let mut current = current.borrow_mut();
            if current.as_ref().is_some_and(|c| c.id == self.id) {
                *current = None;
            }
        });
    }

    /// `NotifyObserversOfIPAddressChange`.
    pub fn notify_observers_of_ip_address_change(change_type: IPAddressChangeType) {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_ip_address_change_impl(change_type);
        }
    }

    /// `NotifyObserversOfConnectionTypeChange`: tells the observers the current
    /// connection type.
    pub fn notify_observers_of_connection_type_change() {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_connection_type_change_impl(Self::get_connection_type());
        }
    }

    /// `NotifyObserversOfNetworkChange`.
    pub fn notify_observers_of_network_change(connection_type: ConnectionType) {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_network_change_impl(connection_type);
        }
    }

    /// `NotifyObserversOfLowLatencyNetworkChange`.
    pub fn notify_observers_of_low_latency_network_change() {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_low_latency_network_change_impl();
        }
    }

    /// `NotifyObserversOfMaxBandwidthChange`.
    pub fn notify_observers_of_max_bandwidth_change(
        max_bandwidth_mbps: f64,
        connection_type: ConnectionType,
    ) {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_max_bandwidth_change_impl(max_bandwidth_mbps, connection_type);
        }
    }

    /// `NotifyObserversOfDNSChange`.
    pub fn notify_observers_of_dns_change() {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_dns_change_impl();
        }
    }

    /// `NotifyObserversOfSpecificNetworkChange`.
    pub fn notify_observers_of_specific_network_change(
        change_type: NetworkChangeType,
        network: NetworkHandle,
    ) {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_specific_network_change_impl(change_type, network);
        }
    }

    /// `NotifyObserversOfConnectionCostChange`: tells the observers the current
    /// cost.
    pub fn notify_observers_of_connection_cost_change() {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_connection_cost_change_impl(Self::get_connection_cost());
        }
    }

    /// `NotifyObserversOfDefaultNetworkActive`.
    pub fn notify_observers_of_default_network_active() {
        if current().is_some() && !Self::is_test_notifications_only() {
            notify_observers_of_default_network_active_impl();
        }
    }
}

impl Drop for NetworkChangeNotifier {
    /// The C++ destructor: the calculator is removed first, then the global
    /// pointer is cleared, then the DNS notifier is stopped.
    fn drop(&mut self) {
        let calculator = self.network_change_calculator.get_mut().take();
        if let Some(calculator) = calculator {
            calculator.unregister();
        }
        self.clear_global_pointer();
        self.stop_system_dns_config_notifier();
    }
}

/// The notifications of IP address changes. Also notifies the low latency
/// observers.
fn notify_observers_of_ip_address_change_impl(change_type: IPAddressChangeType) {
    with_observer_lists(|lists| {
        lists
            .ip_address
            .notify(|observer| observer.on_ip_address_changed(change_type));
    });
    notify_observers_of_low_latency_network_change_impl();
}

/// The notifications of connection type changes. Also notifies the low latency
/// observers.
fn notify_observers_of_connection_type_change_impl(connection_type: ConnectionType) {
    with_observer_lists(|lists| {
        lists
            .connection_type
            .notify(|observer| observer.on_connection_type_changed(connection_type));
    });
    notify_observers_of_low_latency_network_change_impl();
}

fn notify_observers_of_network_change_impl(connection_type: ConnectionType) {
    with_observer_lists(|lists| {
        lists
            .network_change
            .notify(|observer| observer.on_network_changed(connection_type));
    });
}

fn notify_observers_of_low_latency_network_change_impl() {
    with_observer_lists(|lists| {
        lists
            .low_latency_network_change
            .notify(|observer| observer.on_low_latency_network_changed());
    });
}

fn notify_observers_of_dns_change_impl() {
    with_observer_lists(|lists| {
        lists
            .resolver_state
            .notify(|observer| observer.on_dns_changed());
    });
}

fn notify_observers_of_max_bandwidth_change_impl(
    max_bandwidth_mbps: f64,
    connection_type: ConnectionType,
) {
    with_observer_lists(|lists| {
        lists.max_bandwidth.notify(|observer| {
            observer.on_max_bandwidth_changed(max_bandwidth_mbps, connection_type)
        });
    });
}

fn notify_observers_of_specific_network_change_impl(
    change_type: NetworkChangeType,
    network: NetworkHandle,
) {
    with_observer_lists(|lists| {
        lists.network.notify(|observer| match change_type {
            NetworkChangeType::Connected => observer.on_network_connected(network),
            NetworkChangeType::Disconnected => observer.on_network_disconnected(network),
            NetworkChangeType::SoonToDisconnect => observer.on_network_soon_to_disconnect(network),
            NetworkChangeType::MadeDefault => observer.on_network_made_default(network),
        });
    });
}

fn notify_observers_of_connection_cost_change_impl(cost: ConnectionCost) {
    with_observer_lists(|lists| {
        lists
            .connection_cost
            .notify(|observer| observer.on_connection_cost_changed(cost));
    });
}

fn notify_observers_of_default_network_active_impl() {
    with_observer_lists(|lists| {
        lists
            .default_network_active
            .notify(|observer| observer.on_default_network_active());
    });
}

/// The notifier of the mock, which has no connection.
struct MockNetworkChangeNotifier;

impl NetworkChangeNotifierBackend for MockNetworkChangeNotifier {
    fn current_connection_type(&self) -> ConnectionType {
        ConnectionType::Unknown
    }
}

/// `NetworkChangeNotifier::DisableForTest`: makes there be no current notifier
/// until this value is dropped, and then restores the current one.
pub struct DisableForTest {
    saved: Option<CurrentNotifier>,
}

impl DisableForTest {
    /// Clears the current notifier, and keeps it.
    pub fn new() -> Self {
        let saved = CURRENT.with(|current| current.borrow_mut().take());
        Self { saved }
    }
}

impl Default for DisableForTest {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DisableForTest {
    /// Restores the notifier that was current when this was made.
    fn drop(&mut self) {
        let saved = self.saved.take();
        CURRENT.with(|current| *current.borrow_mut() = saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network_interfaces::NetworkInterface;
    use net_base_s1::ip_address::{IPAddress, IPAddressBytes};

    /// The DNS notifier of the tests. It keeps its observers weakly.
    #[derive(Default)]
    struct FakeDnsNotifier {
        observers: RefCell<Vec<Weak<dyn SystemDnsConfigChangeObserver>>>,
    }

    impl FakeDnsNotifier {
        fn observer_count(&self) -> usize {
            self.observers
                .borrow()
                .iter()
                .filter(|o| o.strong_count() > 0)
                .count()
        }
    }

    impl SystemDnsConfigChangeNotifier for FakeDnsNotifier {
        fn add_observer(&self, observer: &Rc<dyn SystemDnsConfigChangeObserver>) {
            self.observers.borrow_mut().push(Rc::downgrade(observer));
        }

        fn remove_observer(&self, observer: &Rc<dyn SystemDnsConfigChangeObserver>) {
            self.observers
                .borrow_mut()
                .retain(|o| !std::ptr::addr_eq(o.as_ptr(), Rc::as_ptr(observer)));
        }
    }

    /// The state that the test backend reports, which tests change.
    struct TestState {
        connection_type: Cell<ConnectionType>,
        /// The cost that is reported. `None` uses the fallback of the type.
        cost: Cell<Option<ConnectionCost>>,
    }

    struct TestBackend(Rc<TestState>);

    impl NetworkChangeNotifierBackend for TestBackend {
        fn current_connection_type(&self) -> ConnectionType {
            self.0.connection_type.get()
        }

        fn current_connection_cost(&self) -> ConnectionCost {
            self.0.cost.get().unwrap_or_else(|| {
                NetworkChangeNotifier::get_fallback_connection_cost(self.current_connection_type())
            })
        }
    }

    /// A notifier for a test, with a settable connection. The calculator is
    /// left out, as in the mock of C++.
    fn make_notifier(
        connection_type: ConnectionType,
    ) -> (Rc<NetworkChangeNotifier>, Rc<TestState>) {
        let state = Rc::new(TestState {
            connection_type: Cell::new(connection_type),
            cost: Cell::new(None),
        });
        let notifier = NetworkChangeNotifier::new(
            Box::new(TestBackend(state.clone())),
            NetworkChangeCalculatorParams::default(),
            Rc::new(FakeDnsNotifier::default()),
            true,
            TaskQueue::default(),
        );
        (notifier, state)
    }

    /// Counts the DNS changes it sees.
    #[derive(Default)]
    struct TestDnsObserver {
        dns_changed_calls: Cell<i32>,
    }

    impl DNSObserver for TestDnsObserver {
        fn on_dns_changed(&self) {
            self.dns_changed_calls.set(self.dns_changed_calls.get() + 1);
        }
    }

    /// Records the costs it sees, and checks them against the current cost.
    #[derive(Default)]
    struct TestConnectionCostObserver {
        cost_changed_inputs: RefCell<Vec<ConnectionCost>>,
    }

    impl ConnectionCostObserver for TestConnectionCostObserver {
        fn on_connection_cost_changed(&self, cost: ConnectionCost) {
            self.cost_changed_inputs.borrow_mut().push(cost);
        }
    }

    /// Checks that the cost it is told is the current cost.
    #[derive(Default)]
    struct CostConsistencyObserver {
        calls: Cell<usize>,
    }

    impl ConnectionCostObserver for CostConsistencyObserver {
        fn on_connection_cost_changed(&self, cost: ConnectionCost) {
            assert_eq!(cost, NetworkChangeNotifier::get_connection_cost());
            self.calls.set(self.calls.get() + 1);
        }
    }

    /// Counts the low latency changes it sees.
    #[derive(Default)]
    struct TestLowLatencyObserver {
        calls: Cell<i32>,
    }

    impl LowLatencyNetworkChangeObserver for TestLowLatencyObserver {
        fn on_low_latency_network_changed(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    /// Records the network changes it sees.
    #[derive(Default)]
    struct TestNetworkChangeObserver {
        changes: RefCell<Vec<ConnectionType>>,
    }

    impl NetworkChangeObserver for TestNetworkChangeObserver {
        fn on_network_changed(&self, connection_type: ConnectionType) {
            self.changes.borrow_mut().push(connection_type);
        }
    }

    fn interface(connection_type: ConnectionType, friendly_name: &str) -> NetworkInterface {
        NetworkInterface {
            connection_type,
            friendly_name: friendly_name.to_string(),
            name: friendly_name.to_string(),
            ..NetworkInterface::default()
        }
    }

    fn all_connection_types() -> [ConnectionType; 9] {
        [
            ConnectionType::Unknown,
            ConnectionType::Ethernet,
            ConnectionType::Wifi,
            ConnectionType::Cellular2G,
            ConnectionType::Cellular3G,
            ConnectionType::Cellular4G,
            ConnectionType::None,
            ConnectionType::Bluetooth,
            ConnectionType::Cellular5G,
        ]
    }

    #[test]
    fn net_max_bandwidth_range() {
        // Without a notifier, the type is unknown and the bandwidth is infinite.
        let (max_bandwidth, connection_type) =
            NetworkChangeNotifier::get_max_bandwidth_and_connection_type();
        assert_eq!(f64::INFINITY, max_bandwidth);
        assert_ne!(ConnectionType::None, connection_type);
    }

    #[test]
    fn net_max_bandwidth_range_by_type() {
        // The base implementation has no bandwidth of its own: it is zero without
        // a connection, and unknown, so infinite, with one.
        for connection_type in all_connection_types() {
            let (_notifier, _state) = make_notifier(connection_type);
            let (max_bandwidth, reported_type) =
                NetworkChangeNotifier::get_max_bandwidth_and_connection_type();
            assert_eq!(reported_type, connection_type);
            if connection_type == ConnectionType::None {
                assert_eq!(0.0, max_bandwidth);
            } else {
                assert_eq!(f64::INFINITY, max_bandwidth);
            }
        }
    }

    #[test]
    fn connection_type_from_interface_list() {
        assert_eq!(
            NetworkChangeNotifier::connection_type_from_interface_list(&[]),
            ConnectionType::None
        );
        for &i in &all_connection_types() {
            let mut list = vec![interface(i, "")];
            assert_eq!(
                NetworkChangeNotifier::connection_type_from_interface_list(&list),
                i
            );
            for &j in &all_connection_types() {
                list.clear();
                list.push(interface(i, ""));
                list.push(interface(j, ""));
                let expected = if i == j { i } else { ConnectionType::Unknown };
                assert_eq!(
                    NetworkChangeNotifier::connection_type_from_interface_list(&list),
                    expected
                );
            }
        }
    }

    #[test]
    fn ignore_teredo_on_windows() {
        // Linux has no Teredo interface, so the Ethernet type is kept.
        let list = [interface(
            ConnectionType::Ethernet,
            "Teredo Tunneling Pseudo-Interface",
        )];
        assert_eq!(
            NetworkChangeNotifier::connection_type_from_interface_list(&list),
            ConnectionType::Ethernet
        );
    }

    #[test]
    fn ignore_airdrop_on_mac() {
        // Only Apple skips link local interfaces, so Linux keeps this one.
        let mut airdrop = interface(ConnectionType::Ethernet, "awdl0");
        airdrop.name = "awdl0".to_string();
        airdrop.address = IPAddress::from_ip_address_bytes(IPAddressBytes::from_span(&[
            0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4,
        ]));
        assert_eq!(
            NetworkChangeNotifier::connection_type_from_interface_list(&[airdrop]),
            ConnectionType::Ethernet
        );
    }

    #[test]
    fn ignore_tunnels_on_mac() {
        let mut tunnel = interface(ConnectionType::Ethernet, "utun0");
        tunnel.name = "utun0".to_string();
        tunnel.address = IPAddress::from_ip_address_bytes(IPAddressBytes::from_span(&[
            0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3, 2, 1,
        ]));
        assert_eq!(
            NetworkChangeNotifier::connection_type_from_interface_list(&[tunnel]),
            ConnectionType::Ethernet
        );
    }

    #[test]
    fn ignore_disconnected_ethernet_on_mac() {
        let mut ethernet = interface(ConnectionType::Ethernet, "en5");
        ethernet.name = "en5".to_string();
        ethernet.address = IPAddress::from_ip_address_bytes(IPAddressBytes::from_span(&[
            0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 1, 2, 3,
        ]));
        assert_eq!(
            NetworkChangeNotifier::connection_type_from_interface_list(&[ethernet]),
            ConnectionType::Ethernet
        );
    }

    #[test]
    fn ignore_vm_interfaces() {
        let mut vmnet_linux = interface(ConnectionType::Ethernet, "vmnet1");
        vmnet_linux.name = "vmnet1".to_string();
        let mut vmnet_win = interface(ConnectionType::Ethernet, "VMware Network Adapter VMnet1");
        vmnet_win.name = "virtualdevice".to_string();
        assert_eq!(
            NetworkChangeNotifier::connection_type_from_interface_list(&[vmnet_linux, vmnet_win]),
            ConnectionType::None
        );
    }

    #[test]
    fn get_address_map_owner_is_none_by_default() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        assert!(NetworkChangeNotifier::get_address_map_owner().is_none());
        assert!(NetworkChangeNotifier::get_address_map_owner().is_none());
    }

    #[test]
    fn get_connection_subtype() {
        // Without a notifier, the subtype is unknown.
        assert_eq!(
            NetworkChangeNotifier::get_connection_subtype(),
            ConnectionSubtype::Unknown
        );
    }

    #[test]
    fn trigger_non_system_dns_change() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestDnsObserver::default());
        let as_dyn: Rc<dyn DNSObserver> = observer.clone();
        NetworkChangeNotifier::add_dns_observer(&as_dyn);
        assert_eq!(0, observer.dns_changed_calls.get());
        NetworkChangeNotifier::trigger_non_system_dns_change();
        assert_eq!(1, observer.dns_changed_calls.get());
        NetworkChangeNotifier::remove_dns_observer(&as_dyn);
    }

    #[test]
    fn system_dns_change_reaches_the_dns_observers() {
        let state = Rc::new(TestState {
            connection_type: Cell::new(ConnectionType::Wifi),
            cost: Cell::new(None),
        });
        let dns = Rc::new(FakeDnsNotifier::default());
        let notifier = NetworkChangeNotifier::new(
            Box::new(TestBackend(state)),
            NetworkChangeCalculatorParams::default(),
            dns.clone(),
            true,
            TaskQueue::default(),
        );
        assert_eq!(1, dns.observer_count());
        let observer = Rc::new(TestDnsObserver::default());
        let as_dyn: Rc<dyn DNSObserver> = observer.clone();
        NetworkChangeNotifier::add_dns_observer(&as_dyn);
        let dns_as_notifier: Rc<dyn SystemDnsConfigChangeNotifier> = dns.clone();
        let observers = dns.observers.borrow().clone();
        assert_eq!(observers.len(), 1);
        for observer in observers {
            if let Some(observer) = observer.upgrade() {
                observer.on_system_dns_config_changed();
            }
        }
        assert_eq!(1, observer.dns_changed_calls.get());
        assert!(NetworkChangeNotifier::get_system_dns_config_notifier().is_some());
        drop(dns_as_notifier);
        drop(notifier);
        assert!(NetworkChangeNotifier::get_system_dns_config_notifier().is_none());
        assert_eq!(0, dns.observer_count());
        NetworkChangeNotifier::remove_dns_observer(&as_dyn);
    }

    #[test]
    fn trigger_connection_cost_change() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestConnectionCostObserver::default());
        let as_dyn: Rc<dyn ConnectionCostObserver> = observer.clone();
        NetworkChangeNotifier::add_connection_cost_observer(&as_dyn);
        assert!(observer.cost_changed_inputs.borrow().is_empty());
        NetworkChangeNotifier::notify_observers_of_connection_cost_change_for_tests(
            ConnectionCost::Metered,
        );
        assert_eq!(
            *observer.cost_changed_inputs.borrow(),
            [ConnectionCost::Metered]
        );
        NetworkChangeNotifier::remove_connection_cost_observer(&as_dyn);
        NetworkChangeNotifier::notify_observers_of_connection_cost_change_for_tests(
            ConnectionCost::Unmetered,
        );
        assert_eq!(observer.cost_changed_inputs.borrow().len(), 1);
    }

    #[test]
    fn connection_cost_defaults_to_cellular() {
        let (_notifier, state) = make_notifier(ConnectionType::Cellular4G);
        assert!(NetworkChangeNotifier::is_connection_cellular(
            NetworkChangeNotifier::get_connection_type()
        ));
        assert_eq!(
            ConnectionCost::Metered,
            NetworkChangeNotifier::get_connection_cost()
        );
        state.connection_type.set(ConnectionType::Wifi);
        assert!(!NetworkChangeNotifier::is_connection_cellular(
            NetworkChangeNotifier::get_connection_type()
        ));
        assert_eq!(
            ConnectionCost::Unmetered,
            NetworkChangeNotifier::get_connection_cost()
        );
    }

    #[test]
    fn set_connection_cost_and_notify_observers() {
        let (notifier, state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestConnectionCostObserver::default());
        let consistency = Rc::new(CostConsistencyObserver::default());
        let as_observer: Rc<dyn ConnectionCostObserver> = observer.clone();
        let as_consistency: Rc<dyn ConnectionCostObserver> = consistency.clone();
        NetworkChangeNotifier::add_connection_cost_observer(&as_observer);
        NetworkChangeNotifier::add_connection_cost_observer(&as_consistency);

        // Sets the cost, then tells the observers, as the mock does.
        state.cost.set(Some(ConnectionCost::Metered));
        NetworkChangeNotifier::notify_observers_of_connection_cost_change();
        assert_eq!(
            ConnectionCost::Metered,
            NetworkChangeNotifier::get_connection_cost()
        );
        assert_eq!(
            *observer.cost_changed_inputs.borrow(),
            [ConnectionCost::Metered]
        );
        assert_eq!(1, consistency.calls.get());

        state.cost.set(Some(ConnectionCost::Unmetered));
        NetworkChangeNotifier::notify_observers_of_connection_cost_change();
        assert_eq!(
            ConnectionCost::Unmetered,
            NetworkChangeNotifier::get_connection_cost()
        );
        assert_eq!(
            *observer.cost_changed_inputs.borrow(),
            [ConnectionCost::Metered, ConnectionCost::Unmetered]
        );
        assert_eq!(2, consistency.calls.get());

        NetworkChangeNotifier::remove_connection_cost_observer(&as_consistency);
        NetworkChangeNotifier::remove_connection_cost_observer(&as_observer);
        drop(notifier);
    }

    #[test]
    fn add_and_remove_low_latency_observer() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestLowLatencyObserver::default());
        let as_dyn: Rc<dyn LowLatencyNetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_low_latency_network_change_observer(&as_dyn);
        NetworkChangeNotifier::remove_low_latency_network_change_observer(&as_dyn);
        assert_eq!(0, observer.calls.get());
    }

    #[test]
    fn trigger_low_latency_network_change() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestLowLatencyObserver::default());
        let as_dyn: Rc<dyn LowLatencyNetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_low_latency_network_change_observer(&as_dyn);
        assert_eq!(0, observer.calls.get());
        NetworkChangeNotifier::notify_observers_of_low_latency_network_change_for_tests();
        assert_eq!(1, observer.calls.get());
        NetworkChangeNotifier::remove_low_latency_network_change_observer(&as_dyn);

        let canary = Rc::new(TestLowLatencyObserver::default());
        let as_canary: Rc<dyn LowLatencyNetworkChangeObserver> = canary.clone();
        NetworkChangeNotifier::add_low_latency_network_change_observer(&as_canary);
        NetworkChangeNotifier::notify_observers_of_low_latency_network_change_for_tests();
        assert_eq!(1, canary.calls.get());
        assert_eq!(1, observer.calls.get());
        NetworkChangeNotifier::remove_low_latency_network_change_observer(&as_canary);
    }

    #[test]
    fn low_latency_observer_triggered_on_ip_address_change() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestLowLatencyObserver::default());
        let as_dyn: Rc<dyn LowLatencyNetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_low_latency_network_change_observer(&as_dyn);
        NetworkChangeNotifier::notify_observers_of_ip_address_change_for_tests(
            IPAddressChangeType::Normal,
        );
        assert_eq!(1, observer.calls.get());
        NetworkChangeNotifier::remove_low_latency_network_change_observer(&as_dyn);
    }

    #[test]
    fn low_latency_observer_triggered_on_connection_type_change() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestLowLatencyObserver::default());
        let as_dyn: Rc<dyn LowLatencyNetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_low_latency_network_change_observer(&as_dyn);
        NetworkChangeNotifier::notify_observers_of_connection_type_change_for_tests(
            ConnectionType::Wifi,
        );
        assert_eq!(1, observer.calls.get());
        NetworkChangeNotifier::remove_low_latency_network_change_observer(&as_dyn);
    }

    #[test]
    fn low_latency_observer_no_debouncing() {
        let (_notifier, _state) = make_notifier(ConnectionType::Wifi);
        let observer = Rc::new(TestLowLatencyObserver::default());
        let as_dyn: Rc<dyn LowLatencyNetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_low_latency_network_change_observer(&as_dyn);
        assert_eq!(0, observer.calls.get());
        const NUM_NOTIFICATIONS: i32 = 5;
        for _ in 0..NUM_NOTIFICATIONS {
            NetworkChangeNotifier::notify_observers_of_low_latency_network_change_for_tests();
        }
        assert_eq!(NUM_NOTIFICATIONS, observer.calls.get());
        NetworkChangeNotifier::remove_low_latency_network_change_observer(&as_dyn);
    }

    #[test]
    fn calculator_announces_the_connection_after_its_delay() {
        let state = Rc::new(TestState {
            connection_type: Cell::new(ConnectionType::Wifi),
            cost: Cell::new(None),
        });
        let queue = TaskQueue::default();
        let params = NetworkChangeCalculatorParams {
            connection_type_offline_delay: TimeDelta::from_secs(1),
            ..NetworkChangeCalculatorParams::default()
        };
        let notifier = NetworkChangeNotifier::new(
            Box::new(TestBackend(state)),
            params,
            Rc::new(FakeDnsNotifier::default()),
            false,
            queue.clone(),
        );
        let observer = Rc::new(TestNetworkChangeObserver::default());
        let as_dyn: Rc<dyn NetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_network_change_observer(&as_dyn);

        NetworkChangeNotifier::notify_observers_of_connection_type_change_for_tests(
            ConnectionType::Wifi,
        );
        assert!(observer.changes.borrow().is_empty());
        assert_eq!(1, queue.pending_count());

        queue.fast_forward_by(TimeDelta::from_millis(999));
        assert!(observer.changes.borrow().is_empty());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(
            *observer.changes.borrow(),
            [ConnectionType::None, ConnectionType::Wifi]
        );
        assert_eq!(
            1,
            HISTOGRAMS.with(|h| h.count(
                "Net.NetworkChangeNotifier.NewConnectionType",
                ConnectionType::Wifi as i64
            ))
        );

        NetworkChangeNotifier::remove_network_change_observer(&as_dyn);
        drop(notifier);
        assert_eq!(0, queue.pending_count());
    }

    #[test]
    fn calculator_debounces_repeated_connection_types() {
        let state = Rc::new(TestState {
            connection_type: Cell::new(ConnectionType::Wifi),
            cost: Cell::new(None),
        });
        let queue = TaskQueue::default();
        let params = NetworkChangeCalculatorParams {
            connection_type_offline_delay: TimeDelta::from_secs(1),
            connection_type_online_delay: TimeDelta::from_secs(2),
            ..NetworkChangeCalculatorParams::default()
        };
        let notifier = NetworkChangeNotifier::new(
            Box::new(TestBackend(state)),
            params,
            Rc::new(FakeDnsNotifier::default()),
            false,
            queue.clone(),
        );
        let observer = Rc::new(TestNetworkChangeObserver::default());
        let as_dyn: Rc<dyn NetworkChangeObserver> = observer.clone();
        NetworkChangeNotifier::add_network_change_observer(&as_dyn);

        // Two changes before the delay: only the last one counts, and the timer
        // starts again from the second.
        NetworkChangeNotifier::notify_observers_of_connection_type_change_for_tests(
            ConnectionType::Wifi,
        );
        queue.fast_forward_by(TimeDelta::from_millis(500));
        NetworkChangeNotifier::notify_observers_of_connection_type_change_for_tests(
            ConnectionType::Ethernet,
        );
        queue.fast_forward_by(TimeDelta::from_millis(999));
        assert!(observer.changes.borrow().is_empty());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(
            *observer.changes.borrow(),
            [ConnectionType::None, ConnectionType::Ethernet]
        );

        NetworkChangeNotifier::remove_network_change_observer(&as_dyn);
        drop(notifier);
    }

    #[test]
    fn connection_type_and_change_type_names() {
        assert_eq!(
            NetworkChangeNotifier::connection_type_to_string(ConnectionType::Cellular2G),
            "CONNECTION_2G"
        );
        assert_eq!(
            NetworkChangeNotifier::connection_type_to_string(ConnectionType::None),
            "CONNECTION_NONE"
        );
        assert_eq!(
            NetworkChangeNotifier::ip_address_change_type_to_string(
                IPAddressChangeType::Ipv6Tempaddr
            ),
            "IP_ADDRESS_CHANGE_IPV6_TEMPADDR"
        );
    }

    #[test]
    fn fallback_cost_and_cellular_types() {
        assert_eq!(
            NetworkChangeNotifier::get_fallback_connection_cost(ConnectionType::Cellular5G),
            ConnectionCost::Metered
        );
        assert_eq!(
            NetworkChangeNotifier::get_fallback_connection_cost(ConnectionType::Bluetooth),
            ConnectionCost::Unmetered
        );
        assert!(!NetworkChangeNotifier::is_connection_cellular(
            ConnectionType::Bluetooth
        ));
        assert!(NetworkChangeNotifier::is_connection_cellular(
            ConnectionType::Cellular3G
        ));
    }

    #[test]
    fn disable_for_test_hides_and_restores_the_notifier() {
        let (notifier, _state) = make_notifier(ConnectionType::Wifi);
        assert_eq!(
            ConnectionType::Wifi,
            NetworkChangeNotifier::get_connection_type()
        );
        {
            let _disabled = DisableForTest::new();
            assert_eq!(
                ConnectionType::Unknown,
                NetworkChangeNotifier::get_connection_type()
            );
        }
        assert_eq!(
            ConnectionType::Wifi,
            NetworkChangeNotifier::get_connection_type()
        );
        drop(notifier);
        assert_eq!(
            ConnectionType::Unknown,
            NetworkChangeNotifier::get_connection_type()
        );
    }

    #[test]
    fn create_if_needed_uses_the_platform_default_once() {
        let state = Rc::new(TestState {
            connection_type: Cell::new(ConnectionType::Wifi),
            cost: Cell::new(None),
        });
        let made = Cell::new(false);
        let notifier = NetworkChangeNotifier::create_if_needed(
            ConnectionType::None,
            ConnectionSubtype::None,
            |_, _| {
                made.set(true);
                Some(NetworkChangeNotifier::new(
                    Box::new(TestBackend(state.clone())),
                    NetworkChangeCalculatorParams::default(),
                    Rc::new(FakeDnsNotifier::default()),
                    true,
                    TaskQueue::default(),
                ))
            },
        );
        assert!(notifier.is_some());
        assert!(made.get());
        let second = NetworkChangeNotifier::create_if_needed(
            ConnectionType::None,
            ConnectionSubtype::None,
            |_, _| panic!("a notifier exists, so none is made"),
        );
        assert!(second.is_none());
    }

    #[test]
    fn create_mock_if_needed_calls_the_dns_maker_only_when_needed() {
        let mock =
            NetworkChangeNotifier::create_mock_if_needed(|| Rc::new(FakeDnsNotifier::default()));
        assert!(mock.is_some());
        assert_eq!(
            ConnectionType::Unknown,
            NetworkChangeNotifier::get_connection_type()
        );
        let again = NetworkChangeNotifier::create_mock_if_needed(|| {
            panic!("a notifier exists, so the DNS notifier is not made")
        });
        assert!(again.is_none());
        drop(mock);
    }
}
