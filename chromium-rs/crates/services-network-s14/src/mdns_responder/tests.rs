// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `services/network/mdns_responder.cc`, from
//! `mdns_responder_unittest.cc`.
//!
//! The C++ tests use gmock for the socket factory. Here `Net` is a fake of
//! `net::MockMDnsSocketFactory` and of `MockFailingMdnsSocketFactory`. Each
//! `EXPECT_CALL(OnSendTo(packet)).Times(n)` is an [`Expectation`]. A send is
//! counted by the newest expectation that matches it, as gmock does, and
//! [`Net::verify`] checks the counts. A send that matches none is not an error,
//! as with the C++ NiceMock.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::task::{RunLoop, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, Remote};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder as MojomMdnsResponder;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::IOBuffer;
use net_cert_s2::dns_protocol;
use net_dns_s2::dns_util::create_name_pointer;
use net_dns_s3::dns_response::{DnsRecordParser, DnsResourceRecord};
use net_dns_s4::dns_query::{DnsQuery, PaddingStrategy};
use net_dns_s4::mdns_client::{DatagramServerSocket, MDnsSocketFactory};
use net_http_s2::dns_names_util;

use super::mdns_helper::{create_negative_response, create_resolution_response};
use super::{MdnsResponderManager, NameGenerator, MANAGER_START_THROTTLE_DELAY};

const K_NUM_ANNOUNCEMENTS_PER_INTERFACE: usize = 2;
const K_NUM_MAX_RETRIES_PER_RESPONSE: usize = 2;
/// `sizeof(dns_protocol::Header)`.
const HEADER_SIZE: usize = 12;

fn default_ttl() -> TimeDelta {
    TimeDelta::from_secs(120)
}

fn public_addrs() -> [IPAddress; 2] {
    [
        IPAddress::from_ipv4(11, 11, 11, 11),
        IPAddress::from_ipv4(22, 22, 22, 22),
    ]
}

fn public_addrs_ipv6() -> [IPAddress; 2] {
    [
        IPAddress::from_ipv6([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]),
        IPAddress::from_ipv6([16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]),
    ]
}

/// `CreateMdnsQuery`: a query for `dotted_name` of type `qtype`.
fn create_mdns_query(query_id: u16, dotted_name: &str, qtype: u16) -> Vec<u8> {
    let qname = dns_names_util::dotted_name_to_network(dotted_name, false).unwrap_or_default();
    let query = DnsQuery::new(
        query_id,
        &qname,
        qtype,
        None,
        PaddingStrategy::None,
        &chromium_base::feature::FeatureList::default(),
    );
    query.io_buffer().span().to_vec()
}

fn create_query_a(name: &str) -> Vec<u8> {
    create_mdns_query(0, name, dns_protocol::TYPE_A)
}

fn create_query(name: &str, qtype: u16) -> Vec<u8> {
    create_mdns_query(0, name, qtype)
}

/// `CreateResolutionResponse` of the tests: the bytes of the response.
fn resolution(ttl: TimeDelta, map: &[(&str, IPAddress)]) -> Vec<u8> {
    let map: BTreeMap<String, IPAddress> = map
        .iter()
        .map(|(name, addr)| ((*name).to_owned(), *addr))
        .collect();
    create_resolution_response(ttl, &map).span().to_vec()
}

/// `CreateNegativeResponse` of the tests: the bytes of the response.
fn negative(map: &[(&str, IPAddress)]) -> Vec<u8> {
    let map: BTreeMap<String, IPAddress> = map
        .iter()
        .map(|(name, addr)| ((*name).to_owned(), *addr))
        .collect();
    create_negative_response(&map).span().to_vec()
}

/// `SimpleNameGenerator`: "0", "1", and so on.
struct SimpleNameGenerator {
    next_available_id: u32,
}

impl NameGenerator for SimpleNameGenerator {
    fn create_name(&mut self) -> String {
        let name = self.next_available_id.to_string();
        self.next_available_id += 1;
        name
    }
}

/// One `EXPECT_CALL(OnSendTo(packet)).Times(times)`. `packet` is `None` for `_`.
#[derive(Clone)]
struct Expectation {
    packet: Option<Vec<u8>>,
    times: usize,
    seen: usize,
}

/// A pending read: its buffer and its callback.
type PendingRead = (Rc<dyn IOBuffer>, Box<dyn FnOnce(i32, IPEndPoint)>);
/// A blocked send: its size and its callback.
type BlockedSend = (usize, Box<dyn FnOnce(i32)>);
/// The clients of the two responders of a fixture.
type Clients = [Option<Remote<dyn MojomMdnsResponder>>; 2];

/// The kind of socket that the fake factory creates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SocketKind {
    /// `MockMDnsSocketFactory`: two sockets, sends succeed at once.
    Pair,
    /// `MockFailingMdnsSocketFactory::FailToSend`: sends fail later, and a read
    /// is pending.
    SendFail,
    /// `MockFailingMdnsSocketFactory::MaybeBlockSend`: a send is blocked when
    /// the factory blocks sends.
    SendBlock,
    /// `MockFailingMdnsSocketFactory::FailToRecv`: a read fails later.
    ReadFail,
}

/// The state shared by the fake factory, its sockets and the test.
struct Net {
    tasks: TaskQueue,
    /// The socket kinds for the next `CreateSockets` calls. `Pair` when empty.
    plans: VecDeque<Vec<SocketKind>>,
    create_calls: usize,
    /// The last `RecvFrom` call of any socket: `SimulateReceive` answers it.
    recv: Option<PendingRead>,
    /// `MockFailingMdnsSocketFactory::BlockSend`.
    block_send: bool,
    /// A blocked send: its size and callback.
    blocked: Option<BlockedSend>,
    expectations: Vec<Expectation>,
}

