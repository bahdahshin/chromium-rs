// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/local_discovery/service_discovery_client_impl.{h,cc}`.
//!
//! The whole file is ported: [`ServiceDiscoveryClientImpl`],
//! [`ServiceWatcherImpl`], [`ServiceResolverImpl`] and
//! [`LocalDomainResolverImpl`], with the unit tests of
//! `service_discovery_client_unittest.cc` in [`tests`].
//!
//! The C++ objects point at each other, and the mDNS callbacks call back into
//! them. Here the state that callbacks reach is in an `Rc<RefCell<..>>`, and the
//! callbacks hold a `Weak` to it. No `RefCell` borrow is held while a listener
//! or transaction is started or created, since those can call back synchronously.
//! Each listener and transaction is itself shared (`Rc<RefCell<Box<..>>>`), so a
//! callback can release it while it is still starting.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::host_port_pair::HostPortPair;
use net_dns_14::dns_protocol::{TYPE_A, TYPE_AAAA, TYPE_PTR, TYPE_SRV, TYPE_TXT};
use net_dns_14::record_parsed::RecordParsed;
use net_dns_s4::mdns_client::{
    transaction_flags, ListenerUpdateType, MDnsClient, MDnsListener, MDnsListenerDelegate,
    MDnsTransaction, ResultCallback, TransactionResult,
};

use net_dns_s4::record_conversion::{
    ARecordRdata, AaaaRecordRdata, PtrRdata, SrvRecordRdata, TxtRecordRdata,
};

use crate::service_discovery_client::{
    IpAddressCallback, LocalDomainResolver, RequestStatus, ResolveCompleteCallback,
    ServiceDescription, ServiceDiscoveryClient, ServiceResolver, ServiceWatcher, UpdateType,
    UpdatedCallback,
};

/// `kInitialRequeryTimeSeconds`.
const INITIAL_REQUERY_TIME_SECONDS: i64 = 1;
/// `kMaxRequeryTimeSeconds`: the time of the last requery.
const MAX_REQUERY_TIME_SECONDS: i64 = 2;
/// `kLocalDomainSecondAddressTimeoutMs`.
const LOCAL_DOMAIN_SECOND_ADDRESS_TIMEOUT_MS: i64 = 100;

/// The mDNS client, shared with the caller, who keeps it alive.
type SharedMDns = Rc<RefCell<dyn MDnsClient>>;
/// A listener, shared so that a callback can release it while it starts.
type ListenerBox = Rc<RefCell<Box<dyn MDnsListener>>>;
/// A transaction, shared so that a callback can release it while it starts.
type TransactionBox = Rc<RefCell<Box<dyn MDnsTransaction>>>;
/// The delegate of one listener.
type DelegateBox = Rc<RefCell<dyn MDnsListenerDelegate>>;

