// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/host_resolver_mdns_listener.h` and `.cc`.
//!
//! `HostResolverMdnsListener` gives the results of a `HostResolver` mDNS
//! listener to a `MdnsListenClient` pipe. The C++ class is its own delegate.
//! Here the listener gets an `Rc` of a small delegate instead, which holds the
//! shared state weakly, so that no cycle is made. The disconnect handler of the
//! pipe holds the shared state weakly too.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsQueryType as MojomDnsQueryType, MdnsListenClient, MdnsListenClient_UpdateType,
};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIPEndPoint;
use chromium_mojom::services::network::public::mojom::network_param::HostPortPair as MojomHostPortPair;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, OK};
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver::{HostResolver, MdnsListener, MdnsListenerDelegate};
use net_dns_s1::mdns_listener_update_type::MdnsListenerUpdateType;

/// The state that the listener and the callbacks that it gives out share.
struct Shared {
    /// `internal_listener_`. Null after a connection error.
    internal_listener: RefCell<Option<Box<dyn MdnsListener>>>,
    /// `response_client_`.
    response_client: RefCell<Option<Remote<dyn MdnsListenClient>>>,
    /// `cancellation_callback_`.
    cancellation_callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// `network::HostResolverMdnsListener`.
pub struct HostResolverMdnsListener {
    shared: Rc<Shared>,
}

impl HostResolverMdnsListener {
    /// The C++ constructor. `resolver` is a reference here, where C++ takes a
    /// pointer that must not be null.
    pub fn new(resolver: &dyn HostResolver, host: &HostPortPair, query_type: DnsQueryType) -> Self {
        let listener = resolver.create_mdns_listener(host, query_type);
        Self {
            shared: Rc::new(Shared {
                internal_listener: RefCell::new(Some(listener)),
                response_client: RefCell::new(None),
                cancellation_callback: RefCell::new(None),
            }),
        }
    }

    /// `Start(response_client, cancellation_callback)`. Returns the error of
    /// the internal listener. On an error the pipe and the callback are dropped
    /// and nothing is kept.
    ///
    /// The C++ DCHECKs become `debug_assert!`s. If the internal listener is
    /// missing, which the C++ would dereference, this returns `ERR_FAILED`.
    pub fn start(
        &mut self,
        response_client: PendingRemote<dyn MdnsListenClient>,
        cancellation_callback: Box<dyn FnOnce()>,
    ) -> i32 {
        let shared = &self.shared;
        debug_assert!(shared.internal_listener.borrow().is_some());
        debug_assert!(shared.response_client.borrow().is_none());
        let delegate: Rc<dyn MdnsListenerDelegate> = Rc::new(ListenerDelegate {
            shared: Rc::downgrade(shared),
        });
        let rv = {
            // The delegate does not use `internal_listener`, so this borrow
            // does not clash with a call that the listener makes.
            let mut listener = shared.internal_listener.borrow_mut();
            match listener.as_mut() {
                Some(listener) => listener.start(delegate),
                None => ERR_FAILED,
            }
        };
        if rv != OK {
            return rv;
        }

        let client = response_client.bind();
        // The C++ uses an unretained `this`. This handler holds the shared state
        // weakly, and it cannot run after the listener is dropped, since the
        // pipe is dropped with it.
        let weak = Rc::downgrade(shared);
        client.set_disconnect_handler(move || {
            if let Some(shared) = weak.upgrade() {
                on_connection_error(&shared);
            }
        });
        *shared.response_client.borrow_mut() = Some(client);
        *shared.cancellation_callback.borrow_mut() = Some(cancellation_callback);
        OK
    }
}

impl Drop for HostResolverMdnsListener {
    /// `~HostResolverMdnsListener()`: drops the internal listener, then the
    /// pipe. The cancellation callback is not run.
    fn drop(&mut self) {
        let listener = self.shared.internal_listener.borrow_mut().take();
        drop(listener);
        let client = self.shared.response_client.borrow_mut().take();
        drop(client);
    }
}

/// `HostResolverMdnsListener::OnConnectionError()`: the client has gone. The
/// internal listener is dropped first. The cancellation callback runs last, as
/// it may drop the `HostResolverMdnsListener`.
fn on_connection_error(shared: &Shared) {
    debug_assert!(shared.cancellation_callback.borrow().is_some());
    let listener = shared.internal_listener.borrow_mut().take();
    drop(listener);
    let callback = shared.cancellation_callback.borrow_mut().take();
    if let Some(callback) = callback {
        callback();
    }
}

/// The delegate that the internal listener reports to. It is the C++ `this` of
/// the `Delegate` methods.
struct ListenerDelegate {
    shared: Weak<Shared>,
}

impl ListenerDelegate {
    /// Posts a call to the response client. Does nothing if the listener is
    /// gone, which the C++ cannot have here.
    fn send(&self, call: impl FnOnce(&(dyn MdnsListenClient + 'static)) + 'static) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let client = shared.response_client.borrow();
        debug_assert!(client.is_some(), "the response client is bound by Start");
        if let Some(client) = client.as_ref() {
            client.call(call);
        }
    }
}

impl MdnsListenerDelegate for ListenerDelegate {
    fn on_address_result(
        &self,
        update_type: MdnsListenerUpdateType,
        result_type: DnsQueryType,
        address: IPEndPoint,
    ) {
        let update_type = update_type_to_mojom(update_type);
        let query_type = query_type_to_mojom(result_type);
        let endpoint = ip_endpoint_to_mojom(&address);
        self.send(move |client| client.on_address_result(update_type, query_type, endpoint));
    }