impl Net {
    fn new(tasks: TaskQueue) -> Self {
        Self {
            tasks,
            plans: VecDeque::new(),
            create_calls: 0,
            recv: None,
            block_send: false,
            blocked: None,
            expectations: Vec::new(),
        }
    }

    /// `OnSendTo(packet)`: counted by the newest expectation that matches.
    fn on_send_to(&mut self, packet: &[u8]) {
        for expectation in self.expectations.iter_mut().rev() {
            if expectation
                .packet
                .as_deref()
                .is_none_or(|expected| expected == packet)
            {
                expectation.seen += 1;
                return;
            }
        }
    }

    /// `EXPECT_CALL(OnSendTo(packet)).Times(times)`.
    fn expect_send(&mut self, packet: Option<&[u8]>, times: usize) {
        self.expectations.push(Expectation {
            packet: packet.map(|p| p.to_vec()),
            times,
            seen: 0,
        });
    }

    /// Checks that every expectation was met exactly.
    fn verify(&self) {
        for expectation in &self.expectations {
            assert_eq!(
                expectation.seen,
                expectation.times,
                "OnSendTo expectation for {:?} was called {} times, expected {}",
                expectation.packet.as_ref().map(|p| p.len()),
                expectation.seen,
                expectation.times
            );
        }
    }
}

/// The factory that the manager uses. It creates the sockets of the plan.
struct FakeFactory {
    net: Rc<RefCell<Net>>,
}

impl MDnsSocketFactory for FakeFactory {
    fn create_sockets(&mut self, sockets: &mut Vec<Box<dyn DatagramServerSocket>>) {
        let plan = {
            let mut net = self.net.borrow_mut();
            net.create_calls += 1;
            net.plans
                .pop_front()
                .unwrap_or_else(|| vec![SocketKind::Pair])
        };
        for kind in plan {
            let families: &[AddressFamily] = match kind {
                SocketKind::Pair => &[AddressFamily::Ipv4, AddressFamily::Ipv6],
                _ => &[AddressFamily::Ipv4],
            };
            for family in families {
                let local =
                    net_cert_s2::util::get_mdns_receive_end_point(*family).unwrap_or_default();
                sockets.push(Box::new(FakeSocket {
                    net: Rc::clone(&self.net),
                    kind,
                    local,
                }));
            }
        }
    }
}

/// A socket of the fake factory. Both of the Mock factories' sockets are here.
struct FakeSocket {
    net: Rc<RefCell<Net>>,
    kind: SocketKind,
    local: IPEndPoint,
}

impl DatagramServerSocket for FakeSocket {
    fn allow_address_sharing_for_multicast(&mut self) {}

    fn set_multicast_interface(&mut self, _interface_index: u32) {}

    fn listen(&mut self, _local_address: &IPEndPoint) -> i32 {
        OK
    }

    fn join_group(&mut self, _group_address: &IPAddress) -> i32 {
        OK
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Ok(self.local.clone())
    }

    fn recv_from(
        &mut self,
        buffer: Rc<dyn IOBuffer>,
        _size: usize,
        callback: Box<dyn FnOnce(i32, IPEndPoint)>,
    ) -> Result<(usize, IPEndPoint), i32> {
        let mut net = self.net.borrow_mut();
        match self.kind {
            SocketKind::ReadFail => {
                // Fails later, as `FailToRecv` does.
                let tasks = net.tasks.clone();
                drop(net);
                tasks.post(move || callback(ERR_FAILED, IPEndPoint::default()));
                Err(ERR_IO_PENDING)
            }
            SocketKind::Pair | SocketKind::SendFail | SocketKind::SendBlock => {
                // `RecvFromInternal` keeps only the last read.
                net.recv = Some((buffer, callback));
                Err(ERR_IO_PENDING)
            }
        }
    }

    fn send_to(
        &mut self,
        data: &[u8],
        _address: &IPEndPoint,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        let mut net = self.net.borrow_mut();
        net.on_send_to(data);
        match self.kind {
            SocketKind::Pair => i32::try_from(data.len()).unwrap_or(i32::MAX),
            SocketKind::SendFail => {
                // `FailToSend`: the callback fails later, and the send is pending.
                let tasks = net.tasks.clone();
                drop(net);
                tasks.post(move || callback(-1));
                ERR_IO_PENDING
            }
            SocketKind::SendBlock => {
                let size = data.len();
                if net.block_send {
                    net.blocked = Some((size, callback));
                    return ERR_IO_PENDING;
                }
                let tasks = net.tasks.clone();
                drop(net);
                tasks.post(move || callback(i32::try_from(size).unwrap_or(i32::MAX)));
                ERR_IO_PENDING
            }
            SocketKind::ReadFail => i32::try_from(data.len()).unwrap_or(i32::MAX),
        }
    }
}

/// `SimulateReceive`: hands the packet to the last read.
fn simulate_receive(net: &Rc<RefCell<Net>>, packet: &[u8]) {
    let recv = net.borrow_mut().recv.take();
    let Some((buffer, callback)) = recv else {
        panic!("SimulateReceive without a pending read");
    };
    let filled = buffer.fill(packet);
    assert!(filled, "the read buffer could not take the packet");
    callback(
        i32::try_from(packet.len()).unwrap_or(i32::MAX),
        IPEndPoint::default(),
    );
}

/// `MockFailingMdnsSocketFactory::ResumeSend`.
fn resume_send(net: &Rc<RefCell<Net>>) {
    let blocked = {
        let mut net = net.borrow_mut();
        assert!(net.block_send);
        net.block_send = false;
        net.blocked.take()
    };
    if let Some((size, callback)) = blocked {
        callback(i32::try_from(size).unwrap_or(i32::MAX));
    }
}

/// `RunUntilNoTasksRemain`.
fn run_until_no_tasks_remain(tasks: &TaskQueue) {
    RunLoop::default().run(tasks);
}

