// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/ipc_packet_socket_factory.h` and
//! `.cc`.
//!
//! The file uses the webrtc types `webrtc::SocketAddress`, `webrtc::IPAddress`,
//! `webrtc::AsyncPacketSocket`, `webrtc::PacketSocketFactory` and
//! `webrtc::AsyncDnsResolverInterface`. None of them is in a crate, and the
//! webrtc sources are not in the tree. So they are traits in this file:
//!
//! - [`WebrtcSocketTypes`] has the address operations, the packet options type
//!   and the `PacketSocketFactory::OPT_*` flag values, which the caller
//!   supplies. The address conversions are the ones of
//!   `components-autofill-s13`, through [`WebrtcAddressTypes`].
//! - [`AsyncPacketSocket`], [`PacketSocketFactory`] and
//!   [`AsyncDnsResolverInterface`] are the interfaces that this file implements.
//! - [`AsyncPacketSocketListener`] takes the signals that the C++ base class
//!   `webrtc::AsyncPacketSocket` raises with its `Notify*` methods.
//!
//! The `webrtc::Environment` argument of the factory methods is not used by any
//! of them, so it is left out. The `PacketSocketTcpOptions` struct is reduced to
//! the `opts` field, the only one this file reads.
//!
//! The C++ `DCHECK_CALLED_ON_VALID_THREAD` checks are not kept: the sockets are
//! `Rc`-based and cannot leave their thread.
//!
//! The socket and its client are separate `RefCell`s, so the client may call
//! the delegate while the socket is not borrowed, and the listener is called
//! only after the borrow of the socket has ended.
//!
//! Errno values are the Linux values (`EWOULDBLOCK` 11, `ENOTCONN` 107,
//! `ECONNABORTED` 103), as in the asm-generic headers of Linux.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chrome_services_s1::sharing::webrtc::p2p_socket_client_delegate::P2PSocketClientDelegate;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::services::network::public::mojom::p2p::{
    P2PSendPacketMetrics as MojomP2PSendPacketMetrics, P2PSocketManager,
};
use components_autofill_s13::net_address_utils::{
    ip_endpoint_to_socket_address, socket_address_to_ip_endpoint, WebrtcAddressTypes,
};
use media_base_s10::p2p_socket_client::P2PSocketClient;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s1::p2p_socket_type::{
    P2PHostAndIPEndPoint as NativeHostAndIpEndPoint, P2PPortRange,
    P2PSendPacketMetrics as NativeSendPacketMetrics, P2PSocketOption, P2PSocketType,
};
use third_party_api::crypto::SecureRandom;

use crate::p2p_async_address_resolver::{DoneCallback, P2PAsyncAddressResolver};

/// `kDefaultNonSetOptionValue`.
const DEFAULT_NON_SET_OPTION_VALUE: i32 = -1;

/// `kMaximumInFlightBytes`: 64 KB.
const MAXIMUM_IN_FLIGHT_BYTES: usize = 64 * 1024;

/// `ECONNABORTED` on Linux.
const ECONNABORTED: i32 = 103;
/// `EWOULDBLOCK` on Linux.
const EWOULDBLOCK: i32 = 11;
/// `ENOTCONN` on Linux.
const ENOTCONN: i32 = 107;

const _: () = assert!(MAXIMUM_IN_FLIGHT_BYTES > 0, "would send at zero rate");

/// The operations of `webrtc::SocketAddress` and `webrtc::IPAddress` that this
/// file uses, and the values that it takes from the webrtc headers.
pub trait WebrtcSocketTypes:
    WebrtcAddressTypes<SocketAddress: Clone, IpAddress: Clone> + 'static
{
    /// `webrtc::PacketSocketFactory::OPT_STUN`. The value is in the webrtc
    /// header, which is not in the tree.
    const OPT_STUN: i32;
    /// `webrtc::PacketSocketFactory::OPT_TLS`.
    const OPT_TLS: i32;
    /// `webrtc::PacketSocketFactory::OPT_SSLTCP`.
    const OPT_SSLTCP: i32;

    /// `webrtc::AsyncSocketPacketOptions`. The client keeps a copy of it for
    /// each packet.
    type PacketOptions: Clone + 'static;

    /// `webrtc::SocketAddress()`, the nil address.
    fn socket_address_nil(&self) -> Self::SocketAddress;
    /// `SocketAddress::IsNil()`.
    fn socket_address_is_nil(&self, address: &Self::SocketAddress) -> bool;
    /// `SocketAddress::IsUnresolvedIP()`.
    fn socket_address_is_unresolved_ip(&self, address: &Self::SocketAddress) -> bool;
    /// `SocketAddress::hostname()`.
    fn socket_address_hostname(&self, address: &Self::SocketAddress) -> String;
    /// `SocketAddress::port()`.
    fn socket_address_port(&self, address: &Self::SocketAddress) -> u16;
    /// `SocketAddress::ipaddr()`.
    fn socket_address_ipaddr(&self, address: &Self::SocketAddress) -> Self::IpAddress;
    /// `SocketAddress::SetResolvedIP()`.
    fn socket_address_set_resolved_ip(
        &self,
        address: &mut Self::SocketAddress,
        ip: &Self::IpAddress,
    );
    /// `IPAddress::family()`: `AF_INET` or `AF_INET6`.
    fn ip_address_family(&self, ip: &Self::IpAddress) -> i32;
}

/// `webrtc::Socket::Option`: the options of the packet sockets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketOption {
    OptRcvbuf,
    OptSndbuf,
    OptDscp,
    OptRecvEcn,
    OptDontfragment,
    OptNodelay,
    OptIpv6V6only,
    OptRtpSendtimeExtnId,
}

/// `webrtc::AsyncPacketSocket::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketSocketState {
    Binding,
    Bound,
    Connected,
    Closed,
}

/// `webrtc::PacketSocketTcpOptions`, with the `opts` field only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PacketSocketTcpOptions {
    pub opts: i32,
}

/// The signals of `webrtc::AsyncPacketSocket`, which the C++ base class raises
/// with `Notify*`. The socket is not passed: a listener is registered for one
/// socket.
pub trait AsyncPacketSocketListener<T: WebrtcSocketTypes> {
    /// `NotifyAddressReady`.
    fn on_address_ready(&self, address: &T::SocketAddress);
    /// `NotifyConnect`.
    fn on_connect(&self);
    /// `NotifyClosed`.
    fn on_closed(&self, error: i32);
    /// `NotifyReadyToSend`.
    fn on_ready_to_send(&self);
    /// `NotifySentPacket`, with `SentPacketInfo(packet_id, send_time_ms)`.
    fn on_sent_packet(&self, packet_id: i32, send_time_ms: i64);
    /// `NotifyPacketReceived`, with `ReceivedIpPacket(data, address,
    /// timestamp)`. `timestamp_micros` is `webrtc::Timestamp::Micros`.
    fn on_packet_received(&self, data: &[u8], address: &T::SocketAddress, timestamp_micros: i64);
}

/// `webrtc::AsyncPacketSocket`, as this file implements it.
pub trait AsyncPacketSocket<T: WebrtcSocketTypes> {
    fn get_local_address(&self) -> T::SocketAddress;
    fn get_remote_address(&self) -> T::SocketAddress;
    fn send(&self, data: &[u8], options: &T::PacketOptions) -> i32;
    fn send_to(&self, data: &[u8], address: &T::SocketAddress, options: &T::PacketOptions) -> i32;
    fn close(&self) -> i32;
    fn get_state(&self) -> PacketSocketState;
    /// Writes `value` only on success, and returns 0 or -1.
    fn get_option(&self, option: SocketOption, value: &mut i32) -> i32;
    fn set_option(&self, option: SocketOption, value: i32) -> i32;
    fn get_error(&self) -> i32;
    fn set_error(&self, error: i32);
    /// Registers the listener of the `Notify*` signals. It replaces any earlier
    /// one.
    fn set_listener(&self, listener: Rc<dyn AsyncPacketSocketListener<T>>);
}

