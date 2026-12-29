// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/mdns_client_impl.{h,cc}`: the mDNS client that reads and
//! sends Multicast DNS on the local network, with its listeners, transactions
//! and socket handlers.
//!
//! The C++ classes are linked by raw pointers and `WeakPtr`s, and their
//! callbacks run from the message loop. Here they share state through `Rc`
//! and `Weak`, and time and posted tasks come from [`TaskQueue`]. Callbacks to
//! listeners, transactions and delegates run with no `RefCell` borrow held, so
//! a callback can start or delete listeners and transactions, as in C++.
//!
//! The UDP socket of the platform is not in any crate. The caller gives the
//! socket constructor to [`MDnsSocketFactoryImpl`], and the list of network
//! interfaces, through the [`NetworkInterfaceSource`] trait.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ops::Bound::{Excluded, Unbounded};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
#[cfg(test)]
use chromium_base::time::TimeTicks;
use chromium_base::time::{Clock, Time, TimeDelta};
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_ADDRESS_INVALID, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_base_s5::network_interfaces::NetworkInterfaceSource;
use net_cert_s2::dns_protocol::{CLASS_IN, FLAG_RESPONSE, MAX_MULTICAST_SIZE, MDNS_CLASS_MASK};
use net_dns_14::dns_protocol::TYPE_NSEC;
use net_dns_14::record_parsed::RecordParsed;
use net_dns_s3::dns_response::DnsResponse;
use net_http_s2::dns_names_util::dotted_name_to_network;

use crate::dns_query::{DnsQuery, PaddingStrategy};
use crate::mdns_cache::{Key, MDnsCache, UpdateType};
use crate::mdns_client::{
    create_and_bind_mdns_socket, get_mdns_group_end_point, get_mdns_interfaces_to_bind,
    transaction_flags, DatagramServerSocket, ListenerUpdateType, MDnsClient, MDnsListener,
    MDnsListenerDelegate, MDnsSocketFactory, MDnsTransaction, ResultCallback, TransactionResult,
    TRANSACTION_TIMEOUT,
};
use crate::record_conversion::{
    NsecRecordRdata, PacketContext, PacketRdataFactory, PacketRecordReader,
};

/// `kListenerRefreshRatio1`: the first refresh is at this fraction of the TTL.
const LISTENER_REFRESH_RATIO_1: f64 = 0.85;
/// `kListenerRefreshRatio2`: the second refresh is at this fraction of the TTL.
const LISTENER_REFRESH_RATIO_2: f64 = 0.95;

/// `mdnsQueryType`: the kind of query that was sent, for the histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MdnsQueryType {
    /// Initial mDNS query sent.
    Initial = 0,
    /// Refresh mDNS query sent.
    Refresh = 1,
}

/// `kPrintScanServices`.
const PRINT_SCAN_SERVICES: [&str; 9] = [
    "_ipps._tcp.local",
    "_ipp._tcp.local",
    "_pdl-datastream._tcp.local",
    "_printer._tcp.local",
    "_print._sub._ipps._tcp.local",
    "_print._sub._ipp._tcp.local",
    "_scanner._tcp.local",
    "_uscans._tcp.local",
    "_uscan._tcp.local",
];

/// True if `host` is `<uuid>.local`, where the UUID is 8-4-4-4-12 hexadecimal
/// digits. This is the RE2 pattern of `RecordQueryMetric`.
fn is_uuid_local_name(host: &str) -> bool {
    let Some(uuid) = host.strip_suffix(".local") else {
        return false;
    };
    let bytes = uuid.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| {
        if matches!(index, 8 | 13 | 18 | 23) {
            *byte == b'-'
        } else {
            byte.is_ascii_hexdigit()
        }
    })
}

/// `RecordQueryMetric`: counts a query under the kind of name it is for.
fn record_query_metric(histograms: &Histograms, query_type: MdnsQueryType, host: &str) {
    let sample = i64::from(query_type as u8);
    if host.ends_with("_googlecast._tcp.local") {
        histograms.record("Network.Mdns.Googlecast", sample);
    } else if PRINT_SCAN_SERVICES
        .iter()
        .any(|service| host.ends_with(service))
    {
        histograms.record("Network.Mdns.PrintScan", sample);
    } else if is_uuid_local_name(host) {
        histograms.record("Network.Mdns.UUID", sample);
    } else {
        histograms.record("Network.Mdns.Other", sample);
    }
}

/// `base::OneShotTimer`: runs one task after a delay. The task is given with
/// each start.
pub trait OneShotTimer {
    /// Runs `task` after `delay`. A timer that is running is stopped first.
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>);

    /// Stops the timer, so that the task does not run.
    fn stop(&mut self);

    /// True while the task is waiting to run.
    fn is_running(&self) -> bool;
}

/// A [`OneShotTimer`] that posts its task on a [`TaskQueue`].
pub struct TaskQueueTimer {
    tasks: TaskQueue,
    pending: Option<TaskId>,
}

impl TaskQueueTimer {
    /// Creates a timer that posts to `tasks`.
    pub fn new(tasks: TaskQueue) -> Self {
        Self {
            tasks,
            pending: None,
        }
    }
}

impl OneShotTimer for TaskQueueTimer {
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.stop();
        self.pending = Some(self.tasks.post_delayed(delay, task));
    }

    fn stop(&mut self) {
        if let Some(id) = self.pending.take() {
            self.tasks.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.pending.is_some_and(|id| self.tasks.is_pending(id))
    }
}

/// `MDnsSocketFactoryImpl`: creates a socket for each interface and address
/// family that mDNS can use.
pub struct MDnsSocketFactoryImpl {
    interfaces: Box<dyn NetworkInterfaceSource>,
    make_socket: Box<dyn Fn(AddressFamily) -> Box<dyn DatagramServerSocket>>,
}

impl MDnsSocketFactoryImpl {
    /// Creates the factory. `interfaces` is the source of `GetNetworkList`, and
    /// `make_socket` creates an unbound UDP socket for an address family.
    pub fn new(
        interfaces: Box<dyn NetworkInterfaceSource>,
        make_socket: Box<dyn Fn(AddressFamily) -> Box<dyn DatagramServerSocket>>,
    ) -> Self {
        Self {
            interfaces,
            make_socket,
        }
    }
}

