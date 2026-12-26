// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/address_sorter_posix.{h,cc}` and of
//! `AddressSorter::CreateAddressSorter()` as the POSIX build defines it.
//!
//! The sorter orders destinations by the RFC 3484 rules, as revised. It takes
//! the source address of each destination from a UDP socket that is connected
//! to it, so the socket factory is supplied by the caller. The source
//! addresses and their policy come from the address map of
//! [`NetworkChangeNotifier`], as the Linux and ChromeOS code reads it.
//!
//! The C++ `ConnectPredictor` is not ported. The sorter takes it as the
//! [`ConnectPredictor`] trait, with the two methods the sorter calls.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use net_base_s1::ip_address::{
    common_prefix_length, convert_ipv4_to_ipv4_mapped_ipv6, ip_address_matches_prefix, IPAddress,
};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_errors::{ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::network_change_notifier::{
    IPAddressChangeType, IPAddressObserver, NetworkChangeNotifier,
};
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s1::client_socket_factory::ClientSocketFactory;
use net_socket_s1::datagram_client_socket::DatagramClientSocket;
use net_socket_s1::datagram_socket::BindType;

use crate::dns::address_sorter::{AddressSorter, CallbackType};

/// `IFA_F_DEPRECATED` of `<linux/if_addr.h>`.
const IFA_F_DEPRECATED: u8 = 0x20;
/// `IFA_F_HOMEADDRESS` of `<linux/if_addr.h>`.
const IFA_F_HOMEADDRESS: u8 = 0x10;

/// `AddressSorterPosix::PolicyEntry`: a generic policy entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolicyEntry {
    /// The prefix. IPv4 addresses must be mapped to IPv6.
    pub prefix: [u8; 16],
    pub prefix_length: u32,
    pub value: u32,
}

/// `AddressSorterPosix::PolicyTable`.
pub type PolicyTable = Vec<PolicyEntry>;

/// `AddressSorterPosix::AddressScope`. The C++ enum is an integer, and a
/// scope taken from an IPv6 address can be any value of its four bits, so the
/// scope is a number here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AddressScope(pub u32);

impl AddressScope {
    pub const SCOPE_UNDEFINED: AddressScope = AddressScope(0);
    pub const SCOPE_NODELOCAL: AddressScope = AddressScope(1);
    pub const SCOPE_LINKLOCAL: AddressScope = AddressScope(2);
    pub const SCOPE_SITELOCAL: AddressScope = AddressScope(5);
    pub const SCOPE_ORGLOCAL: AddressScope = AddressScope(8);
    pub const SCOPE_GLOBAL: AddressScope = AddressScope(14);
}

/// `AddressSorterPosix::SourceAddressInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SourceAddressInfo {
    /// Values read from the policy tables.
    pub scope: AddressScope,
    pub label: u32,

    /// Values from the OS. They matter only if more than one source address is
    /// used.
    pub prefix_length: usize,
    /// Deprecated, rather than preferred (RFC 4862).
    pub deprecated: bool,
    /// Home, rather than care-of (RFC 6275).
    pub home: bool,
    pub native: bool,
}

/// `AddressSorterPosix::SourceAddressMap`.
pub type SourceAddressMap = BTreeMap<IPAddress, SourceAddressInfo>;

/// `ConnectPredictor::ConnectResult`: the outcome of a connection that the
/// predictor knows about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectResult {
    /// A net error code.
    pub rv: i32,
    /// The source address that the connection used.
    pub source_address: IPAddress,
}

/// The part of the C++ `ConnectPredictor` that the sorter uses. The class is not
/// ported.
pub trait ConnectPredictor {
    /// `GetPartition(target_network, anonymization_key)`: the predictions for one
    /// network and key. `None` when the predictor has no partition for them.
    fn get_partition(
        &self,
        target_network: NetworkHandle,
        anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<Weak<dyn ConnectPredictorPartition>>;
}

/// `ConnectPredictor::Partition`, the part that the sorter uses. The methods take
/// `&self`, so an implementation keeps its state in cells.
pub trait ConnectPredictorPartition {
    /// `Predict(address)`: the result of a connection to `address`, if it is known.
    fn predict(&self, address: &IPAddress) -> Option<ConnectResult>;

