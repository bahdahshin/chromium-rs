// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_lan_medium_unittest.cc`.
//!
//! The C++ fixture runs a real CrosNetworkConfig, Shill, and the ash fakes
//! for the socket factory, the firewall and mDNS, on a task environment. Here
//! the same results come from the fakes of this module. Each fake answers a
//! call with the result that the test queued for it, as the C++ fakes answer
//! `FinishNextCreate...()`.
//!
//! The C++ tests that run calls on several threads at once run those calls one
//! after another, with the same inputs and the same expected values. The two
//! `DestroyWhileWaiting` tests keep their calls waiting with the asynchronous
//! calls of the medium, which the fake factory holds until the test answers.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use super::*;
use chrome_services_s3::sharing::nearby::platform::wifi_lan_server_socket::{
    AcceptResult, FirewallHoleRemote, TcpServerSocketRemote,
};
use chrome_services_s3::sharing::nearby::platform::wifi_lan_socket::TcpConnectedSocketRemote;
use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeProducer};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::mdns::{
    MdnsObserver, NsdServiceInfo as MojomNsdServiceInfo,
};
use chromium_mojom::chromeos::services::network_config::public::mojom::cros_network_config::NetworkFilter;
use net_base_s2::net_error_list::{ERR_FAILED, OK};

/// `kLocalIpString`: 192.168.86.75 in bytes.
const LOCAL_IP: [u8; 4] = [0xC0, 0xA8, 0x56, 0x4B];
/// The text of `LOCAL_IP`, as the Wi-Fi network reports it.
const LOCAL_IP_LITERAL: &str = "192.168.86.75";
/// `kLocalPort`: the lowest port of the dynamic range.
const LOCAL_PORT: u16 = TcpServerSocketPort::MIN;

/// `kRemoteIpString`: 192.168.86.62 in bytes.
const REMOTE_IP: [u8; 4] = [0xC0, 0xA8, 0x56, 0x3E];
/// `kRemotePort`: the highest port of the dynamic range.
const REMOTE_PORT: i32 = TcpServerSocketPort::MAX as i32;

const WIFI_GUID: &str = "wifi_guid";

const NEARBY_SERVICE_NAME: &str = "Android1";
const NEARBY_SERVICE_TYPE: &str = "_FC9F5ED42C8A.tcp_.";
const NEARBY_SERVICE_IP_ADDRESS: &str = "192.168.57.64";
const NEARBY_SERVICE_PORT: i16 = 40;
const NEARBY_SERVICE_ENDPOINT_KEY: &str = "n";
const NEARBY_SERVICE_ENDPOINT_VALUE: &str = "TestEndpointInfo";

/// `MakeServiceInfoPtr`: the mDNS manager reports the type with the suffix.
fn make_service_info(service_name: &str, service_type: &str) -> MojomNsdServiceInfo {
    let mut txt_records = BTreeMap::new();
    txt_records.insert(
        NEARBY_SERVICE_ENDPOINT_KEY.to_string(),
        NEARBY_SERVICE_ENDPOINT_VALUE.to_string(),
    );
    MojomNsdServiceInfo {
        service_name: service_name.to_string(),
        service_type: format!("{service_type}local"),
        ip_address: Some(NEARBY_SERVICE_IP_ADDRESS.to_string()),
        port: Some(NEARBY_SERVICE_PORT),
        txt_records: Some(txt_records),
    }
}

/// `ash::nearby::FakeTcpConnectedSocket`: it keeps the other ends of its two
/// pipes alive, as the C++ fake does.
struct FakeTcpConnectedSocket {
    _receive_producer: DataPipeProducer,
    _send_consumer: DataPipeConsumer,
}

impl TcpConnectedSocketRemote for FakeTcpConnectedSocket {}

/// `ash::nearby::FakeTcpServerSocket`. No test accepts a connection, so
/// `accept` is never read. It reports `net::ERR_FAILED`.
struct FakeTcpServerSocket;

impl TcpServerSocketRemote for FakeTcpServerSocket {
    fn accept(&self) -> AcceptResult {
        AcceptResult {
            net_error: ERR_FAILED,
            remote_addr: None,
            connection: None,
        }
    }
}

/// `ash::nearby::FakeFirewallHole`.
struct FakeFirewallHole;

impl FirewallHoleRemote for FakeFirewallHole {}

