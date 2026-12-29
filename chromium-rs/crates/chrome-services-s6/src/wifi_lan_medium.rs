// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_lan_medium.{h,cc}`.
//!
//! The C++ class blocks the calling thread while a mojo call on a background
//! sequence completes. The mojo handles of this tree (data pipes, remotes) are
//! `Rc`-based and cannot be shared with another thread, so the port runs on the
//! calling thread. The blocking calls (`connect_to_service`,
//! `listen_for_service`) return when the socket factory answers during the
//! call. The asynchronous calls (`connect_to_service_async`,
//! `connect_to_service_at_async`, `listen_for_service_async`) return at once,
//! and run their callback when the factory answers. The steps of the C++
//! callback chains (`DoConnect`, `OnConnect`, and the listen chain) run in the
//! same order, one after another.
//!
//! The Nearby `api::WifiLanMedium` interface, its `NsdServiceInfo`,
//! `CancellationFlag` and `DiscoveredServiceCallback` are not in the source
//! tree. The small types below have the members that this class uses.
//!
//! `LOG` and `VLOG` are not ported. `NOTIMPLEMENTED()` does nothing here.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

use chrome_services_s3::sharing::nearby::platform::wifi_lan_server_socket::{
    FirewallHoleRemote, ServerSocketParameters, TcpServerSocketRemote, WifiLanServerSocket,
};
use chrome_services_s3::sharing::nearby::platform::wifi_lan_socket::{
    ConnectedSocketParameters, TcpConnectedSocketRemote, WifiLanSocket,
};
use chromeos_ash_s16::tcp_server_socket_port::TcpServerSocketPort;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::mdns::{
    MdnsObserver, NsdServiceInfo as MojomNsdServiceInfo,
};
use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config::{
    FilterType, NetworkFilter,
};
use chromium_mojom::chromeos::services::network_config::public::mojom::network_types::NetworkType;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::OK;
use net_base_s4::address_list::AddressList;

/// `kConnectTimeout`: the longest connection attempt. The default network
/// timeout takes over two minutes.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// `kBacklog`: the queue of pending connection requests of a server socket.
const BACKLOG: u32 = 10;

/// `kServiceTypeSuffix`.
const SERVICE_TYPE_SUFFIX: &str = "local";

/// The name of the histogram of `ConnectResult`.
const CONNECT_RESULT_HISTOGRAM: &str = "Nearby.Connections.WifiLan.ConnectResult";

/// The name of the histogram of `ListenResult`.
const LISTEN_RESULT_HISTOGRAM: &str = "Nearby.Connections.WifiLan.ListenResult";

/// `api::CancellationFlag`. Its header is not in the source tree. The flag is
/// set from one thread and read by the connect call.
#[derive(Debug, Default)]
pub struct CancellationFlag {
    cancelled: Cell<bool>,
}

impl CancellationFlag {
    /// `CancellationFlag()`: not cancelled.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Cancel()`.
    pub fn cancel(&self) {
        self.cancelled.set(true);
    }

    /// `Cancelled()`.
    pub fn cancelled(&self) -> bool {
        self.cancelled.get()
    }
}

/// `api::NsdServiceInfo`. Its header is not in the source tree. The members are
/// the ones that this class uses. An IP address and a TXT record value are
/// bytes, as the C++ strings are: a found service keeps the text of its
/// address, and a remote service keeps the four bytes of its address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NsdServiceInfo {
    service_name: String,
    service_type: String,
    ip_address: Vec<u8>,
    port: i32,
    txt_records: BTreeMap<String, Vec<u8>>,
}

impl NsdServiceInfo {
    /// `SetServiceName()`.
    pub fn set_service_name(&mut self, service_name: String) {
        self.service_name = service_name;
    }

    /// `GetServiceName()`.
    pub fn get_service_name(&self) -> &str {
        &self.service_name
    }

    /// `SetServiceType()`.
    pub fn set_service_type(&mut self, service_type: String) {
        self.service_type = service_type;
    }

    /// `GetServiceType()`.
    pub fn get_service_type(&self) -> &str {
        &self.service_type
    }

    /// `SetIPAddress()`.
    pub fn set_ip_address(&mut self, ip_address: Vec<u8>) {
        self.ip_address = ip_address;
    }

    /// `GetIPAddress()`. Empty when no address was set.
    pub fn get_ip_address(&self) -> &[u8] {
        &self.ip_address
    }

    /// `SetPort()`.
    pub fn set_port(&mut self, port: i32) {
        self.port = port;
    }

