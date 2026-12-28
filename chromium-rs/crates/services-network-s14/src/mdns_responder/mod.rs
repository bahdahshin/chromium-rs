// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/mdns_responder.{h,cc}`: the mDNS responder that
//! answers queries for the names that a client creates for IP addresses, and
//! the manager that owns the responders and the sockets.
//!
//! The Mojo interface is `network.mojom.MdnsResponder`. Each responder is bound
//! to one pipe. The pipe's target holds only a weak reference to the responder,
//! so the pipe does not keep the responder alive.

mod helper;
mod socket_handler;
#[cfg(test)]
mod tests;

/// The `network::mdns_helper` functions of the C++ file.
pub mod mdns_helper {
    pub use super::helper::{create_negative_response, create_resolution_response};
}

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::{Random, SystemRandom};
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::mdns_responder::MdnsResponder as MojomMdnsResponder;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::get_address_family;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s4::io_buffer::IOBufferWithSize;
use net_dns_s4::dns_query::DnsQuery;
use net_dns_s4::mdns_client::MDnsSocketFactory;
use net_http_s2::dns_names_util;

use self::helper::{
    create_negative_response, create_resolution_response, is_probe_query,
    query_type_and_address_family_are_compatible, DEFAULT_TTL_FOR_RECORD_WITH_HOSTNAME,
};
use self::socket_handler::SocketHandler;

/// RFC 6762, Section 8.3: the number of announcements sent for a new name.
const MIN_NUM_ANNOUNCEMENTS_TO_SEND: usize = 2;

/// `MdnsResponderManager::kManagerStartThrottleDelay`.
pub const MANAGER_START_THROTTLE_DELAY: TimeDelta = TimeDelta::from_secs(1);

/// `MdnsResponseSendOption::ResponseClass`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResponseClass {
    #[default]
    Unspecified,
    Announcement,
    ProbeResolution,
    RegularResolution,
    Negative,
    Goodbye,
}

/// `MdnsResponseSendOption`: options for sending one response. The options are
/// shared by the sends on all interfaces, as C++ shares the reference.
#[derive(Debug, Default)]
pub struct MdnsResponseSendOption {
    /// The interfaces to send on. An empty set denotes all interfaces.
    send_socket_handler_ids: BTreeSet<u16>,
    /// Names for rate limiting.
    names_for_rate_limit: BTreeSet<String>,
    /// The class of the response, which sets its rate limiting.
    klass: ResponseClass,
    /// The retries done for the same response after a send failure.
    num_send_retries_done: Cell<u8>,
}

impl MdnsResponseSendOption {
    /// Creates options for `klass`, with no interface and no name.
    pub fn new(klass: ResponseClass) -> Self {
        Self {
            klass,
            ..Self::default()
        }
    }

    /// Adds an interface to send on.
    pub fn add_send_socket_handler_id(&mut self, id: u16) {
        self.send_socket_handler_ids.insert(id);
    }

    /// Adds a name for rate limiting.
    pub fn add_name_for_rate_limit(&mut self, name: &str) {
        self.names_for_rate_limit.insert(name.to_owned());
    }

    /// The interfaces to send on. Empty means all of them.
    pub fn send_socket_handler_ids(&self) -> &BTreeSet<u16> {
        &self.send_socket_handler_ids
    }

    /// The names for rate limiting.
    pub fn names_for_rate_limit(&self) -> &BTreeSet<String> {
        &self.names_for_rate_limit
    }

    /// The class of the response.
    pub fn klass(&self) -> ResponseClass {
        self.klass
    }

    /// The retries done after a send failure.
    pub fn num_send_retries_done(&self) -> u8 {
        self.num_send_retries_done.get()
    }

    /// Counts one more retry of the response.
    pub(crate) fn increment_send_retries(&self) {
        self.num_send_retries_done
            .set(self.num_send_retries_done.get().wrapping_add(1));
    }
}

/// `MdnsResponderManager::NameGenerator`. The generated name must be no more
/// than 245 characters.
pub trait NameGenerator {
    /// `CreateName()`.
    fn create_name(&mut self) -> String;
}

/// The name generator that the manager uses by default: a random UUID, in
/// lowercase, as `base::Uuid::GenerateRandomV4()` gives.
struct RandomUuidNameGenerator;

