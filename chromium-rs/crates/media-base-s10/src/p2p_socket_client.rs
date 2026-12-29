// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/p2p_socket_client.h` and `.cc`: the
//! client side of a P2P socket that the network service creates.
//!
//! The C++ class is both the client and the mojom receiver of its socket. Here
//! the state lives in `SharedState`, and a `ClientSink` holds a weak reference
//! to it as the mojom receiver. That avoids a reference cycle, as the C++
//! `Unretained` binding does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chrome_services_s1::sharing::webrtc::p2p_socket_client_delegate::P2PSocketClientDelegate;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, NativeValue, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIpAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIpEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::p2p::{
    P2PHostAndIPEndPoint, P2PPacketInfo, P2PPortRange, P2PReceivedPacket, P2PSendPacketMetrics,
    P2PSocket, P2PSocketClient as MojomP2PSocketClient, P2PSocketManager, P2PSocketOption,
    P2PSocketType,
};
use crypto_s1::random::rand_bytes;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s1::p2p_socket_type::{
    P2PHostAndIPEndPoint as NativeHostAndIpEndPoint, P2PPacketInfo as NativePacketInfo,
    P2PPortRange as NativePortRange, P2PSocketOption as NativeSocketOption,
    P2PSocketType as NativeSocketType,
};
use third_party_api::crypto::SecureRandom;

/// `GetUniqueId`: the random socket id in the high 32 bits and the packet id in
/// the low 32 bits.
fn get_unique_id(random_socket_id: u32, packet_id: u32) -> u64 {
    let mut uid = u64::from(random_socket_id);
    uid <<= 32;
    uid |= u64::from(packet_id);
    uid
}

/// The `net::IPEndPoint` to mojom `IPEndPoint` conversion, as the
/// `services-network-s1` typemap does it.
fn ip_endpoint_to_mojom(endpoint: &IPEndPoint) -> MojomIpEndPoint {
    MojomIpEndPoint {
        address: MojomIpAddress {
            address_bytes: endpoint.address().bytes().span().to_vec(),
        },
        port: endpoint.port(),
    }
}

/// Whether an address has a length that the C++ mojom traits accept: 0 (no
/// address), 4 (IPv4) or 16 (IPv6). The traits reject any other length.
fn is_valid_address_length(len: usize) -> bool {
    len == 0 || len == 4 || len == 16
}

/// The mojom `IPEndPoint` to `net::IPEndPoint` conversion. Returns `None` if
/// the address has a length that the C++ mojom traits reject.
fn ip_endpoint_from_mojom(endpoint: &MojomIpEndPoint) -> Option<IPEndPoint> {
    let bytes = &endpoint.address.address_bytes;
    if !is_valid_address_length(bytes.len()) {
        return None;
    }
    Some(IPEndPoint::new(IPAddress::new(bytes), endpoint.port, None))
}

/// `P2PSocketClient::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Uninitialized,
    Opening,
    Open,
    Closed,
    Error,
}

/// The state that the mojom receiver and the client share.
struct SharedState {
    delegate: Option<Rc<dyn P2PSocketClientDelegate>>,
    state: State,
    socket_id: i32,
}

/// The mojom `P2PSocketClient` that the network service calls. It forwards to
/// the client's delegate.
struct ClientSink {
    shared: Weak<RefCell<SharedState>>,
    /// The task queue of the pipe, where the connection error is posted.
    queue: TaskQueue,
    /// Set when a message was rejected. The C++ closes the pipe then, so no
    /// later message arrives.
    rejected: Cell<bool>,
}

impl ClientSink {
    /// Whether the pipe still delivers messages.
    fn accepts_messages(&self) -> bool {
        !self.rejected.get()
    }

    /// Rejects a message whose data cannot be converted. The C++ closes the
    /// pipe, and `OnConnectionError` runs in a later task.
    fn reject_message(&self) {
        self.rejected.set(true);
        let shared = self.shared.clone();
        self.queue
            .post(move || ClientSink::on_connection_error(&shared));
    }

    /// The delegate, copied out so that no borrow is held while it runs.
    fn delegate(&self) -> Option<Rc<dyn P2PSocketClientDelegate>> {
        self.shared
            .upgrade()
            .and_then(|shared| shared.borrow().delegate.clone())
    }

    /// `P2PSocketClient::OnConnectionError`.
    fn on_connection_error(shared: &Weak<RefCell<SharedState>>) {
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let delegate = {
            let mut state = shared.borrow_mut();
            state.state = State::Error;
            state.delegate.clone()
        };
        if let Some(delegate) = delegate {
            delegate.on_error();
        }
    }
}