    /// `GetPort()`. Zero when no port was set.
    pub fn get_port(&self) -> i32 {
        self.port
    }

    /// `SetTxtRecord()`.
    pub fn set_txt_record(&mut self, key: String, value: Vec<u8>) {
        self.txt_records.insert(key, value);
    }

    /// `GetTxtRecord()`. Empty when the key is not set.
    pub fn get_txt_record(&self, key: &str) -> &[u8] {
        self.txt_records.get(key).map_or(&[], Vec::as_slice)
    }
}

/// `api::WifiLanMedium::DiscoveredServiceCallback`: the two functions that a
/// discovery session calls. They are shared, so the table can hand out a copy
/// before it calls one, and a callback may call back into the medium.
#[derive(Clone)]
pub struct DiscoveredServiceCallback {
    /// `service_discovered_cb`.
    pub service_discovered_cb: Rc<dyn Fn(&NsdServiceInfo)>,
    /// `service_lost_cb`.
    pub service_lost_cb: Rc<dyn Fn(&NsdServiceInfo)>,
}

/// `ConnectResult`: the values are persisted to UMA. Keep them in sync with
/// `NearbyConnectionsWifiLanConnectResult` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConnectResult {
    /// `kSuccess`.
    Success = 0,
    /// `kCanceled`.
    Canceled = 1,
    /// `kErrorFailedToCreateTcpSocket`.
    ErrorFailedToCreateTcpSocket = 2,
}

/// `ListenResult`: the values are persisted to UMA. Keep them in sync with
/// `NearbyConnectionsWifiLanListenResult` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ListenResult {
    /// `kSuccess`.
    Success = 0,
    /// `kCanceled`.
    Canceled = 1,
    /// `kErrorInvalidPort`.
    ErrorInvalidPort = 2,
    /// `kErrorFetchIpFailedToGetNetworkStateList`.
    ErrorFetchIpFailedToGetNetworkStateList = 3,
    /// `kErrorFetchIpFailedToGetManagedProperties`.
    ErrorFetchIpFailedToGetManagedProperties = 4,
    /// `kErrorFetchIpMissingIpConfigs`.
    ErrorFetchIpMissingIpConfigs = 5,
    /// `kErrorFetchIpNoValidLocalIpAddress`.
    ErrorFetchIpNoValidLocalIpAddress = 6,
    /// `kErrorFailedToCreateTcpServerSocket`.
    ErrorFailedToCreateTcpServerSocket = 7,
    /// `kErrorUnexpectedTcpServerSocketIpEndpoint`.
    ErrorUnexpectedTcpServerSocketIpEndpoint = 8,
    /// `kErrorFailedToCreateFirewallHole`.
    ErrorFailedToCreateFirewallHole = 9,
}

/// The connected socket that `CreateTCPConnectedSocket()` made.
pub struct ConnectedSocket {
    /// `local_addr`.
    pub local_addr: IPEndPoint,
    /// `peer_addr`.
    pub peer_addr: IPEndPoint,
    /// `tcp_connected_socket`.
    pub tcp_connected_socket: Box<dyn TcpConnectedSocketRemote>,
    /// `receive_stream`.
    pub receive_stream: DataPipeConsumer,
    /// `send_stream`.
    pub send_stream: DataPipeProducer,
}

/// The result of `TcpSocketFactory::CreateTCPConnectedSocket()`, as its
/// callback gets it. `connected` is set only with a result of `net::OK`.
pub struct ConnectedSocketOutcome {
    /// `result`.
    pub result: i32,
    /// The socket and its streams.
    pub connected: Option<ConnectedSocket>,
}

/// The server socket that `CreateTCPServerSocket()` made.
pub struct ServerSocketCreated {
    /// `local_addr`.
    pub local_addr: IPEndPoint,
    /// `tcp_server_socket`.
    pub tcp_server_socket: Box<dyn TcpServerSocketRemote>,
}

/// The result of `TcpSocketFactory::CreateTCPServerSocket()`, as its callback
/// gets it. `created` is set only with a result of `net::OK`.
pub struct ServerSocketOutcome {
    /// `result`.
    pub result: i32,
    /// The server socket and its local address.
    pub created: Option<ServerSocketCreated>,
}

/// `sharing::mojom::TcpSocketFactory`: the calls that this class makes. Each
/// call returns the result that its callback would have passed.
pub trait TcpSocketFactory {
    /// `CreateTCPConnectedSocket(timeout, nullopt, remote_addr_list, ...)`.
    fn create_tcp_connected_socket(
        &self,
        timeout: Duration,
        remote_addr_list: &AddressList,
    ) -> ConnectedSocketOutcome;

