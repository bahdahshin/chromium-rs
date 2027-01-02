// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/local_discovery/service_discovery_client_unittest.cc`.
//!
//! The mock network stands in for `net::MockMDnsSocketFactory`: an IPv4 and an
//! IPv6 socket that share one network. `send_to` records each packet with its
//! destination. `simulate_receive` delivers a packet to the last pending read,
//! as `SimulateReceive` does. Time is the mock time of the task queue, and
//! `run_for` moves it forward as `RunFor` does.
//!
//! The gmock expectations of the C++ tests are checked as the events and sends
//! that the test recorded, compared with the same expected values.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::IOBuffer;
use net_dns_s4::mdns_client::{DatagramServerSocket, MDnsClient, MDnsSocketFactory};
use net_dns_s4::mdns_client_impl::MDnsClientImpl;

use super::ServiceDiscoveryClientImpl;
use crate::service_discovery_client::{
    RequestStatus, ServiceDescription, ServiceDiscoveryClient, ServiceResolver, UpdateType,
    UpdatedCallback,
};

/// `kSamplePacketPTR`: a PTR record for `hello._privet._tcp.local`.
const SAMPLE_PACKET_PTR: &[u8] = &[
    // Header
    0x00, 0x00, // ID is zeroed out
    0x81, 0x80, // Standard query response, RA, no error
    0x00, 0x00, // No questions (for simplicity)
    0x00, 0x01, // 1 RR (answers)
    0x00, 0x00, // 0 authority RRs
    0x00, 0x00, // 0 additional RRs
    0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o',
    b'c', b'a', b'l', 0x00, 0x00, 0x0c, // TYPE is PTR.
    0x00, 0x01, // CLASS is IN.
    0x00, 0x00, // TTL (4 bytes) is 1 second.
    0x00, 0x01, 0x00, 0x08, // RDLENGTH is 8 bytes.
    0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x0c,
];

/// `kSamplePacketSRV`: an SRV record for `hello._privet._tcp.local`, with port
/// 8888 and target `myhello.local`.
const SAMPLE_PACKET_SRV: &[u8] = &[
    // Header
    0x00, 0x00, // ID is zeroed out
    0x81, 0x80, // Standard query response, RA, no error
    0x00, 0x00, // No questions (for simplicity)
    0x00, 0x01, // 1 RR (answers)
    0x00, 0x00, // 0 authority RRs
    0x00, 0x00, // 0 additional RRs
    0x05, b'h', b'e', b'l', b'l', b'o', 0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04, b'_',
    b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x21, // TYPE is SRV.
    0x00, 0x01, // CLASS is IN.
    0x00, 0x00, // TTL (4 bytes) is 1 second.
    0x00, 0x01, 0x00, 0x15, // RDLENGTH is 21 bytes.
    0x00, 0x00, 0x00, 0x00, 0x22, 0xb8, // port 8888
    0x07, b'm', b'y', b'h', b'e', b'l', b'l', b'o', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
];

/// `kSamplePacketTXT`: a TXT record for `hello._privet._tcp.local` with the one
/// string `hello`.
const SAMPLE_PACKET_TXT: &[u8] = &[
    // Header
    0x00, 0x00, // ID is zeroed out
    0x81, 0x80, // Standard query response, RA, no error
    0x00, 0x00, // No questions (for simplicity)
    0x00, 0x01, // 1 RR (answers)
    0x00, 0x00, // 0 authority RRs
    0x00, 0x00, // 0 additional RRs
    0x05, b'h', b'e', b'l', b'l', b'o', 0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04, b'_',
    b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x10, // TYPE is TXT.
    0x00, 0x01, // CLASS is IN.
    0x00, 0x00, // TTL (4 bytes) is 20 hours, 47 minutes, 48 seconds.
    0x00, 0x01, 0x00, 0x06, // RDLENGTH is 6 bytes.
    0x05, b'h', b'e', b'l', b'l', b'o',
];

