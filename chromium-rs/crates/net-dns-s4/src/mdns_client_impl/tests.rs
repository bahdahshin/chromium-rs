// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `mdns_client_impl.rs`, ported from `mdns_client_unittest.cc`.
//!
//! gMock expectations become recorded calls, which each test compares with
//! the calls it expects. The mocked socket factory and sockets share one
//! network state, as `MockMDnsSocketFactory` does, and time comes from a
//! [`TaskQueue`] or from [`ScriptedClock`].

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, ERR_SOCKET_NOT_CONNECTED, OK};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_dns_14::dns_protocol::{TYPE_A, TYPE_PTR};
use net_dns_14::record_parsed::RecordParsed;
use net_dns_s3::dns_response::DnsResponse;

use crate::mdns_client::{
    transaction_flags, DatagramServerSocket, ListenerUpdateType, MDnsClient, MDnsListener,
    MDnsListenerDelegate, MDnsSocketFactory, MDnsTransaction, ResultCallback, TransactionResult,
};
use crate::mdns_client_impl::{
    MDnsClientImpl, MDnsConnection, MDnsConnectionDelegate, MDnsTransactionImpl, OneShotTimer,
};
use crate::record_conversion::{ARecordRdata, PtrRdata};

/// The record fields that the tests compare. `ttl` is not part of equality,
/// so tests that do not care about TTLs can build expected values directly.
#[derive(Clone, Debug)]
struct Copied {
    name: String,
    ttl: u32,
    ptrdomain: Option<String>,
    address: Option<String>,
}

impl PartialEq for Copied {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.ptrdomain == other.ptrdomain
            && self.address == other.address
    }
}

impl Copied {
    fn ptr(name: &str, ptrdomain: &str) -> Self {
        Self {
            name: name.to_owned(),
            ttl: 0,
            ptrdomain: Some(ptrdomain.to_owned()),
            address: None,
        }
    }

    fn a(name: &str, address: &str) -> Self {
        Self {
            name: name.to_owned(),
            ttl: 0,
            ptrdomain: None,
            address: Some(address.to_owned()),
        }
    }
}

fn copy_record(record: &RecordParsed) -> Copied {
    Copied {
        name: record.name().to_owned(),
        ttl: record.ttl(),
        ptrdomain: record
            .rdata::<PtrRdata>()
            .map(|rdata| rdata.ptrdomain().to_owned()),
        address: record
            .rdata::<ARecordRdata>()
            .map(|rdata| rdata.inner().address().to_string()),
    }
}

/// `MDnsTransaction::Result` calls, with the record copied out.
type Results = Rc<RefCell<Vec<(TransactionResult, Option<Copied>)>>>;

/// A transaction callback that records its calls, and the callback itself.
fn result_callback() -> (ResultCallback, Results) {
    let results: Results = Rc::default();
    let sink = Rc::clone(&results);
    let callback: ResultCallback = Rc::new(move |result, record| {
        sink.borrow_mut().push((result, record.map(copy_record)));
    });
    (callback, results)
}

/// `MDnsListener::Delegate` calls, in order.
#[derive(Clone, Debug, PartialEq)]
enum Event {
    Update(ListenerUpdateType, Copied),
    Nsec(String, u32),
    Purged,
}

type Events = Rc<RefCell<Vec<Event>>>;

struct Recorder {
    events: Events,
}

impl MDnsListenerDelegate for Recorder {
    fn on_record_update(&mut self, update: ListenerUpdateType, record: &RecordParsed) {
        self.events
            .borrow_mut()
            .push(Event::Update(update, copy_record(record)));
    }

    fn on_nsec_record(&mut self, name: &str, rtype: u32) {
        self.events
            .borrow_mut()
            .push(Event::Nsec(name.to_owned(), rtype));
    }

    fn on_cache_purged(&mut self) {
        self.events.borrow_mut().push(Event::Purged);
    }
}

fn listener_delegate() -> (Rc<RefCell<dyn MDnsListenerDelegate>>, Events) {
    let events: Events = Rc::default();
    let delegate: Rc<RefCell<dyn MDnsListenerDelegate>> = Rc::new(RefCell::new(Recorder {
        events: Rc::clone(&events),
    }));
    (delegate, events)
}

/// The update types of `events`, without the NSEC and purge calls.
fn update_kinds(events: &Events) -> Vec<ListenerUpdateType> {
    events
        .borrow()
        .iter()
        .filter_map(|event| match event {
            Event::Update(update, _) => Some(*update),
            _ => None,
        })
        .collect()
}

/// True if the last update of `events` added the record, rather than removing it.
fn is_present(events: &Events) -> bool {
    events
        .borrow()
        .iter()
        .rev()
        .find_map(|event| match event {
            Event::Update(ListenerUpdateType::RecordRemoved, _) => Some(false),
            Event::Update(_, _) => Some(true),
            _ => None,
        })
        .unwrap_or(false)
}

/// A clock whose time the test sets. Scripted values are returned first.
#[derive(Default)]
struct ScriptedClock {
    now: Cell<Time>,
    script: RefCell<VecDeque<Time>>,
    /// The number of calls to `now`.
    calls: Cell<usize>,
}