    /// `CreateTCPServerSocket(local_addr, port, backlog, ...)`.
    fn create_tcp_server_socket(
        &self,
        local_addr: &IPAddress,
        port: TcpServerSocketPort,
        backlog: u32,
    ) -> ServerSocketOutcome;

    /// `CreateTCPConnectedSocket(...)` with its callback. The callback may run
    /// after this call returns, as the mojo reply does. The default body runs
    /// the callback at once, with the outcome of `create_tcp_connected_socket`.
    fn create_tcp_connected_socket_async(
        &self,
        timeout: Duration,
        remote_addr_list: &AddressList,
        on_done: Box<dyn FnOnce(ConnectedSocketOutcome)>,
    ) {
        on_done(self.create_tcp_connected_socket(timeout, remote_addr_list));
    }

    /// `CreateTCPServerSocket(...)` with its callback. The callback may run
    /// after this call returns. The default body runs the callback at once,
    /// with the outcome of `create_tcp_server_socket`.
    fn create_tcp_server_socket_async(
        &self,
        local_addr: &IPAddress,
        port: TcpServerSocketPort,
        backlog: u32,
        on_done: Box<dyn FnOnce(ServerSocketOutcome)>,
    ) {
        on_done(self.create_tcp_server_socket(local_addr, port, backlog));
    }
}

/// `sharing::mojom::FirewallHoleFactory`: the call that this class makes.
pub trait FirewallHoleFactory {
    /// `OpenFirewallHole(port, callback)`. `None` is the null remote.
    fn open_firewall_hole(&self, port: TcpServerSocketPort) -> Option<Box<dyn FirewallHoleRemote>>;
}

/// The fields of `NetworkStateProperties` that this class reads.
pub struct NetworkStateSummary {
    /// `guid`.
    pub guid: String,
}

/// The fields of `IPConfigProperties` that this class reads.
pub struct IpConfigSummary {
    /// `ip_address`: the IP literal, if the config has one.
    pub ip_address: Option<String>,
}

/// The fields of `ManagedProperties` that this class reads.
pub struct ManagedPropertiesSummary {
    /// `ip_configs`. `None` when the properties have none.
    pub ip_configs: Option<Vec<IpConfigSummary>>,
}

/// `chromeos::network_config::mojom::CrosNetworkConfig`: the calls that this
/// class makes. A failed call returns `None`, as a null pointer does in C++.
pub trait CrosNetworkConfig {
    /// `GetNetworkStateList(filter, callback)`.
    fn get_network_state_list(&self, filter: &NetworkFilter) -> Vec<NetworkStateSummary>;

    /// `GetManagedProperties(guid, callback)`.
    fn get_managed_properties(&self, guid: &str) -> Option<ManagedPropertiesSummary>;
}

/// `sharing::mojom::MdnsManager`: the calls that this class makes, as their
/// results. The observer is `MdnsObserver` of the mojom bindings.
pub trait MdnsManager {
    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: Rc<dyn MdnsObserver>);

    /// `StartDiscoverySession(service_type, &success)`.
    fn start_discovery_session(&self, service_type: &str) -> bool;

    /// `StopDiscoverySession(service_type, &success)`.
    fn stop_discovery_session(&self, service_type: &str) -> bool;
}

/// The discovery sessions of the medium, keyed by the long service type.
type DiscoveryTable = BTreeMap<String, DiscoveredServiceCallback>;

/// `nearby::chrome::WifiLanMedium`.
///
/// The C++ class is used from several threads, and each call blocks until its
/// result is there. A call that is waiting when the medium is destroyed gets
/// no socket. Here a call that is waiting is an asynchronous call, which keeps
/// its callback until the factory answers, and destroying the medium runs that
/// callback with `None`.
pub struct WifiLanMedium {
    /// The queue that the sockets of this medium are attached to.
    task_queue: TaskQueue,
    /// The histograms that the connect and listen results are recorded in.
    histograms: Histograms,
    /// `socket_factory_`.
    socket_factory: Rc<dyn TcpSocketFactory>,
    /// `cros_network_config_`.
    cros_network_config: Rc<dyn CrosNetworkConfig>,
    /// `firewall_hole_factory_`.
    firewall_hole_factory: Rc<dyn FirewallHoleFactory>,
    /// `mdns_manager_`. `None` when the manager was not bound. The observer is
    /// bound exactly when the manager is given.
    mdns_manager: Option<Rc<dyn MdnsManager>>,
    /// `discovery_callbacks_`. Shared with the observer, which holds a `Weak`.
    discovery_callbacks: Rc<RefCell<DiscoveryTable>>,
    /// The calls that have not finished. Shared with the callbacks that the
    /// socket factory keeps.
    pending: Rc<PendingCalls>,
    /// The number of the next call.
    next_event_id: Cell<u64>,
}