/// The fixture of the `MdnsResponderTest` cases.
struct Fixture {
    tasks: TaskQueue,
    net: Rc<RefCell<Net>>,
    host_manager: Option<MdnsResponderManager>,
    clients: Rc<RefCell<Clients>>,
    last_name_created: Rc<RefCell<String>>,
}

impl Fixture {
    /// The constructor of `MdnsResponderTest`, with the normal factory.
    fn new() -> Self {
        let tasks = TaskQueue::default();
        let net = Rc::new(RefCell::new(Net::new(tasks.clone())));
        let mut fixture = Self {
            tasks,
            net,
            host_manager: None,
            clients: Rc::new(RefCell::new([None, None])),
            last_name_created: Rc::new(RefCell::new(String::new())),
        };
        fixture.reset(&[]);
        fixture
    }

    /// `Reset(use_failing_socket_factory)`: a new manager with the given plans
    /// for its socket creations, and new clients.
    fn reset(&mut self, plans: &[Vec<SocketKind>]) {
        *self.clients.borrow_mut() = [None, None];
        self.host_manager = None;
        {
            let mut net = self.net.borrow_mut();
            net.plans = plans.iter().cloned().collect();
        }
        let manager = MdnsResponderManager::new(
            self.tasks.clone(),
            Box::new(FakeFactory {
                net: Rc::clone(&self.net),
            }),
        );
        manager.set_name_generator_for_testing(Box::new(SimpleNameGenerator {
            next_available_id: 0,
        }));
        manager.set_tick_clock_for_testing(self.tasks.clone());
        self.host_manager = Some(manager);
        self.create_mdns_responders();
    }

    /// `CreateMdnsResponders`: one client per responder.
    fn create_mdns_responders(&mut self) {
        for index in 0..2 {
            let (pending_remote, receiver) = pipe::<dyn MojomMdnsResponder>(&self.tasks);
            let remote = pending_remote.bind();
            let clients = Rc::clone(&self.clients);
            remote.set_disconnect_handler(move || {
                // `OnMojoConnectionError`: the client resets its end.
                let dropped = clients.borrow_mut()[index].take();
                drop(dropped);
            });
            self.clients.borrow_mut()[index] = Some(remote);
            self.manager().create_mdns_responder(receiver);
        }
    }

    fn manager(&self) -> &MdnsResponderManager {
        self.host_manager.as_ref().expect("a manager")
    }

    fn is_bound(&self, client_id: usize) -> bool {
        self.clients.borrow()[client_id]
            .as_ref()
            .is_some_and(|remote| remote.is_connected())
    }

    fn reset_client(&self, client_id: usize) {
        let dropped = self.clients.borrow_mut()[client_id].take();
        drop(dropped);
    }

    /// `CreateNameForAddress`: asks client `client_id` for a name, and returns
    /// the name.
    fn create_name_for_address(&self, client_id: usize, address: &IPAddress) -> String {
        let last = Rc::clone(&self.last_name_created);
        let address = *address;
        self.call_client(client_id, move |remote| {
            remote.create_name_for_address(
                to_mojom(&address),
                Box::new(move |name, _scheduled| *last.borrow_mut() = name),
            );
        });
        self.run_until_no_tasks_remain();
        self.last_name_created.borrow().clone()
    }

    /// `CreateNameForAddress`, whose reply runs `then` at once, as the C++ test
    /// callbacks do. Does not run the tasks.
    fn create_name_for_address_then(
        &self,
        client_id: usize,
        address: &IPAddress,
        then: impl FnOnce(String, bool) + 'static,
    ) {
        let address = *address;
        self.call_client(client_id, move |remote| {
            remote.create_name_for_address(to_mojom(&address), Box::new(then));
        });
    }

    /// `CreateNameForAddress` without the reply.
    fn create_name_for_address_no_reply(&self, client_id: usize, address: &IPAddress) {
        let address = *address;
        self.call_client(client_id, move |remote| {
            remote.create_name_for_address(to_mojom(&address), Box::new(|_, _| {}));
        });
    }

    /// `RemoveNameForAddress` with the expected results, checked when the reply
    /// comes.
    fn remove_name_for_address(
        &self,
        client_id: usize,
        address: &IPAddress,
        expected_removed: bool,
        expected_goodbye_sched: bool,
    ) {
        let address = *address;
        self.call_client(client_id, move |remote| {
            remote.remove_name_for_address(
                to_mojom(&address),
                Box::new(move |removed, goodbye_scheduled| {
                    assert_eq!(expected_removed, removed);
                    assert_eq!(expected_goodbye_sched, goodbye_scheduled);
                }),
            );
        });
    }

    fn remove_name_for_address_and_expect_done(&self, client_id: usize, address: &IPAddress) {
        self.remove_name_for_address(client_id, address, true, true);
    }

    /// `RemoveNameForAddress` without checking the reply.
    fn remove_name_for_address_no_check(&self, client_id: usize, address: &IPAddress) {
        let address = *address;
        self.call_client(client_id, move |remote| {
            remote.remove_name_for_address(to_mojom(&address), Box::new(|_, _| {}));
        });
    }

    fn call_client(&self, client_id: usize, call: impl FnOnce(&dyn MojomMdnsResponder) + 'static) {
        let clients = self.clients.borrow();
        if let Some(remote) = clients[client_id].as_ref() {
            remote.call(move |target| call(target));
        }
    }

    fn run_until_no_tasks_remain(&self) {
        run_until_no_tasks_remain(&self.tasks);
    }

    fn run_for(&self, duration: TimeDelta) {
        self.tasks.fast_forward_by(duration);
    }

    fn simulate_receive(&self, packet: &[u8]) {
        simulate_receive(&self.net, packet);
    }

    fn expect_send(&self, packet: Option<&[u8]>, times: usize) {
        self.net.borrow_mut().expect_send(packet, times);
    }