impl MDnsSocketFactory for MDnsSocketFactoryImpl {
    fn create_sockets(&mut self, sockets: &mut Vec<Box<dyn DatagramServerSocket>>) {
        let interfaces = get_mdns_interfaces_to_bind(&*self.interfaces);
        for (interface_index, address_family) in interfaces {
            debug_assert!(
                address_family == AddressFamily::Ipv4 || address_family == AddressFamily::Ipv6
            );
            let make_socket = &self.make_socket;
            if let Some(socket) =
                create_and_bind_mdns_socket(address_family, interface_index, || {
                    make_socket(address_family)
                })
            {
                sockets.push(socket);
            }
        }
    }
}

/// `MDnsConnection::Delegate`: receives the packets of a connection.
pub trait MDnsConnectionDelegate {
    /// Called with a packet of `bytes_read` bytes.
    fn handle_packet(&self, response: &mut DnsResponse, bytes_read: usize);

    /// Called when a socket fails.
    fn on_connection_error(&self, error: i32);
}

/// `MDnsConnection`: the sockets of one mDNS client, and the sending and
/// receiving over them. Clones share the same connection.
#[derive(Clone)]
pub struct MDnsConnection {
    inner: Rc<ConnectionInner>,
}

/// The state that the socket handlers reach through a `Weak`.
struct ConnectionInner {
    socket_handlers: RefCell<Vec<Rc<SocketHandler>>>,
    delegate: Weak<dyn MDnsConnectionDelegate>,
    tasks: TaskQueue,
}

impl ConnectionInner {
    /// `OnDatagramReceived` of the connection.
    fn on_datagram_received(&self, response: &mut DnsResponse, bytes_read: usize) {
        debug_assert!(bytes_read > 0);
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.handle_packet(response, bytes_read);
        }
    }

    /// `OnError`: runs later, as in C++.
    fn on_error(&self, rv: i32) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_connection_error(rv);
        }
    }
}

/// Posts the error of a socket to the connection's delegate, as
/// `PostOnError` does.
fn post_on_error(connection: &Weak<ConnectionInner>, rv: i32) {
    let Some(connection) = connection.upgrade() else {
        return;
    };
    let weak = Rc::downgrade(&connection);
    connection.tasks.post(move || {
        if let Some(connection) = weak.upgrade() {
            connection.on_error(rv);
        }
    });
}

impl MDnsConnection {
    /// Creates a connection with no sockets. Packets go to `delegate`, and
    /// errors are posted on `tasks`.
    pub fn new(delegate: Weak<dyn MDnsConnectionDelegate>, tasks: TaskQueue) -> Self {
        Self {
            inner: Rc::new(ConnectionInner {
                socket_handlers: RefCell::new(Vec::new()),
                delegate,
                tasks,
            }),
        }
    }

    /// Creates the sockets with `socket_factory`, and starts receiving on the
    /// ones that start. Returns `OK` if at least one starts, and the last error
    /// otherwise.
    pub fn init(&self, socket_factory: &mut dyn MDnsSocketFactory) -> i32 {
        let mut sockets = Vec::new();
        socket_factory.create_sockets(&mut sockets);
        let handlers: Vec<Rc<SocketHandler>> = sockets
            .into_iter()
            .map(|socket| SocketHandler::new(socket, Rc::downgrade(&self.inner)))
            .collect();
        self.inner.socket_handlers.borrow_mut().extend(handlers);

        let mut last_failure = ERR_FAILED;
        let mut index = 0;
        loop {
            let handler = {
                let handlers = self.inner.socket_handlers.borrow();
                handlers.get(index).cloned()
            };
            let Some(handler) = handler else {
                break;
            };
            let rv = SocketHandler::start(&handler);
            if rv != OK {
                last_failure = rv;
                self.inner.socket_handlers.borrow_mut().remove(index);
            } else {
                index += 1;
            }
        }
        debug_assert!(last_failure != ERR_IO_PENDING);
        if self.inner.socket_handlers.borrow().is_empty() {
            last_failure
        } else {
            OK
        }
    }

    /// Sends the first `size` bytes of `buffer` on every socket.
    pub fn send(&self, buffer: &dyn IOBuffer, size: usize) {
        let data = buffer.first(size).to_vec();
        let handlers = self.inner.socket_handlers.borrow().clone();
        for handler in handlers {
            SocketHandler::send(&handler, data.clone());
        }
    }
}

/// `MDnsConnection::SocketHandler`: one socket, its receive loop and its send
/// queue.
struct SocketHandler {
    socket: RefCell<Box<dyn DatagramServerSocket>>,
    connection: Weak<ConnectionInner>,
    /// The group that packets are sent to. Set when the handler starts.
    multicast_addr: RefCell<Option<IPEndPoint>>,
    /// The buffer that the pending read fills.
    current_buffer: RefCell<Option<Rc<FillOnceIOBuffer>>>,
    send_in_progress: Cell<bool>,
    send_queue: RefCell<VecDeque<Vec<u8>>>,
}

impl SocketHandler {
    fn new(socket: Box<dyn DatagramServerSocket>, connection: Weak<ConnectionInner>) -> Rc<Self> {
        Rc::new(Self {
            socket: RefCell::new(socket),
            connection,
            multicast_addr: RefCell::new(None),
            current_buffer: RefCell::new(None),
            send_in_progress: Cell::new(false),
            send_queue: RefCell::new(VecDeque::new()),
        })
    }

    /// `SocketHandler::Start`: finds the group for the socket's family, and
    /// starts receiving. Returns a net error code.
    fn start(handler: &Rc<Self>) -> i32 {
        let local = handler.socket.borrow().get_local_address();
        let end_point = match local {
            Ok(end_point) => end_point,
            Err(rv) => return rv,
        };
        let Some(group) = get_mdns_group_end_point(end_point.get_family()) else {
            // The socket is not IPv4 or IPv6, so it has no mDNS group.
            return ERR_ADDRESS_INVALID;
        };
        *handler.multicast_addr.borrow_mut() = Some(group);
        Self::do_loop(handler, 0)
    }