/// The UTF-8 text of a name from a record. Names that are not UTF-8 cannot be
/// stored in the Rust strings of this port, so they are ignored.
fn utf8(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

/// `base::Seconds`, for the requery times, which are `int` in C++.
fn seconds(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

/// `ServiceDiscoveryClientImpl`: the client that creates watchers, resolvers and
/// local domain resolvers on an mDNS client.
pub struct ServiceDiscoveryClientImpl {
    mdns_client: SharedMDns,
    tasks: TaskQueue,
}

impl ServiceDiscoveryClientImpl {
    /// `mdns_client` must outlive the service discovery client. `tasks` runs the
    /// deferred updates and the requeries.
    pub fn new(mdns_client: SharedMDns, tasks: TaskQueue) -> Self {
        Self { mdns_client, tasks }
    }
}

impl ServiceDiscoveryClient for ServiceDiscoveryClientImpl {
    fn create_service_watcher(
        &mut self,
        service_type: &str,
        callback: UpdatedCallback,
    ) -> Box<dyn ServiceWatcher> {
        Box::new(ServiceWatcherImpl::new(
            service_type,
            callback,
            self.mdns_client.clone(),
            self.tasks.clone(),
        ))
    }

    fn create_service_resolver(
        &mut self,
        service_name: &str,
        callback: ResolveCompleteCallback,
    ) -> Box<dyn ServiceResolver> {
        Box::new(ServiceResolverImpl::new(
            service_name,
            callback,
            self.mdns_client.clone(),
        ))
    }

    fn create_local_domain_resolver(
        &mut self,
        domain: &str,
        address_family: AddressFamily,
        callback: IpAddressCallback,
    ) -> Box<dyn LocalDomainResolver> {
        Box::new(LocalDomainResolverImpl::new(
            domain,
            address_family,
            callback,
            self.mdns_client.clone(),
            self.tasks.clone(),
        ))
    }
}

// ---------------------------------------------------------------------------
// ServiceWatcherImpl
// ---------------------------------------------------------------------------

/// The transactions that a watcher keeps: the network query and the cache read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransactionSlot {
    Network,
    Cache,
}

/// `ServiceWatcherImpl`: listens for the services of one service type.
pub struct ServiceWatcherImpl {
    state: Rc<RefCell<WatcherState>>,
}

/// The state of a watcher. Callbacks reach it through a `Weak`.
struct WatcherState {
    service_type: String,
    /// The services found, by name. A `BTreeMap` iterates in the same order as
    /// the C++ `std::map`.
    services: BTreeMap<String, ServiceListeners>,
    transaction_network: Option<TransactionBox>,
    transaction_cache: Option<TransactionBox>,
    listener: Option<ListenerBox>,
    listener_delegate: Option<DelegateBox>,
    callback: UpdatedCallback,
    started: bool,
    actively_refresh_services: bool,
    mdns_client: SharedMDns,
    tasks: TaskQueue,
}

/// The listeners and transaction of one service found by a watcher. The C++
/// `ServiceWatcherImpl::ServiceListeners`.
struct ServiceListeners {
    service_name: String,
    srv_listener: ListenerBox,
    txt_listener: ListenerBox,
    /// The delegates of the two listeners, which keep them alive.
    _srv_delegate: DelegateBox,
    _txt_delegate: DelegateBox,
    srv_transaction: Option<TransactionBox>,
    mdns_client: SharedMDns,
    update_pending: bool,
    has_ptr: bool,
    has_srv: bool,
}

/// The delegate of one listener of a watcher. It holds the watcher only weakly.
/// Each listener has its own delegate, so that a listener started from inside a
/// callback does not borrow a delegate that is already borrowed.
struct ListenerDelegate {
    watcher: Weak<RefCell<WatcherState>>,
}

impl MDnsListenerDelegate for ListenerDelegate {
    fn on_record_update(&mut self, update: ListenerUpdateType, record: &RecordParsed) {
        if let Some(state) = self.watcher.upgrade() {
            WatcherState::on_record_update(&state, update, record);
        }
    }

    fn on_nsec_record(&mut self, _name: &str, _rtype: u32) {
        // Do nothing. It is an error for hosts to broadcast an NSEC record for
        // PTR on any name.
    }

    fn on_cache_purged(&mut self) {
        // Not yet implemented.
    }
}

impl ServiceWatcherImpl {
    /// Creates a watcher for `service_type`. It calls `callback` for each update,
    /// and `mdns_client` must outlive the watcher.
    pub fn new(
        service_type: &str,
        callback: UpdatedCallback,
        mdns_client: SharedMDns,
        tasks: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(WatcherState {
                service_type: service_type.to_string(),
                services: BTreeMap::new(),
                transaction_network: None,
                transaction_cache: None,
                listener: None,
                listener_delegate: None,
                callback,
                started: false,
                actively_refresh_services: false,
                mdns_client,
                tasks,
            })),
        }
    }
}

