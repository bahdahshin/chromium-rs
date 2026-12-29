// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_direct_medium.{h,cc}`.
//!
//! Differences from the C++:
//! - The C++ runs the mojo calls on an IO thread and waits for each one with a
//!   `WaitableEvent`. Here each call is a trait method that returns its result,
//!   on the calling thread. The `CHECK(RunsTasksInCurrentSequence())` calls
//!   have no thread to check here.
//! - The C++ `base::Thread` is not started.
//! - The mojo connection's disconnect handler is
//!   [`WifiDirectMedium::on_disconnect`], which the mojo layer calls.
//! - The platform socket calls (`net::CreatePlatformSocket`, the TCP server
//!   and client sockets) are the [`WifiDirectNetwork`] trait. The C++ adopts the
//!   same descriptor into two objects. Here the descriptor is duplicated where
//!   the C++ keeps two references to it.
//! - `WifiDirectCredentials` is the nearby class, whose header is not in the
//!   source tree. The type here has the same getters and setters. `frequency`
//!   is `0` when it is not set, and the C++ tests `frequency > 0`.
//! - `GetDynamicPortRange` calls `NOTIMPLEMENTED()` in C++. The Rust returns
//!   `None` without logging.
//! - `LOG` is not ported.

use std::cell::RefCell;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chrome_services_s3::sharing::nearby::platform::wifi_direct_socket::{
    StreamSocket, WifiDirectSocket,
};
use chromeos_ash_s16::tcp_server_socket_port::TcpServerSocketPort;
use chromium_base::metrics::Histograms;
use chromium_mojom::chromeos::ash::services::wifi_direct::public::mojom::wifi_direct_manager::{
    WifiCredentials, WifiDirectConnectionProperties, WifiDirectOperationResult, WifiP2PCapabilities,
};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

use super::wifi_direct_server_socket::{
    FirewallHoleRemote, TcpServerSocketRemote, WifiDirectServerSocket,
};

/// `WifiDirectServiceError`. Persisted to logs: do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiDirectServiceError {
    NoConnection = 0,
    FailedToCreatePlatformSocket = 1,
    FailedToAssociateSocket = 2,
    Cancelled = 3,
    FailedToConnectSocket = 4,
    FailedToOpenFirewallHole = 5,
    FailedToListenToSocket = 6,
}

/// `Nearby.Connections.WifiDirect.ConnectToService`: the prefix of its histograms.
const CONNECT_TO_SERVICE: &str = "Nearby.Connections.WifiDirect.ConnectToService";
/// `Nearby.Connections.WifiDirect.ListenForService`: the prefix of its histograms.
const LISTEN_FOR_SERVICE: &str = "Nearby.Connections.WifiDirect.ListenForService";

/// The credentials of a WiFi Direct group (`nearby::WifiDirectCredentials`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiDirectCredentials {
    ssid: String,
    password: String,
    ip_address: String,
    gateway: String,
    /// `0` when not set.
    frequency: i32,
}

impl WifiDirectCredentials {
    /// `WifiDirectCredentials()`, with empty fields and no frequency.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_ssid(&self) -> &str {
        &self.ssid
    }

    pub fn set_ssid(&mut self, ssid: &str) {
        self.ssid = ssid.to_owned();
    }

    pub fn get_password(&self) -> &str {
        &self.password
    }

    pub fn set_password(&mut self, password: &str) {
        self.password = password.to_owned();
    }

    pub fn get_ip_address(&self) -> &str {
        &self.ip_address
    }

    pub fn set_ip_address(&mut self, ip_address: &str) {
        self.ip_address = ip_address.to_owned();
    }

    pub fn get_gateway(&self) -> &str {
        &self.gateway
    }

    pub fn set_gateway(&mut self, gateway: &str) {
        self.gateway = gateway.to_owned();
    }

    pub fn get_frequency(&self) -> i32 {
        self.frequency
    }

    pub fn set_frequency(&mut self, frequency: i32) {
        self.frequency = frequency;
    }
}

/// `api::CancellationFlag`: the header is not in the source tree.
pub trait CancellationFlag {
    /// `Cancelled()`.
    fn cancelled(&self) -> bool;
}

/// `ash::wifi_direct::mojom::WifiDirectConnection`: the calls that the medium
/// makes. A connection is a group that lasts until it is reset.
pub trait WifiDirectConnectionRemote {
    /// `GetProperties(callback)`.
    fn get_properties(&self) -> WifiDirectConnectionProperties;

    /// `AssociateSocket(socket, callback)`: returns the `success` of the callback.
    fn associate_socket(&self, socket: OwnedFd) -> bool;
}

/// `ash::wifi_direct::mojom::WifiDirectManager`: the calls that the medium makes.
pub trait WifiDirectManagerRemote {
    /// `GetWifiP2PCapabilities(callback)`.
    fn get_wifi_p2p_capabilities(&self) -> WifiP2PCapabilities;

    /// `CreateWifiDirectGroup(credentials, callback)`: the result, and the
    /// connection when the result is `kSuccess`.
    fn create_wifi_direct_group(
        &self,
        credentials: WifiCredentials,
    ) -> (
        WifiDirectOperationResult,
        Option<Rc<dyn WifiDirectConnectionRemote>>,
    );

    /// `ConnectToWifiDirectGroup(credentials, frequency, callback)`.
    fn connect_to_wifi_direct_group(
        &self,
        credentials: WifiCredentials,
        frequency: Option<u32>,
    ) -> (
        WifiDirectOperationResult,
        Option<Rc<dyn WifiDirectConnectionRemote>>,
    );
}