/// Takes the result that a test queued for the next call.
fn next_result(results: &RefCell<VecDeque<i32>>) -> i32 {
    results
        .borrow_mut()
        .pop_front()
        .unwrap_or_else(|| panic!("the test queued no result for this call"))
}

/// A `CreateTCPConnectedSocket()` call that the fake has not answered yet.
type HeldConnect = (AddressList, Box<dyn FnOnce(ConnectedSocketOutcome)>);

/// A `CreateTCPServerSocket()` call that the fake has not answered yet.
type HeldServer = (
    IPAddress,
    TcpServerSocketPort,
    Box<dyn FnOnce(ServerSocketOutcome)>,
);

/// `ash::nearby::FakeTcpSocketFactory`. A test queues the result of each call
/// before it makes the call. The call then returns that result, and a socket
/// with `net::OK`, as the C++ fake does. The asynchronous calls are held
/// instead, until the test answers them with `finish_next_connected()` or
/// `finish_next_server()`, as the C++ fake's `FinishNextCreate...()` does.
struct FakeTcpSocketFactory {
    default_local_addr: IPEndPoint,
    connected_results: RefCell<VecDeque<i32>>,
    server_results: RefCell<VecDeque<i32>>,
    /// Runs inside the next connect call, before its result is returned.
    on_connected_call: RefCell<Option<Box<dyn FnOnce()>>>,
    held_connected: RefCell<VecDeque<HeldConnect>>,
    held_server: RefCell<VecDeque<HeldServer>>,
    connected_calls: Cell<usize>,
    server_calls: Cell<usize>,
}

impl FakeTcpSocketFactory {
    fn new(default_local_addr: IPEndPoint) -> Self {
        Self {
            default_local_addr,
            connected_results: RefCell::new(VecDeque::new()),
            server_results: RefCell::new(VecDeque::new()),
            on_connected_call: RefCell::new(None),
            held_connected: RefCell::new(VecDeque::new()),
            held_server: RefCell::new(VecDeque::new()),
            connected_calls: Cell::new(0),
            server_calls: Cell::new(0),
        }
    }

    /// `FinishNextCreateConnectedSocket(result)`, for the next call.
    fn queue_connected_result(&self, result: i32) {
        self.connected_results.borrow_mut().push_back(result);
    }

    /// `FinishNextCreateServerSocket(result)`, for the next call.
    fn queue_server_result(&self, result: i32) {
        self.server_results.borrow_mut().push_back(result);
    }

    /// Sets a function that runs inside the next connect call.
    fn on_next_connected_call(&self, function: impl FnOnce() + 'static) {
        *self.on_connected_call.borrow_mut() = Some(Box::new(function));
    }

    /// `FinishNextCreateConnectedSocket(result)` for a held asynchronous call:
    /// its callback runs now, with the outcome for `result`.
    fn finish_next_connected(&self, result: i32) {
        let held = self.held_connected.borrow_mut().pop_front();
        let (remote_addr_list, on_done) = held.unwrap_or_else(|| panic!("no connect call is held"));
        on_done(self.connected_outcome(result, &remote_addr_list));
    }

    /// `FinishNextCreateServerSocket(result)` for a held asynchronous call.
    fn finish_next_server(&self, result: i32) {
        let held = self.held_server.borrow_mut().pop_front();
        let (local_addr, port, on_done) = held.unwrap_or_else(|| panic!("no server call is held"));
        on_done(self.server_outcome(result, &local_addr, port));
    }

    /// The number of connect calls that are held.
    fn held_connected_count(&self) -> usize {
        self.held_connected.borrow().len()
    }

    /// The number of server socket calls that are held.
    fn held_server_count(&self) -> usize {
        self.held_server.borrow().len()
    }

    /// The number of `CreateTCPConnectedSocket()` calls.
    fn connected_calls(&self) -> usize {
        self.connected_calls.get()
    }

    /// The number of `CreateTCPServerSocket()` calls.
    fn server_calls(&self) -> usize {
        self.server_calls.get()
    }