/// `kSamplePacketSRVA`: an SRV record and an A record (1.2.3.4) for the same
/// name, in one packet.
const SAMPLE_PACKET_SRVA: &[u8] = &[
    // Header
    0x00, 0x00, // ID is zeroed out
    0x81, 0x80, // Standard query response, RA, no error
    0x00, 0x00, // No questions (for simplicity)
    0x00, 0x02, // 2 RR (answers)
    0x00, 0x00, // 0 authority RRs
    0x00, 0x00, // 0 additional RRs
    0x05, b'h', b'e', b'l', b'l', b'o', 0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04, b'_',
    b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x21, // TYPE is SRV.
    0x00, 0x01, // CLASS is IN.
    0x00, 0x00, // TTL (4 bytes) is 16 seconds.
    0x00, 0x10, 0x00, 0x15, // RDLENGTH is 21 bytes.
    0x00, 0x00, 0x00, 0x00, 0x22, 0xb8, // port 8888
    0x07, b'm', b'y', b'h', b'e', b'l', b'l', b'o', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x07,
    b'm', b'y', b'h', b'e', b'l', b'l', b'o', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00,
    0x01, // TYPE is A.
    0x00, 0x01, // CLASS is IN.
    0x00, 0x00, // TTL (4 bytes) is 16 seconds.
    0x00, 0x10, 0x00, 0x04, // RDLENGTH is 4 bytes.
    0x01, 0x02, 0x03, 0x04,
];

/// `kSamplePacketPTR2`: two PTR records, for `hello` and `gdbye`.
const SAMPLE_PACKET_PTR2: &[u8] = &[
    // Header
    0x00, 0x00, // ID is zeroed out
    0x81, 0x80, // Standard query response, RA, no error
    0x00, 0x00, // No questions (for simplicity)
    0x00, 0x02, // 2 RR (answers)
    0x00, 0x00, // 0 authority RRs
    0x00, 0x00, // 0 additional RRs
    0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o',
    b'c', b'a', b'l', 0x00, 0x00, 0x0c, // TYPE is PTR.
    0x00, 0x01, // CLASS is IN.
    0x02, 0x00, // TTL (4 bytes) is 1 second.
    0x00, 0x01, 0x00, 0x08, // RDLENGTH is 8 bytes.
    0x05, b'g', b'd', b'b', b'y', b'e', 0xc0, 0x0c, 0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't',
    0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00,
    0x0c, // TYPE is PTR.
    0x00, 0x01, // CLASS is IN.
    0x02, 0x00, // TTL (4 bytes) is 1 second.
    0x00, 0x01, 0x00, 0x08, // RDLENGTH is 8 bytes.
    0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x0c,
];

/// `kSamplePacketQuerySRV`: the SRV query for `hello._privet._tcp.local`.
const SAMPLE_PACKET_QUERY_SRV: &[u8] = &[
    // Header
    0x00, 0x00, // ID is zeroed out
    0x00, 0x00, // No flags.
    0x00, 0x01, // One question.
    0x00, 0x00, // 0 RRs (answers)
    0x00, 0x00, // 0 authority RRs
    0x00, 0x00, // 0 additional RRs
    // Question
    0x05, b'h', b'e', b'l', b'l', b'o', 0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04, b'_',
    b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x21, // TYPE is SRV.
    0x00, 0x01, // CLASS is IN.
];

/// The `ServiceWatcher` event of the watcher tests: the update and the name.
type WatcherEvents = Rc<RefCell<Vec<(UpdateType, String)>>>;

/// The resolver event of the resolver tests: the status, the address, the
/// metadata and the IP address, each as the test compares them.
type ResolverResults = Rc<RefCell<Vec<(RequestStatus, String, Vec<Vec<u8>>, String)>>>;

/// The packets that the mock sockets sent, and the read that is pending.
#[derive(Default)]
struct NetState {
    /// Each send: the packet and its destination.
    sent: Vec<(Vec<u8>, String)>,
    /// The last pending read. A new read replaces it, as in C++.
    pending_read: Option<PendingRead>,
}

struct PendingRead {
    buffer: Rc<dyn IOBuffer>,
    callback: Box<dyn FnOnce(i32, IPEndPoint)>,
}

#[derive(Clone, Default)]
struct MockNet(Rc<RefCell<NetState>>);

impl MockNet {
    /// `SimulateReceive`: delivers `packet` to the pending read.
    fn simulate_receive(&self, packet: &[u8]) {
        let read = self
            .0
            .borrow_mut()
            .pending_read
            .take()
            .expect("a read is pending");
        assert!(read.buffer.fill(packet));
        let size = i32::try_from(packet.len()).expect("the packet fits in an i32");
        (read.callback)(size, endpoint(AddressFamily::Ipv4, 5353));
    }