impl Clock for ScriptedClock {
    fn now(&self) -> Time {
        self.calls.set(self.calls.get() + 1);
        let scripted = self.script.borrow_mut().pop_front();
        scripted.unwrap_or_else(|| self.now.get())
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

/// A timer that keeps its task until the test fires it, as `MockOneShotTimer`
/// does. Each start is recorded with its delay.
#[derive(Default)]
struct MockTimer {
    task: Option<Box<dyn FnOnce()>>,
    delays: Vec<TimeDelta>,
}

impl MockTimer {
    /// Runs the pending task, if any. The timer is not borrowed while it runs,
    /// because the task stops and starts this timer.
    fn fire(timer: &Rc<RefCell<MockTimer>>) {
        let task = timer.borrow_mut().task.take();
        if let Some(task) = task {
            task();
        }
    }
}

impl OneShotTimer for MockTimer {
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.delays.push(delay);
        self.task = Some(task);
    }

    fn stop(&mut self) {
        self.task = None;
    }

    fn is_running(&self) -> bool {
        self.task.is_some()
    }
}

fn endpoint(family: AddressFamily, port: u16) -> IPEndPoint {
    let address = match family {
        AddressFamily::Ipv6 => IPAddress::new(&[0; 16]),
        _ => IPAddress::new(&[0; 4]),
    };
    IPEndPoint::new(address, port, None)
}

/// A read that is waiting for a packet.
struct PendingRead {
    buffer: Rc<dyn IOBuffer>,
    callback: Box<dyn FnOnce(i32, IPEndPoint)>,
}

/// What a mocked socket does for its next read.
enum RecvStep {
    /// Completes now with this packet.
    Sync(Vec<u8>),
    /// Completes later, from a posted task, with this packet.
    Async(Vec<u8>),
    /// Waits for the test to deliver a packet.
    Pending,
}

/// The state that the mocked sockets of one factory share.
#[derive(Default)]
struct NetState {
    /// Each send: the packet and the destination.
    sent: Vec<(Vec<u8>, String)>,
    /// The last pending read. A new read replaces it, as in C++.
    pending_read: Option<PendingRead>,
    /// The callback of the last send that returned `ERR_IO_PENDING`.
    pending_send: Option<Box<dyn FnOnce(i32)>>,
    /// Scripted results of the next reads.
    recv_steps: VecDeque<RecvStep>,
    /// Scripted results of the next sends. Empty means the length is sent.
    send_results: VecDeque<i32>,
    /// True if every read fails with `ERR_FAILED`.
    fail_all_reads: bool,
}

#[derive(Clone, Default)]
struct MockNet(Rc<RefCell<NetState>>);

impl MockNet {
    /// Delivers `packet` to the pending read, as `SimulateReceive` does.
    fn simulate_receive(&self, packet: &[u8]) {
        let read = self.0.borrow_mut().pending_read.take();
        let read = read.expect("a read is pending");
        assert!(read.buffer.fill(packet));
        let size = i32::try_from(packet.len()).expect("the packet fits in an i32");
        (read.callback)(size, endpoint(AddressFamily::Ipv4, 5353));
    }

    fn sent(&self) -> Vec<(Vec<u8>, String)> {
        self.0.borrow().sent.clone()
    }

    /// The number of sends of `packet`, to any destination.
    fn sent_count(&self, packet: &[u8]) -> usize {
        self.0
            .borrow()
            .sent
            .iter()
            .filter(|(data, _)| data == packet)
            .count()
    }

    fn sent_to(&self, destination: &str) -> Vec<Vec<u8>> {
        self.0
            .borrow()
            .sent
            .iter()
            .filter(|(_, to)| to == destination)
            .map(|(data, _)| data.clone())
            .collect()
    }

    fn take_pending_read(&self) -> PendingRead {
        self.0
            .borrow_mut()
            .pending_read
            .take()
            .expect("a read is pending")
    }

    fn take_pending_send(&self) -> Box<dyn FnOnce(i32)> {
        self.0
            .borrow_mut()
            .pending_send
            .take()
            .expect("a send is pending")
    }

    fn push_recv(&self, step: RecvStep) {
        self.0.borrow_mut().recv_steps.push_back(step);
    }

    fn push_send_result(&self, rv: i32) {
        self.0.borrow_mut().send_results.push_back(rv);
    }
}

/// A datagram socket that the test drives through [`MockNet`].
struct MockSocket {
    family: AddressFamily,
    net: MockNet,
    tasks: TaskQueue,
}

impl MockSocket {
    fn new(family: AddressFamily, net: MockNet, tasks: TaskQueue) -> Self {
        Self { family, net, tasks }
    }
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
        let step = {
            let mut net = self.net.0.borrow_mut();
            if net.fail_all_reads {
                return Err(ERR_FAILED);
            }
            net.recv_steps.pop_front()
        };
        let address = endpoint(self.family, 5353);
        match step.unwrap_or(RecvStep::Pending) {
            RecvStep::Sync(packet) => {
                assert!(buffer.fill(&packet));
                Ok((packet.len(), address))
            }
            RecvStep::Async(packet) => {
                self.tasks.post(move || {
                    assert!(buffer.fill(&packet));
                    let size = i32::try_from(packet.len()).unwrap_or(i32::MAX);
                    callback(size, address);
                });
                Err(ERR_IO_PENDING)
            }
            RecvStep::Pending => {
                self.net.0.borrow_mut().pending_read = Some(PendingRead { buffer, callback });
                Err(ERR_IO_PENDING)
            }
        }
    }

    fn send_to(
        &mut self,
        data: &[u8],
        address: &IPEndPoint,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        let mut net = self.net.0.borrow_mut();
        net.sent.push((data.to_vec(), address.to_string()));
        let rv = net
            .send_results
            .pop_front()
            .unwrap_or_else(|| i32::try_from(data.len()).unwrap_or(i32::MAX));
        if rv == ERR_IO_PENDING {
            net.pending_send = Some(callback);
        }
        rv
    }
}

/// `MockMDnsSocketFactory`: an IPv4 and an IPv6 socket that share one network.
struct MockFactory {
    net: MockNet,
    tasks: TaskQueue,
}

impl MDnsSocketFactory for MockFactory {
    fn create_sockets(&mut self, sockets: &mut Vec<Box<dyn DatagramServerSocket>>) {
        for family in [AddressFamily::Ipv4, AddressFamily::Ipv6] {
            sockets.push(Box::new(MockSocket::new(
                family,
                self.net.clone(),
                self.tasks.clone(),
            )));
        }
    }
}

/// Hands out the sockets that the test made.
struct ListFactory(Vec<Box<dyn DatagramServerSocket>>);