/// `webrtc::AsyncDnsResolverResult`.
pub trait AsyncDnsResolverResult<T: WebrtcSocketTypes> {
    /// Writes the resolved address of `family` to `address`, and returns
    /// whether there was one.
    fn get_resolved_address(&self, family: i32, address: &mut T::SocketAddress) -> bool;
    fn get_error(&self) -> i32;
}

/// `webrtc::AsyncDnsResolverInterface`.
pub trait AsyncDnsResolverInterface<T: WebrtcSocketTypes> {
    /// `Start(addr, callback)`. The callback runs when the lookup finishes.
    fn start(&mut self, address: &T::SocketAddress, callback: Box<dyn FnMut()>);
    /// `Start(addr, family, callback)`.
    fn start_with_family(
        &mut self,
        address: &T::SocketAddress,
        family: i32,
        callback: Box<dyn FnMut()>,
    );
    /// `result()`: the same object, as an [`AsyncDnsResolverResult`].
    fn result(&self) -> &dyn AsyncDnsResolverResult<T>;
}

/// `webrtc::PacketSocketFactory`, as this file implements it.
pub trait PacketSocketFactory<T: WebrtcSocketTypes> {
    fn create_udp_socket(
        &self,
        local_address: &T::SocketAddress,
        min_port: u16,
        max_port: u16,
    ) -> Option<Box<dyn AsyncPacketSocket<T>>>;

    /// `CreateServerTcpSocket`. This file's implementation reaches
    /// `NOTREACHED()`, so no listening socket is ever built, and the result
    /// type has no value.
    fn create_server_tcp_socket(
        &self,
        local_address: &T::SocketAddress,
        min_port: u16,
        max_port: u16,
        opts: i32,
    ) -> Option<std::convert::Infallible>;

    fn create_client_tcp_socket(
        &self,
        local_address: &T::SocketAddress,
        remote_address: &T::SocketAddress,
        opts: &PacketSocketTcpOptions,
    ) -> Option<Box<dyn AsyncPacketSocket<T>>>;

    fn create_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolverInterface<T>>;
}

/// `IsTcpClientSocket`.
fn is_tcp_client_socket(socket_type: P2PSocketType) -> bool {
    matches!(
        socket_type,
        P2PSocketType::StunTcpClient
            | P2PSocketType::TcpClient
            | P2PSocketType::StunSslTcpClient
            | P2PSocketType::SslTcpClient
            | P2PSocketType::TlsClient
            | P2PSocketType::StunTlsClient
    )
}

/// `JingleSocketOptionToP2PSocketOption`. `None` is the C++ `false`: the option
/// is not supported by the chrome sockets.
fn jingle_socket_option_to_p2p_socket_option(option: SocketOption) -> Option<P2PSocketOption> {
    match option {
        SocketOption::OptRcvbuf => Some(P2PSocketOption::RcvBuf),
        SocketOption::OptSndbuf => Some(P2PSocketOption::SndBuf),
        SocketOption::OptDscp => Some(P2PSocketOption::Dscp),
        SocketOption::OptRecvEcn => Some(P2PSocketOption::RecvEcn),
        SocketOption::OptDontfragment
        | SocketOption::OptNodelay
        | SocketOption::OptIpv6V6only
        | SocketOption::OptRtpSendtimeExtnId => None,
    }
}

/// The index of a `P2PSocketOption` in `options_`. `Max` is the count.
const fn option_index(option: P2PSocketOption) -> usize {
    match option {
        P2PSocketOption::RcvBuf => 0,
        P2PSocketOption::SndBuf => 1,
        P2PSocketOption::Dscp => 2,
        P2PSocketOption::RecvEcn => 3,
        P2PSocketOption::Max => 4,
    }
}

/// `P2P_SOCKET_OPT_MAX`.
const P2P_SOCKET_OPT_MAX: usize = option_index(P2PSocketOption::Max);

/// The options in index order, for the loop of `OnOpen`.
const P2P_SOCKET_OPTIONS: [P2PSocketOption; P2P_SOCKET_OPT_MAX] = [
    P2PSocketOption::RcvBuf,
    P2PSocketOption::SndBuf,
    P2PSocketOption::Dscp,
    P2PSocketOption::RecvEcn,
];

/// `IpcPacketSocket::InFlightPacketRecord`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InFlightPacketRecord {
    packet_id: u64,
    packet_size: usize,
}

/// `IpcPacketSocket::InternalState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InternalState {
    Uninitialized,
    Opening,
    Open,
    Closed,
    Error,
}

/// The state of the socket, which the delegate reaches through a `Weak`.
struct Shared<T: WebrtcSocketTypes> {
    /// The socket's state. Borrowed on its own, so a listener is never called
    /// while it is borrowed.
    inner: RefCell<Inner<T>>,
    /// The client. Kept apart from `inner`, since the client calls the
    /// delegate, and the delegate borrows `inner`.
    client: RefCell<P2PSocketClient>,
}

struct Inner<T: WebrtcSocketTypes> {
    types: Rc<T>,
    socket_type: P2PSocketType,
    /// Local address is allocated by the browser process. The renderer side
    /// only knows it after `OnOpen`.
    local_address: T::SocketAddress,
    /// Remote address for client TCP connections.
    remote_address: T::SocketAddress,
    state: InternalState,
    /// Bytes that may be sent without blocking. Decreased for each packet sent,
    /// and increased again by each `OnSendComplete`.
    send_bytes_available: usize,
    /// The packets whose completion the browser process has not reported yet.
    in_flight_packet_records: VecDeque<InFlightPacketRecord>,
    /// Set once `EWOULDBLOCK` was returned from `Send()`.
    writable_signal_expected: bool,
    /// Current error code. Valid when `state == IS_ERROR`.
    error: i32,
    /// The options that were set, one per `P2PSocketOption`.
    options: [i32; P2P_SOCKET_OPT_MAX],
    /// The largest and the current run of consecutive bytes discarded.
    max_discard_bytes_sequence: usize,
    current_discard_bytes_sequence: usize,
    /// Packets discarded, and packets seen. The C++ keeps them for its
    /// diagnostics. Here they are only checked against each other.
    packets_discarded: usize,
    total_packets: usize,
    listener: Option<Rc<dyn AsyncPacketSocketListener<T>>>,
}

/// `sharing::IpcPacketSocket`: a packet socket whose transport is the P2P
/// socket client, which talks to the network service.
pub struct IpcPacketSocket<T: WebrtcSocketTypes> {
    shared: Rc<Shared<T>>,
}

/// The delegate of the client. It holds only a `Weak` reference to the socket,
/// so the client does not keep the socket alive.
struct DelegateAdapter<T: WebrtcSocketTypes> {
    shared: Weak<Shared<T>>,
}

impl<T: WebrtcSocketTypes> DelegateAdapter<T> {
    fn with_socket(&self, call: impl FnOnce(&Rc<Shared<T>>)) {
        if let Some(shared) = self.shared.upgrade() {
            call(&shared);
        }
    }
}