    /// The outcome of a connect call that fails with `result`, or that
    /// succeeds with a socket to `remote_addr_list`'s last address.
    fn connected_outcome(
        &self,
        result: i32,
        remote_addr_list: &AddressList,
    ) -> ConnectedSocketOutcome {
        if result != OK {
            return ConnectedSocketOutcome {
                result,
                connected: None,
            };
        }
        let (receive_producer, receive_consumer) = data_pipe(64);
        let (send_producer, send_consumer) = data_pipe(64);
        let peer_addr = remote_addr_list.back().cloned().unwrap_or_default();
        ConnectedSocketOutcome {
            result,
            connected: Some(ConnectedSocket {
                local_addr: self.default_local_addr.clone(),
                peer_addr,
                tcp_connected_socket: Box::new(FakeTcpConnectedSocket {
                    _receive_producer: receive_producer,
                    _send_consumer: send_consumer,
                }),
                receive_stream: receive_consumer,
                send_stream: send_producer,
            }),
        }
    }

    /// The outcome of a server socket call that fails with `result`, or that
    /// succeeds at `local_addr` and `port`.
    fn server_outcome(
        &self,
        result: i32,
        local_addr: &IPAddress,
        port: TcpServerSocketPort,
    ) -> ServerSocketOutcome {
        if result != OK {
            return ServerSocketOutcome {
                result,
                created: None,
            };
        }
        ServerSocketOutcome {
            result,
            created: Some(ServerSocketCreated {
                local_addr: IPEndPoint::new(*local_addr, port.port(), None),
                tcp_server_socket: Box::new(FakeTcpServerSocket),
            }),
        }
    }
}

impl TcpSocketFactory for FakeTcpSocketFactory {
    fn create_tcp_connected_socket(
        &self,
        _timeout: Duration,
        remote_addr_list: &AddressList,
    ) -> ConnectedSocketOutcome {
        self.connected_calls.set(self.connected_calls.get() + 1);
        let hook = self.on_connected_call.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }

        let result = next_result(&self.connected_results);
        self.connected_outcome(result, remote_addr_list)
    }

    fn create_tcp_server_socket(
        &self,
        local_addr: &IPAddress,
        port: TcpServerSocketPort,
        _backlog: u32,
    ) -> ServerSocketOutcome {
        self.server_calls.set(self.server_calls.get() + 1);
        let result = next_result(&self.server_results);
        self.server_outcome(result, local_addr, port)
    }

    fn create_tcp_connected_socket_async(
        &self,
        _timeout: Duration,
        remote_addr_list: &AddressList,
        on_done: Box<dyn FnOnce(ConnectedSocketOutcome)>,
    ) {
        self.connected_calls.set(self.connected_calls.get() + 1);
        self.held_connected
            .borrow_mut()
            .push_back((remote_addr_list.clone(), on_done));
    }

    fn create_tcp_server_socket_async(
        &self,
        local_addr: &IPAddress,
        port: TcpServerSocketPort,
        _backlog: u32,
        on_done: Box<dyn FnOnce(ServerSocketOutcome)>,
    ) {
        self.server_calls.set(self.server_calls.get() + 1);
        self.held_server
            .borrow_mut()
            .push_back((*local_addr, port, on_done));
    }
}

/// `ash::nearby::FakeFirewallHoleFactory`.
struct FakeFirewallHoleFactory {
    /// `should_succeed_`.
    should_succeed: Cell<bool>,
}

impl FirewallHoleFactory for FakeFirewallHoleFactory {
    fn open_firewall_hole(
        &self,
        _port: TcpServerSocketPort,
    ) -> Option<Box<dyn FirewallHoleRemote>> {
        if self.should_succeed.get() {
            Some(Box::new(FakeFirewallHole))
        } else {
            None
        }
    }
}

/// The CrosNetworkConfig of a test: the networks, and the properties of the
/// first network. `managed` is `None` when GetManagedProperties fails. Its
/// inner `None` means that the properties have no IP configs.
struct FakeCrosNetworkConfig {
    network_guids: Vec<String>,
    managed: Option<Option<Vec<String>>>,
}

impl CrosNetworkConfig for FakeCrosNetworkConfig {
    fn get_network_state_list(&self, _filter: &NetworkFilter) -> Vec<NetworkStateSummary> {
        self.network_guids
            .iter()
            .map(|guid| NetworkStateSummary { guid: guid.clone() })
            .collect()
    }

    fn get_managed_properties(&self, _guid: &str) -> Option<ManagedPropertiesSummary> {
        let ip_literals = self.managed.clone()?;
        Some(ManagedPropertiesSummary {
            ip_configs: ip_literals.map(|literals| {
                literals
                    .into_iter()
                    .map(|literal| IpConfigSummary {
                        ip_address: Some(literal),
                    })
                    .collect()
            }),
        })
    }
}