impl MDnsSocketFactory for ListFactory {
    fn create_sockets(&mut self, sockets: &mut Vec<Box<dyn DatagramServerSocket>>) {
        sockets.append(&mut self.0);
    }
}

/// A client on a mock network, with its own task queue for time.
struct Fixture {
    tasks: TaskQueue,
    client: MDnsClientImpl,
    net: MockNet,
}

impl Fixture {
    /// A client that is listening on the mock network.
    fn new() -> Self {
        let tasks = TaskQueue::default();
        let client = MDnsClientImpl::new(tasks.clone());
        let mut fixture = Self {
            tasks,
            client,
            net: MockNet::default(),
        };
        let mut factory = MockFactory {
            net: fixture.net.clone(),
            tasks: fixture.tasks.clone(),
        };
        assert_eq!(fixture.client.start_listening(&mut factory), OK);
        fixture
    }

    /// A client that is listening, with the given clock and cleanup timer.
    fn with_clock(clock: Rc<dyn Clock>, timer: Rc<RefCell<dyn OneShotTimer>>) -> Self {
        let tasks = TaskQueue::default();
        let client = MDnsClientImpl::with_clock_and_timer(clock, timer, tasks.clone());
        let mut fixture = Self {
            tasks,
            client,
            net: MockNet::default(),
        };
        let mut factory = MockFactory {
            net: fixture.net.clone(),
            tasks: fixture.tasks.clone(),
        };
        assert_eq!(fixture.client.start_listening(&mut factory), OK);
        fixture
    }

    fn listener(
        &mut self,
        rrtype: u16,
        name: &str,
        delegate: Rc<RefCell<dyn MDnsListenerDelegate>>,
    ) -> Box<dyn MDnsListener> {
        self.client.create_listener(rrtype, name, delegate)
    }

    fn transaction(
        &mut self,
        rrtype: u16,
        name: &str,
        flags: i32,
        callback: ResultCallback,
    ) -> Box<dyn MDnsTransaction> {
        self.client
            .create_transaction(rrtype, name, flags, callback)
    }

    fn simulate(&self, packet: &[u8]) {
        self.net.simulate_receive(packet);
    }

    /// Runs the tasks for `period`, as `RunFor` does.
    fn run_for(&self, period: TimeDelta) {
        self.tasks.fast_forward_by(period);
    }
}

fn packet_buffer(packet: &[u8]) -> FillOnceIOBuffer {
    let buffer = FillOnceIOBuffer::new(packet.len());
    assert!(buffer.fill(packet));
    buffer
}

// Packets from mdns_client_unittest.cc, generated from the C++ arrays.
const K_SAMPLE_PACKET1: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o',
    0xc0, 0x0c, 0x08, b'_', b'p', b'r', b'i', b'n', b't', b'e', b'r', 0xc0, 0x14, 0x00, 0x0c, 0x00,
    0x01, 0x00, 0x01, 0x24, 0x75, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x32,
];

const K_SAMPLE_PACKET1_WITH_CAPITALIZATION: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b'T', b'C', b'P', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o',
    0xc0, 0x0c, 0x08, b'_', b'P', b'r', b'i', b'n', b't', b'e', b'R', 0xc0, 0x14, 0x00, 0x0c, 0x00,
    0x01, 0x00, 0x01, 0x24, 0x75, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x32,
];

const K_CORRUPTED_PACKET_BAD_QUESTION: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x99, b'h', b'e', b'l',
    b'l', b'o', 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r', b'i', b'v', b'e', b't', 0x04,
    b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x0c, 0x00, 0x01, 0x00,
    0x01, 0x24, 0x74, 0x00, 0x99, 0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x0c, 0x08, b'_', b'p',
    b'r',
];

const K_CORRUPTED_PACKET_UNSALVAGABLE: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x99, 0x05, b'h', b'e', b'l', b'l', b'o',
    0xc0, 0x0c, 0x08, b'_', b'p', b'r',
];

const K_CORRUPTED_PACKET_DOUBLE_RECORD: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x06, b'p', b'r', b'i',
    b'v', b'e', b't', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x01,
    0x24, 0x74, 0x00, 0x04, 0x05, 0x03, 0xc0, 0x0c, 0x06, b'p', b'r', b'i', b'v', b'e', b't', 0x05,
    b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x04,
    0x02, 0x03, 0x04, 0x05,
];

const K_CORRUPTED_PACKET_SALVAGABLE: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x08, 0x99, b'h', b'e', b'l', b'l', b'o',
    0xc0, 0x0c, 0x08, b'_', b'p', b'r', b'i', b'n', b't', b'e', b'r', 0xc0, 0x14, 0x00, 0x0c, 0x00,
    0x01, 0x00, 0x01, 0x24, 0x75, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x32,
];

const K_SAMPLE_PACKET2: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x08, 0x05, b'z', b'z', b'z', b'z', b'z',
    0xc0, 0x0c, 0x08, b'_', b'p', b'r', b'i', b'n', b't', b'e', b'r', 0xc0, 0x14, 0x00, 0x0c, 0x00,
    0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x08, 0x05, b'z', b'z', b'z', b'z', b'z', 0xc0, 0x32,
];

const K_SAMPLE_PACKET3: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o',
    0xc0, 0x0c, 0x08, b'_', b'p', b'r', b'i', b'n', b't', b'e', b'r', 0xc0, 0x14, 0x00, 0x0c, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x03, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o', 0xc0, 0x32,
];

const K_QUERY_PACKET_PRIVET: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01,
];

const K_QUERY_PACKET_PRIVET_WITH_CAPITALIZATION: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'P', b'R',
    b'I', b'V', b'E', b'T', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01,
];

const K_QUERY_PACKET_PRIVET_A: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x01, 0x00, 0x01,
];

const K_SAMPLE_PACKET_ADDITIONAL_ONLY: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x08, 0x05, b'h', b'e', b'l', b'l', b'o',
    0xc0, 0x0c,
];