impl MojomP2PSocketClient for ClientSink {
    /// `P2PSocketClient::SocketCreated`.
    fn socket_created(&self, local_address: MojomIpEndPoint, remote_address: MojomIpEndPoint) {
        if !self.accepts_messages() {
            return;
        }
        // Both addresses are read before the state changes, as the C++ traits
        // reject the whole message.
        let (Some(local), Some(remote)) = (
            ip_endpoint_from_mojom(&local_address),
            ip_endpoint_from_mojom(&remote_address),
        ) else {
            self.reject_message();
            return;
        };
        if let Some(shared) = self.shared.upgrade() {
            shared.borrow_mut().state = State::Open;
        }
        if let Some(delegate) = self.delegate() {
            delegate.on_open(&local, &remote);
        }
    }

    /// `P2PSocketClient::SendComplete`.
    fn send_complete(&self, send_metrics: P2PSendPacketMetrics) {
        if !self.accepts_messages() {
            return;
        }
        if let Some(delegate) = self.delegate() {
            delegate.on_send_complete(&send_metrics);
        }
    }

    /// `P2PSocketClient::SendBatchComplete`.
    fn send_batch_complete(&self, send_metrics_batch: Vec<P2PSendPacketMetrics>) {
        if !self.accepts_messages() {
            return;
        }
        if let Some(delegate) = self.delegate() {
            for send_metrics in &send_metrics_batch {
                delegate.on_send_complete(send_metrics);
            }
        }
    }

    /// `P2PSocketClient::DataReceived`.
    fn data_received(&self, packets: Vec<P2PReceivedPacket>) {
        if !self.accepts_messages() {
            return;
        }
        debug_assert!(!packets.is_empty());
        debug_assert!(
            self.shared
                .upgrade()
                .is_some_and(|shared| shared.borrow().state == State::Open),
            "DataReceived while the socket is not open"
        );
        // The C++ traits read the whole vector first: one bad address rejects
        // the message, and no packet of it is delivered.
        let mut addresses = Vec::with_capacity(packets.len());
        for packet in &packets {
            let Some(address) = ip_endpoint_from_mojom(&packet.socket_address) else {
                self.reject_message();
                return;
            };
            addresses.push(address);
        }
        if let Some(delegate) = self.delegate() {
            for (packet, address) in packets.iter().zip(&addresses) {
                delegate.on_data_received(address, &packet.data, packet.timestamp);
            }
        }
    }
}

/// `P2PSocketClient`.
pub struct P2PSocketClient {
    socket_manager: Rc<dyn P2PSocketManager>,
    traffic_annotation: NetworkTrafficAnnotationTag,
    shared: Rc<RefCell<SharedState>>,
    random_socket_id: u32,
    next_packet_id: u32,
    socket: Option<Remote<dyn P2PSocket>>,
    receiver: Option<Receiver<dyn MojomP2PSocketClient>>,
}

impl P2PSocketClient {
    /// `P2PSocketClient::P2PSocketClient`. The random socket id comes from
    /// `rng`, which the C++ takes from `crypto::RandBytes`.
    pub fn new(
        socket_manager: Rc<dyn P2PSocketManager>,
        traffic_annotation: NetworkTrafficAnnotationTag,
        rng: &dyn SecureRandom,
    ) -> Self {
        let mut random = [0u8; 4];
        rand_bytes(rng, &mut random);
        Self {
            socket_manager,
            traffic_annotation,
            shared: Rc::new(RefCell::new(SharedState {
                delegate: None,
                state: State::Uninitialized,
                socket_id: 0,
            })),
            random_socket_id: u32::from_ne_bytes(random),
            next_packet_id: 0,
            socket: None,
            receiver: None,
        }
    }

    fn state(&self) -> State {
        self.shared.borrow().state
    }