    /// `RecordResult(address, result)`.
    fn record_result(&self, address: &IPAddress, result: ConnectResult);
}

/// The state of one `AddressSorterPosix`, shared with its sort contexts and its
/// observer through `Rc` and `Weak`.
struct SorterInner {
    socket_factory: Rc<dyn ClientSocketFactory>,
    connect_predictor: Option<Box<dyn ConnectPredictor>>,
    /// `source_map_`. Mutable, to fill in source addresses that the OS has not
    /// reported yet.
    source_map: RefCell<SourceAddressMap>,
    precedence_table: PolicyTable,
    label_table: PolicyTable,
    ipv4_scope_table: PolicyTable,
    /// `sort_contexts_`: the sorts that are not finished, by id.
    sort_contexts: RefCell<BTreeMap<u64, Rc<RefCell<SortContext>>>>,
    next_context_id: Cell<u64>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

/// `AddressSorterPosix::SortContext`: the state of one `Sort()` that completes
/// asynchronously.
struct SortContext {
    id: u64,
    num_endpoints: usize,
    num_completed: usize,
    connect_calls_made: usize,
    sort_list: Vec<DestinationInfo>,
    target_network: NetworkHandle,
    callback: Option<CallbackType>,
    sorter: Weak<SorterInner>,
    partition: Option<Weak<dyn ConnectPredictorPartition>>,
    start_time: TimeTicks,
}

/// `DestinationInfo`: one destination of a sort.
struct DestinationInfo {
    endpoint: IPEndPoint,
    scope: AddressScope,
    precedence: u32,
    label: u32,
    src: SourceAddressInfo,
    socket: Option<Box<dyn DatagramClientSocket>>,
    common_prefix_length: usize,
    failed: bool,
    source_address: Option<IPAddress>,
}

/// `AddressSorterPosix`: sorts endpoints by RFC 3484, with the connections made
/// by UDP sockets. It is not thread-safe, and it completes each sort on the
/// thread of the caller or of the socket that finishes last.
pub struct AddressSorterPosix {
    inner: Rc<SorterInner>,
    /// The observer of the IP address changes, which is registered with
    /// [`NetworkChangeNotifier`] while this sorter lives.
    ip_observer: Rc<dyn IPAddressObserver>,
}

/// The observer that the sorter registers. It holds the sorter weakly, so the
/// registration does not keep the sorter alive.
struct SorterIpObserver {
    sorter: Weak<SorterInner>,
}

impl IPAddressObserver for SorterIpObserver {
    fn on_ip_address_changed(&self, _change_type: IPAddressChangeType) {
        if let Some(sorter) = self.sorter.upgrade() {
            sorter.on_ip_address_changed();
        }
    }
}

/// `AddressSorter::CreateAddressSorter()` for POSIX. The C++ function takes the
/// socket factory from `ClientSocketFactory::GetDefaultFactory()`, and the
/// histogram recorder and clock from the process. Here the caller supplies all
/// three.
///
/// No connect predictor is given. The C++ one is created only when
/// `kAddressSorterConnectCache` is enabled, which is off by default on Linux.
pub fn create_address_sorter(
    socket_factory: Rc<dyn ClientSocketFactory>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
) -> Box<dyn AddressSorter> {
    Box::new(AddressSorterPosix::new(
        socket_factory,
        None,
        histograms,
        clock,
    ))
}

impl AddressSorterPosix {
    /// `AddressSorterPosix(socket_factory)`. The C++ constructor creates the
    /// connect predictor itself. Here the caller gives it, or `None`.
    ///
    /// The sorter registers for IP address changes, and reads the current
    /// address map once.
    pub fn new(
        socket_factory: Rc<dyn ClientSocketFactory>,
        connect_predictor: Option<Box<dyn ConnectPredictor>>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let inner = Rc::new(SorterInner {
            socket_factory,
            connect_predictor,
            source_map: RefCell::new(BTreeMap::new()),
            precedence_table: load_policy(&DEFAULT_PRECEDENCE_TABLE),
            label_table: load_policy(&DEFAULT_LABEL_TABLE),
            ipv4_scope_table: load_policy(&DEFAULT_IPV4_SCOPE_TABLE),
            sort_contexts: RefCell::new(BTreeMap::new()),
            next_context_id: Cell::new(0),
            histograms,
            clock,
        });
        let ip_observer: Rc<dyn IPAddressObserver> = Rc::new(SorterIpObserver {
            sorter: Rc::downgrade(&inner),
        });
        NetworkChangeNotifier::add_ip_address_observer(&ip_observer);
        inner.on_ip_address_changed();
        Self { inner, ip_observer }
    }
}

impl Drop for AddressSorterPosix {
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_ip_address_observer(&self.ip_observer);
    }
}

impl AddressSorter for AddressSorterPosix {
    fn sort(
        &self,
        endpoints: &[IPEndPoint],
        anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        callback: CallbackType,
    ) {
        sort_endpoints(
            &self.inner,
            endpoints,
            anonymization_key,
            target_network,
            callback,
        );
    }
}

/// The default policy table. RFC 3484, section 2.1.
const DEFAULT_PRECEDENCE_TABLE: [PolicyEntry; 9] = [
    // ::1/128 -- loopback
    entry(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 128, 50),
    // ::/0 -- any
    entry(&[], 0, 40),
    // ::ffff:0:0/96 -- IPv4 mapped
    entry(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF], 96, 35),
    // 2002::/16 -- 6to4
    entry(&[0x20, 0x02], 16, 30),
    // 2001::/32 -- Teredo
    entry(&[0x20, 0x01, 0, 0], 32, 5),
    // fc00::/7 -- unique local address
    entry(&[0xFC], 7, 3),
    // ::/96 -- IPv4 compatible
    entry(&[0; 12], 96, 1),
    // fec0::/10 -- site-local expanded scope
    entry(&[0xFE, 0xC0], 10, 1),
    // 3ffe::/16 -- 6bone
    entry(&[0x3F, 0xFE], 16, 1),
];

