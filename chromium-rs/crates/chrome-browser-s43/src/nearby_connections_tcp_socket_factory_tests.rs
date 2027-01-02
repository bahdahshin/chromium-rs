// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `nearby_connections_tcp_socket_factory_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{
    DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote,
};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::tcp_server_socket_port::TcpServerSocketPort as MojomTcpServerSocketPort;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::tcp_socket_factory::TcpSocketFactory;
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::tcp_socket::{
    SocketObserver, TCPConnectedSocket, TCPConnectedSocketOptions, TCPServerSocket,
    TCPServerSocketOptions,
};
use net_base_s2::net_errors::{ERR_FAILED, ERR_TIMED_OUT, OK};

use crate::nearby_connections_tcp_socket_factory::{
    NearbyConnectionsTcpSocketFactory, NetworkContextGetter, TcpSocketNetworkContext,
    TIME_TO_CONNECT_HISTOGRAM,
};

const BACKLOG: u32 = 10;

/// `TRAFFIC_ANNOTATION_FOR_TESTS`. The factory only passes the tag on, and the
/// tests check that it is the same tag.
fn annotation() -> MutableNetworkTrafficAnnotationTag {
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

/// `net::IPEndPoint(net::IPAddress(192, 168, 86, 01), TcpServerSocketPort::kMin)`.
fn local_address() -> IPEndPoint {
    IPEndPoint {
        address: IPAddress {
            address_bytes: vec![192, 168, 86, 1],
        },
        port: 49152,
    }
}

/// `net::IPEndPoint(net::IPAddress(192, 168, 86, 02), TcpServerSocketPort::kMax)`.
fn remote_address() -> IPEndPoint {
    IPEndPoint {
        address: IPAddress {
            address_bytes: vec![192, 168, 86, 2],
        },
        port: 65535,
    }
}

fn server_port() -> MojomTcpServerSocketPort {
    MojomTcpServerSocketPort {
        port: local_address().port,
    }
}

fn single_remote_list() -> AddressList {
    AddressList {
        addresses: vec![remote_address()],
        dns_aliases: Vec::new(),
    }
}

/// "Verifies input data and immediately invokes callbacks."
struct FakeNetworkContext {
    should_invoke_connect_callback: Cell<bool>,
}

impl Default for FakeNetworkContext {
    /// `bool should_invoke_connect_callback_ = true;`
    fn default() -> Self {
        Self {
            should_invoke_connect_callback: Cell::new(true),
        }
    }
}

impl TcpSocketNetworkContext for FakeNetworkContext {
    fn create_tcp_server_socket(
        &self,
        local_addr: IPEndPoint,
        options: TCPServerSocketOptions,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        _socket: PendingReceiver<dyn TCPServerSocket>,
        callback: Box<dyn FnOnce(i32, Option<IPEndPoint>)>,
    ) {
        assert_eq!(local_addr, local_address());
        assert_eq!(options.backlog, BACKLOG);
        assert_eq!(traffic_annotation, annotation());
        callback(OK, Some(local_addr));
    }

    fn create_tcp_connected_socket(
        &self,
        local_addr: Option<IPEndPoint>,
        remote_addr_list: AddressList,
        _tcp_connected_socket_options: Option<TCPConnectedSocketOptions>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        _socket: PendingReceiver<dyn TCPConnectedSocket>,
        _observer: Option<PendingRemote<dyn SocketObserver>>,
        callback: Box<
            dyn FnOnce(
                i32,
                Option<IPEndPoint>,
                Option<IPEndPoint>,
                Option<DataPipeConsumer>,
                Option<DataPipeProducer>,
            ),
        >,
    ) {
        assert_eq!(local_addr, Some(local_address()));
        assert_eq!(remote_addr_list.addresses.len(), 1);
        assert_eq!(remote_addr_list.addresses[0], remote_address());
        assert_eq!(traffic_annotation, annotation());
        if self.should_invoke_connect_callback.get() {
            callback(
                OK,
                local_addr,
                Some(remote_addr_list.addresses[0].clone()),
                None,
                None,
            );
        }
        // Otherwise the callback is never run, as a network stack that does not finish.
    }
}

/// The receiver that the C++ passes as `mojo::NullReceiver()`. The factory
/// only passes it on, and the fake never binds it. A pipe whose remote is
/// dropped stands in for it.
fn null_receiver<T: ?Sized + 'static>() -> PendingReceiver<T> {
    let queue = TaskQueue::default();
    let (_remote, receiver) = chromium_mojom::bindings::pipe::<T>(&queue);
    receiver
}

/// What a `CreateTCPServerSocket` callback received.
type ServerResult = Rc<RefCell<Option<(i32, Option<IPEndPoint>)>>>;
/// What a `CreateTCPConnectedSocket` callback received. The pipes are kept as
/// whether they are set, since the test only checks that they are null.
type ConnectedResult = Rc<RefCell<Option<ConnectedOutcome>>>;