    /// `DoLoop`: delivers each packet that has been read, and reads the next.
    /// Returns `OK` when a read is pending, or the error that stopped the loop.
    fn do_loop(handler: &Rc<Self>, mut rv: i32) -> i32 {
        loop {
            if rv > 0 {
                Self::deliver(handler, rv);
            }
            let buffer = Rc::new(FillOnceIOBuffer::new(max_multicast_size()));
            *handler.current_buffer.borrow_mut() = Some(Rc::clone(&buffer));
            let weak = Rc::downgrade(handler);
            let on_read = Box::new(move |rv: i32, _address: IPEndPoint| {
                if let Some(handler) = weak.upgrade() {
                    Self::on_datagram_received(&handler, rv);
                }
            });
            let shared: Rc<dyn IOBuffer> = buffer;
            let result =
                handler
                    .socket
                    .borrow_mut()
                    .recv_from(shared, max_multicast_size(), on_read);
            rv = match result {
                Ok((bytes, _address)) => i32::try_from(bytes).unwrap_or(i32::MAX),
                Err(code) => code,
            };
            if rv <= 0 {
                break;
            }
        }
        if rv != ERR_IO_PENDING {
            return rv;
        }
        OK
    }

    /// Hands the packet of the current buffer to the connection.
    fn deliver(handler: &Rc<Self>, bytes_read: i32) {
        let Some(buffer) = handler.current_buffer.borrow().clone() else {
            return;
        };
        let Ok(bytes_read) = usize::try_from(bytes_read) else {
            return;
        };
        let shared: Rc<dyn IOBuffer> = buffer;
        let mut response = DnsResponse::from_io_buffer(shared, max_multicast_size());
        if let Some(connection) = handler.connection.upgrade() {
            connection.on_datagram_received(&mut response, bytes_read);
        }
    }

    /// `OnDatagramReceived`: the read completed with `rv`.
    fn on_datagram_received(handler: &Rc<Self>, rv: i32) {
        let mut rv = rv;
        if rv >= OK {
            rv = Self::do_loop(handler, rv);
        }
        if rv != OK {
            post_on_error(&handler.connection, rv);
        }
    }

    /// `SocketHandler::Send`: sends now, or queues the packet while a send is
    /// pending.
    fn send(handler: &Rc<Self>, data: Vec<u8>) {
        if handler.send_in_progress.get() {
            handler.send_queue.borrow_mut().push_back(data);
            return;
        }
        Self::send_now(handler, data);
    }

    fn send_now(handler: &Rc<Self>, data: Vec<u8>) {
        let Some(address) = handler.multicast_addr.borrow().clone() else {
            return;
        };
        let weak = Rc::downgrade(handler);
        let rv = handler.socket.borrow_mut().send_to(
            &data,
            &address,
            Box::new(move |rv: i32| {
                if let Some(handler) = weak.upgrade() {
                    Self::send_done(&handler, rv);
                }
            }),
        );
        if rv == ERR_IO_PENDING {
            handler.send_in_progress.set(true);
        } else if rv < OK {
            post_on_error(&handler.connection, rv);
        }
    }

    /// `SendDone`: a send completed. Sends the queued packets while no send is
    /// pending.
    fn send_done(handler: &Rc<Self>, rv: i32) {
        debug_assert!(handler.send_in_progress.get());
        handler.send_in_progress.set(false);
        if rv != OK {
            post_on_error(&handler.connection, rv);
        }
        while !handler.send_in_progress.get() {
            let next = handler.send_queue.borrow_mut().pop_front();
            let Some(data) = next else {
                break;
            };
            Self::send(handler, data);
        }
    }
}

/// The largest mDNS packet, `kMaxMulticastSize`.
fn max_multicast_size() -> usize {
    usize::try_from(MAX_MULTICAST_SIZE).unwrap_or(0)
}

/// The key of a listener in [`Core`]: the lowercase name and the type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ListenerKey {
    name_lowercase: String,
    type_: u16,
}

impl ListenerKey {
    fn new(name: &str, type_: u16) -> Self {
        Self {
            name_lowercase: name.to_ascii_lowercase(),
            type_,
        }
    }
}

/// `MDnsClientImpl::Core`: the state of a client that listens. It exists from
/// `StartListening` until `StopListening`.
pub struct Core {
    /// The listeners of each name and type, in the order they were added.
    listeners: BTreeMap<ListenerKey, Vec<Weak<ListenerState>>>,
    cache: MDnsCache,
    clock: Rc<dyn Clock>,
    cleanup_timer: Rc<RefCell<dyn OneShotTimer>>,
    /// The time at which the cleanup is scheduled. `Time()` for none.
    scheduled_cleanup: Time,
    connection: MDnsConnection,
    tasks: TaskQueue,
    self_weak: Weak<RefCell<Core>>,
    /// Keeps the connection delegate alive. The connection holds a `Weak`.
    _connection_delegate: Rc<dyn MDnsConnectionDelegate>,
}

/// The delegate of the connection of a [`Core`]. It holds the core only as a
/// `Weak`, so the core and the connection do not own each other.
struct CoreConnectionDelegate {
    core: Weak<RefCell<Core>>,
}

impl MDnsConnectionDelegate for CoreConnectionDelegate {
    fn handle_packet(&self, response: &mut DnsResponse, bytes_read: usize) {
        if let Some(core) = self.core.upgrade() {
            Core::handle_packet(&core, response, bytes_read);
        }
    }

    fn on_connection_error(&self, error: i32) {
        // C++ `OnConnectionError` only logs the error.
        let _ = error;
    }
}

impl Core {
    /// `Core::Core`: creates the core with no sockets.
    fn new(
        clock: Rc<dyn Clock>,
        cleanup_timer: Rc<RefCell<dyn OneShotTimer>>,
        tasks: TaskQueue,
    ) -> Rc<RefCell<Core>> {
        debug_assert!(!cleanup_timer.borrow().is_running());
        Rc::new_cyclic(|weak| {
            let delegate: Rc<dyn MDnsConnectionDelegate> =
                Rc::new(CoreConnectionDelegate { core: weak.clone() });
            let delegate_weak: Weak<dyn MDnsConnectionDelegate> = Rc::downgrade(&delegate);
            let connection = MDnsConnection::new(delegate_weak, tasks.clone());
            RefCell::new(Core {
                listeners: BTreeMap::new(),
                cache: MDnsCache::new(),
                clock,
                cleanup_timer,
                scheduled_cleanup: Time::default(),
                connection,
                tasks,
                self_weak: weak.clone(),
                _connection_delegate: delegate,
            })
        })
    }