/// `sharing::mojom::FirewallHoleFactory`: the calls that the medium makes.
pub trait FirewallHoleFactoryRemote {
    /// `OpenFirewallHole(port, callback)`: the hole, or `None` when the callback
    /// gives an invalid remote.
    fn open_firewall_hole(&self, port: TcpServerSocketPort) -> Option<Box<dyn FirewallHoleRemote>>;
}

/// The platform calls that the medium makes.
pub trait WifiDirectNetwork {
    /// `net::CreatePlatformSocket(AF_INET, SOCK_STREAM, IPPROTO_TCP)`: `None`
    /// when the socket cannot be made.
    fn create_platform_socket(&self) -> Option<OwnedFd>;

    /// `TCPServerSocket::AdoptSocket(fd)`, then `Listen(end_point, 4, nullopt)`.
    /// `None` when either step fails.
    fn listen(&self, fd: OwnedFd, end_point: IPEndPoint) -> Option<Box<dyn TcpServerSocketRemote>>;

    /// `TCPSocket::AdoptUnconnectedSocket(fd)`, then `Connect(end_point)`. `Err`
    /// holds the negative net error of the connect.
    fn connect(
        &self,
        fd: OwnedFd,
        end_point: IPEndPoint,
    ) -> Result<Rc<RefCell<dyn StreamSocket>>, i32>;
}

/// `nearby::chrome::WifiDirectMedium`.
pub struct WifiDirectMedium {
    /// `wifi_direct_manager_`.
    wifi_direct_manager: Rc<dyn WifiDirectManagerRemote>,
    /// `firewall_hole_factory_`.
    firewall_hole_factory: Rc<dyn FirewallHoleFactoryRemote>,
    /// The platform socket calls.
    network: Rc<dyn WifiDirectNetwork>,
    /// `connection_`. `None` when there is no group.
    connection: Option<Rc<dyn WifiDirectConnectionRemote>>,
    /// `ipv4_address_`.
    ipv4_address: String,
    histograms: Histograms,
}

impl WifiDirectMedium {
    /// `WifiDirectMedium(manager, firewall_hole_factory)`.
    pub fn new(
        wifi_direct_manager: Rc<dyn WifiDirectManagerRemote>,
        firewall_hole_factory: Rc<dyn FirewallHoleFactoryRemote>,
        network: Rc<dyn WifiDirectNetwork>,
        histograms: Histograms,
    ) -> Self {
        Self {
            wifi_direct_manager,
            firewall_hole_factory,
            network,
            connection: None,
            ipv4_address: String::new(),
            histograms,
        }
    }

    /// `IsInterfaceValid()`: whether the device supports P2P.
    pub fn is_interface_valid(&self) -> bool {
        // GetCapabilities() and OnCapabilities().
        let capabilities = self.wifi_direct_manager.get_wifi_p2p_capabilities();
        self.histograms.record(
            "Nearby.Connections.WifiDirect.IsP2pSupported",
            i64::from(capabilities.is_p2p_supported),
        );
        capabilities.is_p2p_supported
    }

    /// `StartWifiDirect(credentials)`: creates the group. The group's SSID and
    /// password are fixed, as in C++.
    pub fn start_wifi_direct(&mut self, credentials: &mut WifiDirectCredentials) -> bool {
        // CreateGroup().
        // This is validated in the Chrome connectivity layer, but ignored at the
        // platform level. Both SSID and password need to be valid for this call to succeed.
        credentials.set_ssid("DIRECT-00");
        credentials.set_password("SecretPassword");
        let wifi_credentials = WifiCredentials {
            ssid: credentials.get_ssid().to_owned(),
            passphrase: credentials.get_password().to_owned(),
        };
        let (result, connection) = self
            .wifi_direct_manager
            .create_wifi_direct_group(wifi_credentials);
        // OnGroupCreated().
        match (result, connection) {
            (WifiDirectOperationResult::kSuccess, Some(connection)) => {
                self.connection = Some(connection);
                // Fetch the IPv4 address from the connection.
                self.on_properties(credentials);
            }
            _ => {
                self.histograms.record(
                    "Nearby.Connections.WifiDirect.CreateWifiDirectGroup.Error",
                    result as i64,
                );
            }
        }

        // An active connection means the group has been created.
        self.histograms.record(
            "Nearby.Connections.WifiDirect.CreateWifiDirectGroup.Result",
            i64::from(self.connection.is_some()),
        );
        self.connection.is_some()
    }

    /// `OnProperties(credentials, properties)`.
    fn on_properties(&mut self, credentials: &mut WifiDirectCredentials) {
        let Some(connection) = self.connection.as_ref() else {
            return;
        };
        let properties = connection.get_properties();
        credentials.set_ssid(&properties.credentials.ssid);
        credentials.set_password(&properties.credentials.passphrase);
        credentials.set_ip_address(&properties.ipv4_address);
        credentials.set_gateway(&properties.ipv4_address);
        self.ipv4_address = properties.ipv4_address;
        // The C++ `SetFrequency(uint32)` narrows to `int`.
        credentials.set_frequency(properties.frequency as i32);
    }

    /// `StopWifiDirect()`: resets the group. `false` when there was none.
    pub fn stop_wifi_direct(&mut self) -> bool {
        self.connection.take().is_some()
    }