impl ServiceWatcher for ServiceWatcherImpl {
    /// # Panics
    ///
    /// Panics if the watcher was started already.
    fn start(&mut self) {
        WatcherState::start(&self.state);
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn discover_new_services(&mut self) {
        let started = self.state.borrow().started;
        assert!(started, "DiscoverNewServices before Start");
        WatcherState::send_query(&self.state, INITIAL_REQUERY_TIME_SECONDS);
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn set_actively_refresh_services(&mut self, actively_refresh_services: bool) {
        let started = self.state.borrow().started;
        assert!(started, "SetActivelyRefreshServices before Start");
        // The names are taken first, since refreshing can start transactions.
        let names: Vec<String> = {
            let mut state = self.state.borrow_mut();
            state.actively_refresh_services = actively_refresh_services;
            state.services.keys().cloned().collect()
        };
        for name in names {
            ServiceListeners::set_active_refresh(&self.state, &name, actively_refresh_services);
        }
    }

    fn get_service_type(&self) -> String {
        self.state.borrow().service_type.clone()
    }
}

impl WatcherState {
    /// # Panics
    ///
    /// Panics if the watcher was started already.
    fn start(state: &Rc<RefCell<Self>>) {
        let (mdns_client, service_type) = {
            let watcher = state.borrow();
            assert!(!watcher.started, "Start called twice");
            (watcher.mdns_client.clone(), watcher.service_type.clone())
        };
        let delegate: DelegateBox = Rc::new(RefCell::new(ListenerDelegate {
            watcher: Rc::downgrade(state),
        }));
        let listener: ListenerBox = Rc::new(RefCell::new(
            mdns_client
                .borrow_mut()
                .create_listener(TYPE_PTR, &service_type, delegate.clone()),
        ));
        {
            let mut watcher = state.borrow_mut();
            watcher.listener = Some(listener.clone());
            watcher.listener_delegate = Some(delegate);
        }
        let started = listener.borrow_mut().start();
        state.borrow_mut().started = started;
        if started {
            Self::read_cached_services(state);
        }
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn read_cached_services(state: &Rc<RefCell<Self>>) {
        assert!(state.borrow().started, "ReadCachedServices before Start");
        Self::create_transaction(state, false, true, TransactionSlot::Cache);
    }

    /// Creates a transaction for the PTR records of the service type, puts it
    /// in `slot` and starts it. Returns false if it could not start. A
    /// transaction with neither flag is not created, and the result is true.
    fn create_transaction(
        state: &Rc<RefCell<Self>>,
        network: bool,
        cache: bool,
        slot: TransactionSlot,
    ) -> bool {
        let mut flags = 0;
        if network {
            flags |= transaction_flags::QUERY_NETWORK;
        }
        if cache {
            flags |= transaction_flags::QUERY_CACHE;
        }
        if flags == 0 {
            return true;
        }
        let (mdns_client, service_type) = {
            let watcher = state.borrow();
            (watcher.mdns_client.clone(), watcher.service_type.clone())
        };
        let weak = Rc::downgrade(state);
        let callback: ResultCallback = Rc::new(move |result, record| {
            if let Some(state) = weak.upgrade() {
                WatcherState::on_transaction_response(&state, slot, result, record);
            }
        });
        let transaction: TransactionBox = Rc::new(RefCell::new(
            mdns_client
                .borrow_mut()
                .create_transaction(TYPE_PTR, &service_type, flags, callback),
        ));
        // The old transaction is released after the borrow ends.
        let old = state
            .borrow_mut()
            .set_transaction(slot, Some(transaction.clone()));
        drop(old);
        let started = transaction.borrow_mut().start();
        started
    }

    fn set_transaction(
        &mut self,
        slot: TransactionSlot,
        value: Option<TransactionBox>,
    ) -> Option<TransactionBox> {
        match slot {
            TransactionSlot::Network => std::mem::replace(&mut self.transaction_network, value),
            TransactionSlot::Cache => std::mem::replace(&mut self.transaction_cache, value),
        }
    }

    /// The `OnTransactionResponse` of the C++ class.
    ///
    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn on_transaction_response(
        state: &Rc<RefCell<Self>>,
        slot: TransactionSlot,
        result: TransactionResult,
        record: Option<&RecordParsed>,
    ) {
        assert!(state.borrow().started, "OnTransactionResponse before Start");
        match result {
            TransactionResult::Record => {
                let domain = record
                    .and_then(|record| record.rdata::<PtrRdata>())
                    .map(|rdata| rdata.ptrdomain());
                if let Some(domain) = domain {
                    Self::add_service(state, domain);
                }
            }
            TransactionResult::Done => {
                let old = state.borrow_mut().set_transaction(slot, None);
                drop(old);
            }
            // Do nothing for NSEC records. It is an error for hosts to broadcast
            // an NSEC record for PTR records on any name.
            TransactionResult::NoResults | TransactionResult::Nsec => {}
        }
    }

    /// The `OnRecordUpdate` of the C++ class, reached through a listener's
    /// delegate.
    ///
    /// # Panics
    ///
    /// Panics if the watcher has not been started, or if a record of another type
    /// than PTR, SRV or TXT is reported. A PTR record that changes is also a
    /// panic, as in C++.
    fn on_record_update(
        state: &Rc<RefCell<Self>>,
        update: ListenerUpdateType,
        record: &RecordParsed,
    ) {
        assert!(state.borrow().started, "OnRecordUpdate before Start");
        if record.record_type() == TYPE_PTR {
            debug_assert!(record.name() == state.borrow().service_type);
            let Some(rdata) = record.rdata::<PtrRdata>() else {
                return;
            };
            let domain = rdata.ptrdomain();
            match update {
                ListenerUpdateType::RecordAdded => Self::add_service(state, domain),
                ListenerUpdateType::RecordChanged => {
                    unreachable!("a PTR record of the service type never changes")
                }
                ListenerUpdateType::RecordRemoved => Self::remove_ptr(state, domain),
            }
            return;
        }

        let known = state.borrow().services.contains_key(record.name());
        if !known {
            return;
        }
        assert!(
            record.record_type() == TYPE_SRV || record.record_type() == TYPE_TXT,
            "a listener of a service reports SRV or TXT records"
        );
        if record.record_type() == TYPE_SRV {
            if update == ListenerUpdateType::RecordRemoved {
                Self::remove_srv(state, record.name());
            } else if update == ListenerUpdateType::RecordAdded {
                Self::add_srv(state, record.name());
            }
        }
        // If this is the first time an SRV record is seen, UPDATE_CHANGED is not
        // sent.
        if record.record_type() != TYPE_SRV || update != ListenerUpdateType::RecordAdded {
            Self::defer_update(state, UpdateType::Changed, record.name());
        }
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn add_service(state: &Rc<RefCell<Self>>, service: &str) {
        assert!(state.borrow().started, "AddService before Start");
        let created = {
            let mdns_client = state.borrow().mdns_client.clone();
            let weak = Rc::downgrade(state);
            let mut watcher = state.borrow_mut();
            if watcher.services.contains_key(service) {
                false
            } else {
                let listeners = ServiceListeners::new(service, weak, mdns_client);
                watcher.services.insert(service.to_string(), listeners);
                true
            }
        };
        if created {
            let success = ServiceListeners::start(state, service);
            assert!(success, "the listeners of a new service start");
            let actively_refresh = state.borrow().actively_refresh_services;
            ServiceListeners::set_active_refresh(state, service, actively_refresh);
            Self::defer_update(state, UpdateType::Added, service);
        }
        if let Some(listeners) = state.borrow_mut().services.get_mut(service) {
            listeners.set_has_ptr(true);
        }
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn add_srv(state: &Rc<RefCell<Self>>, service: &str) {
        assert!(state.borrow().started, "AddSRV before Start");
        if let Some(listeners) = state.borrow_mut().services.get_mut(service) {
            listeners.set_has_srv(true);
        }
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn remove_ptr(state: &Rc<RefCell<Self>>, service: &str) {
        assert!(state.borrow().started, "RemovePTR before Start");
        Self::remove_if_unreferenced(state, service, |listeners| listeners.set_has_ptr(false));
    }

    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn remove_srv(state: &Rc<RefCell<Self>>, service: &str) {
        assert!(state.borrow().started, "RemoveSRV before Start");
        Self::remove_if_unreferenced(state, service, |listeners| listeners.set_has_srv(false));
    }

    /// Clears one reference to a service, then removes the service and reports
    /// `UPDATE_REMOVED` if nothing refers to it any more.
    fn remove_if_unreferenced(
        state: &Rc<RefCell<Self>>,
        service: &str,
        clear: impl FnOnce(&mut ServiceListeners),
    ) {
        let (removed, callback) = {
            let mut watcher = state.borrow_mut();
            let Some(listeners) = watcher.services.get_mut(service) else {
                return;
            };
            clear(listeners);
            if listeners.has_ptr_or_srv() {
                return;
            }
            let removed = watcher.services.remove(service);
            (removed, watcher.callback.clone())
        };
        // The listeners are dropped after the borrow ends.
        drop(removed);
        callback(UpdateType::Removed, service);
    }

    /// Calls the callback later, on the task queue, unless an update of the
    /// service is already pending.
    fn defer_update(state: &Rc<RefCell<Self>>, update: UpdateType, service: &str) {
        let tasks = {
            let mut watcher = state.borrow_mut();
            let Some(listeners) = watcher.services.get_mut(service) else {
                return;
            };
            if listeners.update_pending() {
                return;
            }
            listeners.set_update_pending(true);
            watcher.tasks.clone()
        };
        let weak = Rc::downgrade(state);
        let service = service.to_string();
        tasks.post(move || {
            if let Some(state) = weak.upgrade() {
                WatcherState::deliver_deferred_update(&state, update, &service);
            }
        });
    }

    fn deliver_deferred_update(state: &Rc<RefCell<Self>>, update: UpdateType, service: &str) {
        let callback = {
            let mut watcher = state.borrow_mut();
            let Some(listeners) = watcher.services.get_mut(service) else {
                return;
            };
            listeners.set_update_pending(false);
            watcher.callback.clone()
        };
        callback(update, service);
    }

    /// Queries the network now, and again after `timeout_seconds` for as long as
    /// the timeout is at most `MAX_REQUERY_TIME_SECONDS`.
    fn send_query(state: &Rc<RefCell<Self>>, next_timeout_seconds: i64) {
        Self::create_transaction(state, true, false, TransactionSlot::Network);
        Self::schedule_query(state, next_timeout_seconds);
    }

    fn schedule_query(state: &Rc<RefCell<Self>>, timeout_seconds: i64) {
        if timeout_seconds <= MAX_REQUERY_TIME_SECONDS {
            let (tasks, weak) = {
                let watcher = state.borrow();
                (watcher.tasks.clone(), Rc::downgrade(state))
            };
            tasks.post_delayed(seconds(timeout_seconds), move || {
                if let Some(state) = weak.upgrade() {
                    // The next timeout is double the current one.
                    WatcherState::send_query(&state, timeout_seconds * 2);
                }
            });
        }
    }
}

impl ServiceListeners {
    /// Creates the SRV and TXT listeners of `service_name`. Their delegates
    /// report to the watcher, which is `watcher`.
    fn new(
        service_name: &str,
        watcher: Weak<RefCell<WatcherState>>,
        mdns_client: SharedMDns,
    ) -> Self {
        let srv_delegate: DelegateBox = Rc::new(RefCell::new(ListenerDelegate {
            watcher: watcher.clone(),
        }));
        let txt_delegate: DelegateBox = Rc::new(RefCell::new(ListenerDelegate { watcher }));
        let srv_listener: ListenerBox = Rc::new(RefCell::new(
            mdns_client
                .borrow_mut()
                .create_listener(TYPE_SRV, service_name, srv_delegate.clone()),
        ));
        let txt_listener: ListenerBox = Rc::new(RefCell::new(
            mdns_client
                .borrow_mut()
                .create_listener(TYPE_TXT, service_name, txt_delegate.clone()),
        ));
        Self {
            service_name: service_name.to_string(),
            srv_listener,
            txt_listener,
            _srv_delegate: srv_delegate,
            _txt_delegate: txt_delegate,
            srv_transaction: None,
            mdns_client,
            update_pending: false,
            has_ptr: true,
            has_srv: false,
        }
    }

    /// Starts both listeners of `service`. Returns false if one of them failed.
    fn start(state: &Rc<RefCell<WatcherState>>, service: &str) -> bool {
        let listeners = {
            let watcher = state.borrow();
            let Some(listeners) = watcher.services.get(service) else {
                return false;
            };
            (
                listeners.srv_listener.clone(),
                listeners.txt_listener.clone(),
            )
        };
        let srv_started = listeners.0.borrow_mut().start();
        srv_started && listeners.1.borrow_mut().start()
    }

    fn update_pending(&self) -> bool {
        self.update_pending
    }

    fn set_update_pending(&mut self, update_pending: bool) {
        self.update_pending = update_pending;
    }

    fn set_has_ptr(&mut self, has_ptr: bool) {
        self.has_ptr = has_ptr;
    }

    /// Sets whether an SRV record was seen, and drops the SRV transaction, which
    /// is not needed then.
    fn set_has_srv(&mut self, has_srv: bool) {
        self.has_srv = has_srv;
        self.srv_transaction = None;
    }

    fn has_ptr_or_srv(&self) -> bool {
        self.has_ptr || self.has_srv
    }

    /// `SetActiveRefresh`: refreshes the SRV listener, and starts or stops the
    /// SRV transaction that queries the network for the SRV record.
    fn set_active_refresh(state: &Rc<RefCell<WatcherState>>, service: &str, active_refresh: bool) {
        let (srv_listener, mdns_client) = {
            let watcher = state.borrow();
            let Some(listeners) = watcher.services.get(service) else {
                return;
            };
            (
                listeners.srv_listener.clone(),
                listeners.mdns_client.clone(),
            )
        };
        srv_listener.borrow_mut().set_active_refresh(active_refresh);

        let transaction = {
            let mut watcher = state.borrow_mut();
            let Some(listeners) = watcher.services.get_mut(service) else {
                return;
            };
            if active_refresh && !listeners.has_srv {
                assert!(
                    listeners.has_ptr,
                    "a service with no PTR record is not refreshed"
                );
                let weak = Rc::downgrade(state);
                let name = listeners.service_name.clone();
                let callback: ResultCallback = Rc::new(move |_result, record| {
                    if let Some(state) = weak.upgrade() {
                        ServiceListeners::on_srv_record(&state, &name, record.is_some());
                    }
                });
                let transaction: TransactionBox =
                    Rc::new(RefCell::new(mdns_client.borrow_mut().create_transaction(
                        TYPE_SRV,
                        &listeners.service_name,
                        transaction_flags::SINGLE_RESULT
                            | transaction_flags::QUERY_CACHE
                            | transaction_flags::QUERY_NETWORK,
                        callback,
                    )));
                listeners.srv_transaction = Some(transaction.clone());
                Some(transaction)
            } else {
                if !active_refresh {
                    listeners.srv_transaction = None;
                }
                None
            }
        };
        if let Some(transaction) = transaction {
            // The result of starting is not used, as in C++.
            let _started = transaction.borrow_mut().start();
        }
    }

    /// The `OnSRVRecord` of the C++ class: the SRV transaction reports whether
    /// a record was found.
    fn on_srv_record(state: &Rc<RefCell<WatcherState>>, service: &str, has_srv: bool) {
        if let Some(listeners) = state.borrow_mut().services.get_mut(service) {
            listeners.set_has_srv(has_srv);
        }
    }
}

// ---------------------------------------------------------------------------
// ServiceResolverImpl
// ---------------------------------------------------------------------------

/// The transactions of a resolver. Each one has its own result callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResolverSlot {
    Txt,
    Srv,
    A,
}

/// `ServiceResolverImpl`: resolves one service name to its address, metadata
/// and IP address.
pub struct ServiceResolverImpl {
    state: Rc<RefCell<ResolverState>>,
}

/// The state of a resolver. Callbacks reach it through a `Weak`.
struct ResolverState {
    service_name: String,
    callback: Option<ResolveCompleteCallback>,
    metadata_resolved: bool,
    address_resolved: bool,
    txt_transaction: Option<TransactionBox>,
    srv_transaction: Option<TransactionBox>,
    a_transaction: Option<TransactionBox>,
    service_staging: ServiceDescription,
    mdns_client: SharedMDns,
}

impl ServiceResolverImpl {
    /// Creates a resolver for `service_name`. `callback` runs once, when the
    /// service is resolved or not found.
    pub fn new(
        service_name: &str,
        callback: ResolveCompleteCallback,
        mdns_client: SharedMDns,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(ResolverState {
                service_name: service_name.to_string(),
                callback: Some(callback),
                metadata_resolved: false,
                address_resolved: false,
                txt_transaction: None,
                srv_transaction: None,
                a_transaction: None,
                service_staging: ServiceDescription::default(),
                mdns_client,
            })),
        }
    }
}

impl ServiceResolver for ServiceResolverImpl {
    fn start_resolving(&mut self) {
        ResolverState::start_resolving(&self.state);
    }

    fn get_name(&self) -> String {
        self.state.borrow().service_name.clone()
    }
}

impl ResolverState {
    fn start_resolving(state: &Rc<RefCell<Self>>) {
        {
            let mut resolver = state.borrow_mut();
            resolver.address_resolved = false;
            resolver.metadata_resolved = false;
            let name = resolver.service_name.clone();
            resolver.service_staging = ServiceDescription {
                service_name: name,
                ..ServiceDescription::default()
            };
        }
        let txt_started = Self::create_txt_transaction(state);
        if !txt_started || !Self::create_srv_transaction(state) {
            Self::service_not_found(state, RequestStatus::RequestTimeout);
        }
    }

    fn create_txt_transaction(state: &Rc<RefCell<Self>>) -> bool {
        let name = state.borrow().service_name.clone();
        Self::create_transaction(
            state,
            ResolverSlot::Txt,
            TYPE_TXT,
            &name,
            transaction_flags::SINGLE_RESULT
                | transaction_flags::QUERY_CACHE
                | transaction_flags::QUERY_NETWORK,
        )
    }

    fn create_srv_transaction(state: &Rc<RefCell<Self>>) -> bool {
        let name = state.borrow().service_name.clone();
        Self::create_transaction(
            state,
            ResolverSlot::Srv,
            TYPE_SRV,
            &name,
            transaction_flags::SINGLE_RESULT
                | transaction_flags::QUERY_CACHE
                | transaction_flags::QUERY_NETWORK,
        )
    }

    /// The A record of the address that the SRV record names. It is read from
    /// the cache only.
    fn create_a_transaction(state: &Rc<RefCell<Self>>) {
        let host = state.borrow().service_staging.address.host().to_string();
        // The result of starting is not used, as in C++.
        let _started = Self::create_transaction(
            state,
            ResolverSlot::A,
            TYPE_A,
            &host,
            transaction_flags::SINGLE_RESULT | transaction_flags::QUERY_CACHE,
        );
    }

    /// Creates a transaction, keeps it in `slot` and starts it. Returns the
    /// result of starting.
    fn create_transaction(
        state: &Rc<RefCell<Self>>,
        slot: ResolverSlot,
        rrtype: u16,
        name: &str,
        flags: i32,
    ) -> bool {
        let mdns_client = state.borrow().mdns_client.clone();
        let weak = Rc::downgrade(state);
        let callback: ResultCallback = Rc::new(move |result, record| {
            if let Some(state) = weak.upgrade() {
                ResolverState::on_transaction(&state, slot, result, record);
            }
        });
        let transaction: TransactionBox = Rc::new(RefCell::new(
            mdns_client
                .borrow_mut()
                .create_transaction(rrtype, name, flags, callback),
        ));
        let old = state
            .borrow_mut()
            .set_transaction(slot, Some(transaction.clone()));
        drop(old);
        let started = transaction.borrow_mut().start();
        started
    }

    fn set_transaction(
        &mut self,
        slot: ResolverSlot,
        value: Option<TransactionBox>,
    ) -> Option<TransactionBox> {
        match slot {
            ResolverSlot::Txt => std::mem::replace(&mut self.txt_transaction, value),
            ResolverSlot::Srv => std::mem::replace(&mut self.srv_transaction, value),
            ResolverSlot::A => std::mem::replace(&mut self.a_transaction, value),
        }
    }

    fn on_transaction(
        state: &Rc<RefCell<Self>>,
        slot: ResolverSlot,
        result: TransactionResult,
        record: Option<&RecordParsed>,
    ) {
        match slot {
            ResolverSlot::Txt => Self::txt_record_transaction_response(state, result, record),
            ResolverSlot::Srv => Self::srv_record_transaction_response(state, result, record),
            ResolverSlot::A => Self::a_record_transaction_response(state, result, record),
        }
    }

    /// # Panics
    ///
    /// Panics if the result is a record but no record is given.
    fn srv_record_transaction_response(
        state: &Rc<RefCell<Self>>,
        status: TransactionResult,
        record: Option<&RecordParsed>,
    ) {
        let old = state.borrow_mut().set_transaction(ResolverSlot::Srv, None);
        drop(old);
        if status != TransactionResult::Record {
            Self::service_not_found(state, mdns_status_to_request_status(status));
            return;
        }
        let Some(record) = record else {
            unreachable!("a record result has a record");
        };
        match record_to_address(record) {
            Some(address) => {
                let mut resolver = state.borrow_mut();
                resolver.service_staging.address = address;
                resolver.service_staging.last_seen = record.time_created();
            }
            None => {
                // The target is not UTF-8, so the address cannot be stored.
                Self::service_not_found(state, RequestStatus::RequestTimeout);
                return;
            }
        }
        Self::create_a_transaction(state);
    }

    /// # Panics
    ///
    /// Panics if the result is a record but no record is given.
    fn txt_record_transaction_response(
        state: &Rc<RefCell<Self>>,
        status: TransactionResult,
        record: Option<&RecordParsed>,
    ) {
        let old = state.borrow_mut().set_transaction(ResolverSlot::Txt, None);
        drop(old);
        let metadata = if status == TransactionResult::Record {
            let Some(record) = record else {
                unreachable!("a record result has a record");
            };
            record_to_metadata(record)
        } else {
            Vec::new()
        };
        {
            let mut resolver = state.borrow_mut();
            resolver.service_staging.metadata = metadata;
            resolver.metadata_resolved = true;
        }
        Self::alert_callback_if_ready(state);
    }

    /// # Panics
    ///
    /// Panics if the result is a record but no record is given.
    fn a_record_transaction_response(
        state: &Rc<RefCell<Self>>,
        status: TransactionResult,
        record: Option<&RecordParsed>,
    ) {
        let old = state.borrow_mut().set_transaction(ResolverSlot::A, None);
        drop(old);
        let ip_address = if status == TransactionResult::Record {
            let Some(record) = record else {
                unreachable!("a record result has a record");
            };
            record_to_ip_address(record)
        } else {
            IPAddress::default()
        };
        {
            let mut resolver = state.borrow_mut();
            resolver.service_staging.ip_address = ip_address;
            resolver.address_resolved = true;
        }
        Self::alert_callback_if_ready(state);
    }

    fn alert_callback_if_ready(state: &Rc<RefCell<Self>>) {
        let (callback, description, dropped) = {
            let mut resolver = state.borrow_mut();
            if !(resolver.metadata_resolved && resolver.address_resolved) {
                return;
            }
            let dropped = [
                resolver.txt_transaction.take(),
                resolver.srv_transaction.take(),
                resolver.a_transaction.take(),
            ];
            (
                resolver.callback.take(),
                resolver.service_staging.clone(),
                dropped,
            )
        };
        drop(dropped);
        if let Some(callback) = callback {
            callback(RequestStatus::Success, &description);
        }
    }

    fn service_not_found(state: &Rc<RefCell<Self>>, status: RequestStatus) {
        let (callback, dropped) = {
            let mut resolver = state.borrow_mut();
            let dropped = [
                resolver.txt_transaction.take(),
                resolver.srv_transaction.take(),
                resolver.a_transaction.take(),
            ];
            (resolver.callback.take(), dropped)
        };
        drop(dropped);
        if let Some(callback) = callback {
            callback(status, &ServiceDescription::default());
        }
    }
}

/// `MDnsStatusToRequestStatus`.
///
/// # Panics
///
/// Panics for `Done`, which the C++ code does not expect here.
fn mdns_status_to_request_status(status: TransactionResult) -> RequestStatus {
    match status {
        TransactionResult::Record => RequestStatus::Success,
        TransactionResult::NoResults => RequestStatus::RequestTimeout,
        TransactionResult::Nsec => RequestStatus::KnownNonexistent,
        TransactionResult::Done => unreachable!("a single result transaction is never done"),
    }
}

/// `RecordToMetadata`: the strings of a TXT record.
///
/// # Panics
///
/// Panics if the record is not a TXT record.
fn record_to_metadata(record: &RecordParsed) -> Vec<Vec<u8>> {
    assert_eq!(
        record.record_type(),
        TYPE_TXT,
        "RecordToMetadata of a TXT record"
    );
    let Some(rdata) = record.rdata::<TxtRecordRdata>() else {
        unreachable!("a TXT record has TXT data");
    };
    rdata.inner().texts().to_vec()
}

/// `RecordToAddress`: the host and port of an SRV record. `None` if the target is
/// not UTF-8.
///
/// # Panics
///
/// Panics if the record is not an SRV record.
fn record_to_address(record: &RecordParsed) -> Option<HostPortPair> {
    assert_eq!(
        record.record_type(),
        TYPE_SRV,
        "RecordToAddress of an SRV record"
    );
    let Some(rdata) = record.rdata::<SrvRecordRdata>() else {
        unreachable!("an SRV record has SRV data");
    };
    let host = utf8(rdata.inner().target())?;
    Some(HostPortPair::new(host, rdata.inner().port()))
}

/// `RecordToIPAddress`: the address of an A record.
///
/// # Panics
///
/// Panics if the record is not an A record.
fn record_to_ip_address(record: &RecordParsed) -> IPAddress {
    assert_eq!(
        record.record_type(),
        TYPE_A,
        "RecordToIPAddress of an A record"
    );
    let Some(rdata) = record.rdata::<ARecordRdata>() else {
        unreachable!("an A record has A data");
    };
    *rdata.inner().address()
}

// ---------------------------------------------------------------------------
// LocalDomainResolverImpl
// ---------------------------------------------------------------------------

/// `LocalDomainResolverImpl`: resolves a local domain to an IPv4 and an IPv6
/// address.
pub struct LocalDomainResolverImpl {
    state: Rc<RefCell<LocalState>>,
}

/// The state of a local domain resolver. Callbacks reach it through a `Weak`.
struct LocalState {
    domain: String,
    address_family: AddressFamily,
    callback: Option<IpAddressCallback>,
    transaction_a: Option<TransactionBox>,
    transaction_aaaa: Option<TransactionBox>,
    transactions_finished: i32,
    mdns_client: SharedMDns,
    address_ipv4: IPAddress,
    address_ipv6: IPAddress,
    /// The timer that sends the addresses when the second answer is late.
    timeout: Option<TaskId>,
    tasks: TaskQueue,
}

impl LocalDomainResolverImpl {
    /// Creates a resolver for `domain`. `callback` runs once.
    pub fn new(
        domain: &str,
        address_family: AddressFamily,
        callback: IpAddressCallback,
        mdns_client: SharedMDns,
        tasks: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(LocalState {
                domain: domain.to_string(),
                address_family,
                callback: Some(callback),
                transaction_a: None,
                transaction_aaaa: None,
                transactions_finished: 0,
                mdns_client,
                address_ipv4: IPAddress::default(),
                address_ipv6: IPAddress::default(),
                timeout: None,
                tasks,
            })),
        }
    }

    /// The domain that this resolver resolves.
    pub fn domain(&self) -> String {
        self.state.borrow().domain.clone()
    }
}

impl Drop for LocalDomainResolverImpl {
    fn drop(&mut self) {
        let (tasks, timeout) = {
            let mut resolver = self.state.borrow_mut();
            (resolver.tasks.clone(), resolver.timeout.take())
        };
        if let Some(timeout) = timeout {
            tasks.cancel(timeout);
        }
    }
}

impl LocalDomainResolver for LocalDomainResolverImpl {
    fn start(&mut self) {
        let family = self.state.borrow().address_family;
        if family == AddressFamily::Ipv4 || family == AddressFamily::Unspecified {
            let transaction = LocalState::create_transaction(&self.state, TYPE_A);
            self.state.borrow_mut().transaction_a = Some(transaction.clone());
            let _started = transaction.borrow_mut().start();
        }
        if family == AddressFamily::Ipv6 || family == AddressFamily::Unspecified {
            let transaction = LocalState::create_transaction(&self.state, TYPE_AAAA);
            self.state.borrow_mut().transaction_aaaa = Some(transaction.clone());
            let _started = transaction.borrow_mut().start();
        }
    }
}

impl LocalState {
    fn create_transaction(state: &Rc<RefCell<Self>>, rrtype: u16) -> TransactionBox {
        let (mdns_client, domain) = {
            let resolver = state.borrow();
            (resolver.mdns_client.clone(), resolver.domain.clone())
        };
        let weak = Rc::downgrade(state);
        let callback: ResultCallback = Rc::new(move |result, record| {
            if let Some(state) = weak.upgrade() {
                LocalState::on_transaction_complete(&state, result, record);
            }
        });
        let transaction = mdns_client.borrow_mut().create_transaction(
            rrtype,
            &domain,
            transaction_flags::SINGLE_RESULT
                | transaction_flags::QUERY_CACHE
                | transaction_flags::QUERY_NETWORK,
            callback,
        );
        Rc::new(RefCell::new(transaction))
    }