impl NameGenerator for RandomUuidNameGenerator {
    fn create_name(&mut self) -> String {
        let mut bytes = [0u8; 16];
        let random = SystemRandom;
        for chunk in bytes.chunks_mut(8) {
            let value = random.next_u64().to_be_bytes();
            chunk.copy_from_slice(&value[..chunk.len()]);
        }
        // Version 4 and the RFC 4122 variant.
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        )
    }
}

/// `MdnsResponderManager::ServiceError`: used in histograms to measure the
/// health of the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceError {
    /// Fail to start the manager after all socket handlers fail to start.
    FailToStartManager = 0,
    /// Fail to create a responder after all socket handlers fail to start.
    FailToCreateResponder = 1,
    /// All socket handlers have failed on read errors.
    FatalSocketHandlerError = 2,
    /// An invalid IP address is given to register an mDNS name for.
    InvalidIpToRegisterName = 3,
    /// A record received from the network resolves an owned name to another
    /// address.
    ConflictingNameResolution = 4,
}

/// `MdnsResponderManager::SocketHandlerStartResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SocketHandlerStartResult {
    Unspecified,
    AllSuccess,
    PartialSuccess,
    AllFailure,
}

/// The shared state of a manager. Responders and socket handlers hold a weak
/// reference to it. Borrows of the cells are short, and are not held while a
/// responder, a handler or a callback runs.
pub(crate) struct ManagerCore {
    tick_clock: RefCell<TaskQueue>,
    socket_factory: RefCell<Box<dyn MDnsSocketFactory>>,
    socket_handler_by_id: RefCell<BTreeMap<u16, Rc<SocketHandler>>>,
    start_result: Cell<SocketHandlerStartResult>,
    names: RefCell<BTreeSet<String>>,
    name_generator: RefCell<Rc<RefCell<Box<dyn NameGenerator>>>>,
    responders: RefCell<BTreeMap<u64, Rc<MdnsResponder>>>,
    next_responder_id: Cell<u64>,
    /// The end of the throttling period for `start_if_needed`. Null if none.
    throttled_start_end: Cell<TimeTicks>,
    weak_self: Weak<ManagerCore>,
}

/// `network::MdnsResponderManager`. It creates the responders, which answer
/// queries for names, and it manages the sockets of all interfaces.
pub struct MdnsResponderManager {
    core: Rc<ManagerCore>,
}

impl MdnsResponderManager {
    /// Creates a manager that uses `socket_factory` for its sockets, and
    /// `tasks` for its clock and timers, and starts it.
    ///
    /// C++ uses the platform factory when none is given. That factory is not in
    /// any crate, so the caller supplies it.
    pub fn new(tasks: TaskQueue, socket_factory: Box<dyn MDnsSocketFactory>) -> Self {
        let core = Rc::new_cyclic(|weak_self| ManagerCore {
            tick_clock: RefCell::new(tasks),
            socket_factory: RefCell::new(socket_factory),
            socket_handler_by_id: RefCell::new(BTreeMap::new()),
            start_result: Cell::new(SocketHandlerStartResult::Unspecified),
            names: RefCell::new(BTreeSet::new()),
            name_generator: RefCell::new(Rc::new(RefCell::new(Box::new(RandomUuidNameGenerator)))),
            responders: RefCell::new(BTreeMap::new()),
            next_responder_id: Cell::new(0),
            throttled_start_end: Cell::new(TimeTicks::default()),
            weak_self: weak_self.clone(),
        });
        let manager = Self { core };
        manager.core.start_if_needed();
        manager
    }

    /// `CreateMdnsResponder`: creates a responder for the pipe. If the manager
    /// is not started, the pipe is closed.
    pub fn create_mdns_responder(&self, receiver: PendingReceiver<dyn MojomMdnsResponder>) {
        self.core.start_if_needed();
        let start_result = self.core.start_result.get();
        if start_result == SocketHandlerStartResult::Unspecified
            || start_result == SocketHandlerStartResult::AllFailure
        {
            // C++ `receiver = mojo::NullReceiver()`: the pipe is closed.
            drop(receiver);
            return;
        }
        let id = self.core.next_responder_id.get();
        self.core.next_responder_id.set(id + 1);
        let responder = MdnsResponder::new(id, receiver, self.core.weak_self.clone());
        self.core.responders.borrow_mut().insert(id, responder);
    }