    /// `ConnectWifiDirect(credentials)`: joins the group.
    pub fn connect_wifi_direct(&mut self, credentials: &mut WifiDirectCredentials) -> bool {
        // ConnectGroup().
        let wifi_credentials = WifiCredentials {
            ssid: credentials.get_ssid().to_owned(),
            passphrase: credentials.get_password().to_owned(),
        };
        let frequency = credentials.get_frequency();
        let frequency = (frequency > 0).then_some(frequency as u32);
        let (result, connection) = self
            .wifi_direct_manager
            .connect_to_wifi_direct_group(wifi_credentials, frequency);
        // OnGroupConnected().
        match (result, connection) {
            (WifiDirectOperationResult::kSuccess, Some(connection)) => {
                self.connection = Some(connection);
            }
            _ => {
                self.histograms.record(
                    "Nearby.Connections.WifiDirect.ConnectToWifiDirectGroup.Error",
                    result as i64,
                );
            }
        }

        // An active connection means the group has been connected to.
        self.histograms.record(
            "Nearby.Connections.WifiDirect.ConnectToWifiDirectGroup.Result",
            i64::from(self.connection.is_some()),
        );
        self.connection.is_some()
    }

    /// `DisconnectWifiDirect()`: leaves the group. `false` when there was none.
    pub fn disconnect_wifi_direct(&mut self) -> bool {
        self.connection.take().is_some()
    }

    /// `ConnectToService(ip_address, port, cancellation_flag)`.
    pub fn connect_to_service(
        &mut self,
        ip_address: &str,
        port: i32,
        cancellation_flag: Option<&dyn CancellationFlag>,
    ) -> Option<Box<WifiDirectSocket>> {
        let cancelled = || cancellation_flag.is_some_and(|flag| flag.cancelled());

        // Ensure that there is a valid WiFi Direct connection.
        if self.connection.is_none() {
            self.record_failure(CONNECT_TO_SERVICE, WifiDirectServiceError::NoConnection);
            return None;
        }

        // Ensure the connection attempt hasn't been cancelled.
        if cancelled() {
            self.record_failure(CONNECT_TO_SERVICE, WifiDirectServiceError::Cancelled);
            return None;
        }

        let Some(handle) = self.network.create_platform_socket() else {
            // Failed to get a socket file descriptor.
            self.record_failure(
                CONNECT_TO_SERVICE,
                WifiDirectServiceError::FailedToCreatePlatformSocket,
            );
            return None;
        };

        // Socket not associated at the platform layer.
        let Some(associate_fd) = handle.try_clone().ok() else {
            self.record_failure(
                CONNECT_TO_SERVICE,
                WifiDirectServiceError::FailedToAssociateSocket,
            );
            return None;
        };
        if !self.associate_socket(associate_fd) {
            self.record_failure(
                CONNECT_TO_SERVICE,
                WifiDirectServiceError::FailedToAssociateSocket,
            );
            return None;
        }

        // Cancelled during the connection attempt.
        if cancelled() {
            self.record_failure(CONNECT_TO_SERVICE, WifiDirectServiceError::Cancelled);
            return None;
        }

        // CreateAndConnectSocket(): the socket adopts a duplicate of `handle`.
        let socket = handle
            .try_clone()
            .ok()
            .and_then(|fd| self.create_and_connect_socket(ip_address, port, fd));
        let Some(socket) = socket else {
            self.record_failure(
                CONNECT_TO_SERVICE,
                WifiDirectServiceError::FailedToConnectSocket,
            );
            return None;
        };

        // Cancelled during the connection attempt.
        if cancelled() {
            self.record_failure(CONNECT_TO_SERVICE, WifiDirectServiceError::Cancelled);
            return None;
        }

        self.histograms
            .record("Nearby.Connections.WifiDirect.ConnectToService.Result", 1);
        Some(Box::new(WifiDirectSocket::with_handle(
            handle,
            socket,
            self.histograms.clone(),
        )))
    }

    /// `ListenForService(port)`.
    pub fn listen_for_service(&mut self, port: i32) -> Option<Box<WifiDirectServerSocket>> {
        // Ensure that there is a valid WiFi Direct connection.
        if self.connection.is_none() {
            self.record_failure(LISTEN_FOR_SERVICE, WifiDirectServiceError::NoConnection);
            return None;
        }

        // Create the server socket.
        let Some(handle) = self.network.create_platform_socket() else {
            self.record_failure(
                LISTEN_FOR_SERVICE,
                WifiDirectServiceError::FailedToCreatePlatformSocket,
            );
            return None;
        };

        // Socket not associated at the platform layer.
        let associated = handle
            .try_clone()
            .ok()
            .is_some_and(|fd| self.associate_socket(fd));
        if !associated {
            self.record_failure(
                LISTEN_FOR_SERVICE,
                WifiDirectServiceError::FailedToAssociateSocket,
            );
            return None;
        }

        let tcp_port =
            TcpServerSocketPort::from_int(port).unwrap_or_else(TcpServerSocketPort::random);

        // Open a firewall hole.
        let Some(firewall_hole) = self.firewall_hole_factory.open_firewall_hole(tcp_port) else {
            self.record_failure(
                LISTEN_FOR_SERVICE,
                WifiDirectServiceError::FailedToOpenFirewallHole,
            );
            return None;
        };

        // Listen last, so that the socket is assigned at once.
        let socket = self.create_and_listen_to_socket(tcp_port.port(), handle);
        let Some(socket) = socket else {
            self.record_failure(
                LISTEN_FOR_SERVICE,
                WifiDirectServiceError::FailedToListenToSocket,
            );
            return None;
        };

        self.histograms
            .record("Nearby.Connections.WifiDirect.ListenForService.Result", 1);
        // The TCP server socket owns the descriptor, as `handle.release()` does in C++.
        Some(Box::new(WifiDirectServerSocket::new(
            Some(firewall_hole),
            Some(socket),
            self.histograms.clone(),
        )))
    }