const K_SAMPLE_PACKET_NSEC: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x2f, 0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x06, 0xc0, 0x0c, 0x00, 0x02, 0x00, 0x08,
];

const K_SAMPLE_PACKET_A_PRIVET: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x05, 0x00, 0x04, 0xc0, 0x0c, 0x00, 0x02,
];

const K_SAMPLE_PACKET_GOODBYE: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x0c, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x05, b'z', b'z', b'z', b'z', b'z',
    0xc0, 0x0c,
];

/// `kSamplePacketAPrivetMaxTTL`: the A record of `K_SAMPLE_PACKET_A_PRIVET`
/// with a TTL of 0xFFFFFFFF seconds.
const K_SAMPLE_PACKET_A_PRIVET_MAX_TTL: &[u8] = &[
    0x00, 0x00, 0x81, 0x80, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x07, b'_', b'p', b'r',
    b'i', b'v', b'e', b't', 0x04, b'_', b't', b'c', b'p', 0x05, b'l', b'o', b'c', b'a', b'l', 0x00,
    0x00, 0x01, 0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0x00, 0x04, 0xc0, 0x0c, 0x00, 0x02,
];

/// Expected transaction flags for a network query with a cache lookup.
const NETWORK_CACHE: i32 = transaction_flags::QUERY_NETWORK | transaction_flags::QUERY_CACHE;
const NETWORK_CACHE_SINGLE: i32 = NETWORK_CACHE | transaction_flags::SINGLE_RESULT;
const CACHE_SINGLE: i32 = transaction_flags::QUERY_CACHE | transaction_flags::SINGLE_RESULT;

const PRIVET: &str = "_privet._tcp.local";
const PRINTER: &str = "_printer._tcp.local";
const HELLO_PRIVET: &str = "hello._privet._tcp.local";
const HELLO_PRINTER: &str = "hello._printer._tcp.local";

#[test]
fn passive_listeners() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let (delegate_printer, events_printer) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    let mut listener_printer = f.listener(TYPE_PTR, PRINTER, delegate_printer);
    assert!(listener_privet.start());
    assert!(listener_printer.start());

    f.simulate(K_SAMPLE_PACKET1);
    f.simulate(K_SAMPLE_PACKET1);
    assert_eq!(
        *events_privet.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRIVET, HELLO_PRIVET)
        )]
    );
    assert_eq!(
        *events_printer.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRINTER, HELLO_PRINTER)
        )]
    );
}

#[test]
fn passive_listeners_with_capitalization() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let (delegate_printer, events_printer) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, "_privet._tcp.LOCAL", delegate_privet);
    let mut listener_printer = f.listener(TYPE_PTR, "_prinTER._Tcp.Local", delegate_printer);
    assert!(listener_privet.start());
    assert!(listener_printer.start());

    f.simulate(K_SAMPLE_PACKET1_WITH_CAPITALIZATION);
    f.simulate(K_SAMPLE_PACKET1_WITH_CAPITALIZATION);
    assert_eq!(
        *events_privet.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr("_privet._TCP.local", "hello._privet._TCP.local")
        )]
    );
    assert_eq!(
        *events_printer.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr("_PrinteR._TCP.local", "hello._PrinteR._TCP.local")
        )]
    );
}

#[test]
fn passive_listeners_cache_cleanup() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET1);
    // The cleanup runs after the record's TTL, so wait one second more than that.
    let ttl = match events_privet.borrow().first() {
        Some(Event::Update(_, copied)) => copied.ttl,
        other => panic!("expected the record to be added, got {other:?}"),
    };
    f.run_for(TimeDelta::from_secs(i64::from(ttl) + 1));
    assert_eq!(
        *events_privet.borrow(),
        vec![
            Event::Update(
                ListenerUpdateType::RecordAdded,
                Copied::ptr(PRIVET, HELLO_PRIVET)
            ),
            Event::Update(
                ListenerUpdateType::RecordRemoved,
                Copied::ptr(PRIVET, HELLO_PRIVET)
            ),
        ]
    );
}

#[test]
fn cache_cleanup_with_short_ttl() {
    let start_time = Time::default() + TimeDelta::from_secs(1);
    let clock = Rc::new(ScriptedClock {
        now: Cell::new(start_time),
        ..ScriptedClock::default()
    });
    let timer = Rc::new(RefCell::new(MockTimer::default()));
    let mut f = Fixture::with_clock(clock.clone(), timer.clone());

    let (delegate_privet, events_privet) = listener_delegate();
    let (delegate_printer, events_printer) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    let mut listener_printer = f.listener(TYPE_PTR, PRINTER, delegate_printer);
    assert!(listener_privet.start());
    assert!(listener_printer.start());

    f.simulate(K_SAMPLE_PACKET3);
    // The C++ mock expects exactly three reads of the clock before the cleanup.
    assert_eq!(clock.calls.get(), 3);
    assert_eq!(timer.borrow().delays.len(), 1);
    assert_eq!(
        *events_privet.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRIVET, HELLO_PRIVET)
        )]
    );
    assert_eq!(
        *events_printer.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRINTER, "hello._printer._tcp.local")
        )]
    );

    // The cleanup reads the clock at start + 2 s, then at start + 4 s, which
    // is past the expiry of the printer record. So its timer has no delay.
    clock.script.borrow_mut().extend([
        start_time + TimeDelta::from_secs(2),
        start_time + TimeDelta::from_secs(4),
    ]);
    MockTimer::fire(&timer);
    assert_eq!(clock.calls.get(), 5);
    assert_eq!(
        *events_privet.borrow(),
        vec![
            Event::Update(
                ListenerUpdateType::RecordAdded,
                Copied::ptr(PRIVET, HELLO_PRIVET)
            ),
            Event::Update(
                ListenerUpdateType::RecordRemoved,
                Copied::ptr(PRIVET, HELLO_PRIVET)
            ),
        ]
    );
    assert_eq!(timer.borrow().delays.last(), Some(&TimeDelta::ZERO));
}