    /// `AddName`: adds a name to the names of all responders. Returns false if
    /// it was already there.
    pub fn add_name(&self, name: &str) -> bool {
        self.core.add_name_for_responder(name)
    }

    /// `RemoveName`: removes a name. Returns true if it was there.
    pub fn remove_name(&self, name: &str) -> bool {
        self.core.remove_name_for_responder(name)
    }

    /// `Send`: sends the response on the interfaces of `option`, or on all
    /// interfaces if it names none. Returns true if it is scheduled on all of
    /// them.
    pub fn send(&self, buf: Rc<IOBufferWithSize>, option: Rc<MdnsResponseSendOption>) -> bool {
        self.core.send(buf, option)
    }

    /// `SetNameGeneratorForTesting`: changes the generator of all responders.
    pub fn set_name_generator_for_testing(&self, name_generator: Box<dyn NameGenerator>) {
        *self.core.name_generator.borrow_mut() = Rc::new(RefCell::new(name_generator));
        let generator = self.core.name_generator.borrow().clone();
        for responder in self.core.responders_snapshot() {
            responder.set_name_generator(Rc::clone(&generator));
        }
    }

    /// `name_generator()`: the generator that new responders use.
    pub fn name_generator(&self) -> Rc<RefCell<Box<dyn NameGenerator>>> {
        self.core.name_generator.borrow().clone()
    }

    /// `SetTickClockForTesting`: changes the clock and timers, and restarts the
    /// schedules of the sockets from now.
    pub fn set_tick_clock_for_testing(&self, tasks: TaskQueue) {
        *self.core.tick_clock.borrow_mut() = tasks.clone();
        for handler in self.core.handlers_snapshot() {
            handler.set_tick_clock_for_testing(tasks.clone());
        }
    }
}

impl Drop for MdnsResponderManager {
    /// The responders are destroyed before the manager. Each one sends its
    /// goodbye packets through the manager, which is still alive here.
    fn drop(&mut self) {
        let responders = std::mem::take(&mut *self.core.responders.borrow_mut());
        drop(responders);
    }
}

impl ManagerCore {
    /// The responders at this moment, in the order they were created.
    fn responders_snapshot(&self) -> Vec<Rc<MdnsResponder>> {
        self.responders.borrow().values().cloned().collect()
    }

    /// The socket handlers at this moment, by id.
    fn handlers_snapshot(&self) -> Vec<Rc<SocketHandler>> {
        self.socket_handler_by_id
            .borrow()
            .values()
            .cloned()
            .collect()
    }

    /// `AddName` of the manager, for a responder.
    fn add_name_for_responder(&self, name: &str) -> bool {
        self.names.borrow_mut().insert(name.to_owned())
    }

    /// `RemoveName` of the manager, for a responder.
    fn remove_name_for_responder(&self, name: &str) -> bool {
        self.names.borrow_mut().remove(name)
    }

    /// The current time of the clock.
    pub(crate) fn clock_now(&self) -> Time {
        self.tick_clock.borrow().now()
    }

    /// `StartIfNeeded`: starts the socket handlers, unless they are running or
    /// starting failed too recently.
    fn start_if_needed(&self) {
        let result = self.start_result.get();
        if result == SocketHandlerStartResult::AllSuccess
            || result == SocketHandlerStartResult::PartialSuccess
        {
            // Start not needed.
            return;
        }
        let now = self.tick_clock.borrow().now_ticks();
        let throttled_end = self.throttled_start_end.get();
        if !throttled_end.is_null() && now < throttled_end {
            // Attempts are throttled. Nothing to do for now.
            return;
        }
        self.throttled_start_end.set(TimeTicks::default());

        let sockets = {
            let mut sockets = Vec::new();
            self.socket_factory
                .borrow_mut()
                .create_sockets(&mut sockets);
            sockets
        };
        let tasks = self.tick_clock.borrow().clone();
        let mut next_available_id: u16 = 1;
        for socket in sockets {
            let handler = SocketHandler::new(
                next_available_id,
                socket,
                self.weak_self.clone(),
                tasks.clone(),
            );
            self.socket_handler_by_id
                .borrow_mut()
                .insert(next_available_id, handler);
            next_available_id += 1;
        }
        // Start to process untrusted input.
        for handler in self.handlers_snapshot() {
            let rv = handler.start();
            if rv != net_base_s2::net_error_list::OK {
                self.socket_handler_by_id.borrow_mut().remove(&handler.id());
            }
        }
        let num_started = self.socket_handler_by_id.borrow().len();
        if num_started == 0 {
            self.start_result.set(SocketHandlerStartResult::AllFailure);
            let now = self.tick_clock.borrow().now_ticks();
            self.throttled_start_end
                .set(now + MANAGER_START_THROTTLE_DELAY);
            return;
        }
        // The C++ comparison with `next_available_id` is kept as it is.
        if num_started == usize::from(next_available_id) {
            self.start_result.set(SocketHandlerStartResult::AllSuccess);
            return;
        }
        self.start_result
            .set(SocketHandlerStartResult::PartialSuccess);
    }