    /// `P2PSocketClient::Init`. Creates the socket in the network service.
    /// `delegate` is owned by the client, where the C++ keeps a raw pointer.
    /// `queue` carries the mojo messages of the new pipes. The C++ min and max
    /// ports are one `P2PPortRange`.
    pub fn init(
        &mut self,
        queue: &TaskQueue,
        socket_type: NativeSocketType,
        local_address: &IPEndPoint,
        port_range: NativePortRange,
        remote_address: NativeHostAndIpEndPoint,
        delegate: Rc<dyn P2PSocketClientDelegate>,
    ) {
        self.shared.borrow_mut().delegate = Some(delegate);
        debug_assert_eq!(self.state(), State::Uninitialized, "Init called twice");
        self.shared.borrow_mut().state = State::Opening;

        let (client_remote, client_receiver) = bindings::pipe::<dyn MojomP2PSocketClient>(queue);
        let (socket_remote, socket_receiver) = bindings::pipe::<dyn P2PSocket>(queue);
        self.socket = Some(socket_remote.bind());

        let sink: Rc<dyn MojomP2PSocketClient> = Rc::new(ClientSink {
            shared: Rc::downgrade(&self.shared),
            queue: queue.clone(),
            rejected: Cell::new(false),
        });
        let receiver = client_receiver.bind(sink);
        let weak = Rc::downgrade(&self.shared);
        receiver.set_disconnect_handler(move || ClientSink::on_connection_error(&weak));
        self.receiver = Some(receiver);

        let annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: self.traffic_annotation.unique_id_hash_code as u32,
        };
        self.socket_manager.create_socket(
            P2PSocketType(socket_type as i32),
            ip_endpoint_to_mojom(local_address),
            P2PPortRange {
                native: NativeValue::new(port_range),
            },
            P2PHostAndIPEndPoint {
                native: NativeValue::new(remote_address),
            },
            annotation,
            client_remote,
            socket_receiver,
        );
    }

    /// `P2PSocketClient::Send`. Returns the unique id of the packet. The packet
    /// is only sent when the socket is open.
    pub fn send<O: Clone + 'static>(
        &mut self,
        address: &IPEndPoint,
        data: &[u8],
        options: O,
    ) -> u64 {
        self.next_packet_id = self.next_packet_id.wrapping_add(1);
        let unique_id = get_unique_id(self.random_socket_id, self.next_packet_id);
        let state = self.state();
        debug_assert!(state == State::Open || state == State::Error);
        if state == State::Open {
            self.send_with_packet_id(address, data, options, unique_id);
        }
        unique_id
    }

    /// `P2PSocketClient::SendWithPacketId`.
    fn send_with_packet_id<O: Clone + 'static>(
        &self,
        address: &IPEndPoint,
        data: &[u8],
        options: O,
        packet_id: u64,
    ) {
        let info = NativePacketInfo::new(address.clone(), options, packet_id);
        let packet_info = P2PPacketInfo {
            native: NativeValue::new(info),
        };
        let data = data.to_vec();
        if let Some(socket) = &self.socket {
            socket.call(move |socket| socket.send(data, packet_info));
        }
    }

    /// `P2PSocketClient::SetOption`.
    pub fn set_option(&mut self, option: NativeSocketOption, value: i32) {
        let state = self.state();
        debug_assert!(state == State::Open || state == State::Error);
        if state == State::Open {
            if let Some(socket) = &self.socket {
                socket.call(move |socket| {
                    socket.set_option(P2PSocketOption(option as i32), value);
                });
            }
        }
    }

    /// `P2PSocketClient::Close`.
    pub fn close(&mut self) {
        {
            let mut shared = self.shared.borrow_mut();
            shared.delegate = None;
        }
        self.socket = None;
        self.shared.borrow_mut().state = State::Closed;
    }

    /// `P2PSocketClient::GetSocketID`.
    pub fn get_socket_id(&self) -> i32 {
        self.shared.borrow().socket_id
    }

    /// `P2PSocketClient::SetDelegate`.
    pub fn set_delegate(&mut self, delegate: Option<Rc<dyn P2PSocketClientDelegate>>) {
        self.shared.borrow_mut().delegate = delegate;
    }
}

impl Drop for P2PSocketClient {
    fn drop(&mut self) {
        // The C++ destructor CHECKs this. It is skipped while unwinding, so a
        // panic is not doubled into an abort.
        if !std::thread::panicking() {
            let state = self.state();
            assert!(
                state == State::Closed || state == State::Uninitialized,
                "P2PSocketClient dropped while open"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chromium_base::time::TimeTicks;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver};
    use chromium_mojom::services::network::public::mojom::address_family::AddressFamily;
    use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomAddress;
    use chromium_mojom::services::network::public::mojom::p2p::{
        P2PNetworkNotificationClient, P2PPacketInfo as MojomPacketInfo, P2PSendPacket,
        P2PSendPacketMetrics as MojomSendMetrics,
    };

    use super::*;

    #[test]
    fn unique_id_combines_the_random_id_and_the_packet_id() {
        assert_eq!(get_unique_id(0, 0), 0);
        assert_eq!(get_unique_id(1, 2), (1u64 << 32) | 2);
        assert_eq!(get_unique_id(u32::MAX, u32::MAX), u64::MAX);
    }

    /// The random bytes of the socket id: four bytes of 0x2a.
    struct FixedRandom;

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            out.fill(0x2a);
        }
    }

