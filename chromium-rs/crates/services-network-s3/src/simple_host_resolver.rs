// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/simple_host_resolver.h` and `.cc`.
//!
//! The C++ class wraps `mojom::HostResolver`, so that a caller gives a callback
//! instead of a `ResolveHostClient`. Each request gets a pipe with its own
//! client, which is kept in a table until the reply or the pipe break.
//!
//! Difference from the C++: the parameters and results are the mojom types of
//! `chromium-mojom`. The C++ uses `net::` types, which the typemaps of
//! `mojom` convert to; those typemaps are not in this slice.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, Receiver};
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    HostResolverHost, ResolveHostClient, ResolveHostParameters,
};
use chromium_mojom::services::network::public::mojom::host_resolver_endpoint_result::HostResolverEndpointResult;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::network_param::ResolveErrorInfo;
use net_base_s2::net_error_list::ERR_FAILED;

use crate::resolve_host_client_base::ResolveHostClientBase;

/// `SimpleHostResolver::ResolveHostCallback`: the arguments of
/// `ResolveHostClient::OnComplete`.
pub type ResolveHostCallback =
    Box<dyn FnOnce(i32, ResolveErrorInfo, AddressList, Vec<HostResolverEndpointResult>)>;

/// `SimpleHostResolver::NetworkContextFactory`: gives the network context to
/// use for a request. The context may change over time.
pub type NetworkContextFactory = Box<dyn Fn() -> Rc<dyn NetworkContext>>;

/// `network::SimpleHostResolver`. Deleting it cancels the outstanding requests,
/// and their callbacks are not run.
pub trait SimpleHostResolver {
    /// Mimics `mojom::HostResolver::ResolveHost()`, but gives the result to
    /// `callback` instead of an `OnComplete()` call on a client.
    ///
    /// If the pipe breaks, `callback` runs with `net::ERR_FAILED`.
    fn resolve_host(
        &self,
        host: HostResolverHost,
        network_anonymization_key: NetworkAnonymizationKey,
        optional_parameters: Option<ResolveHostParameters>,
        callback: ResolveHostCallback,
    );

    /// `SimpleHostResolver::GetNumOutstandingRequestsForTesting()`.
    fn get_num_outstanding_requests_for_testing(&self) -> u32;
}

/// `SimpleHostResolver::Create(NetworkContextFactory)`: the network context may
/// change, for instance when it comes from a StoragePartition.
pub fn create_with_factory(
    factory: NetworkContextFactory,
    queue: TaskQueue,
) -> Box<dyn SimpleHostResolver> {
    Box::new(SimpleHostResolverImpl::new(None, Some(factory), queue))
}

/// `SimpleHostResolver::Create(mojom::NetworkContext*)`. The C++ takes a raw
/// pointer that must outlive the resolver. Here the resolver holds an `Rc`, so
/// the context stays alive as long as the resolver does.
pub fn create(
    network_context: Rc<dyn NetworkContext>,
    queue: TaskQueue,
) -> Box<dyn SimpleHostResolver> {
    Box::new(SimpleHostResolverImpl::new(
        Some(network_context),
        None,
        queue,
    ))
}

/// A request that waits for its reply.
struct PendingRequest {
    /// Kept so that the pipe stays open until the reply.
    receiver: Receiver<dyn ResolveHostClient>,
    callback: ResolveHostCallback,
}

struct Inner {
    queue: TaskQueue,
    network_context: Option<Rc<dyn NetworkContext>>,
    network_context_factory: Option<NetworkContextFactory>,
    requests: RefCell<BTreeMap<u64, PendingRequest>>,
    next_id: Cell<u64>,
}

impl Inner {
    /// `SimpleHostResolverImpl::GetNetworkContext()`.
    fn network_context(&self) -> Option<Rc<dyn NetworkContext>> {
        match &self.network_context_factory {
            Some(factory) => Some(factory()),
            None => self.network_context.clone(),
        }
    }