    /// `Send`: schedules the response on the interfaces of `option`.
    fn send(&self, buf: Rc<IOBufferWithSize>, option: Rc<MdnsResponseSendOption>) -> bool {
        let mut all_success = true;
        if option.send_socket_handler_ids.is_empty() {
            for handler in self.handlers_snapshot() {
                all_success &= handler.send(Rc::clone(&buf), Rc::clone(&option));
            }
            return all_success;
        }
        for id in option.send_socket_handler_ids.iter() {
            let handler = self.socket_handler_by_id.borrow().get(id).cloned();
            assert!(handler.is_some(), "no socket handler with this id");
            if let Some(handler) = handler {
                all_success &= handler.send(Rc::clone(&buf), Rc::clone(&option));
            }
        }
        all_success
    }

    /// `OnMojoConnectionError`: removes the responder. Its names are released
    /// when it is dropped.
    pub(crate) fn on_mojo_connection_error(&self, id: u64) {
        let responder = self.responders.borrow_mut().remove(&id);
        assert!(responder.is_some(), "the responder is not known");
        // Dropped after the borrow ends: dropping sends goodbye packets.
        drop(responder);
    }

    /// `HandleAddressNameConflictIfAny`: for each name with a resolution from
    /// outside, closes the responder that owns the name if the address differs.
    pub(crate) fn handle_address_name_conflict_if_any(
        &self,
        external_maps: &BTreeMap<String, BTreeSet<IPAddress>>,
    ) {
        for (name, addresses) in external_maps {
            let snapshot: Vec<(u64, Rc<MdnsResponder>)> = self
                .responders
                .borrow()
                .iter()
                .map(|(id, responder)| (*id, Rc::clone(responder)))
                .collect();
            for (id, responder) in snapshot {
                if responder.has_conflict_with_external_resolution(name, addresses) {
                    // The other side of the pipe sees the error, and may bind again
                    // to a responder that makes new names.
                    self.on_mojo_connection_error(id);
                    // Each name is owned by one responder: stop at the first conflict.
                    break;
                }
            }
        }
    }

    /// `OnMdnsQueryReceived`: every responder answers the query for its names.
    pub(crate) fn on_mdns_query_received(&self, query: &DnsQuery, recv_socket_handler_id: u16) {
        for responder in self.responders_snapshot() {
            responder.on_mdns_query_received(query, recv_socket_handler_id);
        }
    }

    /// `OnSocketHandlerReadError`: removes the handler that failed. If none is
    /// left, the manager is started again.
    pub(crate) fn on_socket_handler_read_error(&self, socket_handler_id: u16, result: i32) {
        debug_assert!(self.is_fatal_error(result));
        let handler = self
            .socket_handler_by_id
            .borrow_mut()
            .remove(&socket_handler_id);
        assert!(handler.is_some(), "the socket handler is not known");
        // Dropped after the borrow ends.
        drop(handler);
        let empty = self.socket_handler_by_id.borrow().is_empty();
        if empty {
            self.start_result.set(SocketHandlerStartResult::Unspecified);
            debug_assert!(self.throttled_start_end.get().is_null());
            self.start_if_needed();
        }
    }

    /// `IsFatalError`: every error except `ERR_MSG_TOO_BIG` and `ERR_IO_PENDING`
    /// is fatal. Results that are not errors are not fatal.
    pub(crate) fn is_fatal_error(&self, result: i32) -> bool {
        is_fatal_error(result)
    }
}