#[test]
fn stop_listening() {
    let mut f = Fixture::new();
    assert!(f.client.is_listening());
    f.client.stop_listening();
    assert!(!f.client.is_listening());
}

#[test]
fn stop_listening_cache_cleanup_scheduled() {
    let clock = Rc::new(ScriptedClock {
        now: Cell::new(Time::default() + TimeDelta::from_secs(1)),
        ..ScriptedClock::default()
    });
    let timer = Rc::new(RefCell::new(MockTimer::default()));
    let mut f = Fixture::with_clock(clock, timer.clone());
    assert!(f.client.is_listening());

    f.simulate(K_SAMPLE_PACKET3);
    assert!(timer.borrow().is_running());
    f.client.stop_listening();
    assert!(!f.client.is_listening());
    assert!(!timer.borrow().is_running());
}

#[test]
fn malformed_packet() {
    let mut f = Fixture::new();
    let (delegate_printer, events_printer) = listener_delegate();
    let mut listener_printer = f.listener(TYPE_PTR, PRINTER, delegate_printer);
    assert!(listener_printer.start());

    f.simulate(K_CORRUPTED_PACKET_UNSALVAGABLE);
    f.simulate(K_CORRUPTED_PACKET_BAD_QUESTION);
    f.simulate(K_CORRUPTED_PACKET_SALVAGABLE);
    assert_eq!(
        *events_printer.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRINTER, "hello._printer._tcp.local")
        )]
    );
}

#[test]
fn transaction_with_empty_cache() {
    let mut f = Fixture::new();
    let (callback, results) = result_callback();
    let mut transaction = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE_SINGLE, callback);
    assert!(transaction.start());
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET), 2);

    f.simulate(K_SAMPLE_PACKET1);
    assert_eq!(
        *results.borrow(),
        vec![(
            TransactionResult::Record,
            Some(Copied::ptr(PRIVET, HELLO_PRIVET))
        )]
    );
}

#[test]
fn transaction_with_empty_cache_and_capitalization() {
    let mut f = Fixture::new();
    let (callback, results) = result_callback();
    let mut transaction = f.transaction(
        TYPE_PTR,
        "_PRIVET._tcp.local",
        NETWORK_CACHE_SINGLE,
        callback,
    );
    assert!(transaction.start());
    assert_eq!(
        f.net.sent_count(K_QUERY_PACKET_PRIVET_WITH_CAPITALIZATION),
        2
    );

    f.simulate(K_SAMPLE_PACKET1_WITH_CAPITALIZATION);
    assert_eq!(
        *results.borrow(),
        vec![(
            TransactionResult::Record,
            Some(Copied::ptr(
                "_privet._TCP.local",
                "hello._privet._TCP.local"
            ))
        )]
    );
}

#[test]
fn transaction_cache_only_no_result() {
    let mut f = Fixture::new();
    let (callback, results) = result_callback();
    let mut transaction = f.transaction(TYPE_PTR, PRIVET, CACHE_SINGLE, callback);
    assert!(transaction.start());
    assert_eq!(
        *results.borrow(),
        vec![(TransactionResult::NoResults, None)]
    );
}

#[test]
fn transaction_with_cache() {
    let mut f = Fixture::new();
    let (delegate_irrelevant, _events) = listener_delegate();
    let mut listener_irrelevant =
        f.listener(TYPE_A, "codereview.chromium.local", delegate_irrelevant);
    assert!(listener_irrelevant.start());
    f.simulate(K_SAMPLE_PACKET1);

    let (callback, results) = result_callback();
    let mut transaction = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE_SINGLE, callback);
    assert!(transaction.start());
    assert_eq!(
        *results.borrow(),
        vec![(
            TransactionResult::Record,
            Some(Copied::ptr(PRIVET, HELLO_PRIVET))
        )]
    );
}

#[test]
fn record_query_metric() {
    let mut f = Fixture::new();
    // A query whose name is `<uuid>.local`.
    let mut query_uuid = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x24];
    query_uuid.extend_from_slice(b"d962c9de-af2a-4560-acc5-ac3a098416b2");
    query_uuid.extend_from_slice(&[
        0x05, b'l', b'o', b'c', b'a', b'l', 0x00, 0x00, 0x0c, 0x00, 0x01,
    ]);

    let (callback, _results) = result_callback();
    let mut transaction = f.transaction(
        TYPE_PTR,
        "d962c9de-af2a-4560-acc5-ac3a098416b2.local",
        NETWORK_CACHE_SINGLE,
        callback,
    );
    assert!(transaction.start());
    assert_eq!(f.net.sent_count(&query_uuid), 2);
    assert_eq!(f.client.histograms().samples("Network.Mdns.UUID"), vec![0]);
}

#[test]
fn additional_records() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET_ADDITIONAL_ONLY);
    assert_eq!(
        *events_privet.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRIVET, HELLO_PRIVET)
        )]
    );
}

#[test]
fn transaction_timeout() {
    let mut f = Fixture::new();
    let (callback, results) = result_callback();
    let mut transaction = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE_SINGLE, callback);
    assert!(transaction.start());
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET), 2);

    f.run_for(TimeDelta::from_secs(4));
    assert_eq!(
        *results.borrow(),
        vec![(TransactionResult::NoResults, None)]
    );
}

#[test]
fn transaction_multiple_records() {
    let mut f = Fixture::new();
    let (callback, results) = result_callback();
    let mut transaction = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE, callback);
    assert!(transaction.start());
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET), 2);

    f.simulate(K_SAMPLE_PACKET1);
    f.simulate(K_SAMPLE_PACKET2);
    f.run_for(TimeDelta::from_secs(4));
    assert_eq!(
        *results.borrow(),
        vec![
            (
                TransactionResult::Record,
                Some(Copied::ptr(PRIVET, HELLO_PRIVET))
            ),
            (
                TransactionResult::Record,
                Some(Copied::ptr(PRIVET, "zzzzz._privet._tcp.local"))
            ),
            (TransactionResult::Done, None),
        ]
    );
}