/// The callback of `connect_to_service_async()`. It gets the socket, or `None`
/// when the call fails or is canceled.
pub type ConnectDone = Box<dyn FnOnce(Option<WifiLanSocket>)>;

/// The callback of `listen_for_service_async()`. It gets the server socket, or
/// `None` when the call fails.
pub type ListenDone = Box<dyn FnOnce(Option<WifiLanServerSocket>)>;

/// The calls of the medium that have not finished. The two sets are the C++
/// `pending_connect_waitable_events_` and `pending_listen_waitable_events_`.
/// An asynchronous call also keeps its callback here, so that destroying the
/// medium can finish it. The factory's callbacks hold a `Weak` reference to
/// this table, so a completion that comes after the medium is gone finds no
/// call.
#[derive(Default)]
struct PendingCalls {
    connects: RefCell<BTreeSet<u64>>,
    listens: RefCell<BTreeSet<u64>>,
    connect_callbacks: RefCell<BTreeMap<u64, ConnectDone>>,
    listen_callbacks: RefCell<BTreeMap<u64, ListenDone>>,
}

/// `FinishConnectAttempt(event, result)`. The result is recorded once. An event
/// that is not pending is ignored. Otherwise the callback of the call, if it
/// has one, is returned, so that the caller runs it outside any borrow.
fn finish_connect_attempt(
    pending: &PendingCalls,
    histograms: &Histograms,
    event: u64,
    result: ConnectResult,
) -> Option<ConnectDone> {
    if !pending.connects.borrow_mut().remove(&event) {
        return None;
    }
    histograms.record(CONNECT_RESULT_HISTOGRAM, i64::from(result as i32));
    pending.connect_callbacks.borrow_mut().remove(&event)
}

/// `FinishListenAttempt(event, result)`, as `finish_connect_attempt`.
fn finish_listen_attempt(
    pending: &PendingCalls,
    histograms: &Histograms,
    event: u64,
    result: ListenResult,
) -> Option<ListenDone> {
    if !pending.listens.borrow_mut().remove(&event) {
        return None;
    }
    histograms.record(LISTEN_RESULT_HISTOGRAM, i64::from(result as i32));
    pending.listen_callbacks.borrow_mut().remove(&event)
}

/// `OnConnect(...)`. A result other than `net::OK` fails the attempt. A success
/// without a socket also fails it, so no missing value is used.
fn connect_result(
    outcome: ConnectedSocketOutcome,
) -> (ConnectResult, Option<ConnectedSocketParameters>) {
    match (outcome.result == OK, outcome.connected) {
        (true, Some(connected)) => (
            ConnectResult::Success,
            Some(ConnectedSocketParameters {
                tcp_connected_socket: connected.tcp_connected_socket,
                receive_stream: connected.receive_stream,
                send_stream: connected.send_stream,
            }),
        ),
        _ => (ConnectResult::ErrorFailedToCreateTcpSocket, None),
    }
}

/// `OnTcpServerSocketCreated` and `OnFirewallHoleCreated`: the server socket
/// and its firewall hole, or the `ListenResult` of the step that failed.
fn listen_socket_parameters(
    firewall_hole_factory: &dyn FirewallHoleFactory,
    tcp_port: TcpServerSocketPort,
    ip_address: &IPAddress,
    outcome: ServerSocketOutcome,
) -> Result<ServerSocketParameters, ListenResult> {
    let created = match (outcome.result == OK, outcome.created) {
        (true, Some(created)) => created,
        _ => return Err(ListenResult::ErrorFailedToCreateTcpServerSocket),
    };
    if *created.local_addr.address() != *ip_address || created.local_addr.port() != tcp_port.port()
    {
        return Err(ListenResult::ErrorUnexpectedTcpServerSocketIpEndpoint);
    }

    let firewall_hole = firewall_hole_factory
        .open_firewall_hole(tcp_port)
        .ok_or(ListenResult::ErrorFailedToCreateFirewallHole)?;
    Ok(ServerSocketParameters {
        local_end_point: created.local_addr,
        tcp_server_socket: created.tcp_server_socket,
        firewall_hole,
    })
}