/// `MdnsResponderManager::IsFatalError`, which does not need the manager.
pub(crate) fn is_fatal_error(result: i32) -> bool {
    if result >= 0 {
        return false;
    }
    !(result == net_base_s2::net_error_list::ERR_MSG_TOO_BIG || result == ERR_IO_PENDING)
}

/// `MdnsResponder`: answers the mDNS queries for the names that a client
/// created for its addresses. It is bound to one Mojo pipe.
pub struct MdnsResponder {
    id: u64,
    manager: Weak<ManagerCore>,
    receiver: RefCell<Option<Receiver<dyn MojomMdnsResponder>>>,
    name_addr_map: RefCell<BTreeMap<String, IPAddress>>,
    name_refcount_map: RefCell<BTreeMap<String, u16>>,
    name_generator: RefCell<Rc<RefCell<Box<dyn NameGenerator>>>>,
}

/// The target of the pipe of a responder. It holds only a weak reference.
struct ResponderTarget {
    responder: Weak<MdnsResponder>,
}

/// Converts the mojom address, as the `IPAddress` traits `Read` does: an
/// address of 0, 4 or 16 bytes. Any other size is rejected.
fn ip_address_from_mojom(input: &MojomIPAddress) -> Option<IPAddress> {
    let size = input.address_bytes.len();
    if size != 0 && size != IPAddress::IPV4_ADDRESS_SIZE && size != IPAddress::IPV6_ADDRESS_SIZE {
        return None;
    }
    Some(IPAddress::new(&input.address_bytes))
}

impl MdnsResponder {
    /// Binds the pipe to a new responder, which is kept by the manager.
    fn new(
        id: u64,
        receiver: PendingReceiver<dyn MojomMdnsResponder>,
        manager: Weak<ManagerCore>,
    ) -> Rc<MdnsResponder> {
        let responder =
            Rc::new_cyclic(|weak_responder| {
                let generator = manager
                    .upgrade()
                    .map(|core| core.name_generator.borrow().clone());
                let target: Rc<dyn MojomMdnsResponder> = Rc::new(ResponderTarget {
                    responder: weak_responder.clone(),
                });
                let bound = receiver.bind(target);
                bound.set_disconnect_handler({
                    let manager = manager.clone();
                    move || {
                        if let Some(core) = manager.upgrade() {
                            core.on_mojo_connection_error(id);
                        }
                    }
                });
                MdnsResponder {
                    id,
                    manager: manager.clone(),
                    receiver: RefCell::new(Some(bound)),
                    name_addr_map: RefCell::new(BTreeMap::new()),
                    name_refcount_map: RefCell::new(BTreeMap::new()),
                    name_generator: RefCell::new(generator.unwrap_or_else(|| {
                        Rc::new(RefCell::new(Box::new(RandomUuidNameGenerator)))
                    })),
                }
            });
        responder
    }

    /// Sets the generator of this responder only. Used by the manager.
    fn set_name_generator(&self, generator: Rc<RefCell<Box<dyn NameGenerator>>>) {
        *self.name_generator.borrow_mut() = generator;
    }

    fn manager(&self) -> Option<Rc<ManagerCore>> {
        self.manager.upgrade()
    }

    /// `SetNameGeneratorForTesting` of one responder.
    pub fn set_name_generator_for_testing(&self, generator: Rc<RefCell<Box<dyn NameGenerator>>>) {
        self.set_name_generator(generator);
    }