    /// `Core::Init`: starts the sockets. Returns a net error code.
    ///
    /// # Panics
    ///
    /// Panics if the cleanup timer is already running, as the C++ `CHECK` does.
    fn init(core: &Rc<RefCell<Core>>, socket_factory: &mut dyn MDnsSocketFactory) -> i32 {
        // The connection is cloned out, so that packets that arrive while the
        // sockets start find the core free.
        let connection = core.borrow().connection.clone();
        assert!(
            !core.borrow().cleanup_timer.borrow().is_running(),
            "the cleanup timer must be idle when the sockets start"
        );
        connection.init(socket_factory)
    }

    /// `Core::SendQuery`: sends a query for `name` and `rrtype`. Returns false
    /// if the name is not a valid DNS name.
    fn send_query(core: &Rc<RefCell<Core>>, rrtype: u16, name: &str) -> bool {
        let Some(name_dns) = dotted_name_to_network(name, false) else {
            return false;
        };
        let mut query = DnsQuery::new(
            0,
            &name_dns,
            rrtype,
            None,
            PaddingStrategy::None,
            &FeatureList::default(),
        );
        // Remove the RD flag from the query. It is unneeded.
        query.set_flags(0);
        let connection = core.borrow().connection.clone();
        let size = usize::try_from(query.io_buffer().size()).unwrap_or(0);
        connection.send(query.io_buffer(), size);
        true
    }

    /// `Core::HandlePacket`: reads the records of a packet into the cache, and
    /// tells the listeners about them.
    fn handle_packet(core: &Rc<RefCell<Core>>, response: &mut DnsResponse, bytes_read: usize) {
        debug_assert!(bytes_read > 0);
        if !response.init_parse_without_query(bytes_read) {
            // The message is unreadable.
            return;
        }
        if response.flags() & FLAG_RESPONSE == 0 {
            // The message is a query. Ignore it.
            return;
        }
        let Some(buffer) = response.io_buffer() else {
            return;
        };
        let packet = buffer.first(bytes_read);
        let context = PacketContext::new(packet);
        let mut reader = PacketRecordReader::new(response.parser(), &context);
        let factory = PacketRdataFactory::new(&context);
        let features = FeatureList::default();
        let clock = Rc::clone(&core.borrow().clock);

        let answer_count = response.answer_count() + response.additional_answer_count();
        // Keeps the first update of each record, as `emplace` does in C++.
        let mut update_keys: BTreeMap<Key, UpdateType> = BTreeMap::new();
        for _ in 0..answer_count {
            let offset = reader.offset();
            let now = clock.now();
            let Some(record) = RecordParsed::create_from(&mut reader, &factory, &features, now)
            else {
                if offset == reader.offset() {
                    // The parser did not advance. Abandon the rest of the packet.
                    return;
                }
                // Other records of the packet may still be read.
                continue;
            };
            if (record.klass() & MDNS_CLASS_MASK) != CLASS_IN {
                // Ignore all records not in the IN class.
                continue;
            }
            let update_key = Key::create_for(&record);
            let update = {
                let mut core = core.borrow_mut();
                let update = core.cache.update_dns_record(record);
                let next_expiration = core.cache.next_expiration();
                core.schedule_cleanup(next_expiration);
                update
            };
            update_keys.entry(update_key).or_insert(update);
        }

        for (update_key, update) in update_keys {
            let record = core.borrow().cache.lookup_key(&update_key);
            let Some(record) = record else {
                continue;
            };
            if record.record_type() == TYPE_NSEC {
                Self::notify_nsec_record(core, &record);
            } else {
                let key = ListenerKey::new(record.name(), record.record_type());
                Self::alert_listeners(core, update, &key, &record);
            }
        }
    }

    /// `Core::NotifyNsecRecord`: an NSEC record says which types of a name do
    /// not exist. Removes the cached records of those types, and tells the
    /// listeners of them.
    fn notify_nsec_record(core: &Rc<RefCell<Core>>, record: &RecordParsed) {
        let Some(rdata) = record.rdata::<NsecRecordRdata>() else {
            debug_assert!(false, "an NSEC record has NSEC rdata");
            return;
        };
        let now = core.borrow().clock.now();
        let records_to_remove = core.borrow().cache.find_dns_records(0, record.name(), now);
        for record_to_remove in records_to_remove {
            if record_to_remove.record_type() == TYPE_NSEC {
                continue;
            }
            if !rdata.get_bit(record_to_remove.record_type()) {
                let removed = core.borrow_mut().cache.remove_record(&record_to_remove);
                debug_assert!(removed.is_some());
                if let Some(removed) = removed {
                    Self::on_record_removed(core, &removed);
                }
            }
        }

        let key = ListenerKey::new(record.name(), 0);
        let targets: Vec<Weak<ListenerState>> = {
            let core = core.borrow();
            core.listeners
                .range((Excluded(key.clone()), Unbounded))
                .take_while(|(listener_key, _)| listener_key.name_lowercase == key.name_lowercase)
                .filter(|(listener_key, _)| !rdata.get_bit(listener_key.type_))
                .flat_map(|(_, observers)| observers.iter().cloned())
                .collect()
        };
        for target in targets {
            if let Some(listener) = target.upgrade() {
                listener.alert_nsec_record();
            }
        }
    }

    /// `AlertListeners`: tells the listeners of `key` about `record`.
    fn alert_listeners(
        core: &Rc<RefCell<Core>>,
        update_type: UpdateType,
        key: &ListenerKey,
        record: &RecordParsed,
    ) {
        let targets = core
            .borrow()
            .listeners
            .get(key)
            .cloned()
            .unwrap_or_default();
        for target in targets {
            if let Some(listener) = target.upgrade() {
                listener.handle_record_update(update_type, record);
            }
        }
    }

    /// `AddListener`.
    fn add_listener(&mut self, listener: &Rc<ListenerState>) {
        let key = ListenerKey::new(&listener.name, listener.rrtype);
        self.listeners
            .entry(key)
            .or_default()
            .push(Rc::downgrade(listener));
    }