#[derive(Debug, PartialEq)]
struct ConnectedOutcome {
    result: i32,
    local_addr: Option<IPEndPoint>,
    peer_addr: Option<IPEndPoint>,
    receive_stream_set: bool,
    send_stream_set: bool,
}

struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    /// What the network context getter returns.
    network_context: Rc<RefCell<Option<Rc<FakeNetworkContext>>>>,
    factory: NearbyConnectionsTcpSocketFactory<FakeNetworkContext>,
}

impl Fixture {
    fn new() -> Self {
        let network_context = Rc::new(RefCell::new(Some(Rc::new(FakeNetworkContext::default()))));
        let getter_source = Rc::clone(&network_context);
        let getter: NetworkContextGetter<FakeNetworkContext> =
            Rc::new(move || getter_source.borrow().clone());
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let factory =
            NearbyConnectionsTcpSocketFactory::new(getter, queue.clone(), histograms.clone());
        Self {
            queue,
            histograms,
            network_context,
            factory,
        }
    }

    /// The fake that the getter returns.
    fn fake(&self) -> Rc<FakeNetworkContext> {
        self.network_context
            .borrow()
            .clone()
            .expect("the fake network context exists")
    }

    fn create_server_socket(&self) -> ServerResult {
        let slot: ServerResult = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        self.factory.create_tcp_server_socket(
            local_address().address,
            server_port(),
            BACKLOG,
            annotation(),
            null_receiver(),
            Box::new(move |result, local_addr| {
                *sink.borrow_mut() = Some((result, local_addr));
            }),
        );
        slot
    }

    fn create_connected_socket(&self, timeout: TimeDelta) -> ConnectedResult {
        let slot: ConnectedResult = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        self.factory.create_tcp_connected_socket(
            timeout,
            Some(local_address()),
            single_remote_list(),
            None,
            annotation(),
            null_receiver(),
            None,
            Box::new(move |result, local_addr, peer_addr, receive, send| {
                *sink.borrow_mut() = Some(ConnectedOutcome {
                    result,
                    local_addr,
                    peer_addr,
                    receive_stream_set: receive.is_some(),
                    send_stream_set: send.is_some(),
                });
            }),
        );
        slot
    }
}

#[test]
fn network_context_exists() {
    let fixture = Fixture::new();
    {
        let slot = fixture.create_server_socket();
        assert_eq!(slot.borrow_mut().take(), Some((OK, Some(local_address()))));
    }
    {
        let slot = fixture.create_connected_socket(TimeDelta::from_secs(5));
        let outcome = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(outcome.result, OK);
        assert_eq!(outcome.local_addr, Some(local_address()));
        assert_eq!(outcome.peer_addr, Some(remote_address()));
    }
    // The successful connection is timed, as the C++ does in OnFinished.
    assert_eq!(fixture.histograms.total(TIME_TO_CONNECT_HISTOGRAM), 1);
}

#[test]
fn network_context_does_not_exist() {
    let fixture = Fixture::new();
    *fixture.network_context.borrow_mut() = None;

    // Expect trivial data in callback when the network context is null.
    {
        let slot = fixture.create_server_socket();
        assert_eq!(slot.borrow_mut().take(), Some((ERR_FAILED, None)));
    }
    {
        let slot = fixture.create_connected_socket(TimeDelta::from_secs(5));
        assert_eq!(
            slot.borrow_mut().take(),
            Some(ConnectedOutcome {
                result: ERR_FAILED,
                local_addr: None,
                peer_addr: None,
                receive_stream_set: false,
                send_stream_set: false,
            })
        );
    }
}

#[test]
fn connect_timeout() {
    let fixture = Fixture::new();
    // Finishes in time.
    {
        let slot = fixture.create_connected_socket(TimeDelta::from_secs(5));
        let outcome = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(outcome.result, OK);
        assert_eq!(outcome.local_addr, Some(local_address()));
        assert_eq!(outcome.peer_addr, Some(remote_address()));
    }

    // Does not finish in time.
    fixture.fake().should_invoke_connect_callback.set(false);
    let slot = fixture.create_connected_socket(TimeDelta::from_secs(5));
    assert!(slot.borrow().is_none());
    // The mock-time queue runs the timeout once its time has come. The C++
    // RunLoop advances time by itself.
    fixture.queue.fast_forward_by(TimeDelta::from_secs(5));
    assert_eq!(
        slot.borrow_mut().take(),
        Some(ConnectedOutcome {
            result: ERR_TIMED_OUT,
            local_addr: None,
            peer_addr: None,
            receive_stream_set: false,
            send_stream_set: false,
        })
    );
}