    /// `CreateNameForAddress`.
    fn create_name_for_address(
        &self,
        address: &IPAddress,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        debug_assert!(address.is_valid() || address.empty());
        if !address.is_valid() {
            // Closes the pipe, and the responder with it.
            self.receiver.borrow_mut().take();
            if let Some(core) = self.manager() {
                core.on_mojo_connection_error(self.id);
            }
            return;
        }
        let Some(manager) = self.manager() else {
            return;
        };
        let found = self.find_name_created_for_address(address);
        let mut announcement_sched_at_least_once = false;
        let name = match found {
            None => {
                let generator = self.name_generator.borrow().clone();
                let name = format!("{}.local", generator.borrow_mut().create_name());
                // The name is owned by one responder only.
                let added = manager.add_name_for_responder(&name);
                debug_assert!(added);
                self.name_addr_map
                    .borrow_mut()
                    .insert(name.clone(), *address);
                debug_assert!(!self.name_refcount_map.borrow().contains_key(&name));
                self.name_refcount_map.borrow_mut().insert(name.clone(), 1);
                // RFC 6762, Section 8.3: announcements for a new name, paced by the
                // scheduler.
                let mut map_to_announce = BTreeMap::new();
                map_to_announce.insert(name.clone(), *address);
                let option = Rc::new(MdnsResponseSendOption::new(ResponseClass::Announcement));
                for _ in 0..MIN_NUM_ANNOUNCEMENTS_TO_SEND {
                    let scheduled = self.send_mdns_response(
                        create_resolution_response(
                            DEFAULT_TTL_FOR_RECORD_WITH_HOSTNAME,
                            &map_to_announce,
                        ),
                        Rc::clone(&option),
                    );
                    announcement_sched_at_least_once |= scheduled;
                    if !scheduled {
                        break;
                    }
                }
                name
            }
            Some(name) => {
                let mut refcounts = self.name_refcount_map.borrow_mut();
                debug_assert!(refcounts.contains_key(&name));
                let count = refcounts.entry(name.clone()).or_insert(0);
                *count = count.wrapping_add(1);
                name
            }
        };
        callback(name, announcement_sched_at_least_once);
    }

    /// `RemoveNameForAddress`.
    fn remove_name_for_address(&self, address: &IPAddress, callback: Box<dyn FnOnce(bool, bool)>) {
        debug_assert!(address.is_valid() || address.empty());
        let Some(name) = self.find_name_created_for_address(address) else {
            callback(false, false);
            return;
        };
        let refcount = {
            let mut refcounts = self.name_refcount_map.borrow_mut();
            let count = refcounts.entry(name.clone()).or_insert(0);
            *count = count.wrapping_sub(1);
            *count
        };
        let mut goodbye_scheduled = false;
        if refcount == 0 {
            let mut single = BTreeMap::new();
            if let Some(addr) = self.name_addr_map.borrow().get(&name) {
                single.insert(name.clone(), *addr);
            }
            goodbye_scheduled = self.send_goodbye_packet_for_name_address_map(&single);
            // The name was owned by this responder.
            if let Some(manager) = self.manager() {
                let removed = manager.remove_name_for_responder(&name);
                debug_assert!(removed);
            }
            self.name_refcount_map.borrow_mut().remove(&name);
            self.name_addr_map.borrow_mut().remove(&name);
        }
        debug_assert!(refcount == 0 || !goodbye_scheduled);
        callback(refcount == 0, goodbye_scheduled);
    }

    /// `OnMdnsQueryReceived`: answers the query for a name of this responder.
    pub(crate) fn on_mdns_query_received(&self, query: &DnsQuery, recv_socket_handler_id: u16) {
        // Only one question is supported in DnsQuery.
        let Some(qname) = query.qname() else {
            return;
        };
        let Some(dotted) = dns_names_util::network_to_dotted_name(qname, false) else {
            return;
        };
        let Ok(dotted_name) = String::from_utf8(dotted) else {
            // Generated names are ASCII, so no name matches.
            return;
        };
        let Some(address) = self.name_addr_map.borrow().get(&dotted_name).copied() else {
            return;
        };
        let Some(manager) = self.manager() else {
            return;
        };
        let mut map_to_respond = BTreeMap::new();
        map_to_respond.insert(dotted_name.clone(), address);
        let qtype = query.qtype().unwrap_or(0);
        let family = get_address_family(&address);
        let klass = if !query_type_and_address_family_are_compatible(qtype, family) {
            // The query asks for a record that does not exist for the name, so
            // a negative response is sent, rate limited per record.
            ResponseClass::Negative
        } else if is_probe_query(query) {
            ResponseClass::ProbeResolution
        } else {
            ResponseClass::RegularResolution
        };
        let mut option = MdnsResponseSendOption::new(klass);
        option.add_send_socket_handler_id(recv_socket_handler_id);
        option.add_name_for_rate_limit(&dotted_name);
        let option = Rc::new(option);
        if klass == ResponseClass::Negative {
            let buffer = create_negative_response(&map_to_respond);
            manager.send(buffer, option);
            return;
        }
        // Send the name resolution for the received query.
        let buffer =
            create_resolution_response(DEFAULT_TTL_FOR_RECORD_WITH_HOSTNAME, &map_to_respond);
        manager.send(buffer, option);
    }