    /// # Panics
    ///
    /// Panics if a record is reported that is neither A nor AAAA.
    fn on_transaction_complete(
        state: &Rc<RefCell<Self>>,
        result: TransactionResult,
        record: Option<&RecordParsed>,
    ) {
        let (schedule_timeout, send_now) = {
            let mut resolver = state.borrow_mut();
            resolver.transactions_finished += 1;
            if result == TransactionResult::Record {
                let Some(record) = record else {
                    unreachable!("a record result has a record");
                };
                if record.record_type() == TYPE_A {
                    let Some(rdata) = record.rdata::<ARecordRdata>() else {
                        unreachable!("an A record has A data");
                    };
                    resolver.address_ipv4 = *rdata.inner().address();
                } else {
                    assert_eq!(record.record_type(), TYPE_AAAA, "the other type is AAAA");
                    let Some(rdata) = record.rdata::<AaaaRecordRdata>() else {
                        unreachable!("an AAAA record has AAAA data");
                    };
                    resolver.address_ipv6 = *rdata.inner().address();
                }
            }
            if resolver.transactions_finished == 1
                && resolver.address_family == AddressFamily::Unspecified
            {
                (true, false)
            } else if resolver.transactions_finished == 2
                || resolver.address_family != AddressFamily::Unspecified
            {
                (false, true)
            } else {
                (false, false)
            }
        };

        if schedule_timeout {
            let (tasks, weak) = {
                let resolver = state.borrow();
                (resolver.tasks.clone(), Rc::downgrade(state))
            };
            let timeout = tasks.post_delayed(
                TimeDelta::from_millis(LOCAL_DOMAIN_SECOND_ADDRESS_TIMEOUT_MS),
                move || {
                    if let Some(state) = weak.upgrade() {
                        LocalState::send_resolved_addresses(&state);
                    }
                },
            );
            state.borrow_mut().timeout = Some(timeout);
        }
        if send_now {
            Self::send_resolved_addresses(state);
        }
    }

    /// `IsSuccess`: an IPv4 or an IPv6 address was found.
    fn is_success(&self) -> bool {
        self.address_ipv4.is_valid() || self.address_ipv6.is_valid()
    }

    fn send_resolved_addresses(state: &Rc<RefCell<Self>>) {
        let (callback, dropped, success, ipv4, ipv6) = {
            let mut resolver = state.borrow_mut();
            let dropped = [
                resolver.transaction_a.take(),
                resolver.transaction_aaaa.take(),
            ];
            if let Some(timeout) = resolver.timeout.take() {
                resolver.tasks.cancel(timeout);
            }
            let success = resolver.is_success();
            (
                resolver.callback.take(),
                dropped,
                success,
                resolver.address_ipv4,
                resolver.address_ipv6,
            )
        };
        drop(dropped);
        if let Some(callback) = callback {
            callback(success, &ipv4, &ipv6);
        }
    }
}

#[cfg(test)]
mod tests;