    fn on_text_result(
        &self,
        update_type: MdnsListenerUpdateType,
        result_type: DnsQueryType,
        text_records: Vec<String>,
    ) {
        let update_type = update_type_to_mojom(update_type);
        let query_type = query_type_to_mojom(result_type);
        self.send(move |client| client.on_text_result(update_type, query_type, text_records));
    }

    fn on_hostname_result(
        &self,
        update_type: MdnsListenerUpdateType,
        result_type: DnsQueryType,
        host: HostPortPair,
    ) {
        let update_type = update_type_to_mojom(update_type);
        let query_type = query_type_to_mojom(result_type);
        let host = host_port_pair_to_mojom(&host);
        self.send(move |client| client.on_hostname_result(update_type, query_type, host));
    }

    fn on_unhandled_result(&self, update_type: MdnsListenerUpdateType, result_type: DnsQueryType) {
        let update_type = update_type_to_mojom(update_type);
        let query_type = query_type_to_mojom(result_type);
        self.send(move |client| client.on_unhandled_result(update_type, query_type));
    }
}

/// The `net::MdnsListenerUpdateType` to `MdnsListenClient_UpdateType` typemap.
fn update_type_to_mojom(update_type: MdnsListenerUpdateType) -> MdnsListenClient_UpdateType {
    match update_type {
        MdnsListenerUpdateType::Added => MdnsListenClient_UpdateType::ADDED,
        MdnsListenerUpdateType::Changed => MdnsListenClient_UpdateType::CHANGED,
        MdnsListenerUpdateType::Removed => MdnsListenClient_UpdateType::REMOVED,
    }
}

/// The `net::DnsQueryType` to mojom `DnsQueryType` typemap.
fn query_type_to_mojom(query_type: DnsQueryType) -> MojomDnsQueryType {
    match query_type {
        DnsQueryType::Unspecified => MojomDnsQueryType::UNSPECIFIED,
        DnsQueryType::A => MojomDnsQueryType::A,
        DnsQueryType::Aaaa => MojomDnsQueryType::AAAA,
        DnsQueryType::Txt => MojomDnsQueryType::TXT,
        DnsQueryType::Ptr => MojomDnsQueryType::PTR,
        DnsQueryType::Srv => MojomDnsQueryType::SRV,
        DnsQueryType::Https => MojomDnsQueryType::HTTPS,
    }
}

/// The `net::IPEndPoint` to mojom `IPEndPoint` typemap: the address bytes,
/// which are as many as the address has, and the port.
fn ip_endpoint_to_mojom(endpoint: &IPEndPoint) -> MojomIPEndPoint {
    MojomIPEndPoint {
        address: MojomIPAddress {
            address_bytes: endpoint.address().bytes().span().to_vec(),
        },
        port: endpoint.port(),
    }
}

/// The `net::HostPortPair` to mojom `HostPortPair` typemap.
fn host_port_pair_to_mojom(pair: &HostPortPair) -> MojomHostPortPair {
    MojomHostPortPair {
        host: pair.host().to_string(),
        port: pair.port(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::net_error_list::ERR_NAME_NOT_RESOLVED;
    use net_base_s3::network_handle::NetworkHandle;
    use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
    use net_dns_s1::host_resolver::{
        create_failing_request, create_failing_service_endpoint_request, Host,
        ResolveHostParameters, ResolveHostRequest, ServiceEndpointRequest,
    };
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use url_s3::scheme_host_port::SchemeHostPort;

    type Log = Rc<RefCell<Vec<String>>>;
    type Slot = Rc<RefCell<Option<Rc<dyn MdnsListenerDelegate>>>>;

    /// Records the calls that reach the client.
    struct Client {
        log: Log,
    }

    impl MdnsListenClient for Client {
        fn on_address_result(
            &self,
            update_type: MdnsListenClient_UpdateType,
            query_type: MojomDnsQueryType,
            endpoint: MojomIPEndPoint,
        ) {
            self.log.borrow_mut().push(format!(
                "address {update_type:?} {query_type:?} {:?} {}",
                endpoint.address.address_bytes, endpoint.port
            ));
        }

        fn on_text_result(
            &self,
            update_type: MdnsListenClient_UpdateType,
            query_type: MojomDnsQueryType,
            text_records: Vec<String>,
        ) {
            self.log.borrow_mut().push(format!(
                "text {update_type:?} {query_type:?} {text_records:?}"
            ));
        }

        fn on_hostname_result(
            &self,
            update_type: MdnsListenClient_UpdateType,
            query_type: MojomDnsQueryType,
            host: MojomHostPortPair,
        ) {
            self.log.borrow_mut().push(format!(
                "host {update_type:?} {query_type:?} {}:{}",
                host.host, host.port
            ));
        }

        fn on_unhandled_result(
            &self,
            update_type: MdnsListenClient_UpdateType,
            query_type: MojomDnsQueryType,
        ) {
            self.log
                .borrow_mut()
                .push(format!("unhandled {update_type:?} {query_type:?}"));
        }
    }

    /// A listener that returns `rv` from `start`, keeps the delegate in `slot`
    /// and sets `dropped` when it is dropped.
    struct FakeListener {
        rv: i32,
        slot: Slot,
        dropped: Rc<Cell<bool>>,
    }

    impl MdnsListener for FakeListener {
        fn start(&mut self, delegate: Rc<dyn MdnsListenerDelegate>) -> i32 {
            *self.slot.borrow_mut() = Some(delegate);
            self.rv
        }
    }

    impl Drop for FakeListener {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    /// A resolver whose only working part is `create_mdns_listener`. Every
    /// request fails.
    struct FakeResolver {
        rv: i32,
        slot: Slot,
        dropped: Rc<Cell<bool>>,
    }

    impl HostResolver for FakeResolver {
        fn on_shutdown(&mut self) {}

        fn create_request(
            &self,
            _host: SchemeHostPort,
            _network_anonymization_key: NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: NetLogWithSource<'_>,
            _optional_parameters: Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            create_failing_request(ERR_FAILED)
        }

        fn create_request_for_host_port(
            &self,
            _host: &HostPortPair,
            _network_anonymization_key: &NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: &NetLogWithSource<'_>,
            _optional_parameters: &Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            create_failing_request(ERR_FAILED)
        }

        fn create_service_endpoint_request(
            &self,
            _host: Host,
            _network_anonymization_key: NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: NetLogWithSource<'_>,
            _parameters: ResolveHostParameters,
        ) -> Box<dyn ServiceEndpointRequest> {
            create_failing_service_endpoint_request(ERR_FAILED)
        }

        fn is_happy_eyeballs_v3_enabled(&self) -> bool {
            false
        }

        fn create_mdns_listener(
            &self,
            _host: &HostPortPair,
            _query_type: DnsQueryType,
        ) -> Box<dyn MdnsListener> {
            Box::new(FakeListener {
                rv: self.rv,
                slot: Rc::clone(&self.slot),
                dropped: Rc::clone(&self.dropped),
            })
        }
    }

    fn resolver(rv: i32) -> (FakeResolver, Slot, Rc<Cell<bool>>) {
        let slot: Slot = Rc::default();
        let dropped = Rc::new(Cell::new(false));
        let resolver = FakeResolver {
            rv,
            slot: Rc::clone(&slot),
            dropped: Rc::clone(&dropped),
        };
        (resolver, slot, dropped)
    }

    #[test]
    fn results_reach_the_client_in_order() {
        let queue = TaskQueue::default();
        let log: Log = Rc::default();
        let (resolver, slot, _dropped) = resolver(OK);
        let host = HostPortPair::new("example.local", 5353);
        let mut listener = HostResolverMdnsListener::new(&resolver, &host, DnsQueryType::A);
        let (remote, receiver) = pipe::<dyn MdnsListenClient>(&queue);
        let _receiver: Receiver<dyn MdnsListenClient> = receiver.bind(Rc::new(Client {
            log: Rc::clone(&log),
        }));
        let cancelled = Rc::new(Cell::new(false));
        let flag = Rc::clone(&cancelled);
        assert_eq!(listener.start(remote, Box::new(move || flag.set(true))), OK);

        let delegate = slot.borrow().clone();
        let Some(delegate) = delegate else {
            panic!("the internal listener is given the delegate");
        };
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal("192.0.2.1"));
        delegate.on_address_result(
            MdnsListenerUpdateType::Added,
            DnsQueryType::A,
            IPEndPoint::new(address, 5353, None),
        );
        delegate.on_text_result(
            MdnsListenerUpdateType::Changed,
            DnsQueryType::Txt,
            vec!["a=b".to_string()],
        );
        delegate.on_hostname_result(
            MdnsListenerUpdateType::Removed,
            DnsQueryType::Srv,
            HostPortPair::new("host.local", 80),
        );
        delegate.on_unhandled_result(MdnsListenerUpdateType::Added, DnsQueryType::Ptr);
        queue.run_until_idle();

        assert_eq!(
            [
                "address ADDED A [192, 0, 2, 1] 5353",
                "text CHANGED TXT [\"a=b\"]",
                "host REMOVED SRV host.local:80",
                "unhandled ADDED PTR",
            ],
            log.borrow().as_slice()
        );
        assert!(!cancelled.get());
    }

    #[test]
    fn a_failed_start_keeps_nothing_and_runs_no_callback() {
        let queue = TaskQueue::default();
        let (resolver, slot, dropped) = resolver(ERR_NAME_NOT_RESOLVED);
        let host = HostPortPair::new("example.local", 5353);
        let mut listener = HostResolverMdnsListener::new(&resolver, &host, DnsQueryType::A);
        let (remote, _receiver) = pipe::<dyn MdnsListenClient>(&queue);
        let cancelled = Rc::new(Cell::new(false));
        let flag = Rc::clone(&cancelled);

        assert_eq!(
            listener.start(remote, Box::new(move || flag.set(true))),
            ERR_NAME_NOT_RESOLVED
        );
        queue.run_until_idle();
        assert!(!cancelled.get());
        assert!(listener.shared.response_client.borrow().is_none());
        assert!(listener.shared.cancellation_callback.borrow().is_none());
        assert!(!dropped.get());
        assert!(slot.borrow().is_some());
    }

    #[test]
    fn closing_the_client_cancels_and_drops_the_internal_listener() {
        let queue = TaskQueue::default();
        let (resolver, _slot, dropped) = resolver(OK);
        let host = HostPortPair::new("example.local", 5353);
        let mut listener = HostResolverMdnsListener::new(&resolver, &host, DnsQueryType::A);
        let log: Log = Rc::default();
        let (remote, receiver) = pipe::<dyn MdnsListenClient>(&queue);
        let receiver = receiver.bind(Rc::new(Client { log }));
        let cancelled = Rc::new(Cell::new(false));
        let flag = Rc::clone(&cancelled);
        assert_eq!(listener.start(remote, Box::new(move || flag.set(true))), OK);

        drop(receiver);
        queue.run_until_idle();
        assert!(cancelled.get());
        assert!(dropped.get());
        assert!(listener.shared.internal_listener.borrow().is_none());
    }

    #[test]
    fn dropping_the_listener_drops_the_internal_listener_and_cancels_nothing() {
        let queue = TaskQueue::default();
        let log: Log = Rc::default();
        let (resolver, slot, dropped) = resolver(OK);
        let host = HostPortPair::new("example.local", 5353);
        let mut listener = HostResolverMdnsListener::new(&resolver, &host, DnsQueryType::A);
        let (remote, receiver) = pipe::<dyn MdnsListenClient>(&queue);
        let _receiver = receiver.bind(Rc::new(Client {
            log: Rc::clone(&log),
        }));
        let cancelled = Rc::new(Cell::new(false));
        let flag = Rc::clone(&cancelled);
        assert_eq!(listener.start(remote, Box::new(move || flag.set(true))), OK);
        let delegate = slot.borrow().clone();
        let Some(delegate) = delegate else {
            panic!("the internal listener is given the delegate");
        };

        drop(listener);
        assert!(dropped.get());
        // A report that arrives after the listener is gone does nothing.
        delegate.on_unhandled_result(MdnsListenerUpdateType::Added, DnsQueryType::A);
        queue.run_until_idle();
        assert!(log.borrow().is_empty());
        assert!(!cancelled.get());
    }
}