/// `ash::nearby::FakeMdnsManager`: it records the sessions, and passes the
/// services that a test reports to its observers.
#[derive(Default)]
struct FakeMdnsManager {
    sessions: RefCell<BTreeSet<String>>,
    observers: RefCell<Vec<Rc<dyn MdnsObserver>>>,
}

impl FakeMdnsManager {
    /// `NotifyObserversServiceFound()`.
    fn notify_observers_service_found(&self, service_info: MojomNsdServiceInfo) {
        let observers = self.observers.borrow().clone();
        for observer in observers {
            observer.service_found(service_info.clone());
        }
    }

    /// `NotifyObserversServiceLost()`.
    fn notify_observers_service_lost(&self, service_info: MojomNsdServiceInfo) {
        let observers = self.observers.borrow().clone();
        for observer in observers {
            observer.service_lost(service_info.clone());
        }
    }
}

impl MdnsManager for FakeMdnsManager {
    fn add_observer(&self, observer: Rc<dyn MdnsObserver>) {
        self.observers.borrow_mut().push(observer);
    }

    fn start_discovery_session(&self, service_type: &str) -> bool {
        self.sessions.borrow_mut().insert(service_type.to_string());
        true
    }

    fn stop_discovery_session(&self, service_type: &str) -> bool {
        self.sessions.borrow_mut().remove(service_type)
    }
}

/// `WifiLanMediumTest::WifiInitState`.
#[derive(Clone, Copy)]
enum WifiInitState {
    /// The network is set up, with a valid IP address.
    Complete,
    /// The IP address is a loopback address.
    IpAddressInvalid,
    /// The properties have no IP configs.
    NoIpConfigs,
    /// GetManagedProperties fails.
    NoManagedProperties,
    /// There is no Wi-Fi network.
    NoWifiService,
}

/// The fixture of `WifiLanMediumTest`.
struct Fixture {
    socket_factory: Rc<FakeTcpSocketFactory>,
    firewall_hole_factory: Rc<FakeFirewallHoleFactory>,
    mdns_manager: Rc<FakeMdnsManager>,
    medium: WifiLanMedium,
    /// `nsd_service_info_`: the remote service, at `REMOTE_IP:REMOTE_PORT`.
    nsd_service_info: NsdServiceInfo,
    /// `found_service_info_`.
    found: Rc<RefCell<Vec<NsdServiceInfo>>>,
    /// `lost_service_info_`.
    lost: Rc<RefCell<Vec<NsdServiceInfo>>>,
}