    /// `GetDynamicPortRange()`: not implemented, as in C++.
    pub fn get_dynamic_port_range(&self) -> Option<(i32, i32)> {
        None
    }

    /// `OnDisconnect()`: the group has been disconnected, so the connection is reset.
    pub fn on_disconnect(&mut self) {
        self.connection = None;
    }

    /// `AssociateSocket(socket)` and `OnSocketAssociated`.
    ///
    /// # Panics
    ///
    /// Panics if there is no connection (`CHECK(connection_.is_bound())`).
    fn associate_socket(&self, socket: OwnedFd) -> bool {
        // CHECK(connection_.is_bound()): both callers have a connection.
        let connection = self
            .connection
            .as_ref()
            .expect("AssociateSocket without a WiFi Direct connection");
        let success = connection.associate_socket(socket);
        self.histograms.record(
            "Nearby.Connections.WifiDirect.AssociateSocket.Result",
            i64::from(success),
        );
        success
    }

    /// `CreateAndConnectSocket(ip_address, port, fd)`.
    fn create_and_connect_socket(
        &self,
        ip_address: &str,
        port: i32,
        fd: OwnedFd,
    ) -> Option<Rc<RefCell<dyn StreamSocket>>> {
        // Invalid address.
        let ip = IPAddress::from_ip_literal(ip_address)?;
        // The C++ IPEndPoint takes a uint16_t port, so `port` wraps.
        let end_point = IPEndPoint::new(ip, port as u16, None);
        // OnSocketConnected(): a negative result gives no socket.
        self.network.connect(fd, end_point).ok()
    }

    /// `CreateAndListenToSocket(port, fd)`.
    fn create_and_listen_to_socket(
        &self,
        port: u16,
        fd: OwnedFd,
    ) -> Option<Box<dyn TcpServerSocketRemote>> {
        // Build the address object.
        let address = IPAddress::from_ip_literal(&self.ipv4_address)?;
        let end_point = IPEndPoint::new(address, port, None);
        self.network.listen(fd, end_point)
    }