    /// Takes the request out of the table, so that it can be answered once.
    fn take_request(&self, id: u64) -> Option<PendingRequest> {
        self.requests.borrow_mut().remove(&id)
    }

    /// `OnReceiverDisconnected()`: the pipe of request `id` broke.
    fn on_receiver_disconnected(&self, id: u64) {
        if let Some(request) = self.take_request(id) {
            (request.callback)(
                ERR_FAILED,
                ResolveErrorInfo {
                    error: ERR_FAILED,
                    is_secure_network_error: false,
                },
                AddressList::default(),
                Vec::new(),
            );
        }
    }
}

/// `SimpleHostResolverImpl`. Build it with [`create`] or [`create_with_factory`].
struct SimpleHostResolverImpl {
    inner: Rc<Inner>,
}

impl SimpleHostResolverImpl {
    fn new(
        network_context: Option<Rc<dyn NetworkContext>>,
        network_context_factory: Option<NetworkContextFactory>,
        queue: TaskQueue,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                queue,
                network_context,
                network_context_factory,
                requests: RefCell::new(BTreeMap::new()),
                next_id: Cell::new(0),
            }),
        }
    }
}

/// The client of one request. It is bound to the receiver of the request.
struct RequestClient {
    id: u64,
    owner: Weak<Inner>,
}

impl ResolveHostClient for RequestClient {
    fn on_complete(
        &self,
        result: i32,
        resolve_error_info: ResolveErrorInfo,
        resolved_addresses: AddressList,
        alternative_endpoints: Vec<HostResolverEndpointResult>,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        // The receiver is removed before the callback runs, as in C++. Dropping
        // it closes the pipe.
        let Some(request) = owner.take_request(self.id) else {
            return;
        };
        drop(request.receiver);
        (request.callback)(
            result,
            resolve_error_info,
            resolved_addresses,
            alternative_endpoints,
        );
    }

    fn on_text_results(&self, text_results: Vec<String>) {
        ResolveHostClientBase::on_text_results(&text_results);
    }

    fn on_hostname_results(
        &self,
        hosts: Vec<chromium_mojom::services::network::public::mojom::network_param::HostPortPair>,
    ) {
        ResolveHostClientBase::on_hostname_results(&hosts);
    }
}

impl SimpleHostResolver for SimpleHostResolverImpl {
    fn resolve_host(
        &self,
        host: HostResolverHost,
        network_anonymization_key: NetworkAnonymizationKey,
        optional_parameters: Option<ResolveHostParameters>,
        callback: ResolveHostCallback,
    ) {
        let inner = &self.inner;
        let Some(network_context) = inner.network_context() else {
            // With no context the request cannot be sent. It is answered with an
            // error, so that the caller is not left waiting.
            (callback)(
                ERR_FAILED,
                ResolveErrorInfo {
                    error: ERR_FAILED,
                    is_secure_network_error: false,
                },
                AddressList::default(),
                Vec::new(),
            );
            return;
        };
        let (remote, receiver): (PendingRemote<dyn ResolveHostClient>, _) =
            bindings::pipe(&inner.queue);
        network_context.resolve_host(host, network_anonymization_key, optional_parameters, remote);
        let id = inner.next_id.get();
        inner.next_id.set(id + 1);
        let receiver = receiver.bind(Rc::new(RequestClient {
            id,
            owner: Rc::downgrade(inner),
        }));
        let owner = Rc::downgrade(inner);
        receiver.set_disconnect_handler(move || {
            if let Some(owner) = owner.upgrade() {
                owner.on_receiver_disconnected(id);
            }
        });
        inner
            .requests
            .borrow_mut()
            .insert(id, PendingRequest { receiver, callback });
    }