/// The `ListenResult` of a listen attempt, with the parameters when it succeeded.
fn listen_outcome(
    result: Result<ServerSocketParameters, ListenResult>,
) -> (ListenResult, Option<ServerSocketParameters>) {
    match result {
        Ok(parameters) => (ListenResult::Success, Some(parameters)),
        Err(listen_result) => (listen_result, None),
    }
}

/// The `MdnsObserver` of the medium. It holds only a `Weak` reference, so the
/// manager does not keep the medium alive. Once the medium is destroyed, its
/// events are dropped, as the C++ unbound receiver drops them.
struct MdnsObserverTarget {
    discovery_callbacks: Weak<RefCell<DiscoveryTable>>,
}

impl MdnsObserver for MdnsObserverTarget {
    fn service_found(&self, service_info: MojomNsdServiceInfo) {
        if let Some(discovery_callbacks) = self.discovery_callbacks.upgrade() {
            on_service_found(&discovery_callbacks, service_info);
        }
    }

    fn service_lost(&self, service_info: MojomNsdServiceInfo) {
        if let Some(discovery_callbacks) = self.discovery_callbacks.upgrade() {
            on_service_lost(&discovery_callbacks, service_info);
        }
    }
}

impl WifiLanMedium {
    /// `WifiLanMedium(socket_factory, cros_network_config, firewall_hole_factory,
    /// mdns_manager)`. The C++ constructor adds the observer when the manager
    /// is bound.
    pub fn new(
        task_queue: TaskQueue,
        histograms: Histograms,
        socket_factory: Rc<dyn TcpSocketFactory>,
        cros_network_config: Rc<dyn CrosNetworkConfig>,
        firewall_hole_factory: Rc<dyn FirewallHoleFactory>,
        mdns_manager: Option<Rc<dyn MdnsManager>>,
    ) -> Self {
        let discovery_callbacks = Rc::new(RefCell::new(DiscoveryTable::new()));
        if let Some(manager) = &mdns_manager {
            manager.add_observer(Rc::new(MdnsObserverTarget {
                discovery_callbacks: Rc::downgrade(&discovery_callbacks),
            }));
        }
        Self {
            task_queue,
            histograms,
            socket_factory,
            cros_network_config,
            firewall_hole_factory,
            mdns_manager,
            discovery_callbacks,
            pending: Rc::new(PendingCalls::default()),
            next_event_id: Cell::new(0),
        }
    }

    /// `IsNetworkConnected()`: always true, as on ChromeOS.
    pub fn is_network_connected(&self) -> bool {
        true
    }

    /// `ConnectToService(remote_service_info, cancellation_flag)`.
    pub fn connect_to_service(
        &self,
        remote_service_info: &NsdServiceInfo,
        cancellation_flag: Option<&CancellationFlag>,
    ) -> Option<WifiLanSocket> {
        if is_cancelled(cancellation_flag) {
            return None;
        }
        self.connect_to_service_at(
            remote_service_info.get_ip_address(),
            remote_service_info.get_port(),
            cancellation_flag,
        )
    }

    /// `ConnectToService(ip_address, port, cancellation_flag)`. The port is
    /// truncated to 16 bits, as the C++ implicit conversion does.
    ///
    /// This call returns only when the socket factory answers during the call.
    /// A factory that answers later is used through
    /// `connect_to_service_at_async`.
    pub fn connect_to_service_at(
        &self,
        ip_address: &[u8],
        port: i32,
        cancellation_flag: Option<&CancellationFlag>,
    ) -> Option<WifiLanSocket> {
        let ip = IPAddress::new(ip_address);
        let address_list = AddressList::create_from_ip_address(&ip, port as u16);

        let parameters = self.do_connect(&address_list);
        if is_cancelled(cancellation_flag) {
            return None;
        }
        let parameters = parameters?;
        Some(WifiLanSocket::new(
            parameters,
            self.task_queue.clone(),
            self.histograms.clone(),
        ))
    }

    /// `DoConnect(address_list, ...)` for a factory that answers during the
    /// call. The attempt is finished at once, so it has no callback.
    fn do_connect(&self, address_list: &AddressList) -> Option<ConnectedSocketParameters> {
        let event = self.new_event();
        self.pending.connects.borrow_mut().insert(event);
        let outcome = self
            .socket_factory
            .create_tcp_connected_socket(CONNECT_TIMEOUT, address_list);
        let (result, parameters) = connect_result(outcome);
        finish_connect_attempt(&self.pending, &self.histograms, event, result);
        parameters
    }