    /// Records a failed `ConnectToService` or `ListenForService`: the error,
    /// and `Result` false.
    fn record_failure(&self, prefix: &str, error: WifiDirectServiceError) {
        self.histograms
            .record(&format!("{prefix}.Error"), error as i64);
        self.histograms.record(&format!("{prefix}.Result"), 0);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::rc::Rc;

    use chrome_services_s3::sharing::nearby::platform::wifi_direct_socket::StreamSocket;
    use chromeos_ash_s16::tcp_server_socket_port::TcpServerSocketPort;
    use chromium_base::metrics::Histograms;
    use chromium_mojom::chromeos::ash::services::wifi_direct::public::mojom::wifi_direct_manager::{
        WifiCredentials, WifiDirectConnectionProperties, WifiDirectOperationResult,
        WifiP2PCapabilities,
    };
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::ip_endpoint::IPEndPoint;

    use super::super::wifi_direct_server_socket::test_support::{
        FakeFirewallHole, FakeStreamSocket, FakeTcpServerSocket,
    };
    use super::super::wifi_direct_server_socket::{FirewallHoleRemote, TcpServerSocketRemote};
    use super::*;

    const TEST_IPV4_ADDRESS: &str = "127.0.0.1";
    /// The C++ tests use a random port. The fake listener does not bind a
    /// socket, so a fixed port is enough.
    const TEST_PORT: i32 = 50123;
    const TEST_SSID: &str = "DIRECT-xx";
    const TEST_PASSWORD: &str = "ABCD1234";
    const TEST_FREQUENCY: u32 = 123456;

    /// `ERR_CONNECTION_REFUSED`: the connect to an endpoint that nothing accepts on.
    const ERR_CONNECTION_REFUSED: i32 = -102;

    const IS_P2P_SUPPORTED: &str = "Nearby.Connections.WifiDirect.IsP2pSupported";
    const CREATE_GROUP_RESULT: &str = "Nearby.Connections.WifiDirect.CreateWifiDirectGroup.Result";
    const CREATE_GROUP_ERROR: &str = "Nearby.Connections.WifiDirect.CreateWifiDirectGroup.Error";
    const CONNECT_GROUP_RESULT: &str =
        "Nearby.Connections.WifiDirect.ConnectToWifiDirectGroup.Result";
    const CONNECT_GROUP_ERROR: &str =
        "Nearby.Connections.WifiDirect.ConnectToWifiDirectGroup.Error";
    const ASSOCIATE_SOCKET_RESULT: &str = "Nearby.Connections.WifiDirect.AssociateSocket.Result";
    const CONNECT_TO_SERVICE_RESULT: &str = "Nearby.Connections.WifiDirect.ConnectToService.Result";
    const CONNECT_TO_SERVICE_ERROR: &str = "Nearby.Connections.WifiDirect.ConnectToService.Error";
    const LISTEN_FOR_SERVICE_RESULT: &str = "Nearby.Connections.WifiDirect.ListenForService.Result";
    const LISTEN_FOR_SERVICE_ERROR: &str = "Nearby.Connections.WifiDirect.ListenForService.Error";

    /// `ash::wifi_direct::mojom::WifiDirectConnection`. `did_associate` is set to
    /// `should_associate` when a socket is associated, as in the C++ fake.
    struct FakeWifiDirectConnection {
        did_associate: Cell<bool>,
        should_associate: bool,
        ipv4_address: String,
    }

    impl FakeWifiDirectConnection {
        fn new(should_associate: bool, ipv4_address: &str) -> Rc<Self> {
            Rc::new(Self {
                did_associate: Cell::new(false),
                should_associate,
                ipv4_address: ipv4_address.to_owned(),
            })
        }
    }

    impl WifiDirectConnectionRemote for FakeWifiDirectConnection {
        fn get_properties(&self) -> WifiDirectConnectionProperties {
            WifiDirectConnectionProperties {
                credentials: WifiCredentials {
                    ssid: TEST_SSID.to_owned(),
                    passphrase: TEST_PASSWORD.to_owned(),
                },
                frequency: TEST_FREQUENCY,
                ipv4_address: self.ipv4_address.clone(),
            }
        }

        fn associate_socket(&self, _socket: OwnedFd) -> bool {
            self.did_associate.set(self.should_associate);
            self.should_associate
        }
    }

    /// `ash::wifi_direct::mojom::WifiDirectManager`. It hands out its connection
    /// once, as the C++ fake moves it into the mojo pipe.
    struct FakeWifiDirectManager {
        is_interface_valid: Cell<bool>,
        connection: RefCell<Option<Rc<FakeWifiDirectConnection>>>,
        expected_ssid: RefCell<String>,
        expected_password: RefCell<String>,
        expected_frequency: Cell<Option<u32>>,
    }

    impl FakeWifiDirectManager {
        fn new() -> Self {
            Self {
                is_interface_valid: Cell::new(true),
                connection: RefCell::new(None),
                expected_ssid: RefCell::new(String::new()),
                expected_password: RefCell::new(String::new()),
                expected_frequency: Cell::new(None),
            }
        }

        fn set_connection(&self, connection: Option<Rc<FakeWifiDirectConnection>>) {
            *self.connection.borrow_mut() = connection;
        }

        fn set_expected_credentials(&self, ssid: &str, password: &str) {
            *self.expected_ssid.borrow_mut() = ssid.to_owned();
            *self.expected_password.borrow_mut() = password.to_owned();
        }

        fn set_expected_frequency(&self, frequency: Option<u32>) {
            self.expected_frequency.set(frequency);
        }

        fn return_connection(
            &self,
        ) -> (
            WifiDirectOperationResult,
            Option<Rc<dyn WifiDirectConnectionRemote>>,
        ) {
            let connection = self.connection.borrow_mut().take();
            match connection {
                None => (WifiDirectOperationResult::kNotSupported, None),
                Some(connection) => {
                    let connection: Rc<dyn WifiDirectConnectionRemote> = connection;
                    (WifiDirectOperationResult::kSuccess, Some(connection))
                }
            }
        }
    }

    impl WifiDirectManagerRemote for FakeWifiDirectManager {
        fn get_wifi_p2p_capabilities(&self) -> WifiP2PCapabilities {
            WifiP2PCapabilities {
                is_owner_ready: false,
                is_client_ready: false,
                is_p2p_supported: self.is_interface_valid.get(),
            }
        }

        fn create_wifi_direct_group(
            &self,
            _credentials: WifiCredentials,
        ) -> (
            WifiDirectOperationResult,
            Option<Rc<dyn WifiDirectConnectionRemote>>,
        ) {
            self.return_connection()
        }

        fn connect_to_wifi_direct_group(
            &self,
            credentials: WifiCredentials,
            frequency: Option<u32>,
        ) -> (
            WifiDirectOperationResult,
            Option<Rc<dyn WifiDirectConnectionRemote>>,
        ) {
            assert_eq!(credentials.ssid, *self.expected_ssid.borrow());
            assert_eq!(credentials.passphrase, *self.expected_password.borrow());
            assert_eq!(frequency, self.expected_frequency.get());
            self.return_connection()
        }
    }

    /// `sharing::mojom::FirewallHoleFactory`. It opens a hole when `should_succeed`.
    struct FakeFirewallHoleFactory {
        should_succeed: Cell<bool>,
    }

    impl FirewallHoleFactoryRemote for FakeFirewallHoleFactory {
        fn open_firewall_hole(
            &self,
            _port: TcpServerSocketPort,
        ) -> Option<Box<dyn FirewallHoleRemote>> {
            if self.should_succeed.get() {
                Some(Box::new(FakeFirewallHole {
                    dropped: Rc::new(Cell::new(false)),
                }))
            } else {
                None
            }
        }
    }

    /// The platform calls. A connect succeeds only to an endpoint that a test
    /// has put in `accepting`, which takes the place of the C++ `AcceptSocket`.
    struct FakeWifiDirectNetwork {
        accepting: RefCell<Vec<IPEndPoint>>,
    }

    impl FakeWifiDirectNetwork {
        fn new() -> Self {
            Self {
                accepting: RefCell::new(Vec::new()),
            }
        }

        /// The C++ `AcceptSocket(port)`: a server accepts on the test address.
        fn accept_socket(&self, port: i32) {
            let ip = IPAddress::from_ip_literal(TEST_IPV4_ADDRESS).unwrap();
            let port = u16::try_from(port).unwrap();
            self.accepting
                .borrow_mut()
                .push(IPEndPoint::new(ip, port, None));
        }
    }

    impl WifiDirectNetwork for FakeWifiDirectNetwork {
        fn create_platform_socket(&self) -> Option<OwnedFd> {
            // A real descriptor, so that the medium can duplicate it. The other
            // end is dropped at once.
            let (fd, _peer) = UnixStream::pair().ok()?;
            Some(OwnedFd::from(fd))
        }

        fn listen(
            &self,
            _fd: OwnedFd,
            end_point: IPEndPoint,
        ) -> Option<Box<dyn TcpServerSocketRemote>> {
            Some(Box::new(FakeTcpServerSocket {
                local: end_point,
                accept_result: Ok(()),
            }))
        }

        fn connect(
            &self,
            _fd: OwnedFd,
            end_point: IPEndPoint,
        ) -> Result<Rc<RefCell<dyn StreamSocket>>, i32> {
            if self.accepting.borrow().contains(&end_point) {
                let stream: Rc<RefCell<dyn StreamSocket>> = Rc::new(RefCell::new(FakeStreamSocket));
                Ok(stream)
            } else {
                Err(ERR_CONNECTION_REFUSED)
            }
        }
    }

    struct FakeCancellationFlag {
        cancelled: bool,
    }

    impl CancellationFlag for FakeCancellationFlag {
        fn cancelled(&self) -> bool {
            self.cancelled
        }
    }

    /// The fakes, the medium and the histograms that the medium records to.
    struct Fixture {
        manager: Rc<FakeWifiDirectManager>,
        firewall_hole_factory: Rc<FakeFirewallHoleFactory>,
        network: Rc<FakeWifiDirectNetwork>,
        histograms: Histograms,
        medium: WifiDirectMedium,
    }

    impl Fixture {
        fn new() -> Self {
            let manager = Rc::new(FakeWifiDirectManager::new());
            let firewall_hole_factory = Rc::new(FakeFirewallHoleFactory {
                should_succeed: Cell::new(false),
            });
            let network = Rc::new(FakeWifiDirectNetwork::new());
            let histograms = Histograms::default();
            let medium = WifiDirectMedium::new(
                manager.clone(),
                firewall_hole_factory.clone(),
                network.clone(),
                histograms.clone(),
            );
            Self {
                manager,
                firewall_hole_factory,
                network,
                histograms,
                medium,
            }
        }

        /// Credentials as the C++ tests set them before a connect.
        fn credentials(frequency: i32) -> WifiDirectCredentials {
            let mut credentials = WifiDirectCredentials::new();
            credentials.set_ssid(TEST_SSID);
            credentials.set_password(TEST_PASSWORD);
            credentials.set_frequency(frequency);
            credentials
        }
    }

    fn expect_total(histograms: &Histograms, name: &str, total: usize) {
        assert_eq!(histograms.total(name), total, "total count of {name}");
    }

    fn expect_bucket(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(
            histograms.count(name, sample),
            count,
            "count of {name} sample {sample}"
        );
    }

    #[test]
    fn is_interface_valid_valid() {
        let f = Fixture::new();
        f.manager.is_interface_valid.set(true);
        expect_total(&f.histograms, IS_P2P_SUPPORTED, 0);
        assert!(f.medium.is_interface_valid());
        expect_total(&f.histograms, IS_P2P_SUPPORTED, 1);
        expect_bucket(&f.histograms, IS_P2P_SUPPORTED, 1, 1);
    }

    #[test]
    fn is_interface_valid_invalid() {
        let f = Fixture::new();
        f.manager.is_interface_valid.set(false);
        expect_total(&f.histograms, IS_P2P_SUPPORTED, 0);
        assert!(!f.medium.is_interface_valid());
        expect_total(&f.histograms, IS_P2P_SUPPORTED, 1);
        expect_bucket(&f.histograms, IS_P2P_SUPPORTED, 0, 1);
    }

    #[test]
    fn start_wifi_direct_missing_connection() {
        let mut f = Fixture::new();
        f.manager.set_connection(None);
        expect_total(&f.histograms, CREATE_GROUP_RESULT, 0);
        expect_total(&f.histograms, CREATE_GROUP_ERROR, 0);
        let mut credentials = WifiDirectCredentials::new();
        assert!(!f.medium.start_wifi_direct(&mut credentials));
        expect_total(&f.histograms, CREATE_GROUP_RESULT, 1);
        expect_bucket(&f.histograms, CREATE_GROUP_RESULT, 0, 1);
        expect_total(&f.histograms, CREATE_GROUP_ERROR, 1);
        expect_bucket(
            &f.histograms,
            CREATE_GROUP_ERROR,
            WifiDirectOperationResult::kNotSupported as i64,
            1,
        );
    }

    #[test]
    fn start_wifi_direct_valid_connection() {
        let mut f = Fixture::new();
        let connection = FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS);
        f.manager.set_connection(Some(connection));
        expect_total(&f.histograms, CREATE_GROUP_RESULT, 0);
        expect_total(&f.histograms, CREATE_GROUP_ERROR, 0);
        let mut credentials = WifiDirectCredentials::new();
        assert!(f.medium.start_wifi_direct(&mut credentials));
        assert_eq!(credentials.get_ip_address(), TEST_IPV4_ADDRESS);
        assert_eq!(credentials.get_gateway(), TEST_IPV4_ADDRESS);
        assert_eq!(credentials.get_ssid(), TEST_SSID);
        assert_eq!(credentials.get_password(), TEST_PASSWORD);
        assert_eq!(credentials.get_frequency(), TEST_FREQUENCY as i32);
        expect_total(&f.histograms, CREATE_GROUP_RESULT, 1);
        expect_bucket(&f.histograms, CREATE_GROUP_RESULT, 1, 1);
        expect_total(&f.histograms, CREATE_GROUP_ERROR, 0);
    }