    /// `RemoveListener`: removes `listener`, and schedules the removal of the
    /// key if no listener is left.
    fn remove_listener(&mut self, listener: &Rc<ListenerState>) {
        let key = ListenerKey::new(&listener.name, listener.rrtype);
        let listener_ptr = Rc::as_ptr(listener);
        assert!(
            self.listeners.contains_key(&key),
            "the listener is not registered"
        );
        let Some(observers) = self.listeners.get_mut(&key) else {
            return;
        };
        observers.retain(|observer| !std::ptr::eq(observer.as_ptr(), listener_ptr));
        if observers.is_empty() {
            let weak = self.self_weak.clone();
            self.tasks.post(move || {
                if let Some(core) = weak.upgrade() {
                    Core::cleanup_observer_list(&core, &key);
                }
            });
        }
    }

    /// `CleanupObserverList`: removes the key of `key` if it has no listener.
    fn cleanup_observer_list(core: &Rc<RefCell<Core>>, key: &ListenerKey) {
        let mut core = core.borrow_mut();
        let empty = core
            .listeners
            .get(key)
            .is_some_and(|observers| observers.is_empty());
        if empty {
            core.listeners.remove(key);
        }
    }

    /// `ScheduleCleanup`: runs the cleanup at `cleanup`. `Time()` cancels it.
    fn schedule_cleanup(&mut self, cleanup: Time) {
        let mut cleanup = cleanup;
        if self.cache.is_cache_overfilled() {
            cleanup = self.clock.now();
        }
        if cleanup == self.scheduled_cleanup {
            return;
        }
        self.scheduled_cleanup = cleanup;
        self.cleanup_timer.borrow_mut().stop();
        if cleanup != Time::default() {
            let delay = (cleanup - self.clock.now()).max(TimeDelta::ZERO);
            let weak = self.self_weak.clone();
            self.cleanup_timer.borrow_mut().start(
                delay,
                Box::new(move || {
                    if let Some(core) = weak.upgrade() {
                        Core::do_cleanup(&core);
                    }
                }),
            );
        }
    }

    /// `DoCleanup`: removes the expired records, and schedules the next cleanup.
    ///
    /// As in C++, the listeners are told about each record while it is still
    /// in the cache, and the record is removed after that. No `RefCell` borrow
    /// of the core is held while they are told.
    fn do_cleanup(core: &Rc<RefCell<Core>>) {
        let now = core.borrow().clock.now();
        let keys = core.borrow().cache.cleanup_keys(now);
        if let Some(keys) = keys {
            for key in &keys {
                let record = core.borrow().cache.lookup_key(key);
                if let Some(record) = record {
                    Self::on_record_removed(core, &record);
                }
                core.borrow_mut().cache.erase_for_cleanup(key);
            }
            core.borrow_mut().cache.finish_cleanup();
        }
        let next_expiration = core.borrow().cache.next_expiration();
        core.borrow_mut().schedule_cleanup(next_expiration);
    }

    /// `OnRecordRemoved`: tells the listeners that `record` was removed.
    fn on_record_removed(core: &Rc<RefCell<Core>>, record: &RecordParsed) {
        let key = ListenerKey::new(record.name(), record.record_type());
        Self::alert_listeners(core, UpdateType::RecordRemoved, &key, record);
    }

    /// `QueryCache`: the cached records of `rrtype` and `name` that have not
    /// expired.
    fn query_cache(core: &Rc<RefCell<Core>>, rrtype: u32, name: &str) -> Vec<Rc<RecordParsed>> {
        let core = core.borrow();
        let now = core.clock.now();
        core.cache.find_dns_records(rrtype, name, now)
    }

    /// `cache_for_testing`.
    pub fn cache_for_testing(&mut self) -> &mut MDnsCache {
        &mut self.cache
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // `~Core` stops the cleanup timer.
        self.cleanup_timer.borrow_mut().stop();
    }
}

/// The state that the client shares with its listeners and transactions. They
/// hold it as a `Weak`, so that they do not keep the client alive.
struct ClientInner {
    clock: Rc<dyn Clock>,
    cleanup_timer: Rc<RefCell<dyn OneShotTimer>>,
    tasks: TaskQueue,
    histograms: Histograms,
    core: RefCell<Option<Rc<RefCell<Core>>>>,
}

impl ClientInner {
    /// `core()`: the core, while the client listens.
    fn core(&self) -> Option<Rc<RefCell<Core>>> {
        self.core.borrow().clone()
    }
}

/// `MDnsClientImpl`: an mDNS client over sockets from an [`MDnsSocketFactory`].
pub struct MDnsClientImpl {
    inner: Rc<ClientInner>,
}

impl MDnsClientImpl {
    /// `MDnsClientImpl()`: the clock and the timer of `tasks`.
    pub fn new(tasks: TaskQueue) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(tasks.clone());
        let timer: Rc<RefCell<dyn OneShotTimer>> =
            Rc::new(RefCell::new(TaskQueueTimer::new(tasks.clone())));
        Self::with_clock_and_timer(clock, timer, tasks)
    }

    /// `MDnsClientImpl(clock, cleanup_timer)`. `tasks` runs the refresh and
    /// timeout tasks of listeners and transactions.
    pub fn with_clock_and_timer(
        clock: Rc<dyn Clock>,
        cleanup_timer: Rc<RefCell<dyn OneShotTimer>>,
        tasks: TaskQueue,
    ) -> Self {
        Self {
            inner: Rc::new(ClientInner {
                clock,
                cleanup_timer,
                tasks,
                histograms: Histograms::default(),
                core: RefCell::new(None),
            }),
        }
    }

    /// `core()`: the core, while the client is listening.
    pub fn core(&self) -> Option<Rc<RefCell<Core>>> {
        self.inner.core()
    }

    /// The histograms that record the queries.
    pub fn histograms(&self) -> &Histograms {
        &self.inner.histograms
    }
}

impl Drop for MDnsClientImpl {
    fn drop(&mut self) {
        self.stop_listening();
    }
}

impl MDnsClient for MDnsClientImpl {
    fn create_listener(
        &mut self,
        rrtype: u16,
        name: &str,
        delegate: Rc<RefCell<dyn MDnsListenerDelegate>>,
    ) -> Box<dyn MDnsListener> {
        Box::new(MDnsListenerImpl::new(
            rrtype,
            name,
            Rc::downgrade(&self.inner),
            delegate,
        ))
    }