impl Fixture {
    fn new(state: WifiInitState) -> Self {
        let socket_factory = Rc::new(FakeTcpSocketFactory::new(IPEndPoint::new(
            IPAddress::from_ipv4(192, 168, 86, 75),
            LOCAL_PORT,
            None,
        )));

        let (network_guids, managed) = match state {
            WifiInitState::Complete => (
                vec![WIFI_GUID.to_string()],
                Some(Some(vec![LOCAL_IP_LITERAL.to_string()])),
            ),
            WifiInitState::IpAddressInvalid => (
                vec![WIFI_GUID.to_string()],
                Some(Some(vec!["127.0.0.1".to_string()])),
            ),
            WifiInitState::NoIpConfigs => (vec![WIFI_GUID.to_string()], Some(None)),
            WifiInitState::NoManagedProperties => (vec![WIFI_GUID.to_string()], None),
            WifiInitState::NoWifiService => (Vec::new(), None),
        };
        let cros_network_config = Rc::new(FakeCrosNetworkConfig {
            network_guids,
            managed,
        });

        let firewall_hole_factory = Rc::new(FakeFirewallHoleFactory {
            should_succeed: Cell::new(true),
        });
        let mdns_manager = Rc::new(FakeMdnsManager::default());

        let medium = WifiLanMedium::new(
            TaskQueue::default(),
            Histograms::default(),
            socket_factory.clone() as Rc<dyn TcpSocketFactory>,
            cros_network_config as Rc<dyn CrosNetworkConfig>,
            firewall_hole_factory.clone() as Rc<dyn FirewallHoleFactory>,
            Some(mdns_manager.clone() as Rc<dyn MdnsManager>),
        );

        let mut nsd_service_info = NsdServiceInfo::default();
        nsd_service_info.set_ip_address(REMOTE_IP.to_vec());
        nsd_service_info.set_port(REMOTE_PORT);

        Self {
            socket_factory,
            firewall_hole_factory,
            mdns_manager,
            medium,
            nsd_service_info,
            found: Rc::new(RefCell::new(Vec::new())),
            lost: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// `StartMdnsDiscovery(service_type)`: the found and lost callbacks record
    /// the service that they get.
    fn start_mdns_discovery(&self, service_type: &str) {
        let found = Rc::clone(&self.found);
        let lost = Rc::clone(&self.lost);
        let callback = DiscoveredServiceCallback {
            service_discovered_cb: Rc::new(move |info: &NsdServiceInfo| {
                found.borrow_mut().push(info.clone());
            }),
            service_lost_cb: Rc::new(move |info: &NsdServiceInfo| {
                lost.borrow_mut().push(info.clone());
            }),
        };
        assert!(self.medium.start_discovery(service_type, callback));
    }

    /// `ConnectToService(nsd_service_info_, flag)`.
    fn connect(&self, cancellation_flag: Option<&CancellationFlag>) -> Option<WifiLanSocket> {
        self.medium
            .connect_to_service(&self.nsd_service_info, cancellation_flag)
    }
}

// Begin: ConnectToService()

#[test]
fn connect_success() {
    let fixture = Fixture::new(WifiInitState::Complete);
    fixture.socket_factory.queue_connected_result(OK);

    assert!(fixture.connect(None).is_some());
    assert_eq!(fixture.socket_factory.connected_calls(), 1);
}

#[test]
fn connect_cancelled() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let flag = CancellationFlag::new();
    flag.cancel();

    assert!(fixture.connect(Some(&flag)).is_none());
}

#[test]
fn connect_cancelled_during_call() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let flag = Rc::new(CancellationFlag::new());
    let flag_for_call = Rc::clone(&flag);
    fixture
        .socket_factory
        .on_next_connected_call(move || flag_for_call.cancel());
    fixture.socket_factory.queue_connected_result(OK);

    assert!(fixture.connect(Some(&flag)).is_none());
}

#[test]
fn connect_success_concurrent_calls() {
    let fixture = Fixture::new(WifiInitState::Complete);
    const NUM_CALLS: usize = 3;
    for _ in 0..NUM_CALLS {
        fixture.socket_factory.queue_connected_result(OK);
    }

    for _ in 0..NUM_CALLS {
        assert!(fixture.connect(None).is_some());
    }
    assert_eq!(fixture.socket_factory.connected_calls(), NUM_CALLS);
}

#[test]
fn connect_failure() {
    let fixture = Fixture::new(WifiInitState::Complete);
    fixture.socket_factory.queue_connected_result(ERR_FAILED);

    assert!(fixture.connect(None).is_none());
}

#[test]
fn connect_failure_concurrent_calls() {
    let fixture = Fixture::new(WifiInitState::Complete);
    const NUM_CALLS: usize = 3;
    for _ in 0..NUM_CALLS {
        fixture.socket_factory.queue_connected_result(ERR_FAILED);
    }

    for _ in 0..NUM_CALLS {
        assert!(fixture.connect(None).is_none());
    }
    assert_eq!(fixture.socket_factory.connected_calls(), NUM_CALLS);
}

/// `Connect_DestroyWhileWaiting`: three calls wait for the socket factory when
/// the medium is destroyed, and each of them returns null.
#[test]
fn connect_destroy_while_waiting() {
    let fixture = Fixture::new(WifiInitState::Complete);
    const NUM_CALLS: usize = 3;
    let results = Rc::new(RefCell::new(Vec::new()));
    for _ in 0..NUM_CALLS {
        let results = Rc::clone(&results);
        fixture.medium.connect_to_service_async(
            &fixture.nsd_service_info,
            None,
            Box::new(move |socket: Option<WifiLanSocket>| {
                results.borrow_mut().push(socket.is_some())
            }),
        );
    }
    assert_eq!(fixture.socket_factory.connected_calls(), NUM_CALLS);
    assert_eq!(fixture.socket_factory.held_connected_count(), NUM_CALLS);
    assert!(results.borrow().is_empty());

    // The WifiLanMedium cancels all pending calls before destruction.
    drop(fixture.medium);
    assert_eq!(*results.borrow(), vec![false; NUM_CALLS]);
}