    /// `ConnectToService(remote_service_info, cancellation_flag)`, with the
    /// result passed to `on_done` instead of returned. The C++ call blocks
    /// until the connection is made or has failed. Here the socket factory
    /// may answer later, so `on_done` runs when it does. If the medium is
    /// destroyed first, `on_done` runs with `None`, as the C++ call returns
    /// null after `Shutdown()`.
    pub fn connect_to_service_async(
        &self,
        remote_service_info: &NsdServiceInfo,
        cancellation_flag: Option<Rc<CancellationFlag>>,
        on_done: ConnectDone,
    ) {
        if is_cancelled(cancellation_flag.as_deref()) {
            on_done(None);
            return;
        }
        self.connect_to_service_at_async(
            remote_service_info.get_ip_address(),
            remote_service_info.get_port(),
            cancellation_flag,
            on_done,
        );
    }

    /// `ConnectToService(ip_address, port, cancellation_flag)`, as
    /// `connect_to_service_async`.
    pub fn connect_to_service_at_async(
        &self,
        ip_address: &[u8],
        port: i32,
        cancellation_flag: Option<Rc<CancellationFlag>>,
        on_done: ConnectDone,
    ) {
        let ip = IPAddress::new(ip_address);
        let address_list = AddressList::create_from_ip_address(&ip, port as u16);

        let event = self.new_event();
        self.pending.connects.borrow_mut().insert(event);
        self.pending
            .connect_callbacks
            .borrow_mut()
            .insert(event, on_done);

        let pending = Rc::downgrade(&self.pending);
        let histograms = self.histograms.clone();
        let task_queue = self.task_queue.clone();
        self.socket_factory.create_tcp_connected_socket_async(
            CONNECT_TIMEOUT,
            &address_list,
            Box::new(move |outcome| {
                let Some(pending) = pending.upgrade() else {
                    return;
                };
                let (result, parameters) = connect_result(outcome);
                let Some(on_done) = finish_connect_attempt(&pending, &histograms, event, result)
                else {
                    return;
                };
                // The result is recorded before the cancellation is checked,
                // as in C++. A canceled call gives no socket.
                let socket = match parameters {
                    Some(parameters) if !is_cancelled(cancellation_flag.as_deref()) => {
                        Some(WifiLanSocket::new(parameters, task_queue, histograms))
                    }
                    _ => None,
                };
                on_done(socket);
            }),
        );
    }

    /// `ListenForService(port)`. This call returns only when the socket factory
    /// answers during the call. A factory that answers later is used through
    /// `listen_for_service_async`.
    pub fn listen_for_service(&self, port: i32) -> Option<WifiLanServerSocket> {
        let event = self.new_event();
        self.pending.listens.borrow_mut().insert(event);
        let result = self
            .listen_prepare(port)
            .and_then(|(tcp_port, ip_address)| {
                let outcome =
                    self.socket_factory
                        .create_tcp_server_socket(&ip_address, tcp_port, BACKLOG);
                listen_socket_parameters(
                    self.firewall_hole_factory.as_ref(),
                    tcp_port,
                    &ip_address,
                    outcome,
                )
            });
        let (listen_result, parameters) = listen_outcome(result);
        finish_listen_attempt(&self.pending, &self.histograms, event, listen_result);
        parameters.map(|parameters| {
            WifiLanServerSocket::new(parameters, self.task_queue.clone(), self.histograms.clone())
        })
    }

    /// `ListenForService(port)`, with the result passed to `on_done` instead of
    /// returned. As `connect_to_service_async`, `on_done` runs with `None`
    /// when the medium is destroyed first.
    pub fn listen_for_service_async(&self, port: i32, on_done: ListenDone) {
        let event = self.new_event();
        self.pending.listens.borrow_mut().insert(event);
        self.pending
            .listen_callbacks
            .borrow_mut()
            .insert(event, on_done);

        let (tcp_port, ip_address) = match self.listen_prepare(port) {
            Ok(prepared) => prepared,
            Err(listen_result) => {
                if let Some(on_done) =
                    finish_listen_attempt(&self.pending, &self.histograms, event, listen_result)
                {
                    on_done(None);
                }
                return;
            }
        };

        let pending = Rc::downgrade(&self.pending);
        let histograms = self.histograms.clone();
        let task_queue = self.task_queue.clone();
        let firewall_hole_factory = self.firewall_hole_factory.clone();
        self.socket_factory.create_tcp_server_socket_async(
            &ip_address,
            tcp_port,
            BACKLOG,
            Box::new(move |outcome| {
                let Some(pending) = pending.upgrade() else {
                    return;
                };
                let result = listen_socket_parameters(
                    firewall_hole_factory.as_ref(),
                    tcp_port,
                    &ip_address,
                    outcome,
                );
                let (listen_result, parameters) = listen_outcome(result);
                let Some(on_done) =
                    finish_listen_attempt(&pending, &histograms, event, listen_result)
                else {
                    return;
                };
                on_done(parameters.map(|parameters| {
                    WifiLanServerSocket::new(parameters, task_queue, histograms)
                }));
            }),
        );
    }