    /// The number of sends of `packet`, on any socket.
    fn sent_count(&self, packet: &[u8]) -> usize {
        self.0
            .borrow()
            .sent
            .iter()
            .filter(|(data, _)| data == packet)
            .count()
    }

    /// The number of sends of any packet, on any socket.
    fn sent_total(&self) -> usize {
        self.0.borrow().sent.len()
    }
}

/// `endpoint`: an address of the family with the port.
fn endpoint(family: AddressFamily, port: u16) -> IPEndPoint {
    let address = match family {
        AddressFamily::Ipv6 => IPAddress::new(&[0; 16]),
        _ => IPAddress::new(&[0; 4]),
    };
    IPEndPoint::new(address, port, None)
}

/// A datagram socket of the mock network.
struct MockSocket {
    family: AddressFamily,
    net: MockNet,
}

impl DatagramServerSocket for MockSocket {
    fn allow_address_sharing_for_multicast(&mut self) {}

    fn set_multicast_interface(&mut self, _interface_index: u32) {}

    fn listen(&mut self, _local_address: &IPEndPoint) -> i32 {
        OK
    }

    fn join_group(&mut self, _group_address: &IPAddress) -> i32 {
        OK
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Ok(endpoint(self.family, 0))
    }

    fn recv_from(
        &mut self,
        buffer: Rc<dyn IOBuffer>,
        _size: usize,
        callback: Box<dyn FnOnce(i32, IPEndPoint)>,
    ) -> Result<(usize, IPEndPoint), i32> {
        self.net.0.borrow_mut().pending_read = Some(PendingRead { buffer, callback });
        Err(ERR_IO_PENDING)
    }

    fn send_to(
        &mut self,
        data: &[u8],
        address: &IPEndPoint,
        _callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        self.net
            .0
            .borrow_mut()
            .sent
            .push((data.to_vec(), address.to_string()));
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }
}

/// `MockMDnsSocketFactory`: an IPv4 and an IPv6 socket on one network.
struct MockFactory {
    net: MockNet,
}

impl MDnsSocketFactory for MockFactory {
    fn create_sockets(&mut self, sockets: &mut Vec<Box<dyn DatagramServerSocket>>) {
        for family in [AddressFamily::Ipv4, AddressFamily::Ipv6] {
            sockets.push(Box::new(MockSocket {
                family,
                net: self.net.clone(),
            }));
        }
    }
}

/// `ServiceDiscoveryTest`: a client on the mock network, with its mock time.
struct Fixture {
    tasks: TaskQueue,
    net: MockNet,
    client: ServiceDiscoveryClientImpl,
}

impl Fixture {
    fn new() -> Self {
        let tasks = TaskQueue::default();
        let net = MockNet::default();
        let mut mdns_client = MDnsClientImpl::new(tasks.clone());
        assert_eq!(
            mdns_client.start_listening(&mut MockFactory { net: net.clone() }),
            OK
        );
        let mdns_client: Rc<RefCell<dyn MDnsClient>> = Rc::new(RefCell::new(mdns_client));
        let client = ServiceDiscoveryClientImpl::new(mdns_client, tasks.clone());
        Self { tasks, net, client }
    }

    /// `RunFor`: runs the tasks for `period` of mock time.
    fn run_for(&self, period: TimeDelta) {
        self.tasks.fast_forward_by(period);
    }

    /// `base::RunLoop().RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.tasks.run_until_idle();
    }
}

/// A callback that records each update.
fn recording_callback(events: &WatcherEvents) -> UpdatedCallback {
    let events = events.clone();
    Rc::new(move |update, name| events.borrow_mut().push((update, name.to_string())))
}

fn new_events() -> WatcherEvents {
    Rc::new(RefCell::new(Vec::new()))
}

fn sorted(mut events: Vec<(UpdateType, String)>) -> Vec<(UpdateType, String)> {
    events.sort_by(|a, b| a.1.cmp(&b.1).then((a.0 as i32).cmp(&(b.0 as i32))));
    events
}

fn expected(update: UpdateType, name: &str) -> (UpdateType, String) {
    (update, name.to_string())
}