    fn block_send(&self) {
        self.net.borrow_mut().block_send = true;
    }

    fn resume_send(&self) {
        resume_send(&self.net);
    }

    fn create_calls(&self) -> usize {
        self.net.borrow().create_calls
    }

    /// `host_manager_.reset()`.
    fn destroy_manager(&mut self) {
        let manager = self.host_manager.take();
        drop(manager);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.net.borrow().verify();
        }
    }
}

/// `mojom::IPAddress` of an address, as the `IPAddress` traits write it.
fn to_mojom(address: &IPAddress) -> MojomIPAddress {
    MojomIPAddress {
        address_bytes: address.bytes().span().to_vec(),
    }
}

#[cfg(test)]
mod response_helper_tests {
    use super::*;

    #[test]
    fn single_a_record_answer() {
        #[rustfmt::skip]
        let response_data: Vec<u8> = vec![
            0x00, 0x00,  // mDNS response ID mus be zero.
            0x84, 0x00,  // flags, response with authoritative answer
            0x00, 0x00,  // number of questions
            0x00, 0x01,  // number of answer rr
            0x00, 0x00,  // number of name server rr
            0x00, 0x01,  // number of additional rr
            0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c',
            b'o', b'm',
            0x00,                    // null label
            0x00, 0x01,              // type A Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x78,  // TTL, 120 seconds
            0x00, 0x04,              // rdlength, 32 bits
            0xc0, 0xa8, 0x00, 0x01,  // 192.168.0.1
            // Additional section
            0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c',
            b'o', b'm',
            0x00,                    // null label
            0x00, 0x2f,              // type NSEC Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x78,  // TTL, 120 seconds
            0x00, 0x05,              // rdlength, 5 bytes
            0xc0, 0x2b,              // pointer to the previous "www.example.com"
            0x00, 0x01, 0x40,        // type bit map of type A
        ];
        let actual = resolution(
            default_ttl(),
            &[(
                "www.example.com",
                IPAddress::from_ipv4(0xc0, 0xa8, 0x00, 0x01),
            )],
        );
        assert_eq!(response_data, actual);
    }

    #[test]
    fn single_a_record_goodbye() {
        #[rustfmt::skip]
        let response_data: Vec<u8> = vec![
            0x00, 0x00,  // mDNS response ID mus be zero.
            0x84, 0x00,  // flags, response with authoritative answer
            0x00, 0x00,  // number of questions
            0x00, 0x01,  // number of answer rr
            0x00, 0x00,  // number of name server rr
            0x00, 0x00,  // number of additional rr
            0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a',
            b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm',
            0x00,                    // null label
            0x00, 0x01,              // type A Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x00,  // zero TTL
            0x00, 0x04,              // rdlength, 32 bits
            0xc0, 0xa8, 0x00, 0x01,  // 192.168.0.1
        ];
        let actual = resolution(
            TimeDelta::ZERO,
            &[(
                "www.example.com",
                IPAddress::from_ipv4(0xc0, 0xa8, 0x00, 0x01),
            )],
        );
        assert_eq!(response_data, actual);
    }

    #[test]
    fn single_quad_a_record_answer() {
        #[rustfmt::skip]
        let response_data: Vec<u8> = vec![
            0x00, 0x00,  // mDNS response ID mus be zero.
            0x84, 0x00,  // flags, response with authoritative answer
            0x00, 0x00,  // number of questions
            0x00, 0x01,  // number of answer rr
            0x00, 0x00,  // number of name server rr
            0x00, 0x01,  // number of additional rr
            0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'o', b'r', b'g',
            0x00,                    // null label
            0x00, 0x1c,              // type AAAA Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x78,  // TTL, 120 seconds
            0x00, 0x10,              // rdlength, 128 bits
            0xfd, 0x12, 0x34, 0x56, 0x78, 0x9a, 0x00, 0x01,  // fd12:3456:789a:1::1
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
            0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'o', b'r', b'g',
            0x00,                    // null label
            0x00, 0x2f,              // type NSEC Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x78,  // TTL, 120 seconds
            0x00, 0x08,              // rdlength, 8 bytes
            0xc0, 0x33,              // pointer to the previous "example.org"
            0x00, 0x04, 0x00, 0x00, 0x00,
            0x08,  // type bit map of type AAAA
        ];
        let actual = resolution(
            default_ttl(),
            &[(
                "example.org",
                IPAddress::from_ipv6([
                    0xfd, 0x12, 0x34, 0x56, 0x78, 0x9a, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 1,
                ]),
            )],
        );
        assert_eq!(response_data, actual);
    }

    #[test]
    fn single_nsec_record_answer() {
        #[rustfmt::skip]
        let response_data: Vec<u8> = vec![
            0x00, 0x00,  // mDNS response ID mus be zero.
            0x84, 0x00,  // flags, response with authoritative answer
            0x00, 0x00,  // number of questions
            0x00, 0x01,  // number of answer rr
            0x00, 0x00,  // number of name server rr
            0x00, 0x01,  // number of additional rr
            0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c',
            b'o', b'm',
            0x00,                    // null label
            0x00, 0x2f,              // type NSEC Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x78,  // TTL, 120 seconds
            0x00, 0x05,              // rdlength, 5 bytes
            0xc0, 0x0c,              // pointer to the previous "www.example.com"
            0x00, 0x01, 0x40,        // type bit map of type A
            0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c',
            b'o', b'm',
            0x00,                    // null label
            0x00, 0x01,              // type A Record
            0x80, 0x01,              // class IN, cache-flush bit set
            0x00, 0x00, 0x00, 0x78,  // TTL, 120 seconds
            0x00, 0x04,              // rdlength, 32 bits
            0xc0, 0xa8, 0x00, 0x01,  // 192.168.0.1
        ];
        let actual = negative(&[(
            "www.example.com",
            IPAddress::from_ipv4(0xc0, 0xa8, 0x00, 0x01),
        )]);
        assert_eq!(response_data, actual);
    }
}