impl<T: WebrtcSocketTypes> P2PSocketClientDelegate for DelegateAdapter<T> {
    fn on_open(&self, local_address: &IPEndPoint, remote_address: &IPEndPoint) {
        self.with_socket(|shared| IpcPacketSocket::on_open(shared, local_address, remote_address));
    }

    fn on_send_complete(&self, send_metrics: &MojomP2PSendPacketMetrics) {
        self.with_socket(|shared| IpcPacketSocket::on_send_complete(shared, send_metrics));
    }

    fn on_error(&self) {
        self.with_socket(IpcPacketSocket::on_error);
    }

    fn on_data_received(&self, address: &IPEndPoint, data: &[u8], timestamp: TimeTicks) {
        self.with_socket(|shared| {
            IpcPacketSocket::on_data_received(shared, address, data, timestamp);
        });
    }
}

/// The listener, read out of the socket so that it is called without a borrow.
fn listener_of<T: WebrtcSocketTypes>(
    shared: &Shared<T>,
) -> Option<Rc<dyn AsyncPacketSocketListener<T>>> {
    shared.inner.borrow().listener.clone()
}

impl<T: WebrtcSocketTypes> IpcPacketSocket<T> {
    /// `IpcPacketSocket::IpcPacketSocket()`, with the client that the factory
    /// makes for it. The C++ takes the client in `Init`.
    pub fn new(types: Rc<T>, client: P2PSocketClient) -> Self {
        let nil = types.socket_address_nil();
        Self {
            shared: Rc::new(Shared {
                inner: RefCell::new(Inner {
                    types,
                    socket_type: P2PSocketType::Udp,
                    local_address: nil.clone(),
                    remote_address: nil,
                    state: InternalState::Uninitialized,
                    send_bytes_available: MAXIMUM_IN_FLIGHT_BYTES,
                    in_flight_packet_records: VecDeque::new(),
                    writable_signal_expected: false,
                    error: 0,
                    options: [DEFAULT_NON_SET_OPTION_VALUE; P2P_SOCKET_OPT_MAX],
                    max_discard_bytes_sequence: 0,
                    current_discard_bytes_sequence: 0,
                    packets_discarded: 0,
                    total_packets: 0,
                    listener: None,
                }),
                client: RefCell::new(client),
            }),
        }
    }

    /// The delegate for the client, which holds a `Weak` reference to the
    /// socket.
    fn delegate(&self) -> Rc<dyn P2PSocketClientDelegate> {
        Rc::new(DelegateAdapter {
            shared: Rc::downgrade(&self.shared),
        })
    }

    /// `IpcPacketSocket::Init`. Returns `false` when the local or remote
    /// address does not convert. The socket is then in the opening state, and
    /// dropping it closes the client, as in C++.
    pub fn init(
        &self,
        queue: &TaskQueue,
        socket_type: P2PSocketType,
        local_address: &T::SocketAddress,
        min_port: u16,
        max_port: u16,
        remote_address: &T::SocketAddress,
    ) -> bool {
        let (types, local_endpoint, remote_endpoint) = {
            let mut inner = self.shared.inner.borrow_mut();
            debug_assert_eq!(inner.state, InternalState::Uninitialized);
            inner.socket_type = socket_type;
            inner.local_address = local_address.clone();
            inner.remote_address = remote_address.clone();
            inner.state = InternalState::Opening;

            let types = Rc::clone(&inner.types);
            let mut local_endpoint = IPEndPoint::default();
            if !socket_address_to_ip_endpoint(&*types, local_address, &mut local_endpoint) {
                return false;
            }
            let mut remote_endpoint = IPEndPoint::default();
            if !types.socket_address_is_nil(remote_address) {
                debug_assert!(is_tcp_client_socket(socket_type));
                if types.socket_address_is_unresolved_ip(remote_address) {
                    remote_endpoint = IPEndPoint::new(
                        IPAddress::default(),
                        types.socket_address_port(remote_address),
                        None,
                    );
                } else if !socket_address_to_ip_endpoint(
                    &*types,
                    remote_address,
                    &mut remote_endpoint,
                ) {
                    return false;
                }
            }
            (types, local_endpoint, remote_endpoint)
        };

        // The unresolved host name is sent with the endpoint. TLS matches the
        // certificate against the host name, not against the IP address.
        let remote_info = NativeHostAndIpEndPoint::new(
            types.socket_address_hostname(remote_address),
            remote_endpoint,
        );
        // The client is called without a borrow of the socket, since it may
        // call the delegate.
        self.shared.client.borrow_mut().init(
            queue,
            socket_type,
            &local_endpoint,
            P2PPortRange::new(min_port, max_port),
            remote_info,
            self.delegate(),
        );
        true
    }

    /// `IpcPacketSocket::InitAcceptedTcp`: the socket of an accepted TCP
    /// connection, whose client was opened elsewhere.
    pub fn init_accepted_tcp(
        &self,
        client: P2PSocketClient,
        local_address: &T::SocketAddress,
        remote_address: &T::SocketAddress,
    ) {
        {
            let mut inner = self.shared.inner.borrow_mut();
            debug_assert_eq!(inner.state, InternalState::Uninitialized);
            inner.local_address = local_address.clone();
            inner.remote_address = remote_address.clone();
            inner.state = InternalState::Open;
        }
        *self.shared.client.borrow_mut() = client;
        self.shared
            .client
            .borrow_mut()
            .set_delegate(Some(self.delegate()));
    }

    /// `IncrementDiscardCounters`.
    fn increment_discard_counters(inner: &mut Inner<T>, bytes_discarded: usize) {
        inner.current_discard_bytes_sequence += bytes_discarded;
        inner.packets_discarded += 1;
        if inner.current_discard_bytes_sequence > inner.max_discard_bytes_sequence {
            inner.max_discard_bytes_sequence = inner.current_discard_bytes_sequence;
        }
    }

    /// `DoSetOption`. The socket must be open.
    fn do_set_option(
        shared: &Shared<T>,
        state: InternalState,
        option: P2PSocketOption,
        value: i32,
    ) -> i32 {
        debug_assert_eq!(state, InternalState::Open);
        shared.client.borrow_mut().set_option(option, value);
        0
    }

    /// `IpcPacketSocket::OnOpen`.
    fn on_open(shared: &Rc<Shared<T>>, local_address: &IPEndPoint, remote_address: &IPEndPoint) {
        let (local, connect, pending) = {
            let mut inner = shared.inner.borrow_mut();
            let types = Rc::clone(&inner.types);
            let mut local = types.socket_address_nil();
            if !ip_endpoint_to_socket_address(&*types, local_address, &mut local) {
                // Always expect correct IPv4 address to be allocated.
                panic!("NOTREACHED: the local address of the socket does not convert");
            }
            inner.local_address = local.clone();
            inner.state = InternalState::Open;

            // The pending options, in the order of the C++ loop. They are sent
            // after the borrow ends, since the client may call the delegate.
            let pending: Vec<(P2PSocketOption, i32)> = P2P_SOCKET_OPTIONS
                .into_iter()
                .map(|option| (option, inner.options[option_index(option)]))
                .filter(|(_, value)| *value != DEFAULT_NON_SET_OPTION_VALUE)
                .collect();
            (local, is_tcp_client_socket(inner.socket_type), pending)
        };
        for (option, value) in pending {
            Self::do_set_option(shared, InternalState::Open, option, value);
        }
        if let Some(listener) = listener_of(shared) {
            listener.on_address_ready(&local);
        }
        if !connect {
            return;
        }
        {
            // If the remote address is unresolved, the resolved IP address of
            // the reply is set, and it is the one used to send packets.
            let mut inner = shared.inner.borrow_mut();
            let types = Rc::clone(&inner.types);
            if types.socket_address_is_unresolved_ip(&inner.remote_address)
                && !remote_address.address().empty()
            {
                let mut resolved = types.socket_address_nil();
                if ip_endpoint_to_socket_address(&*types, remote_address, &mut resolved) {
                    // Only the IP address is set.
                    let ip = types.socket_address_ipaddr(&resolved);
                    let mut remote = inner.remote_address.clone();
                    types.socket_address_set_resolved_ip(&mut remote, &ip);
                    inner.remote_address = remote;
                }
            }
        }
        // The connect signal comes after the remote address is updated.
        if let Some(listener) = listener_of(shared) {
            listener.on_connect();
        }
    }