const DEFAULT_LABEL_TABLE: [PolicyEntry; 9] = [
    // ::1/128 -- loopback
    entry(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 128, 0),
    // ::/0 -- any
    entry(&[], 0, 1),
    // ::ffff:0:0/96 -- IPv4 mapped
    entry(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF], 96, 4),
    // 2002::/16 -- 6to4
    entry(&[0x20, 0x02], 16, 2),
    // 2001::/32 -- Teredo
    entry(&[0x20, 0x01, 0, 0], 32, 5),
    // fc00::/7 -- unique local address
    entry(&[0xFC], 7, 13),
    // ::/96 -- IPv4 compatible
    entry(&[0; 12], 96, 3),
    // fec0::/10 -- site-local expanded scope
    entry(&[0xFE, 0xC0], 10, 11),
    // 3ffe::/16 -- 6bone
    entry(&[0x3F, 0xFE], 16, 12),
];

/// The default mapping of IPv4 addresses to scope.
const DEFAULT_IPV4_SCOPE_TABLE: [PolicyEntry; 3] = [
    entry(
        &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0x7F],
        104,
        AddressScope::SCOPE_LINKLOCAL.0,
    ),
    entry(
        &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xA9, 0xFE],
        112,
        AddressScope::SCOPE_LINKLOCAL.0,
    ),
    entry(&[], 0, AddressScope::SCOPE_GLOBAL.0),
];

/// Makes a policy entry from the bytes of its prefix, which are filled with
/// zeros up to 16 bytes.
const fn entry(prefix: &[u8], prefix_length: u32, value: u32) -> PolicyEntry {
    let mut bytes = [0u8; 16];
    let mut i = 0;
    while i < prefix.len() && i < bytes.len() {
        bytes[i] = prefix[i];
        i += 1;
    }
    PolicyEntry {
        prefix: bytes,
        prefix_length,
        value,
    }
}

/// `LoadPolicy`: a copy of `table`, sorted by decreasing prefix length, so that
/// the longest matching prefix comes first.
fn load_policy(table: &[PolicyEntry]) -> PolicyTable {
    let mut result = table.to_vec();
    result.sort_by_key(|entry| std::cmp::Reverse(entry.prefix_length));
    result
}

/// `GetPolicyValue`: the value of the first entry of `table` whose prefix matches
/// `address`. An IPv4 address is looked up as its IPv4-mapped IPv6 address.
///
/// The C++ code hits `NOTREACHED()` when no entry matches. The tables end with
/// an entry for `::/0`, so that happens only for an address of neither family,
/// and here the result is zero.
fn get_policy_value(table: &PolicyTable, address: &IPAddress) -> u32 {
    if address.is_ipv4() {
        return match convert_ipv4_to_ipv4_mapped_ipv6(address) {
            Some(mapped) => get_policy_value(table, &mapped),
            None => 0,
        };
    }
    for entry in table {
        let prefix = IPAddress::from_ipv6(entry.prefix);
        if ip_address_matches_prefix(address, &prefix, entry.prefix_length as usize) {
            return entry.value;
        }
    }
    0
}