#[cfg(test)]
mod responder_tests {
    use super::*;

    #[test]
    fn persistent_name_address_map_for_the_same_client() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        let name2 = fixture.create_name_for_address(0, &addr2);
        assert_ne!(name1, name2);
        assert_eq!(name1, fixture.create_name_for_address(0, &addr1));
    }

    /// A name-to-address map can be removed when reaching zero refcount and can
    /// be updated afterwards.
    #[test]
    fn name_address_map_can_be_removed_by_owning_client() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let prev_name = fixture.create_name_for_address(0, &addr);
        fixture.remove_name_for_address_and_expect_done(0, &addr);
        fixture.run_until_no_tasks_remain();
        assert_ne!(prev_name, fixture.create_name_for_address(0, &addr));
    }

    /// A name-to-address map is not removed with a positive refcount.
    #[test]
    fn name_address_map_can_only_be_removed_when_reaching_zero_refcount() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let prev_name = fixture.create_name_for_address(0, &addr);
        assert_eq!(prev_name, fixture.create_name_for_address(0, &addr));
        fixture.remove_name_for_address(0, &addr, false, false);
        fixture.run_until_no_tasks_remain();
        assert_eq!(prev_name, fixture.create_name_for_address(0, &addr));
    }

    /// Different clients have isolated name spaces of name-to-address maps.
    #[test]
    fn clients_have_isolated_name_space_for_addresses() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let name_client1 = fixture.create_name_for_address(0, &addr);
        let name_client2 = fixture.create_name_for_address(1, &addr);
        assert_ne!(name_client1, name_client2);
        fixture.remove_name_for_address_and_expect_done(1, &addr);
        assert_eq!(name_client1, fixture.create_name_for_address(0, &addr));
    }

    /// An announcement is sent for a new name only.
    #[test]
    fn creating_name_for_address_only_sends_announcement_for_new_name() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let expected_announcement = resolution(default_ttl(), &[("0.local", addr)]);
        // The mock binds sockets to two interfaces.
        fixture.expect_send(
            Some(&expected_announcement),
            2 * K_NUM_ANNOUNCEMENTS_PER_INTERFACE,
        );
        assert_eq!("0.local", fixture.create_name_for_address(0, &addr));
        // No announcement for a name that is already mapped to an address.
        fixture.create_name_for_address(0, &addr);
        fixture.run_until_no_tasks_remain();
    }

    /// Announcements are sent for the separate name spaces of two clients.
    #[test]
    fn creating_names_for_same_address_but_two_clients_sends_distinct_announcements() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let expected_announcement1 = resolution(default_ttl(), &[("0.local", addr)]);
        let expected_announcement2 = resolution(default_ttl(), &[("1.local", addr)]);
        fixture.expect_send(
            Some(&expected_announcement1),
            2 * K_NUM_ANNOUNCEMENTS_PER_INTERFACE,
        );
        fixture.expect_send(
            Some(&expected_announcement2),
            2 * K_NUM_ANNOUNCEMENTS_PER_INTERFACE,
        );
        fixture.create_name_for_address(0, &addr);
        fixture.create_name_for_address(1, &addr);
        fixture.run_until_no_tasks_remain();
    }

    /// The goodbye message with zero TTL is sent only when an existing name is
    /// removed.
    #[test]
    fn removing_name_for_address_only_sends_response_with_zero_ttl_for_existing_name() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let expected_announcement = resolution(default_ttl(), &[("0.local", addr)]);
        let expected_goodbye = resolution(TimeDelta::ZERO, &[("0.local", addr)]);
        fixture.expect_send(
            Some(&expected_announcement),
            2 * K_NUM_ANNOUNCEMENTS_PER_INTERFACE,
        );
        fixture.expect_send(Some(&expected_goodbye), 2);
        fixture.create_name_for_address(0, &addr);
        fixture.remove_name_for_address_and_expect_done(0, &addr);
        // No goodbye for a name that is already removed.
        fixture.remove_name_for_address(0, &addr, false, false);
        fixture.run_until_no_tasks_remain();
    }

    /// The responder answers a query about a name it knows.
    #[test]
    fn send_response_to_query_for_owned_name() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let name = fixture.create_name_for_address(0, &addr);
        let query1 = create_query_a(&name);
        let query2 = create_query_a("unknown_name");
        let expected_response = resolution(default_ttl(), &[(&name, addr)]);
        // Simulate-receive only lets the last created socket receive.
        fixture.expect_send(Some(&expected_response), 1);
        fixture.simulate_receive(&query1);
        fixture.simulate_receive(&query2);
        fixture.run_until_no_tasks_remain();
    }

    /// The responder does not answer a query about a name that is removed.
    #[test]
    fn send_no_response_to_query_for_removed_name() {
        let mut fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let name = fixture.create_name_for_address(0, &addr);
        fixture.remove_name_for_address_and_expect_done(0, &addr);
        fixture.run_until_no_tasks_remain();
        let query = create_query_a(&name);
        fixture.expect_send(None, 0);
        fixture.simulate_receive(&query);
        fixture.run_until_no_tasks_remain();
        fixture.destroy_manager();
    }

    /// A negative response is sent for any query that is not A, AAAA or ANY.
    #[test]
    fn send_negative_response_to_query_for_non_address_record() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let name = fixture.create_name_for_address(0, &addr);
        let non_address_qtypes = [
            dns_protocol::TYPE_CNAME,
            6, // SOA
            dns_protocol::TYPE_PTR,
            dns_protocol::TYPE_TXT,
            dns_protocol::TYPE_SRV,
            dns_protocol::TYPE_OPT,
            dns_protocol::TYPE_NSEC,
        ];
        let expected_negative_response = negative(&[(&name, addr)]);
        for qtype in non_address_qtypes {
            let query = create_query(&name, qtype);
            fixture.expect_send(Some(&expected_negative_response), 1);
            fixture.simulate_receive(&query);
            fixture.run_until_no_tasks_remain();
        }
    }

    /// The manager closes the connection after an invalid IP address is given
    /// to create a name for.
    #[test]
    fn host_closes_mojo_connection_when_creating_name_for_invalid_address() {
        let fixture = Fixture::new();
        let addr = IPAddress::default();
        assert!(!addr.is_valid());
        assert!(fixture.is_bound(0));
        // No packet should be sent out from interfaces.
        fixture.expect_send(None, 0);
        fixture.create_name_for_address(0, &addr);
        assert!(!fixture.is_bound(0));
    }

    /// The manager closes the connection after observing a conflicting name
    /// resolution in the network.
    #[test]
    fn host_closes_mojo_connection_after_observing_address_name_conflict() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        let name2 = fixture.create_name_for_address(0, &addr2);
        let query1 = create_query_a(&name1);
        let query2 = create_query_a(&name2);
        let conflicting_response = resolution(default_ttl(), &[(&name1, addr2)]);
        let expected_goodbye = resolution(TimeDelta::ZERO, &[(&name1, addr1), (&name2, addr2)]);
        assert!(fixture.is_bound(0));
        // Two goodbyes before the connection closes, and no other packet.
        fixture.expect_send(None, 0);
        fixture.expect_send(Some(&expected_goodbye), 2);
        fixture.simulate_receive(&conflicting_response);
        fixture.run_until_no_tasks_remain();
        assert!(!fixture.is_bound(0));
        // The responder no longer answers the following queries.
        fixture.simulate_receive(&query1);
        fixture.simulate_receive(&query2);
        fixture.run_until_no_tasks_remain();
    }

    /// Truncated responses do not parse the stale bytes that are left in the
    /// receive buffer from an earlier packet.
    #[test]
    fn truncated_response_does_not_read_trailing_buffer_bytes() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        assert!(fixture.is_bound(0));
        let conflicting_response = resolution(default_ttl(), &[(&name1, addr2)]);
        let mut parser = DnsRecordParser::new(&conflicting_response, HEADER_SIZE, 1);
        let mut answer_record = DnsResourceRecord::default();
        assert!(parser.read_record(&mut answer_record));
        let answer_end_offset = parser.offset();
        assert!(answer_end_offset > HEADER_SIZE);

        let prime_stale_buffer = |packet: &[u8]| {
            let mut stale_packet = packet.to_vec();
            // Clears the response bit of the flags.
            stale_packet[2] &= !0x80;
            fixture.simulate_receive(&stale_packet);
            fixture.run_until_no_tasks_remain();
            assert!(fixture.is_bound(0));
        };

        fixture.expect_send(None, 0);
        prime_stale_buffer(&conflicting_response);
        fixture.simulate_receive(&conflicting_response[..HEADER_SIZE - 1]);
        fixture.run_until_no_tasks_remain();
        assert!(fixture.is_bound(0));

        prime_stale_buffer(&conflicting_response);
        fixture.simulate_receive(&conflicting_response[..HEADER_SIZE]);
        fixture.run_until_no_tasks_remain();
        assert!(fixture.is_bound(0));

        let mut large_ancount_header = conflicting_response[..HEADER_SIZE].to_vec();
        large_ancount_header[6] = 0xff;
        large_ancount_header[7] = 0xff;
        prime_stale_buffer(&conflicting_response);
        fixture.simulate_receive(&large_ancount_header);
        fixture.run_until_no_tasks_remain();
        assert!(fixture.is_bound(0));

        prime_stale_buffer(&conflicting_response);
        fixture.simulate_receive(&conflicting_response[..answer_end_offset - 1]);
        fixture.run_until_no_tasks_remain();
        assert!(fixture.is_bound(0));

        let non_conflicting_response = resolution(default_ttl(), &[(&name1, addr1)]);
        let name_pointer = create_name_pointer(HEADER_SIZE as u16);
        const K_RECORD_TAIL_SIZE: usize = 10 + 4;
        assert!(answer_end_offset > HEADER_SIZE + K_RECORD_TAIL_SIZE);
        let mut two_answer_response = non_conflicting_response[..answer_end_offset].to_vec();
        two_answer_response.extend_from_slice(&name_pointer);
        two_answer_response.extend_from_slice(
            &conflicting_response[answer_end_offset - K_RECORD_TAIL_SIZE..answer_end_offset],
        );
        two_answer_response[7] = 2; // answer count = 2
        two_answer_response[11] = 0; // additional count = 0
        prime_stale_buffer(&two_answer_response);
        fixture.simulate_receive(&two_answer_response[..answer_end_offset + 1]);
        fixture.run_until_no_tasks_remain();
        assert!(fixture.is_bound(0));

        let query1 = create_query_a(&name1);
        let expected_response1 = resolution(default_ttl(), &[(&name1, addr1)]);
        fixture.expect_send(Some(&expected_response1), 1);
        fixture.simulate_receive(&query1);
        fixture.run_until_no_tasks_remain();

        let expected_goodbye = resolution(TimeDelta::ZERO, &[(&name1, addr1)]);
        fixture.expect_send(Some(&expected_goodbye), 2);
        fixture.simulate_receive(&two_answer_response);
        fixture.run_until_no_tasks_remain();
        assert!(!fixture.is_bound(0));
    }

    #[test]
    fn responder_host_does_clean_up_after_mojo_connection_error() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        let name2 = fixture.create_name_for_address(0, &addr2);
        let expected_goodbye = resolution(TimeDelta::ZERO, &[(&name1, addr1), (&name2, addr2)]);
        fixture.expect_send(Some(&expected_goodbye), 2);
        fixture.reset_client(0);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn closes_binding_when_no_socket_handler_started() {
        // The first two creations start no socket, and the third one starts two.
        let mut fixture = Fixture::new();
        fixture.destroy_manager();
        fixture.reset(&[vec![], vec![], vec![SocketKind::Pair]]);
        fixture.run_until_no_tasks_remain();
        assert!(!fixture.is_bound(0));
        assert!(!fixture.is_bound(1));
        let throttle_fudge = TimeDelta::from_millis(2);
        fixture.run_for(MANAGER_START_THROTTLE_DELAY - throttle_fudge);
        fixture.create_mdns_responders();
        fixture.run_until_no_tasks_remain();
        assert!(!fixture.is_bound(0));
        assert!(!fixture.is_bound(1));
        fixture.run_for(TimeDelta::from_millis(4));
        fixture.create_mdns_responders();
        fixture.run_until_no_tasks_remain();
        assert!(!fixture.is_bound(0));
        assert!(!fixture.is_bound(1));
        fixture.run_for(MANAGER_START_THROTTLE_DELAY - throttle_fudge);
        fixture.create_mdns_responders();
        fixture.run_until_no_tasks_remain();
        assert!(!fixture.is_bound(0));
        assert!(!fixture.is_bound(1));
        fixture.run_for(TimeDelta::from_millis(4));
        fixture.create_mdns_responders();
        fixture.run_until_no_tasks_remain();
        assert!(fixture.is_bound(0));
        assert!(fixture.is_bound(1));
        fixture.run_for(MANAGER_START_THROTTLE_DELAY + throttle_fudge);
        let (pending_remote, receiver) = pipe::<dyn MojomMdnsResponder>(&fixture.tasks);
        let responder = pending_remote.bind();
        fixture.manager().create_mdns_responder(receiver);
        fixture.run_until_no_tasks_remain();
        assert!(responder.is_connected());
    }

    #[test]
    fn announcement_retried_after_send_failure() {
        let mut fixture = Fixture::new();
        fixture.destroy_manager();
        fixture.reset(&[vec![SocketKind::SendFail]]);
        let [addr, _] = public_addrs();
        let expected_announcement = resolution(default_ttl(), &[("0.local", addr)]);
        fixture.expect_send(
            Some(&expected_announcement),
            K_NUM_ANNOUNCEMENTS_PER_INTERFACE + K_NUM_MAX_RETRIES_PER_RESPONSE,
        );
        fixture.create_name_for_address(0, &addr);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn announcements_are_rate_limited_per_response() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let expected_announcement1 = resolution(default_ttl(), &[("0.local", addr1)]);
        let expected_announcement2 = resolution(default_ttl(), &[("1.local", addr2)]);
        fixture.expect_send(Some(&expected_announcement1), 2);
        fixture.create_name_for_address_no_reply(0, &addr1);
        fixture.create_name_for_address_no_reply(0, &addr2);
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_announcement1), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_announcement2), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_announcement2), 2);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn goodbyes_are_rate_limited_per_response() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        let name2 = fixture.create_name_for_address(0, &addr2);
        let expected_goodbye1 = resolution(TimeDelta::ZERO, &[(&name1, addr1)]);
        let expected_goodbye2 = resolution(TimeDelta::ZERO, &[(&name2, addr2)]);
        fixture.expect_send(Some(&expected_goodbye1), 2);
        fixture.remove_name_for_address_and_expect_done(0, &addr1);
        fixture.remove_name_for_address_and_expect_done(0, &addr2);
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_goodbye2), 2);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn announcements_and_goodbyes_are_rate_limited_per_response() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let expected_announcement1 = resolution(default_ttl(), &[("0.local", addr1)]);
        let expected_announcement2 = resolution(default_ttl(), &[("1.local", addr2)]);
        let expected_goodbye1 = resolution(TimeDelta::ZERO, &[("0.local", addr1)]);
        let expected_goodbye2 = resolution(TimeDelta::ZERO, &[("1.local", addr2)]);
        fixture.expect_send(Some(&expected_announcement1), 2);
        fixture.create_name_for_address_no_reply(0, &addr1);
        fixture.remove_name_for_address_and_expect_done(0, &addr1);
        fixture.create_name_for_address_no_reply(0, &addr2);
        fixture.remove_name_for_address_and_expect_done(0, &addr2);
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_announcement1), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_goodbye1), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_announcement2), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_announcement2), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_goodbye2), 2);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn resolution_responses_are_rate_limited_per_record() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        let name2 = fixture.create_name_for_address(0, &addr2);
        let query1 = create_query_a(&name1);
        let query2 = create_query_a(&name2);
        let expected_response1 = resolution(default_ttl(), &[(&name1, addr1)]);
        let expected_response2 = resolution(default_ttl(), &[(&name2, addr2)]);
        fixture.expect_send(Some(&expected_response1), 1);
        fixture.expect_send(Some(&expected_response2), 1);
        fixture.simulate_receive(&query1);
        fixture.simulate_receive(&query2);
        fixture.simulate_receive(&query1);
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_response1), 1);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn negative_responses_are_rate_limited_per_record() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs();
        let name1 = fixture.create_name_for_address(0, &addr1);
        let name2 = fixture.create_name_for_address(0, &addr2);
        let query1 = create_query(&name1, dns_protocol::TYPE_AAAA);
        let query2 = create_query(&name2, dns_protocol::TYPE_AAAA);
        let expected_response1 = negative(&[(&name1, addr1)]);
        let expected_response2 = negative(&[(&name2, addr2)]);
        fixture.expect_send(Some(&expected_response1), 1);
        fixture.expect_send(Some(&expected_response2), 1);
        fixture.simulate_receive(&query1);
        fixture.simulate_receive(&query2);
        fixture.simulate_receive(&query1);
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_response1), 1);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn resolution_and_negative_responses_are_rate_limited_per_record() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let name = fixture.create_name_for_address(0, &addr);
        let query_a = create_query(&name, dns_protocol::TYPE_A);
        let query_aaaa = create_query(&name, dns_protocol::TYPE_AAAA);
        let expected_resolution = resolution(default_ttl(), &[(&name, addr)]);
        let expected_negative_resp = negative(&[(&name, addr)]);
        fixture.expect_send(Some(&expected_resolution), 1);
        fixture.simulate_receive(&query_a);
        fixture.simulate_receive(&query_aaaa);
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_negative_resp), 1);
        fixture.run_until_no_tasks_remain();
    }

    /// Responses to probes are not rate limited.
    #[test]
    fn responses_to_probes_are_not_rate_limited() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        let name = fixture.create_name_for_address(0, &addr);
        let query = create_query(&name, dns_protocol::TYPE_ANY);
        let expected_response = resolution(default_ttl(), &[(&name, addr)]);
        fixture.expect_send(Some(&expected_response), 2);
        fixture.simulate_receive(&query);
        fixture.simulate_receive(&query);
        fixture.run_for(TimeDelta::from_millis(500));
    }

    #[test]
    fn rate_limit_schemes_do_not_interfere() {
        let fixture = Fixture::new();
        let [addr1, addr2] = public_addrs_ipv6();
        let name1 = "0.local";
        let name2 = "1.local";
        let query1_a = create_query(name1, dns_protocol::TYPE_A);
        let query1_aaaa = create_query(name1, dns_protocol::TYPE_AAAA);
        let query1_any = create_query(name1, dns_protocol::TYPE_ANY);
        let query2_a = create_query(name2, dns_protocol::TYPE_A);
        let query2_aaaa = create_query(name2, dns_protocol::TYPE_AAAA);
        let query2_any = create_query(name2, dns_protocol::TYPE_ANY);
        let expected_resolution1 = resolution(default_ttl(), &[(name1, addr1)]);
        let expected_resolution2 = resolution(default_ttl(), &[(name2, addr2)]);
        let expected_negative_resp1 = negative(&[(name1, addr1)]);
        let expected_negative_resp2 = negative(&[(name2, addr2)]);
        fixture.expect_send(Some(&expected_resolution1), 3);
        fixture.expect_send(Some(&expected_negative_resp1), 1);
        fixture.expect_send(Some(&expected_resolution2), 1);
        fixture.expect_send(Some(&expected_negative_resp2), 1);
        // The three queries of each name are received in the reply to its name.
        let net = Rc::clone(&fixture.net);
        fixture.create_name_for_address_then(0, &addr1, move |_name, _scheduled| {
            simulate_receive(&net, &query1_a);
            simulate_receive(&net, &query1_aaaa);
            simulate_receive(&net, &query1_any);
        });
        let net = Rc::clone(&fixture.net);
        fixture.create_name_for_address_then(0, &addr2, move |_name, _scheduled| {
            simulate_receive(&net, &query2_a);
            simulate_receive(&net, &query2_aaaa);
            simulate_receive(&net, &query2_any);
        });
        fixture.run_for(TimeDelta::from_millis(900));
        fixture.expect_send(Some(&expected_resolution1), 3);
        fixture.expect_send(Some(&expected_resolution2), 1);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_resolution2), 2);
        fixture.run_for(TimeDelta::from_secs(1));
        fixture.expect_send(Some(&expected_resolution2), 2);
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn long_delayed_announcement_is_not_scheduled() {
        let fixture = Fixture::new();
        let [addr, _] = public_addrs();
        for _ in 0..5 {
            fixture.create_name_for_address_no_reply(0, &addr);
            fixture.remove_name_for_address_no_check(0, &addr);
        }
        fixture.create_name_for_address_then(0, &addr, |_name, announcement_scheduled| {
            assert!(!announcement_scheduled);
        });
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn scheduled_sends_are_cancelled_after_manager_destroyed() {
        let mut fixture = Fixture::new();
        let [addr, _] = public_addrs();
        fixture.expect_send(None, 0);
        fixture.create_name_for_address_no_reply(0, &addr);
        fixture.remove_name_for_address_no_check(0, &addr);
        fixture.destroy_manager();
        fixture.run_until_no_tasks_remain();
    }

    #[test]
    fn manager_can_restart_after_all_socket_handlers_fail_to_read() {
        let mut fixture = Fixture::new();
        fixture.destroy_manager();
        let before = fixture.create_calls();
        fixture.reset(&[vec![SocketKind::ReadFail], vec![]]);
        fixture.run_until_no_tasks_remain();
        // The first creation of the reset and the one after the read failures.
        assert_eq!(2, fixture.create_calls() - before);
    }

    #[test]
    fn incomplete_send_blocks_following_sends() {
        let mut fixture = Fixture::new();
        fixture.destroy_manager();
        fixture.reset(&[vec![SocketKind::SendBlock]]);
        let [addr1, addr2] = public_addrs();
        let expected_announcement1 = resolution(default_ttl(), &[("0.local", addr1)]);
        let expected_announcement2 = resolution(default_ttl(), &[("1.local", addr2)]);
        fixture.expect_send(Some(&expected_announcement1), 1);
        fixture.block_send();
        fixture.create_name_for_address(0, &addr1);
        fixture.run_until_no_tasks_remain();
        fixture.create_name_for_address(0, &addr2);
        fixture.expect_send(Some(&expected_announcement2), 0);
        fixture.run_until_no_tasks_remain();
        fixture.expect_send(
            Some(&expected_announcement1),
            K_NUM_ANNOUNCEMENTS_PER_INTERFACE - 1,
        );
        fixture.expect_send(
            Some(&expected_announcement2),
            K_NUM_ANNOUNCEMENTS_PER_INTERFACE,
        );
        fixture.resume_send();
        fixture.run_until_no_tasks_remain();
    }
}