    fn create_transaction(
        &mut self,
        rrtype: u16,
        name: &str,
        flags: i32,
        callback: ResultCallback,
    ) -> Box<dyn MDnsTransaction> {
        Box::new(MDnsTransactionImpl::new(
            rrtype,
            name,
            flags,
            callback,
            Rc::downgrade(&self.inner),
        ))
    }

    fn start_listening(&mut self, factory: &mut dyn MDnsSocketFactory) -> i32 {
        debug_assert!(self.inner.core().is_none());
        let core = Core::new(
            Rc::clone(&self.inner.clock),
            Rc::clone(&self.inner.cleanup_timer),
            self.inner.tasks.clone(),
        );
        *self.inner.core.borrow_mut() = Some(Rc::clone(&core));
        let rv = Core::init(&core, factory);
        if rv != OK {
            debug_assert!(rv != ERR_IO_PENDING);
            let stopped = self.inner.core.borrow_mut().take();
            drop(stopped);
        }
        rv
    }

    fn stop_listening(&mut self) {
        let core = self.inner.core.borrow_mut().take();
        drop(core);
    }

    fn is_listening(&self) -> bool {
        self.inner.core().is_some()
    }
}

/// `MDnsListenerImpl`: a listener for the records of one name and type.
pub struct MDnsListenerImpl {
    state: Rc<ListenerState>,
}

/// The state of a listener, which the core reaches through a `Weak`.
pub struct ListenerState {
    rrtype: u16,
    name: String,
    clock: Rc<dyn Clock>,
    tasks: TaskQueue,
    histograms: Histograms,
    client: Weak<ClientInner>,
    delegate: Rc<RefCell<dyn MDnsListenerDelegate>>,
    self_weak: Weak<ListenerState>,
    last_update: Cell<Time>,
    ttl: Cell<u32>,
    started: Cell<bool>,
    active_refresh: Cell<bool>,
    /// The refresh tasks that are waiting to run.
    next_refresh: RefCell<Vec<TaskId>>,
}

impl MDnsListenerImpl {
    /// `MDnsListenerImpl(rrtype, name, clock, delegate, client)`.
    fn new(
        rrtype: u16,
        name: &str,
        client: Weak<ClientInner>,
        delegate: Rc<RefCell<dyn MDnsListenerDelegate>>,
    ) -> Self {
        let Some(inner) = client.upgrade() else {
            // A client that is gone cannot make listeners, so this one is
            // detached and never gets an update.
            return Self {
                state: Rc::new_cyclic(|weak| ListenerState {
                    rrtype,
                    name: name.to_owned(),
                    clock: Rc::new(TaskQueue::default()),
                    tasks: TaskQueue::default(),
                    histograms: Histograms::default(),
                    client,
                    delegate,
                    self_weak: weak.clone(),
                    last_update: Cell::new(Time::default()),
                    ttl: Cell::new(0),
                    started: Cell::new(false),
                    active_refresh: Cell::new(false),
                    next_refresh: RefCell::new(Vec::new()),
                }),
            };
        };
        let clock = Rc::clone(&inner.clock);
        let tasks = inner.tasks.clone();
        let histograms = inner.histograms.clone();
        Self {
            state: Rc::new_cyclic(|weak| ListenerState {
                rrtype,
                name: name.to_owned(),
                clock,
                tasks,
                histograms,
                client,
                delegate,
                self_weak: weak.clone(),
                last_update: Cell::new(Time::default()),
                ttl: Cell::new(0),
                started: Cell::new(false),
                active_refresh: Cell::new(false),
                next_refresh: RefCell::new(Vec::new()),
            }),
        }
    }

    /// `Start`: registers the listener with the core. Returns false if the
    /// client is not listening.
    pub fn start(&self) -> bool {
        debug_assert!(!self.state.started.get());
        self.state.started.set(true);
        let Some(core) = self.state.client_core() else {
            return false;
        };
        core.borrow_mut().add_listener(&self.state);
        true
    }

    /// `SetActiveRefresh`.
    pub fn set_active_refresh(&self, active_refresh: bool) {
        self.state.set_active_refresh(active_refresh);
    }

    /// `GetName`.
    pub fn get_name(&self) -> &str {
        &self.state.name
    }

    /// `GetType`.
    pub fn get_type(&self) -> u16 {
        self.state.rrtype
    }

    /// `delegate()`.
    pub fn delegate(&self) -> Rc<RefCell<dyn MDnsListenerDelegate>> {
        Rc::clone(&self.state.delegate)
    }

    /// `HandleRecordUpdate`.
    pub fn handle_record_update(&self, update_type: UpdateType, record: &RecordParsed) {
        self.state.handle_record_update(update_type, record);
    }

    /// `AlertNsecRecord`.
    pub fn alert_nsec_record(&self) {
        self.state.alert_nsec_record();
    }
}

impl Drop for MDnsListenerImpl {
    fn drop(&mut self) {
        if self.state.started.get() {
            self.state.cancel_refresh();
            if let Some(core) = self.state.client_core() {
                core.borrow_mut().remove_listener(&self.state);
            }
        }
    }
}

impl MDnsListener for MDnsListenerImpl {
    fn start(&mut self) -> bool {
        MDnsListenerImpl::start(self)
    }

    fn set_active_refresh(&mut self, active_refresh: bool) {
        MDnsListenerImpl::set_active_refresh(self, active_refresh);
    }

    fn get_name(&self) -> &str {
        MDnsListenerImpl::get_name(self)
    }

    fn get_type(&self) -> u16 {
        MDnsListenerImpl::get_type(self)
    }
}

impl ListenerState {
    /// The core of the client, while it listens.
    fn client_core(&self) -> Option<Rc<RefCell<Core>>> {
        self.client.upgrade()?.core()
    }

    /// `SetActiveRefresh`, on the state.
    fn set_active_refresh(&self, active_refresh: bool) {
        self.active_refresh.set(active_refresh);
        if self.started.get() {
            if !active_refresh {
                self.cancel_refresh();
            } else if self.last_update.get() != Time::default() {
                self.schedule_next_refresh();
            }
        }
    }