#[test]
fn add_remove_service() {
    let mut fixture = Fixture::new();
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();

    fixture.net.simulate_receive(SAMPLE_PACKET_PTR);
    fixture.run_for(TimeDelta::from_secs(2));

    assert_eq!(
        *events.borrow(),
        vec![
            expected(UpdateType::Added, "hello._privet._tcp.local"),
            expected(UpdateType::Removed, "hello._privet._tcp.local"),
        ]
    );
}

#[test]
fn discover_new_services() {
    let mut fixture = Fixture::new();
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();

    watcher.discover_new_services();
    // One query on each of the two sockets.
    assert_eq!(fixture.net.sent_total(), 2);

    fixture.run_for(TimeDelta::from_secs(2));
    assert_eq!(fixture.net.sent_total(), 4);
    assert!(events.borrow().is_empty());
}

/// Test that we can query the network with a service name that includes
/// characters beyond those explicitly allowed in DNS such as spaces and parens.
#[test]
fn discover_new_services_unrestricted() {
    let mut fixture = Fixture::new();
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("foo bar(A1B2)_ipp._tcp.local", recording_callback(&events));
    watcher.start();

    watcher.discover_new_services();
    assert_eq!(fixture.net.sent_total(), 2);

    fixture.run_for(TimeDelta::from_secs(2));
    assert_eq!(fixture.net.sent_total(), 4);
    assert!(events.borrow().is_empty());
}

#[test]
fn read_cached_services() {
    let mut fixture = Fixture::new();
    fixture.net.simulate_receive(SAMPLE_PACKET_PTR);
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();
    fixture.run_until_idle();

    assert_eq!(
        *events.borrow(),
        vec![expected(UpdateType::Added, "hello._privet._tcp.local")]
    );
}

#[test]
fn read_cached_services_multiple() {
    let mut fixture = Fixture::new();
    fixture.net.simulate_receive(SAMPLE_PACKET_PTR2);
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();
    fixture.run_until_idle();

    assert_eq!(
        sorted(events.borrow().clone()),
        vec![
            expected(UpdateType::Added, "gdbye._privet._tcp.local"),
            expected(UpdateType::Added, "hello._privet._tcp.local"),
        ]
    );
}

#[test]
fn on_service_changed() {
    let mut fixture = Fixture::new();
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();

    fixture.net.simulate_receive(SAMPLE_PACKET_PTR);
    fixture.run_until_idle();
    assert_eq!(
        *events.borrow(),
        vec![expected(UpdateType::Added, "hello._privet._tcp.local")]
    );

    fixture.net.simulate_receive(SAMPLE_PACKET_SRV);
    fixture.net.simulate_receive(SAMPLE_PACKET_TXT);
    fixture.run_until_idle();
    assert_eq!(
        *events.borrow(),
        vec![
            expected(UpdateType::Added, "hello._privet._tcp.local"),
            expected(UpdateType::Changed, "hello._privet._tcp.local"),
        ]
    );
}

#[test]
fn single_packet() {
    let mut fixture = Fixture::new();
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();

    fixture.net.simulate_receive(SAMPLE_PACKET_PTR);
    // Reset the "already updated" flag.
    fixture.run_until_idle();

    fixture.net.simulate_receive(SAMPLE_PACKET_SRV);
    fixture.net.simulate_receive(SAMPLE_PACKET_TXT);
    fixture.run_until_idle();

    assert_eq!(
        *events.borrow(),
        vec![
            expected(UpdateType::Added, "hello._privet._tcp.local"),
            expected(UpdateType::Changed, "hello._privet._tcp.local"),
        ]
    );
}

#[test]
fn actively_refresh_services() {
    let mut fixture = Fixture::new();
    let events = new_events();
    let mut watcher = fixture
        .client
        .create_service_watcher("_privet._tcp.local", recording_callback(&events));
    watcher.start();
    watcher.set_actively_refresh_services(true);

    fixture.net.simulate_receive(SAMPLE_PACKET_PTR);
    fixture.run_until_idle();
    // The SRV query of the active refresh, on two sockets.
    assert_eq!(fixture.net.sent_count(SAMPLE_PACKET_QUERY_SRV), 2);
    assert_eq!(
        *events.borrow(),
        vec![expected(UpdateType::Added, "hello._privet._tcp.local")]
    );

    fixture.net.simulate_receive(SAMPLE_PACKET_SRV);
    // IPv4 and IPv6 at 85% and 95%.
    fixture.run_for(TimeDelta::from_secs(2));

    assert_eq!(fixture.net.sent_count(SAMPLE_PACKET_QUERY_SRV), 6);
    assert_eq!(
        *events.borrow(),
        vec![
            expected(UpdateType::Added, "hello._privet._tcp.local"),
            expected(UpdateType::Removed, "hello._privet._tcp.local"),
        ]
    );
}