/// The byte at `index` of `address`, or zero past its end.
fn byte_at(address: &IPAddress, index: usize) -> u8 {
    address.bytes().span().get(index).copied().unwrap_or(0)
}

fn is_ipv6_multicast(address: &IPAddress) -> bool {
    byte_at(address, 0) == 0xFF
}

fn ipv6_multicast_scope(address: &IPAddress) -> AddressScope {
    AddressScope(u32::from(byte_at(address, 1) & 0x0F))
}

fn is_ipv6_loopback(address: &IPAddress) -> bool {
    *address == IPAddress::ipv6_localhost()
}

fn is_ipv6_link_local(address: &IPAddress) -> bool {
    // IN6_IS_ADDR_LINKLOCAL
    byte_at(address, 0) == 0xFE && (byte_at(address, 1) & 0xC0) == 0x80
}

fn is_ipv6_site_local(address: &IPAddress) -> bool {
    // IN6_IS_ADDR_SITELOCAL
    byte_at(address, 0) == 0xFE && (byte_at(address, 1) & 0xC0) == 0xC0
}

/// `GetScope`: the scope of `address`. An address of neither family gives
/// `SCOPE_UNDEFINED`, where the C++ code hits `NOTREACHED()`.
fn get_scope(ipv4_scope_table: &PolicyTable, address: &IPAddress) -> AddressScope {
    if address.is_ipv6() {
        if is_ipv6_multicast(address) {
            ipv6_multicast_scope(address)
        } else if is_ipv6_loopback(address) || is_ipv6_link_local(address) {
            AddressScope::SCOPE_LINKLOCAL
        } else if is_ipv6_site_local(address) {
            AddressScope::SCOPE_SITELOCAL
        } else {
            AddressScope::SCOPE_GLOBAL
        }
    } else if address.is_ipv4() {
        AddressScope(get_policy_value(ipv4_scope_table, address))
    } else {
        AddressScope::SCOPE_UNDEFINED
    }
}

/// `CompareDestinations`: whether `dst_a` should precede `dst_b`. RFC 3484,
/// section 6.
fn should_precede(dst_a: &DestinationInfo, dst_b: &DestinationInfo) -> bool {
    // Rule 1: Avoid unusable destinations.
    // Nothing to do here because unusable destinations are already filtered out.

    // Rule 2: Prefer matching scope.
    let scope_match1 = dst_a.src.scope == dst_a.scope;
    let scope_match2 = dst_b.src.scope == dst_b.scope;
    if scope_match1 != scope_match2 {
        return scope_match1;
    }

    // Rule 3: Avoid deprecated addresses.
    if dst_a.src.deprecated != dst_b.src.deprecated {
        return !dst_a.src.deprecated;
    }

    // Rule 4: Prefer home addresses.
    if dst_a.src.home != dst_b.src.home {
        return dst_a.src.home;
    }

    // Rule 5: Prefer matching label.
    let label_match1 = dst_a.src.label == dst_a.label;
    let label_match2 = dst_b.src.label == dst_b.label;
    if label_match1 != label_match2 {
        return label_match1;
    }

    // Rule 6: Prefer higher precedence.
    if dst_a.precedence != dst_b.precedence {
        return dst_a.precedence > dst_b.precedence;
    }

    // Rule 7: Prefer native transport.
    if dst_a.src.native != dst_b.src.native {
        return dst_a.src.native;
    }

    // Rule 8: Prefer smaller scope.
    if dst_a.scope != dst_b.scope {
        return dst_a.scope < dst_b.scope;
    }

    // Rule 9: Use longest matching prefix. Only for matching address families.
    if dst_a.endpoint.address().size() == dst_b.endpoint.address().size()
        && dst_a.common_prefix_length != dst_b.common_prefix_length
    {
        return dst_a.common_prefix_length > dst_b.common_prefix_length;
    }

    // Rule 10: Leave the order unchanged. The stable sort keeps it.
    false
}

/// `std::stable_sort` with the order of [`should_precede`]. Rule 9 compares
/// only destinations of one family, so that order is not transitive across the
/// two families. An insertion sort gives a defined, stable result in that case
/// too. It is the same result as `std::stable_sort` when the order is a strict
/// weak ordering.
fn stable_sort_destinations(list: &mut [DestinationInfo]) {
    for i in 1..list.len() {
        let mut j = i;
        while j > 0 && should_precede(&list[j], &list[j - 1]) {
            list.swap(j, j - 1);
            j -= 1;
        }
    }
}