    /// `HandleRecordUpdate`: a record was added, changed, removed or not
    /// changed.
    fn handle_record_update(&self, update_type: UpdateType, record: &RecordParsed) {
        debug_assert!(self.started.get());
        if update_type != UpdateType::RecordRemoved {
            self.ttl.set(record.ttl());
            self.last_update.set(record.time_created());
            self.schedule_next_refresh();
        }
        let external = match update_type {
            UpdateType::RecordAdded => ListenerUpdateType::RecordAdded,
            UpdateType::RecordChanged => ListenerUpdateType::RecordChanged,
            UpdateType::RecordRemoved => ListenerUpdateType::RecordRemoved,
            UpdateType::NoChange => return,
        };
        self.delegate
            .borrow_mut()
            .on_record_update(external, record);
    }

    /// `AlertNsecRecord`.
    fn alert_nsec_record(&self) {
        debug_assert!(self.started.get());
        self.delegate
            .borrow_mut()
            .on_nsec_record(&self.name, u32::from(self.rrtype));
    }

    /// `ScheduleNextRefresh`: queries again at 85% and 95% of the TTL.
    fn schedule_next_refresh(&self) {
        debug_assert!(self.last_update.get() != Time::default());
        if !self.active_refresh.get() {
            return;
        }
        if self.ttl.get() == 0 {
            self.cancel_refresh();
            return;
        }
        self.cancel_refresh();

        let ttl = f64::from(self.ttl.get());
        let last_update = self.last_update.get();
        let refresh1 = last_update + refresh_delay(LISTENER_REFRESH_RATIO_1, ttl);
        let refresh2 = last_update + refresh_delay(LISTENER_REFRESH_RATIO_2, ttl);
        let delay1 = refresh1 - self.clock.now();
        self.post_refresh(delay1);
        let delay2 = refresh2 - self.clock.now();
        self.post_refresh(delay2);
        #[cfg(test)]
        {
            let now = self.clock.now_ticks();
            let due = (now + delay1.max(TimeDelta::ZERO)).min(now + delay2.max(TimeDelta::ZERO));
            LAST_REFRESH_DUE.with(|last| last.set(Some(due)));
        }
    }

    /// Posts a refresh that runs after `delay`.
    fn post_refresh(&self, delay: TimeDelta) {
        let weak = self.self_weak.clone();
        let id = self.tasks.post_delayed(delay, move || {
            if let Some(listener) = weak.upgrade() {
                listener.do_refresh();
            }
        });
        self.next_refresh.borrow_mut().push(id);
    }

    /// `CancelableRepeatingClosure::Cancel`: stops the pending refreshes.
    fn cancel_refresh(&self) {
        let ids = std::mem::take(&mut *self.next_refresh.borrow_mut());
        for id in ids {
            self.tasks.cancel(id);
        }
    }

    /// `DoRefresh`: sends a refresh query.
    fn do_refresh(&self) {
        record_query_metric(&self.histograms, MdnsQueryType::Refresh, &self.name);
        if let Some(core) = self.client_core() {
            Core::send_query(&core, self.rrtype, &self.name);
        }
    }
}

// The due time of the earlier of the refreshes that a listener scheduled last.
// The C++ test reads `NextMainThreadPendingTaskDelay()` from the task
// environment, which the chromium-base `TaskQueue` does not offer, so tests
// read this instead.
#[cfg(test)]
thread_local! {
    static LAST_REFRESH_DUE: Cell<Option<TimeTicks>> = const { Cell::new(None) };
}

/// `base::Milliseconds(base::Time::kMillisecondsPerSecond * ratio * ttl)`:
/// the delay of a refresh, truncated to whole milliseconds.
fn refresh_delay(ratio: f64, ttl: f64) -> TimeDelta {
    let milliseconds = 1000.0 * ratio * ttl;
    TimeDelta::from_millis(milliseconds as i64)
}

/// The delegate of the listener of a transaction. It holds the transaction as
/// a `Weak`.
struct TransactionDelegate {
    transaction: Weak<TransactionState>,
}

impl MDnsListenerDelegate for TransactionDelegate {
    fn on_record_update(&mut self, update: ListenerUpdateType, record: &RecordParsed) {
        if let Some(transaction) = self.transaction.upgrade() {
            transaction.on_record_update(update, record);
        }
    }

    fn on_nsec_record(&mut self, _name: &str, _rtype: u32) {
        if let Some(transaction) = self.transaction.upgrade() {
            transaction.trigger_callback(TransactionResult::Nsec, None);
        }
    }

    fn on_cache_purged(&mut self) {}
}

/// `MDnsTransactionImpl`: a one-time lookup of a record. The callback runs for
/// each record found, from the cache or the network.
pub struct MDnsTransactionImpl {
    state: Rc<TransactionState>,
}

/// The state of a transaction. Its owner is an [`MDnsTransactionImpl`].
pub struct TransactionState {
    rrtype: u16,
    name: String,
    flags: i32,
    tasks: TaskQueue,
    histograms: Histograms,
    client: Weak<ClientInner>,
    /// The callback. `None` once the transaction is over, as in C++
    /// `is_active()`.
    callback: RefCell<Option<ResultCallback>>,
    listener: RefCell<Option<MDnsListenerImpl>>,
    timeout: Cell<Option<TaskId>>,
    started: Cell<bool>,
    /// False once the owner is dropped. This is the `WeakPtr` check of C++.
    owner_alive: Cell<bool>,
    self_weak: Weak<TransactionState>,
}

impl MDnsTransactionImpl {
    /// `MDnsTransactionImpl`.
    fn new(
        rrtype: u16,
        name: &str,
        flags: i32,
        callback: ResultCallback,
        client: Weak<ClientInner>,
    ) -> Self {
        debug_assert!((flags & !transaction_flags::FLAG_MASK) == 0);
        debug_assert!(
            (flags & transaction_flags::QUERY_CACHE) != 0
                || (flags & transaction_flags::QUERY_NETWORK) != 0
        );
        let (tasks, histograms) = match client.upgrade() {
            Some(inner) => (inner.tasks.clone(), inner.histograms.clone()),
            None => (TaskQueue::default(), Histograms::default()),
        };
        Self {
            state: Rc::new_cyclic(|weak| TransactionState {
                rrtype,
                name: name.to_owned(),
                flags,
                tasks,
                histograms,
                client,
                callback: RefCell::new(Some(callback)),
                listener: RefCell::new(None),
                timeout: Cell::new(None),
                started: Cell::new(false),
                owner_alive: Cell::new(true),
                self_weak: weak.clone(),
            }),
        }
    }