    /// The delegate counts the calls that the tests check.
    #[derive(Default)]
    struct CountingDelegate {
        opened: Cell<usize>,
        errors: Cell<usize>,
        received: Cell<usize>,
    }

    impl P2PSocketClientDelegate for CountingDelegate {
        fn on_open(&self, _local: &IPEndPoint, _remote: &IPEndPoint) {
            self.opened.set(self.opened.get() + 1);
        }
        fn on_send_complete(&self, _send_metrics: &MojomSendMetrics) {}
        fn on_error(&self) {
            self.errors.set(self.errors.get() + 1);
        }
        fn on_data_received(&self, _address: &IPEndPoint, _data: &[u8], _ts: TimeTicks) {
            self.received.set(self.received.get() + 1);
        }
    }

    /// The network service side of the socket: it records the arguments of
    /// `CreateSocket` and the calls that reach the socket.
    #[derive(Default)]
    struct FakeSocket {
        options: Rc<RefCell<Vec<(i32, i32)>>>,
    }

    impl P2PSocket for FakeSocket {
        fn send(&self, _data: Vec<u8>, _packet_info: MojomPacketInfo) {}
        fn send_batch(&self, _packet_batch: Vec<P2PSendPacket>) {}
        fn set_option(&self, option: P2PSocketOption, value: i32) {
            self.options.borrow_mut().push((option.0, value));
        }
    }

    #[derive(Default)]
    struct FakeManager {
        created_types: RefCell<Vec<i32>>,
        client: RefCell<Option<PendingRemote<dyn MojomP2PSocketClient>>>,
        socket_receiver: RefCell<Option<Receiver<dyn P2PSocket>>>,
        options: Rc<RefCell<Vec<(i32, i32)>>>,
    }

    impl P2PSocketManager for FakeManager {
        fn start_network_notifications(
            &self,
            _client: PendingRemote<dyn P2PNetworkNotificationClient>,
        ) {
        }

        fn get_host_address(
            &self,
            _host_name: String,
            _address_family: Option<AddressFamily>,
            _enable_mdns: bool,
            _callback: Box<dyn FnOnce(Vec<MojomAddress>)>,
        ) {
        }

        fn create_socket(
            &self,
            r#type: P2PSocketType,
            _local_address: MojomIpEndPoint,
            _port_range: P2PPortRange,
            _remote_address: P2PHostAndIPEndPoint,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
            client: PendingRemote<dyn MojomP2PSocketClient>,
            socket: PendingReceiver<dyn P2PSocket>,
        ) {
            self.created_types.borrow_mut().push(r#type.0);
            *self.client.borrow_mut() = Some(client);
            let fake: Rc<dyn P2PSocket> = Rc::new(FakeSocket {
                options: Rc::clone(&self.options),
            });
            *self.socket_receiver.borrow_mut() = Some(socket.bind(fake));
        }
    }

    /// A mojom endpoint on port 4000 whose address has the bytes given.
    fn mojom_endpoint(address_bytes: Vec<u8>) -> MojomIpEndPoint {
        MojomIpEndPoint {
            address: MojomIpAddress { address_bytes },
            port: 4000,
        }
    }

    /// Creates the socket of a client through `init`, and returns the client,
    /// its delegate, the fake manager and the network service's end of the
    /// client pipe.
    fn init_client(
        queue: &TaskQueue,
    ) -> (
        P2PSocketClient,
        Rc<CountingDelegate>,
        Rc<FakeManager>,
        Remote<dyn MojomP2PSocketClient>,
    ) {
        let manager = Rc::new(FakeManager::default());
        let mut client = P2PSocketClient::new(
            manager.clone(),
            NetworkTrafficAnnotationTag {
                unique_id_hash_code: 7,
            },
            &FixedRandom,
        );
        let local = IPEndPoint::new(IPAddress::new(&[127, 0, 0, 1]), 4000, None);
        let remote_ip = IPEndPoint::new(IPAddress::new(&[192, 0, 2, 1]), 3478, None);
        let remote =
            NativeHostAndIpEndPoint::new("stun.example.com".to_string(), remote_ip.clone());
        let delegate = Rc::new(CountingDelegate::default());
        client.init(
            queue,
            NativeSocketType::StunTlsClient,
            &local,
            NativePortRange::new(10000, 10100),
            remote,
            delegate.clone(),
        );
        let network_client = manager
            .client
            .borrow_mut()
            .take()
            .expect("the client pipe was passed to CreateSocket")
            .bind();
        (client, delegate, manager, network_client)
    }