/// `Sort`: starts a sort of `endpoints`. The callback runs when every connection
/// has finished, which can be before this function returns.
fn sort_endpoints(
    inner: &Rc<SorterInner>,
    endpoints: &[IPEndPoint],
    anonymization_key: &NetworkAnonymizationKey,
    target_network: NetworkHandle,
    callback: CallbackType,
) {
    let partition = inner
        .connect_predictor
        .as_ref()
        .and_then(|predictor| predictor.get_partition(target_network, anonymization_key));
    let strong_partition = partition.as_ref().and_then(Weak::upgrade);
    let start_time = inner.clock.now_ticks();
    let id = inner.next_context_id.get();
    inner.next_context_id.set(id.wrapping_add(1));
    let ctx = Rc::new(RefCell::new(SortContext {
        id,
        num_endpoints: endpoints.len(),
        num_completed: 0,
        connect_calls_made: 0,
        sort_list: Vec::new(),
        target_network,
        callback: Some(callback),
        sorter: Rc::downgrade(inner),
        partition,
        start_time,
    }));
    inner.sort_contexts.borrow_mut().insert(id, Rc::clone(&ctx));

    for endpoint in endpoints {
        let address = endpoint.address();
        let info = DestinationInfo {
            endpoint: endpoint.clone(),
            scope: get_scope(&inner.ipv4_scope_table, address),
            precedence: get_policy_value(&inner.precedence_table, address),
            label: get_policy_value(&inner.label_table, address),
            src: SourceAddressInfo::default(),
            socket: None,
            common_prefix_length: 0,
            failed: false,
            source_address: None,
        };

        if let Some(predictor_partition) = &strong_partition {
            if let Some(result) = predictor_partition.predict(address) {
                use_cache_result_with_info(&ctx, info, result);
                continue;
            }
        }

        connect_with_info(inner, &ctx, info);
    }
}

/// `SortContext::ConnectWithInfo`: connects a UDP socket to the destination, and
/// records the result when it is known.
fn connect_with_info(
    inner: &Rc<SorterInner>,
    ctx: &Rc<RefCell<SortContext>>,
    info: DestinationInfo,
) {
    let target_network = ctx.borrow().target_network;
    let mut socket = inner.socket_factory.create_datagram_client_socket(
        BindType::DefaultBind,
        target_network,
        None,
        &NetLogSource::default(),
    );
    let mut dest = info.endpoint.clone();
    // Even though no packets are sent, cannot use port 0 in Connect.
    if dest.port() == 0 {
        dest = IPEndPoint::new(*dest.address(), 80, None);
    }
    let index = {
        let mut c = ctx.borrow_mut();
        c.sort_list.push(info);
        c.sort_list.len() - 1
    };
    // The socket is held here while it connects, so that no borrow of the
    // context is held during the call. The callback holds the context weakly,
    // since the context owns the socket.
    let weak_ctx = Rc::downgrade(ctx);
    let callback: CompletionOnceCallback = Box::new(move |rv: i32| {
        if let Some(ctx) = weak_ctx.upgrade() {
            record_connect_result(&ctx, index, rv);
        }
    });
    let rv = socket.connect_async(&dest, callback);
    {
        let mut c = ctx.borrow_mut();
        c.connect_calls_made += 1;
        // The index is valid: entries leave the list only when every
        // connection has finished, and this one has not.
        if let Some(info) = c.sort_list.get_mut(index) {
            info.socket = Some(socket);
        }
    }
    if rv != ERR_IO_PENDING {
        record_connect_result(ctx, index, rv);
    }
}

/// `SortContext::UseCacheResultWithInfo`: records a destination whose result the
/// connect predictor knows.
fn use_cache_result_with_info(
    ctx: &Rc<RefCell<SortContext>>,
    mut info: DestinationInfo,
    result: ConnectResult,
) {
    if result.rv == OK {
        info.source_address = Some(result.source_address);
    } else {
        info.failed = true;
    }
    let index = {
        let mut c = ctx.borrow_mut();
        c.sort_list.push(info);
        c.sort_list.len() - 1
    };
    record_connect_result(ctx, index, result.rv);
}