    /// The steps of `DoListenForService` before the TCP server socket is
    /// created: the port, then the local IP address. Each step that fails gives
    /// the `ListenResult` that the C++ reports for it.
    fn listen_prepare(&self, port: i32) -> Result<(TcpServerSocketPort, IPAddress), ListenResult> {
        // TcpServerSocketPort enforces the restrictions on the port number. A
        // port of 0 means a random port from the acceptable range.
        let tcp_port = if port == 0 {
            TcpServerSocketPort::random()
        } else {
            TcpServerSocketPort::from_int(port).ok_or(ListenResult::ErrorInvalidPort)?
        };

        // Local IP fetching: step 1) the first active network.
        let filter = NetworkFilter {
            filter: FilterType::kActive,
            network_type: NetworkType::kAll,
            limit: 1,
        };
        let network_states = self.cros_network_config.get_network_state_list(&filter);
        let first_network = network_states
            .first()
            .ok_or(ListenResult::ErrorFetchIpFailedToGetNetworkStateList)?;

        // Step 2) the properties of that network, by GUID.
        let properties = self
            .cros_network_config
            .get_managed_properties(&first_network.guid)
            .ok_or(ListenResult::ErrorFetchIpFailedToGetManagedProperties)?;
        let ip_configs = properties
            .ip_configs
            .filter(|ip_configs| !ip_configs.is_empty())
            .ok_or(ListenResult::ErrorFetchIpMissingIpConfigs)?;

        // Step 3) the first valid IPv4 address.
        let ip_address = local_ipv4_address(&ip_configs)
            .ok_or(ListenResult::ErrorFetchIpNoValidLocalIpAddress)?;
        Ok((tcp_port, ip_address))
    }

    /// `StartDiscovery(service_type, callback)`.
    pub fn start_discovery(&self, service_type: &str, callback: DiscoveredServiceCallback) -> bool {
        // The observer is bound only with a manager, so a missing manager is the
        // C++ check that the observer is bound.
        let Some(manager) = self.mdns_manager.as_ref() else {
            return false;
        };
        // The manager expects the long service type, with the suffix.
        let long_type = long_service_type(service_type);
        let success = manager.start_discovery_session(&long_type);
        if success {
            self.discovery_callbacks
                .borrow_mut()
                .insert(long_type, callback);
        }
        success
    }

    /// `StopDiscovery(service_type)`.
    pub fn stop_discovery(&self, service_type: &str) -> bool {
        let long_type = long_service_type(service_type);
        if !self.discovery_callbacks.borrow().contains_key(&long_type) {
            return false;
        }
        let Some(manager) = self.mdns_manager.as_ref() else {
            return false;
        };
        let success = manager.stop_discovery_session(&long_type);
        if success {
            self.discovery_callbacks.borrow_mut().remove(&long_type);
        }
        success
    }

    /// `GetDynamicPortRange()`.
    pub fn get_dynamic_port_range(&self) -> Option<(i32, i32)> {
        Some((
            i32::from(TcpServerSocketPort::MIN),
            i32::from(TcpServerSocketPort::MAX),
        ))
    }

    /// `StartAdvertising()`: not implemented, and it returns `false`.
    pub fn start_advertising(&self, _nsd_service_info: &NsdServiceInfo) -> bool {
        false
    }

    /// `StopAdvertising()`: not implemented, and it returns `false`.
    pub fn stop_advertising(&self, _nsd_service_info: &NsdServiceInfo) -> bool {
        false
    }

    /// Takes the next event number.
    fn new_event(&self) -> u64 {
        let event = self.next_event_id.get();
        self.next_event_id.set(event.wrapping_add(1));
        event
    }
}