    /// `IpcPacketSocket::OnSendComplete`.
    fn on_send_complete(shared: &Rc<Shared<T>>, send_metrics: &MojomP2PSendPacketMetrics) {
        // The metrics are the native value of the mojom struct. A value of
        // another type was not made by the typemap, so it is ignored.
        let Some(metrics) = send_metrics.native.get::<NativeSendPacketMetrics>() else {
            return;
        };
        let ready = {
            let mut inner = shared.inner.borrow_mut();
            let Some(record) = inner.in_flight_packet_records.front().copied() else {
                panic!("CHECK failed: a send completed with no packet in flight");
            };
            // Tracking is not on for TCP, so the id is 0 there. For UDP, a
            // different id is a crash in C++.
            assert!(
                metrics.packet_id == 0 || record.packet_id == metrics.packet_id,
                "CHECK failed: the completed packet is not the first in flight"
            );
            inner.send_bytes_available += record.packet_size;
            debug_assert!(inner.send_bytes_available <= MAXIMUM_IN_FLIGHT_BYTES);
            inner.in_flight_packet_records.pop_front();
            let ready = inner.writable_signal_expected && inner.send_bytes_available > 0;
            if ready {
                inner.writable_signal_expected = false;
            }
            ready
        };
        if let Some(listener) = listener_of(shared) {
            listener.on_sent_packet(metrics.rtc_packet_id, metrics.send_time_ms);
            if ready {
                listener.on_ready_to_send();
            }
        }
    }

    /// `IpcPacketSocket::OnError`.
    fn on_error(shared: &Rc<Shared<T>>) {
        let was_closed = {
            let mut inner = shared.inner.borrow_mut();
            let was_closed = matches!(inner.state, InternalState::Error | InternalState::Closed);
            inner.state = InternalState::Error;
            inner.error = ECONNABORTED;
            was_closed
        };
        if !was_closed {
            if let Some(listener) = listener_of(shared) {
                listener.on_closed(0);
            }
        }
    }

    /// `IpcPacketSocket::OnDataReceived`.
    fn on_data_received(
        shared: &Rc<Shared<T>>,
        address: &IPEndPoint,
        data: &[u8],
        timestamp: TimeTicks,
    ) {
        let address_lj = {
            let inner = shared.inner.borrow();
            let types = Rc::clone(&inner.types);
            if address.address().empty() {
                // The address is empty for TCP connections behind a proxy.
                debug_assert!(is_tcp_client_socket(inner.socket_type));
                inner.remote_address.clone()
            } else {
                let mut converted = types.socket_address_nil();
                if !ip_endpoint_to_socket_address(&*types, address, &mut converted) {
                    // An IPv6 address on an IPv4 connection does not happen.
                    panic!("NOTREACHED: a received address does not convert");
                }
                converted
            }
        };
        if let Some(listener) = listener_of(shared) {
            listener.on_packet_received(data, &address_lj, timestamp.since_origin().in_micros());
        }
    }
}

impl<T: WebrtcSocketTypes> AsyncPacketSocket<T> for IpcPacketSocket<T> {
    fn get_local_address(&self) -> T::SocketAddress {
        self.shared.inner.borrow().local_address.clone()
    }

    fn get_remote_address(&self) -> T::SocketAddress {
        self.shared.inner.borrow().remote_address.clone()
    }

    fn send(&self, data: &[u8], options: &T::PacketOptions) -> i32 {
        let remote = self.shared.inner.borrow().remote_address.clone();
        self.send_to(data, &remote, options)
    }

    fn send_to(&self, data: &[u8], address: &T::SocketAddress, options: &T::PacketOptions) -> i32 {
        let mut inner = self.shared.inner.borrow_mut();
        match inner.state {
            InternalState::Uninitialized => {
                panic!("NOTREACHED: send on a socket that was not initialized")
            }
            InternalState::Opening => {
                inner.error = EWOULDBLOCK;
                return -1;
            }
            InternalState::Closed => {
                inner.error = ENOTCONN;
                return -1;
            }
            InternalState::Error => return -1,
            InternalState::Open => {}
        }
        assert!(!data.is_empty(), "NOTREACHED: an empty packet was sent");
        inner.total_packets += 1;
        debug_assert!(inner.packets_discarded <= inner.total_packets);

        if data.len() > inner.send_bytes_available {
            // The caller expects a writable notification after this.
            inner.writable_signal_expected = true;
            inner.error = EWOULDBLOCK;
            Self::increment_discard_counters(&mut inner, data.len());
            return -1;
        }
        inner.current_discard_bytes_sequence = 0;

        let types = Rc::clone(&inner.types);
        let mut address_chrome = IPEndPoint::default();
        if types.socket_address_is_unresolved_ip(address) {
            address_chrome = IPEndPoint::new(
                IPAddress::default(),
                types.socket_address_port(address),
                None,
            );
        } else if !socket_address_to_ip_endpoint(&*types, address, &mut address_chrome) {
            panic!("NOTREACHED: failed to convert the remote address to an IPEndPoint");
        }

        inner.send_bytes_available -= data.len();
        // The client is called without the borrow of the socket, since the
        // client may call the delegate, which borrows the socket.
        drop(inner);
        let packet_id =
            self.shared
                .client
                .borrow_mut()
                .send(&address_chrome, data, options.clone());
        // P2PSocketClient::Send never returns 0.
        debug_assert_ne!(packet_id, 0);
        self.shared
            .inner
            .borrow_mut()
            .in_flight_packet_records
            .push_back(InFlightPacketRecord {
                packet_id,
                packet_size: data.len(),
            });
        // The data length is at most the in-flight budget, so it fits in an int.
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }

    fn close(&self) -> i32 {
        self.shared.client.borrow_mut().close();
        self.shared.inner.borrow_mut().state = InternalState::Closed;
        0
    }

    fn get_state(&self) -> PacketSocketState {
        let inner = self.shared.inner.borrow();
        match inner.state {
            InternalState::Uninitialized => {
                panic!("NOTREACHED: the state of a socket that was not initialized")
            }
            InternalState::Opening => PacketSocketState::Binding,
            InternalState::Open => {
                if is_tcp_client_socket(inner.socket_type) {
                    PacketSocketState::Connected
                } else {
                    PacketSocketState::Bound
                }
            }
            InternalState::Closed | InternalState::Error => PacketSocketState::Closed,
        }
    }

    fn get_option(&self, option: SocketOption, value: &mut i32) -> i32 {
        let Some(p2p_option) = jingle_socket_option_to_p2p_socket_option(option) else {
            // Unsupported option.
            return -1;
        };
        *value = self.shared.inner.borrow().options[option_index(p2p_option)];
        0
    }