/// The asynchronous `Connect_Success`: the call returns before the socket
/// factory answers, and gets the socket when it answers.
#[test]
fn connect_async_success_is_delivered_when_factory_answers() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let results = Rc::new(RefCell::new(Vec::new()));
    let results_for_call = Rc::clone(&results);
    fixture.medium.connect_to_service_async(
        &fixture.nsd_service_info,
        None,
        Box::new(move |socket: Option<WifiLanSocket>| {
            results_for_call.borrow_mut().push(socket.is_some())
        }),
    );
    assert!(results.borrow().is_empty());

    fixture.socket_factory.finish_next_connected(OK);
    assert_eq!(*results.borrow(), vec![true]);
}

/// The asynchronous `Connect_CancelledDuringCall`: a call canceled while the
/// factory is answering gives no socket, even when the connection succeeded.
#[test]
fn connect_cancelled_during_async_call() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let flag = Rc::new(CancellationFlag::new());
    let results = Rc::new(RefCell::new(Vec::new()));
    let results_for_call = Rc::clone(&results);
    fixture.medium.connect_to_service_async(
        &fixture.nsd_service_info,
        Some(Rc::clone(&flag)),
        Box::new(move |socket: Option<WifiLanSocket>| {
            results_for_call.borrow_mut().push(socket.is_some())
        }),
    );

    flag.cancel();
    fixture.socket_factory.finish_next_connected(OK);
    assert_eq!(*results.borrow(), vec![false]);
}

// End: ConnectToService()

// Begin: ListenForService()

#[test]
fn listen_success() {
    let fixture = Fixture::new(WifiInitState::Complete);
    fixture.socket_factory.queue_server_result(OK);

    let server_socket = fixture.medium.listen_for_service(i32::from(LOCAL_PORT));
    let Some(server_socket) = server_socket else {
        panic!("the server socket was not created");
    };
    assert_eq!(server_socket.get_ip_address(), LOCAL_IP.to_vec());
    assert_eq!(server_socket.get_port(), LOCAL_PORT);
}

#[test]
fn listen_success_concurrent_calls() {
    let fixture = Fixture::new(WifiInitState::Complete);
    const NUM_CALLS: usize = 3;
    for _ in 0..NUM_CALLS {
        fixture.socket_factory.queue_server_result(OK);
    }

    for _ in 0..NUM_CALLS {
        let server_socket = fixture.medium.listen_for_service(i32::from(LOCAL_PORT));
        let Some(server_socket) = server_socket else {
            panic!("the server socket was not created");
        };
        assert_eq!(server_socket.get_ip_address(), LOCAL_IP.to_vec());
        assert_eq!(server_socket.get_port(), LOCAL_PORT);
    }
    assert_eq!(fixture.socket_factory.server_calls(), NUM_CALLS);
}

#[test]
fn listen_failure_invalid_port() {
    let fixture = Fixture::new(WifiInitState::Complete);

    assert!(fixture.medium.listen_for_service(-1).is_none());
}

#[test]
fn listen_failure_fetch_ip_get_network_state_list() {
    // The network state list is empty, so no local IP address is fetched.
    let fixture = Fixture::new(WifiInitState::NoWifiService);

    assert!(fixture
        .medium
        .listen_for_service(i32::from(LOCAL_PORT))
        .is_none());
    assert_eq!(fixture.socket_factory.server_calls(), 0);
}

#[test]
fn listen_failure_fetch_ip_get_managed_properties() {
    // The managed properties of the Wi-Fi network, with its IP address, fail.
    let fixture = Fixture::new(WifiInitState::NoManagedProperties);

    assert!(fixture
        .medium
        .listen_for_service(i32::from(LOCAL_PORT))
        .is_none());
    assert_eq!(fixture.socket_factory.server_calls(), 0);
}

#[test]
fn listen_failure_fetch_ip_missing_ip_configs() {
    // The managed properties succeed, but they have no IP configs.
    let fixture = Fixture::new(WifiInitState::NoIpConfigs);

    assert!(fixture
        .medium
        .listen_for_service(i32::from(LOCAL_PORT))
        .is_none());
    assert_eq!(fixture.socket_factory.server_calls(), 0);
}

