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
//!
//! The generated mojom `P2PSocketType` and `P2PSocketOption` are unit structs
//! with no values, so the socket type and option kind do not reach the network
//! service. See `lib.rs`.

use std::cell::RefCell;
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

/// The mojom `IPEndPoint` to `net::IPEndPoint` conversion.
fn ip_endpoint_from_mojom(endpoint: &MojomIpEndPoint) -> IPEndPoint {
    IPEndPoint::new(
        IPAddress::new(&endpoint.address.address_bytes),
        endpoint.port,
        None,
    )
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
}

impl ClientSink {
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
        if let Some(shared) = self.shared.upgrade() {
            shared.borrow_mut().state = State::Open;
        }
        if let Some(delegate) = self.delegate() {
            delegate.on_open(
                &ip_endpoint_from_mojom(&local_address),
                &ip_endpoint_from_mojom(&remote_address),
            );
        }
    }

    /// `P2PSocketClient::SendComplete`.
    fn send_complete(&self, send_metrics: P2PSendPacketMetrics) {
        if let Some(delegate) = self.delegate() {
            delegate.on_send_complete(&send_metrics);
        }
    }

    /// `P2PSocketClient::SendBatchComplete`.
    fn send_batch_complete(&self, send_metrics_batch: Vec<P2PSendPacketMetrics>) {
        if let Some(delegate) = self.delegate() {
            for send_metrics in &send_metrics_batch {
                delegate.on_send_complete(send_metrics);
            }
        }
    }

    /// `P2PSocketClient::DataReceived`.
    fn data_received(&self, packets: Vec<P2PReceivedPacket>) {
        debug_assert!(!packets.is_empty());
        if let Some(delegate) = self.delegate() {
            for packet in &packets {
                delegate.on_data_received(
                    &ip_endpoint_from_mojom(&packet.socket_address),
                    &packet.data,
                    packet.timestamp,
                );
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
        // The mojom type drops the value. See the module docs.
        let _ = socket_type;
        self.shared.borrow_mut().delegate = Some(delegate);
        debug_assert_eq!(self.state(), State::Uninitialized, "Init called twice");
        self.shared.borrow_mut().state = State::Opening;

        let (client_remote, client_receiver) = bindings::pipe::<dyn MojomP2PSocketClient>(queue);
        let (socket_remote, socket_receiver) = bindings::pipe::<dyn P2PSocket>(queue);
        self.socket = Some(socket_remote.bind());

        let sink: Rc<dyn MojomP2PSocketClient> = Rc::new(ClientSink {
            shared: Rc::downgrade(&self.shared),
        });
        let receiver = client_receiver.bind(sink);
        let weak = Rc::downgrade(&self.shared);
        receiver.set_disconnect_handler(move || ClientSink::on_connection_error(&weak));
        self.receiver = Some(receiver);

        let annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: self.traffic_annotation.unique_id_hash_code as u32,
        };
        self.socket_manager.create_socket(
            // The generated mojom type carries no value. See the module docs.
            P2PSocketType,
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

    /// `P2PSocketClient::SetOption`. The option kind does not reach the network
    /// service. See the module docs.
    pub fn set_option(&mut self, option: NativeSocketOption, value: i32) {
        let state = self.state();
        debug_assert!(state == State::Open || state == State::Error);
        if state == State::Open {
            if let Some(socket) = &self.socket {
                let _ = option;
                socket.call(move |socket| {
                    socket.set_option(P2PSocketOption, value);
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
    use super::*;

    #[test]
    fn unique_id_combines_the_random_id_and_the_packet_id() {
        assert_eq!(get_unique_id(0, 0), 0);
        assert_eq!(get_unique_id(1, 2), (1u64 << 32) | 2);
        assert_eq!(get_unique_id(u32::MAX, u32::MAX), u64::MAX);
    }
}