    fn set_option(&self, option: SocketOption, value: i32) -> i32 {
        let Some(p2p_option) = jingle_socket_option_to_p2p_socket_option(option) else {
            // Option is not supported.
            return -1;
        };
        let is_open = {
            let mut inner = self.shared.inner.borrow_mut();
            inner.options[option_index(p2p_option)] = value;
            inner.state == InternalState::Open
        };
        if is_open {
            // Options are applied when the state becomes IS_OPEN in OnOpen.
            return Self::do_set_option(&self.shared, InternalState::Open, p2p_option, value);
        }
        0
    }

    fn get_error(&self) -> i32 {
        self.shared.inner.borrow().error
    }

    fn set_error(&self, error: i32) {
        self.shared.inner.borrow_mut().error = error;
    }

    fn set_listener(&self, listener: Rc<dyn AsyncPacketSocketListener<T>>) {
        self.shared.inner.borrow_mut().listener = Some(listener);
    }
}

impl<T: WebrtcSocketTypes> Drop for IpcPacketSocket<T> {
    /// `IpcPacketSocket::~IpcPacketSocket`: a socket that is opening, open or
    /// in error is closed.
    fn drop(&mut self) {
        let state = self.shared.inner.borrow().state;
        if matches!(
            state,
            InternalState::Opening | InternalState::Open | InternalState::Error
        ) {
            self.close();
        }
    }
}

/// `AsyncDnsAddressResolverImpl`: a DNS resolver that asks the network service
/// through [`P2PAsyncAddressResolver`].
pub struct AsyncDnsAddressResolverImpl<T: WebrtcSocketTypes> {
    resolver: P2PAsyncAddressResolver,
    types: Rc<T>,
    state: Rc<RefCell<DnsState<T>>>,
}

/// The state that the done callback of the resolver reaches through a `Weak`.
struct DnsState<T: WebrtcSocketTypes> {
    /// Address to resolve.
    address: T::SocketAddress,
    callback: Option<Box<dyn FnMut()>>,
    /// Resolved addresses, as `webrtc::IPAddress`.
    addresses: Vec<T::IpAddress>,
}

impl<T: WebrtcSocketTypes> AsyncDnsAddressResolverImpl<T> {
    /// `AsyncDnsAddressResolverImpl::AsyncDnsAddressResolverImpl`.
    pub fn new(socket_manager: Rc<dyn P2PSocketManager>, types: Rc<T>) -> Self {
        let address = types.socket_address_nil();
        Self {
            resolver: P2PAsyncAddressResolver::new(socket_manager),
            types,
            state: Rc::new(RefCell::new(DnsState {
                address,
                callback: None,
                addresses: Vec::new(),
            })),
        }
    }

    /// `OnAddressResolved`: converts each address, then runs the callback.
    fn on_address_resolved(state: &Rc<RefCell<DnsState<T>>>, types: &T, addresses: &[IPAddress]) {
        let converted: Vec<T::IpAddress> = addresses
            .iter()
            .map(|address| {
                let mut socket_address = types.socket_address_nil();
                if !ip_endpoint_to_socket_address(
                    types,
                    &IPEndPoint::new(*address, 0, None),
                    &mut socket_address,
                ) {
                    panic!("NOTREACHED: a resolved address does not convert");
                }
                types.socket_address_ipaddr(&socket_address)
            })
            .collect();
        let callback = {
            let mut state = state.borrow_mut();
            state.addresses.extend(converted);
            state.callback.take()
        };
        // The callback runs without a borrow, since it may start a lookup.
        if let Some(mut callback) = callback {
            callback();
            let mut state = state.borrow_mut();
            if state.callback.is_none() {
                state.callback = Some(callback);
            }
        }
    }

    fn start_lookup(
        &mut self,
        address: &T::SocketAddress,
        family: Option<i32>,
        callback: Box<dyn FnMut()>,
    ) {
        // Port and hostname are copied to the resolved address that
        // get_resolved_address returns.
        {
            let mut state = self.state.borrow_mut();
            state.address = address.clone();
            state.callback = Some(callback);
        }
        let hostname = self.types.socket_address_hostname(address);
        let state = Rc::clone(&self.state);
        let types = Rc::clone(&self.types);
        let done: DoneCallback = Box::new(move |addresses: &[IPAddress]| {
            Self::on_address_resolved(&state, &types, addresses);
        });
        self.resolver.start(&hostname, family, done);
    }
}

impl<T: WebrtcSocketTypes> AsyncDnsResolverInterface<T> for AsyncDnsAddressResolverImpl<T> {
    fn start(&mut self, address: &T::SocketAddress, callback: Box<dyn FnMut()>) {
        self.start_lookup(address, None, callback);
    }

    fn start_with_family(
        &mut self,
        address: &T::SocketAddress,
        family: i32,
        callback: Box<dyn FnMut()>,
    ) {
        self.start_lookup(address, Some(family), callback);
    }

    fn result(&self) -> &dyn AsyncDnsResolverResult<T> {
        self
    }
}

impl<T: WebrtcSocketTypes> AsyncDnsResolverResult<T> for AsyncDnsAddressResolverImpl<T> {
    fn get_resolved_address(&self, family: i32, address: &mut T::SocketAddress) -> bool {
        let state = self.state.borrow();
        if state.addresses.is_empty() {
            return false;
        }
        for resolved in &state.addresses {
            if family == self.types.ip_address_family(resolved) {
                *address = state.address.clone();
                self.types.socket_address_set_resolved_ip(address, resolved);
                return true;
            }
        }
        false
    }

    fn get_error(&self) -> i32 {
        if self.state.borrow().addresses.is_empty() {
            -1
        } else {
            0
        }
    }
}

impl<T: WebrtcSocketTypes> Drop for AsyncDnsAddressResolverImpl<T> {
    /// `~AsyncDnsAddressResolverImpl`: cancels the lookup.
    fn drop(&mut self) {
        self.resolver.cancel();
    }
}

/// `sharing::IpcPacketSocketFactory`.
pub struct IpcPacketSocketFactory<T: WebrtcSocketTypes> {
    socket_manager: Rc<dyn P2PSocketManager>,
    traffic_annotation: NetworkTrafficAnnotationTag,
    queue: TaskQueue,
    rng: Rc<dyn SecureRandom>,
    types: Rc<T>,
}

impl<T: WebrtcSocketTypes> IpcPacketSocketFactory<T> {
    /// `IpcPacketSocketFactory::IpcPacketSocketFactory`. `queue` carries the
    /// messages of the pipes of the clients, and `rng` gives their random ids,
    /// which the C++ takes from `crypto::RandBytes`.
    pub fn new(
        socket_manager: Rc<dyn P2PSocketManager>,
        traffic_annotation: NetworkTrafficAnnotationTag,
        queue: TaskQueue,
        rng: Rc<dyn SecureRandom>,
        types: Rc<T>,
    ) -> Self {
        Self {
            socket_manager,
            traffic_annotation,
            queue,
            rng,
            types,
        }
    }

    /// Makes a socket with a new client, and runs `init`. `None` when `init`
    /// fails: the socket is dropped, and the C++ returns `nullptr`.
    fn make_socket(
        &self,
        socket_type: P2PSocketType,
        local_address: &T::SocketAddress,
        min_port: u16,
        max_port: u16,
        remote_address: &T::SocketAddress,
    ) -> Option<IpcPacketSocket<T>> {
        // `std::make_unique<P2PSocketClient>(socket_manager_, traffic_annotation_)`.
        let client = P2PSocketClient::new(
            Rc::clone(&self.socket_manager),
            self.traffic_annotation,
            &*self.rng,
        );
        let socket = IpcPacketSocket::new(Rc::clone(&self.types), client);
        if !socket.init(
            &self.queue,
            socket_type,
            local_address,
            min_port,
            max_port,
            remote_address,
        ) {
            return None;
        }
        Some(socket)
    }
}