#[test]
fn transaction_reentrant_delete() {
    let mut f = Fixture::new();
    // The callback drops the transaction from inside its own callback.
    let owner: Rc<RefCell<Option<Box<dyn MDnsTransaction>>>> = Rc::default();
    let (record, results) = result_callback();
    let slot = Rc::clone(&owner);
    let callback: ResultCallback = Rc::new(move |result, found| {
        record(result, found);
        slot.borrow_mut().take();
    });
    let mut transaction = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE_SINGLE, callback);
    assert!(transaction.start());
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET), 2);
    *owner.borrow_mut() = Some(transaction);

    f.run_for(TimeDelta::from_secs(4));
    assert_eq!(
        *results.borrow(),
        vec![(TransactionResult::NoResults, None)]
    );
    assert!(owner.borrow().is_none());
}

#[test]
fn transaction_reentrant_delete_from_cache() {
    let mut f = Fixture::new();
    let (delegate_irrelevant, _events) = listener_delegate();
    let mut listener_irrelevant =
        f.listener(TYPE_A, "codereview.chromium.local", delegate_irrelevant);
    assert!(listener_irrelevant.start());
    f.simulate(K_SAMPLE_PACKET1);

    // The callback deletes the transaction from inside Start, as in C++. The
    // owner is kept in a slot, and its callback drops it. Start runs on a
    // clone of the state, because `MDnsTransaction::start` borrows the owner
    // for the whole call, so the owner cannot be dropped during that call.
    let owner_slot: Rc<RefCell<Option<MDnsTransactionImpl>>> = Rc::default();
    let (record, results) = result_callback();
    let slot = Rc::clone(&owner_slot);
    let callback: ResultCallback = Rc::new(move |result, found| {
        record(result, found);
        slot.borrow_mut().take();
    });
    let owner = MDnsTransactionImpl::new(
        TYPE_PTR,
        PRIVET,
        NETWORK_CACHE,
        callback,
        Rc::downgrade(&f.client.inner),
    );
    let state = Rc::clone(&owner.state);
    *owner_slot.borrow_mut() = Some(owner);

    assert!(state.start());
    assert!(owner_slot.borrow().is_none());
    // Start returns before QueryAndListen, so no query is sent.
    assert!(f.net.sent().is_empty());
    assert_eq!(
        *results.borrow(),
        vec![(
            TransactionResult::Record,
            Some(Copied::ptr(PRIVET, HELLO_PRIVET))
        )]
    );
}

#[test]
fn transaction_reentrant_cache_lookup_start() {
    let mut f = Fixture::new();
    // The callback of the first transaction starts the second one.
    let (callback2, results2) = result_callback();
    let second = f.transaction(TYPE_PTR, PRINTER, CACHE_SINGLE, callback2);
    let second_slot = Rc::new(RefCell::new(Some(second)));

    let (record1, results1) = result_callback();
    let slot = Rc::clone(&second_slot);
    let callback1: ResultCallback = Rc::new(move |result, record| {
        record1(result, record);
        if let Some(second) = slot.borrow_mut().as_mut() {
            assert!(second.start());
        }
    });
    let mut first = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE_SINGLE, callback1);
    assert!(first.start());
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET), 2);

    f.simulate(K_SAMPLE_PACKET1);
    assert_eq!(
        *results1.borrow(),
        vec![(
            TransactionResult::Record,
            Some(Copied::ptr(PRIVET, HELLO_PRIVET))
        )]
    );
    assert_eq!(
        *results2.borrow(),
        vec![(
            TransactionResult::Record,
            Some(Copied::ptr(PRINTER, HELLO_PRINTER))
        )]
    );
}

#[test]
fn goodbye_packet_notification() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET_GOODBYE);
    f.run_for(TimeDelta::from_secs(2));
    assert!(events_privet.borrow().is_empty());
}

#[test]
fn goodbye_packet_removal() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET2);
    f.simulate(K_SAMPLE_PACKET_GOODBYE);
    f.run_for(TimeDelta::from_secs(2));
    assert_eq!(
        update_kinds(&events_privet),
        vec![
            ListenerUpdateType::RecordAdded,
            ListenerUpdateType::RecordRemoved
        ]
    );
}

#[test]
fn listener_reentrant_delete() {
    // The delegate drops both listeners from inside its first callback.
    struct DeleteBoth {
        listeners: Rc<RefCell<Vec<Box<dyn MDnsListener>>>>,
        events: Events,
    }
    impl MDnsListenerDelegate for DeleteBoth {
        fn on_record_update(&mut self, update: ListenerUpdateType, record: &RecordParsed) {
            self.events
                .borrow_mut()
                .push(Event::Update(update, copy_record(record)));
            self.listeners.borrow_mut().clear();
        }
        fn on_nsec_record(&mut self, _name: &str, _rtype: u32) {}
        fn on_cache_purged(&mut self) {}
    }

    let mut f = Fixture::new();
    let events: Events = Rc::default();
    let listeners: Rc<RefCell<Vec<Box<dyn MDnsListener>>>> = Rc::default();
    let delegate: Rc<RefCell<dyn MDnsListenerDelegate>> = Rc::new(RefCell::new(DeleteBoth {
        listeners: Rc::clone(&listeners),
        events: Rc::clone(&events),
    }));
    let mut listener1 = f.listener(TYPE_PTR, PRIVET, Rc::clone(&delegate));
    let mut listener2 = f.listener(TYPE_PTR, PRIVET, delegate);
    assert!(listener1.start());
    assert!(listener2.start());
    listeners.borrow_mut().push(listener1);
    listeners.borrow_mut().push(listener2);

    f.simulate(K_SAMPLE_PACKET1);
    assert!(listeners.borrow().is_empty());
    assert_eq!(
        *events.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::ptr(PRIVET, HELLO_PRIVET)
        )]
    );
}