// ---------------------------------------------------------------------------
// ServiceResolverTest
// ---------------------------------------------------------------------------

/// `ServiceResolverTest`: a resolver for `hello._privet._tcp.local` whose
/// results are recorded.
struct ResolverFixture {
    fixture: Fixture,
    resolver: Box<dyn ServiceResolver>,
    results: ResolverResults,
}

impl ResolverFixture {
    fn new() -> Self {
        let mut fixture = Fixture::new();
        let results: ResolverResults = Rc::new(RefCell::new(Vec::new()));
        let recorded = results.clone();
        let resolver = fixture.client.create_service_resolver(
            "hello._privet._tcp.local",
            Box::new(move |status, description: &ServiceDescription| {
                recorded.borrow_mut().push((
                    status,
                    description.address.to_string(),
                    description.metadata.clone(),
                    description.ip_address.to_string(),
                ));
            }),
        );
        Self {
            fixture,
            resolver,
            results,
        }
    }

    /// The result that the tests expect for `address` and `metadata` with the
    /// IP address `ip`. An IP address of `None` is the empty address.
    fn success(
        metadata: Vec<Vec<u8>>,
        ip: Option<IPAddress>,
    ) -> (RequestStatus, String, Vec<Vec<u8>>, String) {
        (
            RequestStatus::Success,
            HostPortPair::new("myhello.local", 8888).to_string(),
            metadata,
            ip.unwrap_or_default().to_string(),
        )
    }
}

fn hello_ip() -> IPAddress {
    IPAddress::from_ipv4(1, 2, 3, 4)
}

#[test]
fn txt_and_srv_but_no_a() {
    let mut fx = ResolverFixture::new();
    fx.resolver.start_resolving();
    assert_eq!(fx.fixture.net.sent_total(), 4);

    fx.fixture.net.simulate_receive(SAMPLE_PACKET_SRV);
    fx.fixture.run_until_idle();
    assert!(fx.results.borrow().is_empty());

    fx.fixture.net.simulate_receive(SAMPLE_PACKET_TXT);
    assert_eq!(
        *fx.results.borrow(),
        vec![ResolverFixture::success(vec![b"hello".to_vec()], None)]
    );
    assert_eq!(fx.fixture.net.sent_total(), 4);
}

#[test]
fn txt_srv_and_a() {
    let mut fx = ResolverFixture::new();
    fx.resolver.start_resolving();
    assert_eq!(fx.fixture.net.sent_total(), 4);

    fx.fixture.net.simulate_receive(SAMPLE_PACKET_TXT);
    fx.fixture.net.simulate_receive(SAMPLE_PACKET_SRVA);
    assert_eq!(
        *fx.results.borrow(),
        vec![ResolverFixture::success(
            vec![b"hello".to_vec()],
            Some(hello_ip())
        )]
    );
    assert_eq!(fx.fixture.net.sent_total(), 4);
}

#[test]
fn just_srv() {
    let mut fx = ResolverFixture::new();
    fx.resolver.start_resolving();
    assert_eq!(fx.fixture.net.sent_total(), 4);

    fx.fixture.net.simulate_receive(SAMPLE_PACKET_SRVA);
    // As in C++, no NSEC record is sent. The TXT query times out, and the
    // metadata is empty.
    fx.fixture.run_for(TimeDelta::from_secs(4));

    assert_eq!(
        *fx.results.borrow(),
        vec![ResolverFixture::success(Vec::new(), Some(hello_ip()))]
    );
    assert_eq!(fx.fixture.net.sent_total(), 4);
}

#[test]
fn with_nothing() {
    let mut fx = ResolverFixture::new();
    fx.resolver.start_resolving();
    assert_eq!(fx.fixture.net.sent_total(), 4);

    // As in C++, no NSEC record is sent. Both queries time out.
    fx.fixture.run_for(TimeDelta::from_secs(4));

    let results = fx.results.borrow();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, RequestStatus::RequestTimeout);
    assert_eq!(fx.fixture.net.sent_total(), 4);
}