impl<T: WebrtcSocketTypes> PacketSocketFactory<T> for IpcPacketSocketFactory<T> {
    fn create_udp_socket(
        &self,
        local_address: &T::SocketAddress,
        min_port: u16,
        max_port: u16,
    ) -> Option<Box<dyn AsyncPacketSocket<T>>> {
        let nil = self.types.socket_address_nil();
        self.make_socket(P2PSocketType::Udp, local_address, min_port, max_port, &nil)
            .map(|socket| Box::new(socket) as Box<dyn AsyncPacketSocket<T>>)
    }

    fn create_server_tcp_socket(
        &self,
        _local_address: &T::SocketAddress,
        _min_port: u16,
        _max_port: u16,
        _opts: i32,
    ) -> Option<std::convert::Infallible> {
        panic!("NOTREACHED: the server TCP socket is not created by this factory");
    }

    fn create_client_tcp_socket(
        &self,
        local_address: &T::SocketAddress,
        remote_address: &T::SocketAddress,
        opts: &PacketSocketTcpOptions,
    ) -> Option<Box<dyn AsyncPacketSocket<T>>> {
        let has = |flag: i32| opts.opts & flag != 0;
        let stun = has(T::OPT_STUN);
        let socket_type = if has(T::OPT_SSLTCP) {
            if stun {
                P2PSocketType::StunSslTcpClient
            } else {
                P2PSocketType::SslTcpClient
            }
        } else if has(T::OPT_TLS) {
            if stun {
                P2PSocketType::StunTlsClient
            } else {
                P2PSocketType::TlsClient
            }
        } else if stun {
            P2PSocketType::StunTcpClient
        } else {
            P2PSocketType::TcpClient
        };
        self.make_socket(socket_type, local_address, 0, 0, remote_address)
            .map(|socket| Box::new(socket) as Box<dyn AsyncPacketSocket<T>>)
    }

    fn create_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolverInterface<T>> {
        Box::new(AsyncDnsAddressResolverImpl::new(
            Rc::clone(&self.socket_manager),
            Rc::clone(&self.types),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::services::network::public::mojom::address_family::AddressFamily as MojomAddressFamily;
    use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIpAddress;
    use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIpEndPoint;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::p2p::{
        P2PHostAndIPEndPoint as MojomHostAndIpEndPoint, P2PNetworkNotificationClient,
        P2PPortRange as MojomPortRange, P2PSocket, P2PSocketClient as MojomP2PSocketClient,
        P2PSocketType as MojomSocketType,
    };
    use components_autofill_s13::net_address_utils::SOCKADDR_STORAGE_SIZE;
    use net_base_s1::ip_address::IPAddress as NetIp;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, StringLiteralToHash,
    };
    use std::cell::Cell;

    const AF_INET_TEST: i32 = 2;
    const AF_INET6_TEST: i32 = 10;

    /// The `webrtc::IPAddress` of the fake.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum FakeIp {
        Unspecified,
        V4(u32),
        V6([u8; 16]),
    }

    /// The `webrtc::SocketAddress` of the fake.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeSocket {
        ip: FakeIp,
        port: u16,
        hostname: String,
    }

    fn v4(a: u8, b: u8, c: u8, d: u8) -> FakeIp {
        FakeIp::V4(u32::from_be_bytes([a, b, c, d]))
    }

    fn addr(ip: FakeIp, port: u16) -> FakeSocket {
        FakeSocket {
            ip,
            port,
            hostname: String::new(),
        }
    }

    /// The fake types. The option flags are test values, since the webrtc
    /// values are not in the tree.
    struct FakeTypes;

    impl WebrtcAddressTypes for FakeTypes {
        type IpAddress = FakeIp;
        type SocketAddress = FakeSocket;

        fn ip_address_from_v4(&self, address: u32) -> FakeIp {
            FakeIp::V4(address)
        }

        fn ip_address_from_v6(&self, address: [u8; 16]) -> FakeIp {
            FakeIp::V6(address)
        }

        fn ip_address_unspecified(&self) -> FakeIp {
            FakeIp::Unspecified
        }

        fn socket_address_new(&self, ip: &FakeIp, port: u16) -> FakeSocket {
            addr(ip.clone(), port)
        }

        fn socket_address_from_sockaddr_storage(
            &self,
            storage: &[u8; SOCKADDR_STORAGE_SIZE],
        ) -> Option<FakeSocket> {
            let family = i32::from(u16::from_ne_bytes([storage[0], storage[1]]));
            let port = u16::from_be_bytes([storage[2], storage[3]]);
            match family {
                AF_INET_TEST => {
                    let bytes = <[u8; 4]>::try_from(&storage[4..8]).ok()?;
                    Some(addr(FakeIp::V4(u32::from_be_bytes(bytes)), port))
                }
                AF_INET6_TEST => {
                    let bytes = <[u8; 16]>::try_from(&storage[8..24]).ok()?;
                    Some(addr(FakeIp::V6(bytes), port))
                }
                _ => None,
            }
        }

        fn socket_address_to_sockaddr_storage(
            &self,
            address: &FakeSocket,
            storage: &mut [u8; SOCKADDR_STORAGE_SIZE],
        ) -> usize {
            match &address.ip {
                FakeIp::Unspecified => 0,
                FakeIp::V4(value) => {
                    storage[0..2].copy_from_slice(&(AF_INET_TEST as u16).to_ne_bytes());
                    storage[2..4].copy_from_slice(&address.port.to_be_bytes());
                    storage[4..8].copy_from_slice(&value.to_be_bytes());
                    16
                }
                FakeIp::V6(bytes) => {
                    storage[0..2].copy_from_slice(&(AF_INET6_TEST as u16).to_ne_bytes());
                    storage[2..4].copy_from_slice(&address.port.to_be_bytes());
                    storage[8..24].copy_from_slice(bytes);
                    28
                }
            }
        }
    }

    impl WebrtcSocketTypes for FakeTypes {
        const OPT_STUN: i32 = 0x1;
        const OPT_TLS: i32 = 0x2;
        const OPT_SSLTCP: i32 = 0x4;
        type PacketOptions = u8;

        fn socket_address_nil(&self) -> FakeSocket {
            addr(FakeIp::Unspecified, 0)
        }

        fn socket_address_is_nil(&self, address: &FakeSocket) -> bool {
            address.ip == FakeIp::Unspecified && address.port == 0 && address.hostname.is_empty()
        }

        fn socket_address_is_unresolved_ip(&self, address: &FakeSocket) -> bool {
            address.ip == FakeIp::Unspecified && !address.hostname.is_empty()
        }

        fn socket_address_hostname(&self, address: &FakeSocket) -> String {
            address.hostname.clone()
        }

        fn socket_address_port(&self, address: &FakeSocket) -> u16 {
            address.port
        }

        fn socket_address_ipaddr(&self, address: &FakeSocket) -> FakeIp {
            address.ip.clone()
        }

        fn socket_address_set_resolved_ip(&self, address: &mut FakeSocket, ip: &FakeIp) {
            address.ip = ip.clone();
        }

        fn ip_address_family(&self, ip: &FakeIp) -> i32 {
            match ip {
                FakeIp::Unspecified => 0,
                FakeIp::V4(_) => AF_INET_TEST,
                FakeIp::V6(_) => AF_INET6_TEST,
            }
        }
    }