/// `RecordConnectResult` and `RecordConnectResultWithInfo`: records the result of
/// the connection to the destination at `index`, and finishes the sort when it
/// was the last one.
fn record_connect_result(ctx: &Rc<RefCell<SortContext>>, index: usize, rv: i32) {
    let Some(inner) = ctx.borrow().sorter.upgrade() else {
        // The sorter is gone, so its sorts are gone too.
        return;
    };
    let predictor_record = {
        let mut guard = ctx.borrow_mut();
        let c: &mut SortContext = &mut guard;
        c.num_completed += 1;
        let partition = c.partition.as_ref().and_then(Weak::upgrade);
        let Some(info) = c.sort_list.get_mut(index) else {
            return;
        };
        let mut rv = rv;
        if rv == OK {
            if info.source_address.is_none() {
                assert!(
                    info.socket.is_some(),
                    "a destination has its socket while it connects"
                );
                if let Some(socket) = info.socket.as_ref() {
                    match socket.get_local_address() {
                        Ok(src) => info.source_address = Some(*src.address()),
                        Err(error) => {
                            rv = error;
                            info.failed = true;
                        }
                    }
                }
            }
        } else {
            info.failed = true;
        }

        partition.map(|partition| {
            (
                partition,
                *info.endpoint.address(),
                ConnectResult {
                    rv,
                    source_address: info.source_address.unwrap_or_default(),
                },
            )
        })
    };
    if let Some((partition, address, result)) = predictor_record {
        partition.record_result(&address, result);
    }
    maybe_finish_sort(ctx, &inner);
}

/// `SortContext::MaybeFinishSort`: when every connection has finished, sorts the
/// destinations that did not fail, and runs the callback.
fn maybe_finish_sort(ctx: &Rc<RefCell<SortContext>>, inner: &Rc<SorterInner>) {
    let (sorted, callback, id, sort_list) = {
        let mut guard = ctx.borrow_mut();
        let c: &mut SortContext = &mut guard;
        // Sort the list of endpoints only after each Connect call has been made.
        if c.num_completed != c.num_endpoints {
            return;
        }

        inner.histograms.record(
            "Net.DNS.AddressSorterPosix.ConnectCalls",
            c.connect_calls_made as i64,
        );

        {
            let source_map = inner.source_map.borrow();
            for info in c.sort_list.iter_mut() {
                if info.failed {
                    continue;
                }

                assert!(
                    info.source_address.is_some(),
                    "a destination that did not fail has a source address"
                );
                let src_address = info.source_address.unwrap_or_default();

                // |src_address| may not be in the map if the OS has not been
                // read since it was assigned. It is filled in from the policy
                // tables, and the cache is cleared when the map changes.
                info.src = source_map.get(&src_address).copied().unwrap_or_default();

                if info.src.scope == AddressScope::SCOPE_UNDEFINED {
                    inner.fill_policy(&src_address, &mut info.src);
                }

                if info.endpoint.address().size() == src_address.size() {
                    info.common_prefix_length =
                        common_prefix_length(info.endpoint.address(), &src_address)
                            .min(info.src.prefix_length);
                }
            }
        }
        c.sort_list.retain(|info| !info.failed);
        stable_sort_destinations(&mut c.sort_list);

        let sorted: Vec<IPEndPoint> = c
            .sort_list
            .iter()
            .map(|info| info.endpoint.clone())
            .collect();

        let elapsed = inner.clock.now_ticks() - c.start_time;
        inner.histograms.record(
            "Net.DNS.AddressSorterPosix.SortDuration",
            elapsed.in_micros(),
        );

        let callback = c.callback.take();
        let sort_list = std::mem::take(&mut c.sort_list);
        (sorted, callback, c.id, sort_list)
    };

    // The context leaves the sorter, and its sockets are destroyed, before the
    // callback runs.
    drop(sort_list);
    inner.sort_contexts.borrow_mut().remove(&id);
    if let Some(callback) = callback {
        callback(true, sorted);
    }
}

impl SorterInner {
    /// `FillPolicy`: the scope and the label of `address`, from the tables.
    fn fill_policy(&self, address: &IPAddress, info: &mut SourceAddressInfo) {
        info.scope = get_scope(&self.ipv4_scope_table, address);
        info.label = get_policy_value(&self.label_table, address);
    }