#[test]
fn double_record_disagreeing() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_A, "privet.local", delegate_privet);
    assert!(listener_privet.start());

    f.simulate(K_CORRUPTED_PACKET_DOUBLE_RECORD);
    // Both records are added. The listener hears one addition, with the last address.
    assert_eq!(
        *events_privet.borrow(),
        vec![Event::Update(
            ListenerUpdateType::RecordAdded,
            Copied::a("privet.local", "2.3.4.5")
        )]
    );
}

#[test]
fn nsec_with_listener() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let (delegate_privet2, events_privet2) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_A, PRIVET, delegate_privet);
    let listener_privet2 = f.listener(TYPE_PTR, PRIVET, delegate_privet2);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET_NSEC);
    assert_eq!(
        *events_privet.borrow(),
        vec![Event::Nsec(PRIVET.to_owned(), u32::from(TYPE_A))]
    );
    assert!(events_privet2.borrow().is_empty());
    drop(listener_privet2);
}

#[test]
fn nsec_with_transaction_from_network() {
    let mut f = Fixture::new();
    let (callback, results) = result_callback();
    let mut transaction = f.transaction(TYPE_A, PRIVET, NETWORK_CACHE_SINGLE, callback);
    assert!(transaction.start());
    assert_eq!(f.net.sent().len(), 2);
    assert!(results.borrow().is_empty());

    f.simulate(K_SAMPLE_PACKET_NSEC);
    assert_eq!(*results.borrow(), vec![(TransactionResult::Nsec, None)]);
}

#[test]
fn nsec_with_transaction_from_cache() {
    let mut f = Fixture::new();
    let (delegate_irrelevant, _events) = listener_delegate();
    let mut listener_irrelevant = f.listener(TYPE_PTR, PRIVET, delegate_irrelevant);
    assert!(listener_irrelevant.start());
    f.simulate(K_SAMPLE_PACKET_NSEC);

    let (callback_a, results_a) = result_callback();
    let mut transaction_a = f.transaction(TYPE_A, PRIVET, NETWORK_CACHE_SINGLE, callback_a);
    assert!(transaction_a.start());
    assert_eq!(*results_a.borrow(), vec![(TransactionResult::Nsec, None)]);

    let (callback_ptr, results_ptr) = result_callback();
    let mut transaction_ptr = f.transaction(TYPE_PTR, PRIVET, NETWORK_CACHE_SINGLE, callback_ptr);
    assert!(transaction_ptr.start());
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET), 2);
    assert!(results_ptr.borrow().is_empty());
}

#[test]
fn nsec_conflict_removal() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_A, PRIVET, delegate_privet);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET_A_PRIVET);
    f.simulate(K_SAMPLE_PACKET_NSEC);
    let events = events_privet.borrow();
    // The NSEC record removes the cached A record, then reports the NSEC.
    assert_eq!(events.len(), 3);
    let added = match &events[0] {
        Event::Update(ListenerUpdateType::RecordAdded, copied) => copied.clone(),
        other => panic!("expected an addition, got {other:?}"),
    };
    assert_eq!(
        events[1],
        Event::Update(ListenerUpdateType::RecordRemoved, added)
    );
    assert_eq!(events[2], Event::Nsec(PRIVET.to_owned(), u32::from(TYPE_A)));
}

#[test]
fn refresh_query() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_A, PRIVET, delegate_privet);
    listener_privet.set_active_refresh(true);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET_A_PRIVET);
    f.run_for(TimeDelta::from_secs(6));
    assert_eq!(f.net.sent_count(K_QUERY_PACKET_PRIVET_A), 4);
    assert_eq!(
        update_kinds(&events_privet),
        vec![
            ListenerUpdateType::RecordAdded,
            ListenerUpdateType::RecordRemoved
        ]
    );
}

#[test]
fn refresh_query_max_ttl() {
    let mut f = Fixture::new();
    let (delegate_privet, events_privet) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_A, PRIVET, delegate_privet);
    listener_privet.set_active_refresh(true);
    assert!(listener_privet.start());

    f.simulate(K_SAMPLE_PACKET_A_PRIVET_MAX_TTL);
    assert_eq!(
        update_kinds(&events_privet),
        vec![ListenerUpdateType::RecordAdded]
    );

    // Clear out any quick tasks, we're interested in the REALLY long refreshes
    // that got scheduled.
    f.run_for(TimeDelta::from_secs(10));

    // Check the delay for the long-ttl refreshes.
    let due = super::LAST_REFRESH_DUE
        .with(Cell::get)
        .expect("a refresh was scheduled");
    let remaining = due - f.tasks.now_ticks();
    assert!(remaining > TimeDelta::from_secs(0x00FF_FFFF));
}

#[test]
fn start_listening_failure() {
    let tasks = TaskQueue::default();
    let mut client = MDnsClientImpl::new(tasks.clone());
    let net = MockNet::default();
    net.0.borrow_mut().fail_all_reads = true;
    // One IPv4 socket that fails every read, as `FailingSocketFactory` does.
    let mut factory = ListFactory(vec![Box::new(MockSocket::new(
        AddressFamily::Ipv4,
        net,
        tasks,
    ))]);
    assert_eq!(client.start_listening(&mut factory), ERR_FAILED);
}

#[test]
fn clear_overfilled_cache() {
    let mut f = Fixture::new();
    f.client
        .core()
        .expect("the client listens")
        .borrow_mut()
        .cache_for_testing()
        .set_entry_limit_for_testing(1);

    let (delegate_privet, events_privet) = listener_delegate();
    let (delegate_printer, events_printer) = listener_delegate();
    let mut listener_privet = f.listener(TYPE_PTR, PRIVET, delegate_privet);
    let mut listener_printer = f.listener(TYPE_PTR, PRINTER, delegate_printer);
    assert!(listener_privet.start());
    assert!(listener_printer.start());

    f.simulate(K_SAMPLE_PACKET1);
    f.tasks.run_until_idle();
    assert!(!is_present(&events_privet));
    assert!(!is_present(&events_printer));
}