    fn get_num_outstanding_requests_for_testing(&self) -> u32 {
        u32::try_from(self.inner.requests.borrow().len()).unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_network_context::FakeNetworkContext;
    use chromium_mojom::services::network::public::mojom::host_resolver::DnsQueryType;
    use chromium_mojom::services::network::public::mojom::host_resolver::HostResolverHost as Host;
    use chromium_mojom::services::network::public::mojom::network_param::HostPortPair;
    use net_base_s2::net_error_list::{ERR_FAILED, ERR_NAME_NOT_RESOLVED, OK};

    /// One request of the test: the host and port, and whether the client is
    /// dropped instead of answered.
    struct Request {
        host: &'static str,
        port: u16,
        reset_client: bool,
    }

    /// The expected result of a request.
    struct Expected {
        result: i32,
        /// The address of the reply, if there is one.
        address: Option<([u8; 4], u16)>,
    }

    /// `SimpleHostResolverTest.ResolveFourAddresses`: four requests with a pass,
    /// a name error, a pass, and a pipe break that gives `ERR_FAILED`.
    #[test]
    fn resolve_four_addresses() {
        let queue = TaskQueue::default();
        let network_context = Rc::new(FakeNetworkContext::new(
            queue.clone(),
            vec![
                ("example.test".to_owned(), [98, 76, 54, 32]),
                ("another-example.test".to_owned(), [11, 22, 33, 44]),
            ],
        ));
        let simple_resolver = create(network_context.clone(), queue.clone());

        let test_cases = [
            (
                Request {
                    host: "example.test",
                    port: 160,
                    reset_client: false,
                },
                Expected {
                    result: OK,
                    address: Some(([98, 76, 54, 32], 160)),
                },
            ),
            (
                Request {
                    host: "unknown",
                    port: 15,
                    reset_client: false,
                },
                Expected {
                    result: ERR_NAME_NOT_RESOLVED,
                    address: None,
                },
            ),
            (
                Request {
                    host: "another-example.test",
                    port: 85,
                    reset_client: false,
                },
                Expected {
                    result: OK,
                    address: Some(([11, 22, 33, 44], 85)),
                },
            ),
            (
                Request {
                    host: "example.test",
                    port: 3800,
                    reset_client: true,
                },
                Expected {
                    result: ERR_FAILED,
                    address: None,
                },
            ),
        ];

        assert_eq!(
            simple_resolver.get_num_outstanding_requests_for_testing(),
            0
        );
        let mut replies = Vec::new();
        for (request, _) in &test_cases {
            if request.reset_client {
                network_context.set_reset_client_for(request.host, request.port);
            }
            let reply: Rc<RefCell<Option<(i32, AddressList)>>> = Rc::new(RefCell::new(None));
            let sink = reply.clone();
            simple_resolver.resolve_host(
                Host::HostPortPair(HostPortPair {
                    host: request.host.to_owned(),
                    port: request.port,
                }),
                NetworkAnonymizationKey::Empty(Default::default()),
                Some(ResolveHostParameters {
                    dns_query_type: DnsQueryType::A,
                    ..ResolveHostParameters::default()
                }),
                Box::new(move |result, _info, addresses, _endpoints| {
                    *sink.borrow_mut() = Some((result, addresses));
                }),
            );
            replies.push(reply);
        }
        assert_eq!(
            simple_resolver.get_num_outstanding_requests_for_testing(),
            4
        );

        queue.run_until_idle();

        for ((_, expected), reply) in test_cases.iter().zip(&replies) {
            let reply = reply.borrow();
            let Some((result, addresses)) = reply.as_ref() else {
                panic!("every request gets a reply");
            };
            assert_eq!(*result, expected.result);
            match expected.address {
                None => assert!(addresses.addresses.is_empty()),
                Some((bytes, port)) => {
                    assert_eq!(addresses.addresses.len(), 1);
                    let endpoint = &addresses.addresses[0];
                    assert_eq!(endpoint.address.address_bytes, bytes.to_vec());
                    assert_eq!(endpoint.port, port);
                }
            }
        }

        // Every receiver has been erased.
        assert_eq!(
            simple_resolver.get_num_outstanding_requests_for_testing(),
            0
        );
    }
}