#[test]
fn listen_failure_fetch_ip_ip_address_invalid() {
    // The IP address is valid text, but it is a loopback address.
    let fixture = Fixture::new(WifiInitState::IpAddressInvalid);

    assert!(fixture
        .medium
        .listen_for_service(i32::from(LOCAL_PORT))
        .is_none());
    assert_eq!(fixture.socket_factory.server_calls(), 0);
}

#[test]
fn listen_failure_create_tcp_server_socket() {
    let fixture = Fixture::new(WifiInitState::Complete);
    fixture.socket_factory.queue_server_result(ERR_FAILED);

    assert!(fixture
        .medium
        .listen_for_service(i32::from(LOCAL_PORT))
        .is_none());
    assert_eq!(fixture.socket_factory.server_calls(), 1);
}

#[test]
fn listen_failure_create_tcp_server_socket_concurrent_calls() {
    let fixture = Fixture::new(WifiInitState::Complete);
    const NUM_CALLS: usize = 3;
    for _ in 0..NUM_CALLS {
        fixture.socket_factory.queue_server_result(ERR_FAILED);
    }

    for _ in 0..NUM_CALLS {
        assert!(fixture
            .medium
            .listen_for_service(i32::from(LOCAL_PORT))
            .is_none());
    }
    assert_eq!(fixture.socket_factory.server_calls(), NUM_CALLS);
}

#[test]
fn listen_failure_create_firewall_hole() {
    let fixture = Fixture::new(WifiInitState::Complete);
    // Fail to create the firewall hole.
    fixture.firewall_hole_factory.should_succeed.set(false);
    fixture.socket_factory.queue_server_result(OK);

    assert!(fixture
        .medium
        .listen_for_service(i32::from(LOCAL_PORT))
        .is_none());
    assert_eq!(fixture.socket_factory.server_calls(), 1);
}

/// `Listen_DestroyWhileWaiting`: three calls wait for the socket factory when
/// the medium is destroyed, and each of them returns null.
#[test]
fn listen_destroy_while_waiting() {
    let fixture = Fixture::new(WifiInitState::Complete);
    const NUM_CALLS: usize = 3;
    let results = Rc::new(RefCell::new(Vec::new()));
    for _ in 0..NUM_CALLS {
        let results = Rc::clone(&results);
        fixture.medium.listen_for_service_async(
            i32::from(LOCAL_PORT),
            Box::new(move |socket: Option<WifiLanServerSocket>| {
                results.borrow_mut().push(socket.is_some())
            }),
        );
    }
    assert_eq!(fixture.socket_factory.server_calls(), NUM_CALLS);
    assert_eq!(fixture.socket_factory.held_server_count(), NUM_CALLS);
    assert!(results.borrow().is_empty());

    // The WifiLanMedium cancels all pending calls before destruction.
    drop(fixture.medium);
    assert_eq!(*results.borrow(), vec![false; NUM_CALLS]);
}

/// The asynchronous `Listen_Success`: the call gets its server socket when the
/// socket factory answers.
#[test]
fn listen_async_success_is_delivered_when_factory_answers() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let results = Rc::new(RefCell::new(Vec::new()));
    let results_for_call = Rc::clone(&results);
    fixture.medium.listen_for_service_async(
        i32::from(LOCAL_PORT),
        Box::new(move |socket: Option<WifiLanServerSocket>| {
            results_for_call.borrow_mut().push(socket.is_some())
        }),
    );
    assert!(results.borrow().is_empty());

    fixture.socket_factory.finish_next_server(OK);
    assert_eq!(*results.borrow(), vec![true]);
}

// End: ListenForService()

// Begin: StartDiscovery()

#[test]
fn discovery_start_and_stop_succeeds() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let callback = DiscoveredServiceCallback {
        service_discovered_cb: Rc::new(|_: &NsdServiceInfo| {}),
        service_lost_cb: Rc::new(|_: &NsdServiceInfo| {}),
    };

    assert!(fixture
        .medium
        .start_discovery(NEARBY_SERVICE_TYPE, callback));
    assert!(fixture.medium.stop_discovery(NEARBY_SERVICE_TYPE));
}