    #[test]
    fn stop_wifi_direct_missing_connection() {
        let mut f = Fixture::new();
        f.manager.set_connection(None);
        let mut credentials = WifiDirectCredentials::new();
        assert!(!f.medium.start_wifi_direct(&mut credentials));
        assert!(!f.medium.stop_wifi_direct());
    }

    #[test]
    fn stop_wifi_direct_existing_connection() {
        let mut f = Fixture::new();
        f.manager
            .set_connection(Some(FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS)));
        let mut credentials = WifiDirectCredentials::new();
        assert!(f.medium.start_wifi_direct(&mut credentials));
        assert!(f.medium.stop_wifi_direct());
    }

    #[test]
    fn connect_wifi_direct_missing_connection() {
        let mut f = Fixture::new();
        f.manager.set_connection(None);
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(Some(TEST_FREQUENCY));
        expect_total(&f.histograms, CONNECT_GROUP_RESULT, 0);
        expect_total(&f.histograms, CONNECT_GROUP_ERROR, 0);
        let mut credentials = Fixture::credentials(TEST_FREQUENCY as i32);
        assert!(!f.medium.connect_wifi_direct(&mut credentials));
        expect_total(&f.histograms, CONNECT_GROUP_RESULT, 1);
        expect_bucket(&f.histograms, CONNECT_GROUP_RESULT, 0, 1);
        expect_total(&f.histograms, CONNECT_GROUP_ERROR, 1);
        expect_bucket(
            &f.histograms,
            CONNECT_GROUP_ERROR,
            WifiDirectOperationResult::kNotSupported as i64,
            1,
        );
    }

    #[test]
    fn connect_wifi_direct_valid_connection_valid_frequency() {
        let mut f = Fixture::new();
        f.manager
            .set_connection(Some(FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS)));
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(Some(TEST_FREQUENCY));
        expect_total(&f.histograms, CONNECT_GROUP_RESULT, 0);
        expect_total(&f.histograms, CONNECT_GROUP_ERROR, 0);
        let mut credentials = Fixture::credentials(TEST_FREQUENCY as i32);
        assert!(f.medium.connect_wifi_direct(&mut credentials));
        expect_total(&f.histograms, CONNECT_GROUP_RESULT, 1);
        expect_bucket(&f.histograms, CONNECT_GROUP_RESULT, 1, 1);
        expect_total(&f.histograms, CONNECT_GROUP_ERROR, 0);
    }

    #[test]
    fn connect_wifi_direct_valid_connection_invalid_frequency() {
        let mut f = Fixture::new();
        f.manager
            .set_connection(Some(FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS)));
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(None);
        expect_total(&f.histograms, CONNECT_GROUP_RESULT, 0);
        expect_total(&f.histograms, CONNECT_GROUP_ERROR, 0);
        // A frequency of -1 is not set, so no frequency is sent.
        let mut credentials = Fixture::credentials(-1);
        assert!(f.medium.connect_wifi_direct(&mut credentials));
        expect_total(&f.histograms, CONNECT_GROUP_RESULT, 1);
        expect_bucket(&f.histograms, CONNECT_GROUP_RESULT, 1, 1);
        expect_total(&f.histograms, CONNECT_GROUP_ERROR, 0);
    }

    #[test]
    fn disconnect_wifi_direct_missing_connection() {
        let mut f = Fixture::new();
        f.manager.set_connection(None);
        // The C++ test sets only the frequency: no SSID or password.
        let mut credentials = WifiDirectCredentials::new();
        credentials.set_frequency(0);
        assert!(!f.medium.connect_wifi_direct(&mut credentials));
        assert!(!f.medium.disconnect_wifi_direct());
    }

    #[test]
    fn disconnect_wifi_direct_existing_connection() {
        let mut f = Fixture::new();
        f.manager
            .set_connection(Some(FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS)));
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(Some(TEST_FREQUENCY));
        let mut credentials = Fixture::credentials(TEST_FREQUENCY as i32);
        assert!(f.medium.connect_wifi_direct(&mut credentials));
        assert!(f.medium.disconnect_wifi_direct());
    }

    #[test]
    fn connect_to_service_success() {
        let mut f = Fixture::new();
        let connection = FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS);
        f.manager.set_connection(Some(connection.clone()));
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(Some(TEST_FREQUENCY));
        let mut credentials = Fixture::credentials(TEST_FREQUENCY as i32);
        assert!(f.medium.connect_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_ERROR, 0);

        f.network.accept_socket(TEST_PORT);
        let flag = FakeCancellationFlag { cancelled: false };
        assert!(f
            .medium
            .connect_to_service(TEST_IPV4_ADDRESS, TEST_PORT, Some(&flag))
            .is_some());
        assert!(connection.did_associate.get());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_RESULT, 1);
        expect_bucket(&f.histograms, CONNECT_TO_SERVICE_RESULT, 1, 1);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_ERROR, 0);
    }

    #[test]
    fn connect_to_service_missing_connection() {
        let mut f = Fixture::new();
        f.manager.set_connection(None);
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(Some(TEST_FREQUENCY));
        let mut credentials = Fixture::credentials(TEST_FREQUENCY as i32);
        assert!(!f.medium.connect_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_ERROR, 0);

        f.network.accept_socket(TEST_PORT);
        let flag = FakeCancellationFlag { cancelled: false };
        assert!(f
            .medium
            .connect_to_service(TEST_IPV4_ADDRESS, TEST_PORT, Some(&flag))
            .is_none());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_RESULT, 1);
        expect_bucket(&f.histograms, CONNECT_TO_SERVICE_RESULT, 0, 1);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_ERROR, 1);
        expect_bucket(
            &f.histograms,
            CONNECT_TO_SERVICE_ERROR,
            WifiDirectServiceError::NoConnection as i64,
            1,
        );
    }

    #[test]
    fn connect_to_service_fail_to_associates_socket() {
        let mut f = Fixture::new();
        f.manager.set_connection(Some(FakeWifiDirectConnection::new(
            false,
            TEST_IPV4_ADDRESS,
        )));
        f.manager.set_expected_credentials(TEST_SSID, TEST_PASSWORD);
        f.manager.set_expected_frequency(Some(TEST_FREQUENCY));
        let mut credentials = Fixture::credentials(TEST_FREQUENCY as i32);
        assert!(f.medium.connect_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_RESULT, 0);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_ERROR, 0);

        f.network.accept_socket(TEST_PORT);
        let flag = FakeCancellationFlag { cancelled: false };
        assert!(f
            .medium
            .connect_to_service(TEST_IPV4_ADDRESS, TEST_PORT, Some(&flag))
            .is_none());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1);
        expect_bucket(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0, 1);
        expect_bucket(&f.histograms, CONNECT_TO_SERVICE_RESULT, 0, 1);
        expect_total(&f.histograms, CONNECT_TO_SERVICE_ERROR, 1);
        expect_bucket(
            &f.histograms,
            CONNECT_TO_SERVICE_ERROR,
            WifiDirectServiceError::FailedToAssociateSocket as i64,
            1,
        );
    }

    #[test]
    fn listen_for_service_success() {
        let mut f = Fixture::new();
        let connection = FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS);
        f.manager.set_connection(Some(connection.clone()));
        f.firewall_hole_factory.should_succeed.set(true);
        let mut credentials = WifiDirectCredentials::new();
        assert!(f.medium.start_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 0);

        assert!(f.medium.listen_for_service(TEST_PORT).is_some());
        assert!(connection.did_associate.get());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1);
        expect_bucket(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1, 1);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 1);
        expect_bucket(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 1, 1);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 0);
    }

    #[test]
    fn listen_for_service_missing_connection() {
        let mut f = Fixture::new();
        f.manager.set_connection(None);
        f.firewall_hole_factory.should_succeed.set(true);
        let mut credentials = WifiDirectCredentials::new();
        assert!(!f.medium.start_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 0);

        assert!(f.medium.listen_for_service(TEST_PORT).is_none());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_bucket(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0, 1);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 1);
        expect_bucket(
            &f.histograms,
            LISTEN_FOR_SERVICE_ERROR,
            WifiDirectServiceError::NoConnection as i64,
            1,
        );
    }

    #[test]
    fn listen_for_service_fail_to_associate_socket() {
        let mut f = Fixture::new();
        let connection = FakeWifiDirectConnection::new(false, TEST_IPV4_ADDRESS);
        f.manager.set_connection(Some(connection.clone()));
        f.firewall_hole_factory.should_succeed.set(true);
        let mut credentials = WifiDirectCredentials::new();
        assert!(f.medium.start_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 0);

        assert!(f.medium.listen_for_service(TEST_PORT).is_none());
        assert!(!connection.did_associate.get());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1);
        expect_bucket(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0, 1);
        expect_bucket(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0, 1);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 1);
        expect_bucket(
            &f.histograms,
            LISTEN_FOR_SERVICE_ERROR,
            WifiDirectServiceError::FailedToAssociateSocket as i64,
            1,
        );
    }

    #[test]
    fn listen_for_service_fail_to_open_firewall_hole() {
        let mut f = Fixture::new();
        let connection = FakeWifiDirectConnection::new(true, TEST_IPV4_ADDRESS);
        f.manager.set_connection(Some(connection.clone()));
        f.firewall_hole_factory.should_succeed.set(false);
        let mut credentials = WifiDirectCredentials::new();
        assert!(f.medium.start_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 0);

        assert!(f.medium.listen_for_service(TEST_PORT).is_none());
        assert!(connection.did_associate.get());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1);
        expect_bucket(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1, 1);
        expect_bucket(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0, 1);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 1);
        expect_bucket(
            &f.histograms,
            LISTEN_FOR_SERVICE_ERROR,
            WifiDirectServiceError::FailedToOpenFirewallHole as i64,
            1,
        );
    }

    #[test]
    fn listen_for_service_invalid_address() {
        let mut f = Fixture::new();
        let connection = FakeWifiDirectConnection::new(true, "nope");
        f.manager.set_connection(Some(connection.clone()));
        f.firewall_hole_factory.should_succeed.set(true);
        let mut credentials = WifiDirectCredentials::new();
        assert!(f.medium.start_wifi_direct(&mut credentials));
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 0);

        assert!(f.medium.listen_for_service(TEST_PORT).is_none());
        assert!(connection.did_associate.get());
        expect_total(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1);
        expect_bucket(&f.histograms, ASSOCIATE_SOCKET_RESULT, 1, 1);
        expect_bucket(&f.histograms, LISTEN_FOR_SERVICE_RESULT, 0, 1);
        expect_total(&f.histograms, LISTEN_FOR_SERVICE_ERROR, 1);
        expect_bucket(
            &f.histograms,
            LISTEN_FOR_SERVICE_ERROR,
            WifiDirectServiceError::FailedToListenToSocket as i64,
            1,
        );
    }
}