    /// `OnIPAddressChanged`, for Linux and ChromeOS. The address map of the
    /// notifier gives the flags and the prefix length of each source address.
    /// Without a map, the source map stays empty.
    ///
    /// The Apple and BSD branch, which reads `getifaddrs()`, is not ported.
    fn on_ip_address_changed(&self) {
        self.source_map.borrow_mut().clear();
        let Some(owner) = NetworkChangeNotifier::get_address_map_owner() else {
            return;
        };
        let map = owner.get_address_map();
        for (address, msg) in map {
            let mut source_map = self.source_map.borrow_mut();
            let info = source_map.entry(address).or_default();
            // The native flag is not read from netlink.
            info.native = false;
            info.deprecated = (msg.ifa_flags & IFA_F_DEPRECATED) != 0;
            info.home = (msg.ifa_flags & IFA_F_HOMEADDRESS) != 0;
            info.prefix_length = usize::from(msg.ifa_prefixlen);
            self.fill_policy(&address, info);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::time::TestClock;
    use net_base_s2::net_errors::{ERR_FAILED, ERR_NOT_IMPLEMENTED};
    use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
    use net_base_s4::io_buffer::IOBuffer;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_socket_s1::datagram_client_socket::DatagramsMetadata;
    use net_socket_s1::datagram_socket::DatagramSocket;
    use net_socket_s1::diff_serv_code_point::{DscpAndEcn, DSCP_DEFAULT, ECN_DEFAULT};
    use net_socket_s1::socket::{Socket, SocketBase};
    use net_socket_s1::socket_tag::SocketTag;

    /// A UDP socket that connects at once. Once connected, its local address is
    /// the source address of its family, if the socket has one, and its network
    /// is the target network it was created for.
    struct FakeDatagramSocket {
        base: SocketBase,
        network: NetworkHandle,
        /// The source addresses of the IPv4 and of the IPv6 destinations.
        sources: Option<(IPAddress, IPAddress)>,
        local: Option<IPEndPoint>,
        net_log: NetLogWithSource<'static>,
    }

    impl Socket for FakeDatagramSocket {
        fn base(&self) -> &SocketBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut SocketBase {
            &mut self.base
        }
        fn read(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_FAILED
        }
        fn write(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
            _traffic_annotation: &net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag,
        ) -> i32 {
            ERR_FAILED
        }
        fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
            OK
        }
        fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
            OK
        }
    }