#[test]
fn discovery_stop_unknown_service_fails() {
    let fixture = Fixture::new(WifiInitState::Complete);
    let callback = DiscoveredServiceCallback {
        service_discovered_cb: Rc::new(|_: &NsdServiceInfo| {}),
        service_lost_cb: Rc::new(|_: &NsdServiceInfo| {}),
    };

    assert!(fixture
        .medium
        .start_discovery(NEARBY_SERVICE_TYPE, callback));
    assert!(!fixture.medium.stop_discovery("An Unknown Service Type"));
}

#[test]
fn discovery_finds_service() {
    let fixture = Fixture::new(WifiInitState::Complete);
    fixture.start_mdns_discovery(NEARBY_SERVICE_TYPE);

    fixture
        .mdns_manager
        .notify_observers_service_found(make_service_info(
            NEARBY_SERVICE_NAME,
            NEARBY_SERVICE_TYPE,
        ));

    let found = fixture.found.borrow();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].get_service_name(), NEARBY_SERVICE_NAME);
    assert_eq!(found[0].get_service_type(), NEARBY_SERVICE_TYPE);
    assert_eq!(
        found[0].get_ip_address(),
        NEARBY_SERVICE_IP_ADDRESS.as_bytes()
    );
    assert_eq!(found[0].get_port(), i32::from(NEARBY_SERVICE_PORT));
    assert_eq!(
        found[0].get_txt_record(NEARBY_SERVICE_ENDPOINT_KEY),
        NEARBY_SERVICE_ENDPOINT_VALUE.as_bytes()
    );
    drop(found);

    assert!(fixture.medium.stop_discovery(NEARBY_SERVICE_TYPE));
}

#[test]
fn discovery_loses_and_finds_service() {
    let fixture = Fixture::new(WifiInitState::Complete);
    fixture.start_mdns_discovery(NEARBY_SERVICE_TYPE);

    // Find a service.
    fixture
        .mdns_manager
        .notify_observers_service_found(make_service_info(
            NEARBY_SERVICE_NAME,
            NEARBY_SERVICE_TYPE,
        ));
    {
        let found = fixture.found.borrow();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].get_service_type(), NEARBY_SERVICE_TYPE);
    }

    // Lose a service.
    fixture
        .mdns_manager
        .notify_observers_service_lost(make_service_info(NEARBY_SERVICE_NAME, NEARBY_SERVICE_TYPE));
    {
        let lost = fixture.lost.borrow();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].get_service_type(), NEARBY_SERVICE_TYPE);
    }

    // Find the service again.
    fixture
        .mdns_manager
        .notify_observers_service_found(make_service_info(
            NEARBY_SERVICE_NAME,
            NEARBY_SERVICE_TYPE,
        ));
    {
        let found = fixture.found.borrow();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].get_service_type(), NEARBY_SERVICE_TYPE);
    }

    assert!(fixture.medium.stop_discovery(NEARBY_SERVICE_TYPE));
}

#[test]
fn discovery_multiple_discovery() {
    let fixture = Fixture::new(WifiInitState::Complete);

    // Start 2 discovery sessions.
    fixture.start_mdns_discovery(NEARBY_SERVICE_TYPE);
    const ANOTHER_SERVICE_TYPE: &str = "Another Service Type";
    fixture.start_mdns_discovery(ANOTHER_SERVICE_TYPE);

    // Only 1 discovery session is notified.
    fixture
        .mdns_manager
        .notify_observers_service_found(make_service_info(
            NEARBY_SERVICE_NAME,
            ANOTHER_SERVICE_TYPE,
        ));
    {
        let found = fixture.found.borrow();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].get_service_type(), ANOTHER_SERVICE_TYPE);
    }

    // Multiple service types can be discovered at the same time.
    fixture
        .mdns_manager
        .notify_observers_service_found(make_service_info(
            NEARBY_SERVICE_NAME,
            NEARBY_SERVICE_TYPE,
        ));
    {
        let found = fixture.found.borrow();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].get_service_type(), NEARBY_SERVICE_TYPE);
    }

    assert!(fixture.medium.stop_discovery(ANOTHER_SERVICE_TYPE));
    assert!(fixture.medium.stop_discovery(NEARBY_SERVICE_TYPE));
}

// End: StartDiscovery()

#[test]
fn get_dynamic_port_range() {
    let fixture = Fixture::new(WifiInitState::Complete);

    assert_eq!(
        fixture.medium.get_dynamic_port_range(),
        Some((
            i32::from(TcpServerSocketPort::MIN),
            i32::from(TcpServerSocketPort::MAX)
        ))
    );
}