/// The connection of [`MDnsConnection`], with two mocked sockets.
struct ConnectionFixture {
    tasks: TaskQueue,
    recorder: Rc<ConnectionRecorder>,
    /// Keeps the delegate alive. The connection holds a `Weak` to it.
    _delegate: Rc<dyn MDnsConnectionDelegate>,
    connection: MDnsConnection,
    v4: MockNet,
    v6: MockNet,
    factory: ListFactory,
}

/// Records the packets and errors of a connection.
#[derive(Default)]
struct ConnectionRecorder {
    packets: RefCell<Vec<Vec<u8>>>,
    errors: RefCell<Vec<i32>>,
}

impl MDnsConnectionDelegate for ConnectionRecorder {
    fn handle_packet(&self, response: &mut DnsResponse, bytes_read: usize) {
        let buffer = response.io_buffer().expect("the packet has a buffer");
        self.packets
            .borrow_mut()
            .push(buffer.first(bytes_read).to_vec());
    }

    fn on_connection_error(&self, error: i32) {
        self.errors.borrow_mut().push(error);
    }
}

impl ConnectionFixture {
    fn new() -> Self {
        let tasks = TaskQueue::default();
        let recorder = Rc::new(ConnectionRecorder::default());
        let delegate: Rc<dyn MDnsConnectionDelegate> = recorder.clone();
        let connection = MDnsConnection::new(Rc::downgrade(&delegate), tasks.clone());
        let v4 = MockNet::default();
        let v6 = MockNet::default();
        let factory = ListFactory(vec![
            Box::new(MockSocket::new(
                AddressFamily::Ipv4,
                v4.clone(),
                tasks.clone(),
            )),
            Box::new(MockSocket::new(
                AddressFamily::Ipv6,
                v6.clone(),
                tasks.clone(),
            )),
        ]);
        Self {
            tasks,
            recorder,
            _delegate: delegate,
            connection,
            v4,
            v6,
            factory,
        }
    }

    fn init(&mut self) -> i32 {
        self.connection.init(&mut self.factory)
    }

    /// A connection that is started, with both sockets pending.
    fn started() -> Self {
        let mut fixture = Self::new();
        assert_eq!(fixture.init(), OK);
        fixture
    }
}

#[test]
fn connection_receive_synchronous() {
    let mut f = ConnectionFixture::new();
    f.v6.push_recv(RecvStep::Sync(K_SAMPLE_PACKET1.to_vec()));
    f.v6.push_recv(RecvStep::Pending);
    assert_eq!(f.init(), OK);
    assert_eq!(
        *f.recorder.packets.borrow(),
        vec![K_SAMPLE_PACKET1.to_vec()]
    );
}

#[test]
fn connection_receive_asynchronous() {
    let mut f = ConnectionFixture::new();
    f.v6.push_recv(RecvStep::Async(K_SAMPLE_PACKET1.to_vec()));
    f.v6.push_recv(RecvStep::Pending);
    assert_eq!(f.init(), OK);
    assert!(f.recorder.packets.borrow().is_empty());

    f.tasks.run_until_idle();
    assert_eq!(
        *f.recorder.packets.borrow(),
        vec![K_SAMPLE_PACKET1.to_vec()]
    );
}

#[test]
fn connection_error() {
    let f = ConnectionFixture::started();
    let pending = f.v6.take_pending_read();
    (pending.callback)(
        ERR_SOCKET_NOT_CONNECTED,
        endpoint(AddressFamily::Ipv6, 5353),
    );
    f.tasks.run_until_idle();
    assert_eq!(*f.recorder.errors.borrow(), vec![ERR_SOCKET_NOT_CONNECTED]);
}

#[test]
fn connection_send() {
    let f = ConnectionFixture::started();
    f.connection
        .send(&packet_buffer(K_SAMPLE_PACKET1), K_SAMPLE_PACKET1.len());
    assert_eq!(
        f.v4.sent_to("224.0.0.251:5353"),
        vec![K_SAMPLE_PACKET1.to_vec()]
    );
    assert_eq!(
        f.v6.sent_to("[ff02::fb]:5353"),
        vec![K_SAMPLE_PACKET1.to_vec()]
    );
}

#[test]
fn connection_send_error() {
    let f = ConnectionFixture::started();
    f.v6.push_send_result(ERR_SOCKET_NOT_CONNECTED);
    f.connection
        .send(&packet_buffer(K_SAMPLE_PACKET1), K_SAMPLE_PACKET1.len());
    assert_eq!(f.v4.sent_to("224.0.0.251:5353").len(), 1);
    f.tasks.run_until_idle();
    assert_eq!(*f.recorder.errors.borrow(), vec![ERR_SOCKET_NOT_CONNECTED]);
}

#[test]
fn connection_send_queued() {
    let f = ConnectionFixture::started();
    f.v6.push_send_result(ERR_IO_PENDING);
    f.v6.push_send_result(OK);
    let packet = packet_buffer(K_SAMPLE_PACKET1);
    f.connection.send(&packet, K_SAMPLE_PACKET1.len());
    f.connection.send(&packet, K_SAMPLE_PACKET1.len());

    // The IPv4 socket is not busy, so both packets go out on it. The IPv6
    // socket has one send pending, so the second packet waits.
    assert_eq!(f.v4.sent_to("224.0.0.251:5353").len(), 2);
    assert_eq!(f.v6.sent_to("[ff02::fb]:5353").len(), 1);

    let finish = f.v6.take_pending_send();
    finish(OK);
    assert_eq!(f.v4.sent_to("224.0.0.251:5353").len(), 2);
    assert_eq!(f.v6.sent_to("[ff02::fb]:5353").len(), 2);
}