    impl DatagramSocket for FakeDatagramSocket {
        fn close(&mut self) {}
        fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
            Err(ERR_FAILED)
        }
        fn get_local_address(&self) -> Result<IPEndPoint, i32> {
            self.local.clone().ok_or(ERR_FAILED)
        }
        fn use_non_blocking_io(&mut self) {}
        fn set_do_not_fragment(&mut self) -> Result<(), i32> {
            Ok(())
        }
        fn set_recv_tos(&mut self) -> Result<(), i32> {
            Ok(())
        }
        fn set_tos(
            &mut self,
            _dscp: net_socket_s1::diff_serv_code_point::DiffServCodePoint,
            _ecn: net_socket_s1::diff_serv_code_point::EcnCodePoint,
        ) -> Result<(), i32> {
            Ok(())
        }
        fn set_msg_confirm(&mut self, _confirm: bool) {}
        fn net_log(&self) -> &NetLogWithSource<'_> {
            &self.net_log
        }
        fn get_last_tos(&self) -> DscpAndEcn {
            DscpAndEcn {
                dscp: DSCP_DEFAULT,
                ecn: ECN_DEFAULT,
            }
        }
    }

    impl DatagramClientSocket for FakeDatagramSocket {
        fn connect(&mut self, _address: &IPEndPoint) -> i32 {
            OK
        }
        fn connect_using_network(&mut self, _network: NetworkHandle, _address: &IPEndPoint) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn connect_using_default_network(&mut self, _address: &IPEndPoint) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn connect_async(
            &mut self,
            address: &IPEndPoint,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            // Synchronous success.
            self.local = self.sources.map(|(v4, v6)| {
                let source = if address.address().is_ipv4() { v4 } else { v6 };
                IPEndPoint::new(source, address.port(), None)
            });
            OK
        }
        fn connect_using_network_async(
            &mut self,
            _network: NetworkHandle,
            _address: &IPEndPoint,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn connect_using_default_network_async(
            &mut self,
            _address: &IPEndPoint,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn get_bound_network(&self) -> NetworkHandle {
            self.network
        }
        fn read_multiple(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: usize,
            _max_message_size: usize,
            _callback: Box<dyn FnOnce(Result<DatagramsMetadata, i32>)>,
        ) -> Result<DatagramsMetadata, i32> {
            Err(ERR_FAILED)
        }
        fn apply_socket_tag(&mut self, _tag: &SocketTag) {}
        fn set_multicast_interface(&mut self, _interface_index: u32) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
    }

    /// A socket factory that records whether it was called, and whether the
    /// target network of a socket differs from `expected_network`.
    struct FakeSocketFactory {
        expected_network: Option<NetworkHandle>,
        sources: Option<(IPAddress, IPAddress)>,
        network_mismatch: Cell<bool>,
        called: Cell<bool>,
    }

    impl ClientSocketFactory for FakeSocketFactory {
        fn create_datagram_client_socket(
            &self,
            _bind_type: BindType,
            target_network: NetworkHandle,
            _net_log: Option<&net_log_s1::net_log::NetLog>,
            _source: &NetLogSource,
        ) -> Box<dyn DatagramClientSocket> {
            self.called.set(true);
            if self
                .expected_network
                .is_some_and(|expected| expected != target_network)
            {
                self.network_mismatch.set(true);
            }
            Box::new(FakeDatagramSocket {
                base: SocketBase::new(),
                network: target_network,
                sources: self.sources,
                local: None,
                net_log: NetLogWithSource::default(),
            })
        }
    }

    fn make_endpoint(literal: &str) -> IPEndPoint {
        let address = IPAddress::from_ip_literal(literal).unwrap_or_default();
        IPEndPoint::new(address, 0, None)
    }

    /// What the callback of a sort got, if it ran.
    type SortResult = Rc<RefCell<Option<(bool, Vec<IPEndPoint>)>>>;

    fn record_sort(result: &SortResult) -> CallbackType {
        let result = Rc::clone(result);
        Box::new(move |success, sorted| {
            *result.borrow_mut() = Some((success, sorted));
        })
    }

    fn new_clock() -> Rc<dyn Clock> {
        Rc::new(TestClock::default())
    }

    #[test]
    fn sort_completes_with_success() {
        // The port of AddressSorterTest.Sort. The C++ test uses the default
        // socket factory of the platform, which this tree does not have. Here
        // the sockets connect and report source addresses of their family, and
        // the sort must succeed and keep every endpoint.
        let factory = Rc::new(FakeSocketFactory {
            expected_network: None,
            sources: Some((
                IPAddress::from_ip_literal("192.168.1.2").unwrap_or_default(),
                IPAddress::from_ip_literal("2001:4860:4860::1").unwrap_or_default(),
            )),
            network_mismatch: Cell::new(false),
            called: Cell::new(false),
        });
        let sorter = create_address_sorter(factory, Histograms::default(), new_clock());

        let endpoints = vec![
            make_endpoint("10.0.0.1"),
            make_endpoint("8.8.8.8"),
            make_endpoint("::1"),
            make_endpoint("2001:4860:4860::8888"),
        ];
        let result: SortResult = Rc::new(RefCell::new(None));
        sorter.sort(
            &endpoints,
            &NetworkAnonymizationKey::default(),
            INVALID_NETWORK_HANDLE,
            record_sort(&result),
        );

        let outcome = result.borrow_mut().take();
        let Some((success, sorted)) = outcome else {
            panic!("the sort did not complete");
        };
        assert!(success, "the expected result is OK");
        assert_eq!(sorted.len(), endpoints.len());
    }

    #[test]
    fn passes_target_network_to_socket_factory() {
        // The port of AddressSorterPosixTargetNetworkTest.
        // PassesTargetNetworkToSocketFactory. The sockets have no local address,
        // so the destination fails, and the sort still completes.
        let target_network: NetworkHandle = 12345;
        let factory = Rc::new(FakeSocketFactory {
            expected_network: Some(target_network),
            sources: None,
            network_mismatch: Cell::new(false),
            called: Cell::new(false),
        });
        let sorter = AddressSorterPosix::new(
            Rc::clone(&factory) as Rc<dyn ClientSocketFactory>,
            None,
            Histograms::default(),
            new_clock(),
        );

        let endpoints = vec![make_endpoint("10.0.0.1")];
        let result: SortResult = Rc::new(RefCell::new(None));
        sorter.sort(
            &endpoints,
            &NetworkAnonymizationKey::default(),
            target_network,
            record_sort(&result),
        );

        assert!(factory.called.get());
        assert!(!factory.network_mismatch.get());
        assert!(result.borrow().is_some(), "the sort completed");
    }
}