    /// `HasConflictWithExternalResolution`: true if another resolution of the
    /// name of this responder is received from the network.
    pub(crate) fn has_conflict_with_external_resolution(
        &self,
        name: &str,
        external_mapped_addresses: &BTreeSet<IPAddress>,
    ) -> bool {
        debug_assert!(!external_mapped_addresses.is_empty());
        let map = self.name_addr_map.borrow();
        let Some(owned) = map.get(name) else {
            return false;
        };
        if external_mapped_addresses.len() == 1
            && external_mapped_addresses.iter().next() == Some(owned)
        {
            // An external response for an owned record.
            return false;
        }
        true
    }

    /// `SendMdnsResponse`.
    fn send_mdns_response(
        &self,
        response: Rc<IOBufferWithSize>,
        option: Rc<MdnsResponseSendOption>,
    ) -> bool {
        debug_assert_ne!(option.klass(), ResponseClass::Unspecified);
        match self.manager() {
            Some(manager) => manager.send(response, option),
            None => false,
        }
    }

    /// `SendGoodbyePacketForNameAddressMap`: RFC 6762, Section 10.1. A zero TTL
    /// clears the mapping in other hosts.
    fn send_goodbye_packet_for_name_address_map(
        &self,
        name_addr_map: &BTreeMap<String, IPAddress>,
    ) -> bool {
        if name_addr_map.is_empty() {
            return false;
        }
        let option = Rc::new(MdnsResponseSendOption::new(ResponseClass::Goodbye));
        let response = create_resolution_response(TimeDelta::ZERO, name_addr_map);
        self.send_mdns_response(response, option)
    }

    /// `FindNameCreatedForAddress`: the name that this responder created for
    /// `address`, if any.
    fn find_name_created_for_address(&self, address: &IPAddress) -> Option<String> {
        let map = self.name_addr_map.borrow();
        let mut found = None;
        for (name, addr) in map.iter() {
            if addr == address {
                debug_assert!(found.is_none());
                found = Some(name.clone());
            }
        }
        found
    }
}

impl Drop for MdnsResponder {
    /// Removes the names of this responder, and sends goodbye packets for them.
    fn drop(&mut self) {
        let map = std::mem::take(&mut *self.name_addr_map.borrow_mut());
        if let Some(manager) = self.manager() {
            for name in map.keys() {
                let removed = manager.remove_name_for_responder(name);
                debug_assert!(removed);
            }
        }
        self.send_goodbye_packet_for_name_address_map(&map);
    }
}

impl MojomMdnsResponder for ResponderTarget {
    fn create_name_for_address(
        &self,
        address: MojomIPAddress,
        callback: Box<dyn FnOnce(String, bool)>,
    ) {
        let Some(responder) = self.responder.upgrade() else {
            return;
        };
        match ip_address_from_mojom(&address) {
            Some(address) => responder.create_name_for_address(&address, callback),
            // A message that does not read is a bad message: the pipe is closed.
            None => responder.close_pipe(),
        }
    }

    fn remove_name_for_address(
        &self,
        address: MojomIPAddress,
        callback: Box<dyn FnOnce(bool, bool)>,
    ) {
        let Some(responder) = self.responder.upgrade() else {
            return;
        };
        match ip_address_from_mojom(&address) {
            Some(address) => responder.remove_name_for_address(&address, callback),
            None => responder.close_pipe(),
        }
    }
}

impl MdnsResponder {
    /// Closes the pipe of a responder whose message was bad, and removes it.
    fn close_pipe(&self) {
        self.receiver.borrow_mut().take();
        if let Some(core) = self.manager() {
            core.on_mojo_connection_error(self.id);
        }
    }
}

#[cfg(test)]
mod fatal_error_tests {
    use super::is_fatal_error;
    use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, ERR_MSG_TOO_BIG};

    /// `MdnsResponderManager::IsFatalError`: only non-negative results, and
    /// `ERR_MSG_TOO_BIG` and `ERR_IO_PENDING`, are not fatal.
    #[test]
    fn only_errors_other_than_too_big_and_pending_are_fatal() {
        assert!(!is_fatal_error(0));
        assert!(!is_fatal_error(1500));
        assert!(!is_fatal_error(ERR_IO_PENDING));
        assert!(!is_fatal_error(ERR_MSG_TOO_BIG));
        assert!(is_fatal_error(ERR_FAILED));
    }
}