impl Drop for WifiLanMedium {
    /// `~WifiLanMedium()` and `Shutdown()`. The discovery sessions are
    /// cleared, and every pending connect and listen call is finished as
    /// canceled. A call that has a callback runs it with `None`. The mojo
    /// remotes are released when the fields are dropped, after this body.
    fn drop(&mut self) {
        // The table is taken out, and the borrow ends, before its callbacks are
        // dropped, since a drop can run code.
        let discovery_callbacks = std::mem::take(&mut *self.discovery_callbacks.borrow_mut());
        drop(discovery_callbacks);

        let connects: Vec<u64> = self.pending.connects.borrow().iter().copied().collect();
        for event in connects {
            if let Some(on_done) = finish_connect_attempt(
                &self.pending,
                &self.histograms,
                event,
                ConnectResult::Canceled,
            ) {
                on_done(None);
            }
        }

        let listens: Vec<u64> = self.pending.listens.borrow().iter().copied().collect();
        for event in listens {
            if let Some(on_done) = finish_listen_attempt(
                &self.pending,
                &self.histograms,
                event,
                ListenResult::Canceled,
            ) {
                on_done(None);
            }
        }
    }
}

/// `cancellation_flag && cancellation_flag->Cancelled()`.
fn is_cancelled(cancellation_flag: Option<&CancellationFlag>) -> bool {
    cancellation_flag.is_some_and(CancellationFlag::cancelled)
}

/// The first address of `ip_configs` that is a valid, non-loopback, non-zero
/// IPv4 address. The entries that fail any of these checks are skipped.
fn local_ipv4_address(ip_configs: &[IpConfigSummary]) -> Option<IPAddress> {
    ip_configs.iter().find_map(|ip_config| {
        let literal = ip_config.ip_address.as_deref()?;
        let mut ip = IPAddress::default();
        if !ip.assign_from_ip_literal(literal) {
            return None;
        }
        (ip.is_valid() && ip.is_ipv4() && !ip.is_loopback() && !ip.is_zero()).then_some(ip)
    })
}

/// `LongServiceType()`: the type that the manager expects, with the suffix.
///
/// # Panics
///
/// Panics if the type already has the suffix, as the C++ `CHECK` does.
fn long_service_type(service_type: &str) -> String {
    assert!(
        !service_type.ends_with(SERVICE_TYPE_SUFFIX),
        "the service type must not have the suffix"
    );
    format!("{service_type}{SERVICE_TYPE_SUFFIX}")
}

/// `ShortServiceType()`: the type without the suffix.
///
/// # Panics
///
/// Panics if the type does not have the suffix, as the C++ `CHECK` does. Every
/// caller passes a type that is a key of the discovery table, and those keys
/// have the suffix.
fn short_service_type(service_type: &str) -> String {
    let short = service_type.strip_suffix(SERVICE_TYPE_SUFFIX);
    assert!(short.is_some(), "the service type must have the suffix");
    short.unwrap_or_default().to_string()
}

/// `ServiceFound(service_info)`: calls the discovery callback of the type.
fn on_service_found(
    discovery_callbacks: &RefCell<DiscoveryTable>,
    service_info: MojomNsdServiceInfo,
) {
    let callback = discovery_callbacks
        .borrow()
        .get(&service_info.service_type)
        .cloned();
    let Some(callback) = callback else {
        return;
    };

    let mut found = NsdServiceInfo::default();
    found.set_service_name(service_info.service_name);
    found.set_service_type(short_service_type(&service_info.service_type));
    if let Some(ip_address) = service_info.ip_address {
        found.set_ip_address(ip_address.into_bytes());
    }
    if let Some(port) = service_info.port {
        found.set_port(i32::from(port));
    }
    if let Some(txt_records) = service_info.txt_records {
        for (key, value) in txt_records {
            found.set_txt_record(key, value.into_bytes());
        }
    }
    (callback.service_discovered_cb)(&found);
}

/// `ServiceLost(service_info)`: calls the lost callback of the type. Only the
/// name and the type are passed on.
fn on_service_lost(
    discovery_callbacks: &RefCell<DiscoveryTable>,
    service_info: MojomNsdServiceInfo,
) {
    let callback = discovery_callbacks
        .borrow()
        .get(&service_info.service_type)
        .cloned();
    let Some(callback) = callback else {
        return;
    };

    let mut lost = NsdServiceInfo::default();
    lost.set_service_name(service_info.service_name);
    lost.set_service_type(short_service_type(&service_info.service_type));
    (callback.service_lost_cb)(&lost);
}

#[cfg(test)]
mod tests;