    #[test]
    fn socket_created_rejects_a_bad_address_length_and_reports_an_error() {
        let queue = TaskQueue::default();
        let (mut client, delegate, _manager, network_client) = init_client(&queue);
        let remote = ip_endpoint_to_mojom(&IPEndPoint::new(
            IPAddress::new(&[192, 0, 2, 1]),
            3478,
            None,
        ));
        // Three bytes are no IPv4 or IPv6 address, so the C++ traits reject the
        // message and the pipe closes.
        network_client.call(move |c| c.socket_created(mojom_endpoint(vec![1, 2, 3]), remote));
        queue.run_until_idle();
        assert_eq!(delegate.opened.get(), 0);
        assert_eq!(delegate.errors.get(), 1);
        assert_eq!(client.state(), State::Error);
        client.close();
    }

    #[test]
    fn socket_created_accepts_empty_ipv4_and_ipv6_addresses() {
        let queue = TaskQueue::default();
        let (mut client, delegate, _manager, network_client) = init_client(&queue);
        for address in [Vec::new(), vec![192, 0, 2, 1], vec![0x20; 16]] {
            network_client.call(move |c| {
                c.socket_created(mojom_endpoint(address), mojom_endpoint(vec![10, 0, 0, 1]))
            });
        }
        queue.run_until_idle();
        assert_eq!(delegate.opened.get(), 3);
        assert_eq!(delegate.errors.get(), 0);
        assert_eq!(client.state(), State::Open);
        client.close();
    }

    #[test]
    fn data_received_with_a_bad_address_delivers_no_packet() {
        let queue = TaskQueue::default();
        let (mut client, delegate, _manager, network_client) = init_client(&queue);
        let remote = mojom_endpoint(vec![10, 0, 0, 1]);
        network_client.call(move |c| c.socket_created(mojom_endpoint(vec![10, 0, 0, 2]), remote));
        queue.run_until_idle();
        assert_eq!(delegate.opened.get(), 1);

        // The first packet is valid, but the second address has five bytes.
        // The C++ traits read the whole vector, so no packet is delivered.
        let packets = vec![
            P2PReceivedPacket {
                data: vec![1, 2, 3],
                socket_address: mojom_endpoint(vec![10, 0, 0, 3]),
                ..Default::default()
            },
            P2PReceivedPacket {
                data: vec![4],
                socket_address: mojom_endpoint(vec![10, 0, 0, 4, 5]),
                ..Default::default()
            },
        ];
        network_client.call(move |c| c.data_received(packets));
        queue.run_until_idle();
        assert_eq!(delegate.received.get(), 0);
        assert_eq!(delegate.errors.get(), 1);
        assert_eq!(client.state(), State::Error);
        client.close();
    }

    #[test]
    fn init_passes_the_socket_type_and_set_option_passes_the_option_kind() {
        let queue = TaskQueue::default();
        let (mut client, delegate, manager, network_client) = init_client(&queue);
        let local = IPEndPoint::new(IPAddress::new(&[127, 0, 0, 1]), 4000, None);
        let remote_ip = IPEndPoint::new(IPAddress::new(&[192, 0, 2, 1]), 3478, None);

        // C++ P2P_SOCKET_STUN_TLS_CLIENT is the 7th enumerator, so 6.
        assert_eq!(*manager.created_types.borrow(), vec![6]);

        // The network service reports the open socket: this calls
        // `SocketCreated` in the client.
        let local_mojom = ip_endpoint_to_mojom(&local);
        let remote_mojom = ip_endpoint_to_mojom(&remote_ip);
        network_client.call(move |c| c.socket_created(local_mojom, remote_mojom));
        queue.run_until_idle();
        assert_eq!(delegate.opened.get(), 1);

        // P2P_SOCKET_OPT_DSCP is the third enumerator, so 2.
        client.set_option(NativeSocketOption::Dscp, 46);
        queue.run_until_idle();
        assert_eq!(*manager.options.borrow(), vec![(2, 46)]);
        assert!(manager.socket_receiver.borrow().is_some());

        // The destructor CHECKs that the client is closed.
        client.close();
    }
}