    /// `Start`. Returns false if the query cannot be sent.
    pub fn start(&self) -> bool {
        self.state.start()
    }

    /// `GetName`.
    pub fn get_name(&self) -> &str {
        &self.state.name
    }

    /// `GetType`.
    pub fn get_type(&self) -> u16 {
        self.state.rrtype
    }
}

impl Drop for MDnsTransactionImpl {
    fn drop(&mut self) {
        self.state.owner_alive.set(false);
        self.state.cancel_timeout();
        let listener = self.state.listener.borrow_mut().take();
        drop(listener);
    }
}

impl MDnsTransaction for MDnsTransactionImpl {
    fn start(&mut self) -> bool {
        MDnsTransactionImpl::start(self)
    }

    fn get_name(&self) -> &str {
        MDnsTransactionImpl::get_name(self)
    }

    fn get_type(&self) -> u16 {
        MDnsTransactionImpl::get_type(self)
    }
}

impl TransactionState {
    /// `Start`, on the state.
    fn start(&self) -> bool {
        debug_assert!(!self.started.get());
        self.started.set(true);
        if self.flags & transaction_flags::QUERY_CACHE != 0 {
            self.serve_records_from_cache();
            if !self.owner_alive.get() || !self.is_active() {
                return true;
            }
        }
        if self.flags & transaction_flags::QUERY_NETWORK != 0 {
            return self.query_and_listen();
        }
        self.signal_transaction_over();
        true
    }

    /// `is_active()`: the callback has not been reset.
    fn is_active(&self) -> bool {
        self.callback.borrow().is_some()
    }

    /// `TriggerCallback`: runs the callback with `result`. A single-result
    /// transaction, and any result but a record, ends the transaction first.
    fn trigger_callback(&self, result: TransactionResult, record: Option<&RecordParsed>) {
        debug_assert!(self.started.get());
        if !self.is_active() {
            return;
        }
        let callback = self.callback.borrow().clone();
        let Some(callback) = callback else {
            return;
        };
        if self.flags & transaction_flags::SINGLE_RESULT != 0 || result != TransactionResult::Record
        {
            self.reset();
        }
        callback(result, record);
    }

    /// `Reset`: ends the transaction, and stops its listener and timeout.
    fn reset(&self) {
        let callback = self.callback.borrow_mut().take();
        drop(callback);
        let listener = self.listener.borrow_mut().take();
        drop(listener);
        self.cancel_timeout();
    }

    /// `timeout_.Cancel()`.
    fn cancel_timeout(&self) {
        if let Some(id) = self.timeout.take() {
            self.tasks.cancel(id);
        }
    }

    /// `OnRecordUpdate`: a record that was added or changed is a result.
    fn on_record_update(&self, update: ListenerUpdateType, record: &RecordParsed) {
        debug_assert!(self.started.get());
        if update == ListenerUpdateType::RecordAdded || update == ListenerUpdateType::RecordChanged
        {
            self.trigger_callback(TransactionResult::Record, Some(record));
        }
    }

    /// `CacheRecordFound`. C++ never calls it, so nothing here calls it either.
    pub fn cache_record_found(&self, record: &RecordParsed) {
        debug_assert!(self.started.get());
        self.on_record_update(ListenerUpdateType::RecordAdded, record);
    }

    /// `SignalTransactionOver`: the transaction has no more results.
    fn signal_transaction_over(&self) {
        debug_assert!(self.started.get());
        if self.flags & transaction_flags::SINGLE_RESULT != 0 {
            self.trigger_callback(TransactionResult::NoResults, None);
        } else {
            self.trigger_callback(TransactionResult::Done, None);
        }
    }

    /// `ServeRecordsFromCache`: reports the cached records. If there are none,
    /// an NSEC record in the cache can say that the name does not exist.
    fn serve_records_from_cache(&self) {
        let Some(core) = self.client_core() else {
            return;
        };
        let records = Core::query_cache(&core, u32::from(self.rrtype), &self.name);
        for record in &records {
            if !self.owner_alive.get() {
                break;
            }
            self.trigger_callback(TransactionResult::Record, Some(record.as_ref()));
        }

        if records.is_empty() {
            debug_assert!(self.owner_alive.get());
            let nsec_records = Core::query_cache(&core, u32::from(TYPE_NSEC), &self.name);
            if let Some(first) = nsec_records.first() {
                let Some(rdata) = first.rdata::<NsecRecordRdata>() else {
                    debug_assert!(false, "an NSEC record has NSEC rdata");
                    return;
                };
                if !rdata.get_bit(self.rrtype) {
                    self.trigger_callback(TransactionResult::Nsec, None);
                }
            }
        }
    }

    /// `QueryAndListen`: listens for the records, and sends the query.
    fn query_and_listen(&self) -> bool {
        let delegate: Rc<RefCell<dyn MDnsListenerDelegate>> =
            Rc::new(RefCell::new(TransactionDelegate {
                transaction: self.self_weak.clone(),
            }));
        let listener =
            MDnsListenerImpl::new(self.rrtype, &self.name, self.client.clone(), delegate);
        let listener_started = listener.start();
        *self.listener.borrow_mut() = Some(listener);
        if !listener_started {
            return false;
        }

        let Some(core) = self.client_core() else {
            debug_assert!(false, "the client listens while the transaction starts");
            return false;
        };
        record_query_metric(&self.histograms, MdnsQueryType::Initial, &self.name);
        if !Core::send_query(&core, self.rrtype, &self.name) {
            return false;
        }

        self.cancel_timeout();
        let weak = self.self_weak.clone();
        let id = self.tasks.post_delayed(TRANSACTION_TIMEOUT, move || {
            if let Some(transaction) = weak.upgrade() {
                transaction.signal_transaction_over();
            }
        });
        self.timeout.set(Some(id));
        true
    }

    /// The core of the client, while it listens.
    fn client_core(&self) -> Option<Rc<RefCell<Core>>> {
        self.client.upgrade()?.core()
    }
}

#[cfg(test)]
mod tests;