    /// What the listener was told, in order.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Event {
        AddressReady(FakeSocket),
        Connect,
        Closed(i32),
        ReadyToSend,
        SentPacket(i32, i64),
        Received(Vec<u8>, FakeSocket, i64),
    }

    #[derive(Default)]
    struct Recorder {
        events: RefCell<Vec<Event>>,
    }

    impl AsyncPacketSocketListener<FakeTypes> for Recorder {
        fn on_address_ready(&self, address: &FakeSocket) {
            self.events
                .borrow_mut()
                .push(Event::AddressReady(address.clone()));
        }

        fn on_connect(&self) {
            self.events.borrow_mut().push(Event::Connect);
        }

        fn on_closed(&self, error: i32) {
            self.events.borrow_mut().push(Event::Closed(error));
        }

        fn on_ready_to_send(&self) {
            self.events.borrow_mut().push(Event::ReadyToSend);
        }

        fn on_sent_packet(&self, packet_id: i32, send_time_ms: i64) {
            self.events
                .borrow_mut()
                .push(Event::SentPacket(packet_id, send_time_ms));
        }

        fn on_packet_received(&self, data: &[u8], address: &FakeSocket, timestamp_micros: i64) {
            self.events.borrow_mut().push(Event::Received(
                data.to_vec(),
                address.clone(),
                timestamp_micros,
            ));
        }
    }

    /// A socket manager that records the sockets it is asked for, and keeps the
    /// callback of each host lookup.
    #[derive(Default)]
    struct FakeSocketManager {
        /// Socket type, local endpoint, and the native remote host and endpoint.
        sockets: RefCell<
            Vec<(
                MojomSocketType,
                MojomIpEndPoint,
                Option<NativeHostAndIpEndPoint>,
            )>,
        >,
        hosts: RefCell<Vec<(String, Option<MojomAddressFamily>, bool)>>,
        pending: RefCell<Vec<HostCallback>>,
    }

    impl P2PSocketManager for FakeSocketManager {
        fn start_network_notifications(
            &self,
            _client: PendingRemote<dyn P2PNetworkNotificationClient>,
        ) {
            panic!("the factory does not start network notifications");
        }

        fn get_host_address(
            &self,
            host_name: String,
            address_family: Option<MojomAddressFamily>,
            enable_mdns: bool,
            callback: Box<dyn FnOnce(Vec<MojomIpAddress>)>,
        ) {
            self.hosts
                .borrow_mut()
                .push((host_name, address_family, enable_mdns));
            self.pending.borrow_mut().push(callback);
        }

        fn create_socket(
            &self,
            socket_type: MojomSocketType,
            local_address: MojomIpEndPoint,
            _port_range: MojomPortRange,
            remote_address: MojomHostAndIpEndPoint,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
            _client: PendingRemote<dyn MojomP2PSocketClient>,
            _socket: PendingReceiver<dyn P2PSocket>,
        ) {
            let remote = remote_address
                .native
                .get::<NativeHostAndIpEndPoint>()
                .cloned();
            self.sockets
                .borrow_mut()
                .push((socket_type, local_address, remote));
        }
    }

    /// The traffic annotation of the tests.
    fn test_annotation() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(StringLiteralToHash::new("socket_test"), "")
    }

    /// The callback of a host lookup, as the socket manager keeps it.
    type HostCallback = Box<dyn FnOnce(Vec<MojomIpAddress>)>;

    /// The random source of the tests: every byte is 7.
    struct FixedRandom;

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            out.fill(7);
        }
    }

    fn factory(manager: &Rc<FakeSocketManager>) -> IpcPacketSocketFactory<FakeTypes> {
        IpcPacketSocketFactory::new(
            Rc::clone(manager) as Rc<dyn P2PSocketManager>,
            test_annotation(),
            TaskQueue::default(),
            Rc::new(FixedRandom),
            Rc::new(FakeTypes),
        )
    }

    fn local_endpoint() -> IPEndPoint {
        IPEndPoint::new(NetIp::from_ipv4(192, 0, 2, 1), 5000, None)
    }

    /// A UDP socket on 192.0.2.1:5000, with its listener.
    fn open_udp(manager: &Rc<FakeSocketManager>) -> (IpcPacketSocket<FakeTypes>, Rc<Recorder>) {
        let factory = factory(manager);
        let nil = FakeTypes.socket_address_nil();
        let socket = factory
            .make_socket(
                P2PSocketType::Udp,
                &addr(v4(192, 0, 2, 1), 5000),
                0,
                0,
                &nil,
            )
            .expect("the UDP socket is created");
        let recorder = Rc::new(Recorder::default());
        socket.set_listener(recorder.clone());
        (socket, recorder)
    }

    /// The delegate that the client of `socket` calls. It holds a `Weak`
    /// reference, as the one the socket gives its client does.
    fn delegate_for(socket: &IpcPacketSocket<FakeTypes>) -> DelegateAdapter<FakeTypes> {
        DelegateAdapter {
            shared: Rc::downgrade(&socket.shared),
        }
    }

    #[test]
    fn init_fails_for_a_local_address_that_does_not_convert() {
        let manager = Rc::new(FakeSocketManager::default());
        let factory = factory(&manager);
        // An unspecified address without a host name has no sockaddr.
        assert!(factory
            .create_udp_socket(&addr(FakeIp::Unspecified, 5000), 0, 0)
            .is_none());
        assert!(manager.sockets.borrow().is_empty());
    }

    #[test]
    fn udp_socket_is_asked_for_with_its_local_address() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, _recorder) = open_udp(&manager);
        assert_eq!(socket.get_state(), PacketSocketState::Binding);
        let sockets = manager.sockets.borrow();
        assert_eq!(sockets.len(), 1);
        assert_eq!(sockets[0].0 .0, P2PSocketType::Udp as i32);
        assert_eq!(sockets[0].1.address.address_bytes, vec![192, 0, 2, 1]);
        assert_eq!(sockets[0].1.port, 5000);
    }

    #[test]
    fn send_before_open_would_block() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, _recorder) = open_udp(&manager);
        assert_eq!(
            socket.send_to(&[1, 2, 3], &addr(v4(192, 0, 2, 9), 53), &0),
            -1
        );
        assert_eq!(socket.get_error(), EWOULDBLOCK);
    }

    #[test]
    fn option_set_before_open_is_read_back() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, _recorder) = open_udp(&manager);
        assert_eq!(socket.set_option(SocketOption::OptRcvbuf, 4096), 0);
        let mut value = 0;
        assert_eq!(socket.get_option(SocketOption::OptRcvbuf, &mut value), 0);
        assert_eq!(value, 4096);
    }

    #[test]
    fn unsupported_option_is_refused_and_not_written() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, _recorder) = open_udp(&manager);
        assert_eq!(socket.set_option(SocketOption::OptNodelay, 1), -1);
        let mut value = 99;
        assert_eq!(socket.get_option(SocketOption::OptNodelay, &mut value), -1);
        assert_eq!(value, 99);
    }

    #[test]
    fn unset_option_reads_the_default() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, _recorder) = open_udp(&manager);
        let mut value = 0;
        assert_eq!(socket.get_option(SocketOption::OptDscp, &mut value), 0);
        assert_eq!(value, DEFAULT_NON_SET_OPTION_VALUE);
    }

    #[test]
    fn open_reports_the_local_address_and_the_bound_state() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, recorder) = open_udp(&manager);
        delegate_for(&socket).on_open(&local_endpoint(), &IPEndPoint::default());
        assert_eq!(socket.get_state(), PacketSocketState::Bound);
        assert_eq!(
            *recorder.events.borrow(),
            vec![Event::AddressReady(addr(v4(192, 0, 2, 1), 5000))]
        );
        assert_eq!(socket.get_local_address(), addr(v4(192, 0, 2, 1), 5000));
    }

    #[test]
    fn oversize_send_would_block_and_counts_the_discard() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, recorder) = open_udp(&manager);
        delegate_for(&socket).on_open(&local_endpoint(), &IPEndPoint::default());
        let big = vec![0u8; MAXIMUM_IN_FLIGHT_BYTES + 1];
        assert_eq!(socket.send_to(&big, &addr(v4(192, 0, 2, 9), 53), &0), -1);
        assert_eq!(socket.get_error(), EWOULDBLOCK);
        {
            let inner = socket.shared.inner.borrow();
            assert_eq!(inner.max_discard_bytes_sequence, big.len());
            assert!(inner.writable_signal_expected);
        }
        // No packet was handed to the client, so no completion is expected.
        assert_eq!(recorder.events.borrow().len(), 1);
    }

    #[test]
    fn error_closes_once_with_econnaborted() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, recorder) = open_udp(&manager);
        let delegate = delegate_for(&socket);
        delegate.on_open(&local_endpoint(), &IPEndPoint::default());
        delegate.on_error();
        delegate.on_error();
        assert_eq!(socket.get_state(), PacketSocketState::Closed);
        assert_eq!(socket.get_error(), ECONNABORTED);
        let closed = recorder
            .events
            .borrow()
            .iter()
            .filter(|event| matches!(event, Event::Closed(_)))
            .count();
        assert_eq!(closed, 1);
    }

    #[test]
    fn received_packet_reaches_the_listener_with_its_timestamp() {
        let manager = Rc::new(FakeSocketManager::default());
        let (socket, recorder) = open_udp(&manager);
        let delegate = delegate_for(&socket);
        delegate.on_open(&local_endpoint(), &IPEndPoint::default());
        let from = IPEndPoint::new(NetIp::from_ipv4(192, 0, 2, 9), 53, None);
        let timestamp = TimeTicks::from_origin(TimeDelta::from_micros(1234));
        delegate.on_data_received(&from, &[1, 2, 3], timestamp);
        assert_eq!(
            recorder.events.borrow().last(),
            Some(&Event::Received(
                vec![1, 2, 3],
                addr(v4(192, 0, 2, 9), 53),
                1234
            ))
        );
    }

    #[test]
    fn tcp_client_connects_with_the_resolved_address() {
        let manager = Rc::new(FakeSocketManager::default());
        let factory = factory(&manager);
        let remote = FakeSocket {
            ip: FakeIp::Unspecified,
            port: 443,
            hostname: "peer.example".to_string(),
        };
        let socket = factory
            .make_socket(
                P2PSocketType::TlsClient,
                &addr(v4(192, 0, 2, 1), 5000),
                0,
                0,
                &remote,
            )
            .expect("the TCP socket is created");
        let recorder = Rc::new(Recorder::default());
        socket.set_listener(recorder.clone());
        {
            let sockets = manager.sockets.borrow();
            assert_eq!(sockets[0].0 .0, P2PSocketType::TlsClient as i32);
            let Some(remote_info) = sockets[0].2.as_ref() else {
                panic!("the remote host is sent with the socket");
            };
            // The host name goes to the network service with the endpoint.
            assert_eq!(remote_info.hostname, "peer.example");
            assert_eq!(remote_info.ip_address.port(), 443);
        }
        assert_eq!(socket.get_state(), PacketSocketState::Binding);
        let reply = IPEndPoint::new(NetIp::from_ipv4(192, 0, 2, 5), 443, None);
        delegate_for(&socket).on_open(&local_endpoint(), &reply);
        assert_eq!(socket.get_state(), PacketSocketState::Connected);
        assert_eq!(socket.get_remote_address().ip, v4(192, 0, 2, 5));
        assert_eq!(recorder.events.borrow().last(), Some(&Event::Connect));
    }

    #[test]
    fn client_tcp_options_map_to_socket_types() {
        let cases = [
            (0, P2PSocketType::TcpClient),
            (FakeTypes::OPT_STUN, P2PSocketType::StunTcpClient),
            (FakeTypes::OPT_TLS, P2PSocketType::TlsClient),
            (
                FakeTypes::OPT_TLS | FakeTypes::OPT_STUN,
                P2PSocketType::StunTlsClient,
            ),
            (FakeTypes::OPT_SSLTCP, P2PSocketType::SslTcpClient),
            (
                FakeTypes::OPT_SSLTCP | FakeTypes::OPT_STUN,
                P2PSocketType::StunSslTcpClient,
            ),
        ];
        for (opts, expected) in cases {
            let manager = Rc::new(FakeSocketManager::default());
            let factory = factory(&manager);
            let socket = factory.create_client_tcp_socket(
                &addr(v4(192, 0, 2, 1), 5000),
                &addr(v4(192, 0, 2, 5), 443),
                &PacketSocketTcpOptions { opts },
            );
            assert!(socket.is_some());
            assert_eq!(manager.sockets.borrow()[0].0 .0, expected as i32);
        }
    }

    #[test]
    fn dns_resolver_returns_the_address_of_the_family() {
        let manager = Rc::new(FakeSocketManager::default());
        let factory = factory(&manager);
        let mut resolver = factory.create_async_dns_resolver();
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        resolver.start(
            &FakeSocket {
                ip: FakeIp::Unspecified,
                port: 4000,
                hostname: "host.local".to_string(),
            },
            Box::new(move || counter.set(counter.get() + 1)),
        );
        assert_eq!(
            *manager.hosts.borrow(),
            vec![("host.local".to_string(), None, true)]
        );
        let reply = manager.pending.borrow_mut().remove(0);
        reply(vec![MojomIpAddress {
            address_bytes: vec![192, 0, 2, 7],
        }]);
        assert_eq!(calls.get(), 1);
        assert_eq!(resolver.result().get_error(), 0);
        let mut resolved = addr(FakeIp::Unspecified, 0);
        assert!(resolver
            .result()
            .get_resolved_address(AF_INET_TEST, &mut resolved));
        assert_eq!(
            resolved,
            FakeSocket {
                ip: v4(192, 0, 2, 7),
                port: 4000,
                hostname: "host.local".to_string(),
            }
        );
        assert!(!resolver
            .result()
            .get_resolved_address(AF_INET6_TEST, &mut resolved));
    }

    #[test]
    fn dns_resolver_without_an_answer_has_an_error() {
        let manager = Rc::new(FakeSocketManager::default());
        let factory = factory(&manager);
        let resolver = factory.create_async_dns_resolver();
        assert_eq!(resolver.result().get_error(), -1);
    }

    #[test]
    fn dropping_the_dns_resolver_cancels_the_lookup() {
        let manager = Rc::new(FakeSocketManager::default());
        let factory = factory(&manager);
        let mut resolver = factory.create_async_dns_resolver();
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        resolver.start(
            &FakeSocket {
                ip: FakeIp::Unspecified,
                port: 4000,
                hostname: "host.local".to_string(),
            },
            Box::new(move || counter.set(counter.get() + 1)),
        );
        let reply = manager.pending.borrow_mut().remove(0);
        drop(resolver);
        reply(vec![MojomIpAddress {
            address_bytes: vec![192, 0, 2, 7],
        }]);
        assert_eq!(calls.get(), 0);
    }
}
