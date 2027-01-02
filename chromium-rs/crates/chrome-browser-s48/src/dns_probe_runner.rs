// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/net/dns_probe_runner.{h,cc}`.
//!
//! The runner resolves `google.com` for A records through a `HostResolver` that
//! the network context creates, and evaluates the answer. It reports the answer
//! as a [`ProbeResult`].
//!
//! Differences from the C++:
//! - The constructor takes the `TaskQueue` that the mojo pipes deliver on. The
//!   C++ uses the current sequence, and this crate has no current sequence.
//! - The DNS configuration overrides are kept in the mojom form that
//!   `CreateHostResolver` takes. The C++ keeps `net::DnsConfigOverrides` and
//!   converts it at each call. [`crate::secure_dns_util::make_probe_runner`]
//!   builds the mojom form from a DNS-over-HTTPS config.
//! - The network context is the trait [`CreateHostResolver`], which every
//!   `NetworkContext` implements. The getter returns `None` where the C++ getter
//!   returns a null pointer; the runner panics then.
//! - A callback that arrives after the runner is dropped is not run. The C++
//!   mojo receiver is destroyed with the runner in the same way.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings::{self, PendingReceiver, Receiver, Remote};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoUnguessableToken;
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsConfigOverrides, DnsQueryType, HostResolver, HostResolverHost, ResolveHostClient,
    ResolveHostParameters, ResolveHostParameters_CacheUsage, ResolveHostParameters_Source,
};
use chromium_mojom::services::network::public::mojom::host_resolver_endpoint_result::HostResolverEndpointResult;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::{
    NetworkAnonymizationKey, NonEmptyNetworkAnonymizationKey,
};
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::network_isolation_partition::NetworkIsolationPartition;
use chromium_mojom::services::network::public::mojom::network_param::{
    HostPortPair as MojoHostPortPair, ResolveErrorInfo,
};
use chromium_mojom::services::network::public::mojom::schemeful_site::SchemefulSite;
use net_base_s2::net_error_list::{
    ERR_DNS_CACHE_MISS, ERR_DNS_FORMAT_ERROR, ERR_DNS_MALFORMED_RESPONSE, ERR_DNS_NOT_IMPLEMENTED,
    ERR_DNS_OTHER_FAILURE, ERR_DNS_REFUSED, ERR_DNS_SERVER_FAILURE, ERR_DNS_SERVER_REQUIRES_TCP,
    ERR_DNS_SORT_ERROR, ERR_FAILED, ERR_NAME_NOT_RESOLVED, OK,
};

#[cfg(test)]
mod test_util;
#[cfg(test)]
mod tests;

/// `DnsProbeRunner::kKnownGoodHostname`.
pub const KNOWN_GOOD_HOSTNAME: &str = "google.com";

/// `DnsProbeRunner::Result`. The values are used in histograms, so keep their
/// order and add new values at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeResult {
    /// `UNKNOWN`: the probe could not tell whether DNS works.
    Unknown,
    /// `CORRECT`: the response contains at least one A record.
    Correct,
    /// `INCORRECT`: the response claimed success but included no A records.
    Incorrect,
    /// `FAILING`: the response included an error or was malformed.
    Failing,
    /// `UNREACHABLE`: no response was received (timeout, network unreachable).
    Unreachable,
}

/// The part of `network::mojom::NetworkContext` that the runner uses.
pub trait CreateHostResolver {
    /// `CreateHostResolver`: binds `host_resolver` to a new host resolver that
    /// uses `config_overrides`.
    fn create_host_resolver(
        &self,
        config_overrides: Option<DnsConfigOverrides>,
        host_resolver: PendingReceiver<dyn HostResolver>,
    );
}

impl<T: NetworkContext + ?Sized> CreateHostResolver for T {
    fn create_host_resolver(
        &self,
        config_overrides: Option<DnsConfigOverrides>,
        host_resolver: PendingReceiver<dyn HostResolver>,
    ) {
        NetworkContext::create_host_resolver(self, config_overrides, host_resolver);
    }
}

/// `network::NetworkContextGetter`: returns the network context, or `None`
/// where the C++ getter returns a null pointer. The runner may call it many
/// times.
pub type NetworkContextGetter<N> = Rc<dyn Fn() -> Option<Rc<N>>>;

/// `DnsProbeRunner`: runs DNS probes and evaluates the responses.
///
/// Dropping the runner ends a probe that is running, and its callback is not
/// run.
pub struct DnsProbeRunner<N: ?Sized + CreateHostResolver + 'static> {
    imp: Rc<DnsProbeRunnerImpl<N>>,
}

impl<N: ?Sized + CreateHostResolver + 'static> DnsProbeRunner<N> {
    /// The constructor. Creates a host resolver through
    /// `network_context_getter`, with `dns_config_overrides`.
    pub fn new(
        dns_config_overrides: DnsConfigOverrides,
        network_context_getter: NetworkContextGetter<N>,
        queue: TaskQueue,
    ) -> Self {
        let imp = Rc::new_cyclic(|weak| DnsProbeRunnerImpl {
            weak_self: weak.clone(),
            queue,
            dns_config_overrides,
            network_context_getter,
            host_resolver: RefCell::new(None),
            receiver: RefCell::new(None),
            callback: RefCell::new(None),
            result: Cell::new(ProbeResult::Unknown),
        });
        imp.create_host_resolver();
        Self { imp }
    }

    /// `RunProbe`: starts a probe. `callback` runs when the result is ready.
    /// It must not be started again before the callback runs, but it may be
    /// started from inside the callback.
    ///
    /// Panics where the C++ `CHECK`s fail: when a probe is already running, or
    /// when the host resolver is not bound.
    pub fn run_probe(&self, callback: Box<dyn FnOnce()>) {
        self.imp.run_probe(callback);
    }

    /// `IsRunning`: true while a probe runs. It is true after `run_probe`
    /// returns, and false during and after the callback.
    pub fn is_running(&self) -> bool {
        self.imp.callback.borrow().is_some()
    }

    /// `result()`: the result of the last probe.
    pub fn result(&self) -> ProbeResult {
        self.imp.result.get()
    }

    /// `GetConfigOverridesForTesting`.
    pub fn get_config_overrides_for_testing(&self) -> DnsConfigOverrides {
        self.imp.dns_config_overrides.clone()
    }
}

/// `DnsProbeRunner` with its state. The mojo callbacks hold a `Weak` to this
/// object, so that the pipes do not keep it alive.
struct DnsProbeRunnerImpl<N: ?Sized + CreateHostResolver + 'static> {
    weak_self: Weak<DnsProbeRunnerImpl<N>>,
    queue: TaskQueue,
    dns_config_overrides: DnsConfigOverrides,
    network_context_getter: NetworkContextGetter<N>,
    /// `host_resolver_`: the host resolver of the network context.
    host_resolver: RefCell<Option<Remote<dyn HostResolver>>>,
    /// `receiver_`: receives the answer of the running probe.
    receiver: RefCell<Option<Receiver<dyn ResolveHostClient>>>,
    /// `callback_`: set while a probe runs. Taken before it runs.
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `result_`.
    result: Cell<ProbeResult>,
}

impl<N: ?Sized + CreateHostResolver + 'static> DnsProbeRunnerImpl<N> {
    /// `RunProbe`.
    fn run_probe(&self, callback: Box<dyn FnOnce()>) {
        assert!(
            self.host_resolver.borrow().is_some(),
            "the host resolver must be bound"
        );
        assert!(
            self.callback.borrow().is_none(),
            "a probe is already running"
        );
        assert!(
            self.receiver.borrow().is_none(),
            "the receiver must not be bound"
        );

        let parameters = ResolveHostParameters {
            dns_query_type: DnsQueryType::A,
            source: ResolveHostParameters_Source::DNS,
            cache_usage: ResolveHostParameters_CacheUsage::DISALLOWED,
            ..Default::default()
        };

        // The host is a HostPortPair, not a URL, so that no HTTPS DNS record
        // query is made.
        let host = HostResolverHost::HostPortPair(MojoHostPortPair {
            host: KNOWN_GOOD_HOSTNAME.to_string(),
            port: 443,
        });

        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn ResolveHostClient>(&self.queue);
        let target: Rc<dyn ResolveHostClient> = Rc::new(ResolveHostClientTarget {
            runner: self.weak_self.clone(),
        });
        let receiver = pending_receiver.bind(target);
        receiver.set_disconnect_handler(disconnect_handler(&self.weak_self));
        *self.receiver.borrow_mut() = Some(receiver);
        *self.callback.borrow_mut() = Some(callback);

        // Transient: the results are not cached, so no cache is shared.
        let nak = transient_network_anonymization_key();
        if let Some(host_resolver) = self.host_resolver.borrow().as_ref() {
            host_resolver.call(move |host_resolver| {
                host_resolver.resolve_host(host, nak, Some(parameters), pending_remote);
            });
        }
    }

    /// `OnComplete`.
    fn on_complete(&self, resolve_error_info: ResolveErrorInfo, resolved_addresses: AddressList) {
        // The callback is taken before it runs, so that it may start a probe.
        let callback = self.callback.borrow_mut().take();
        let callback = callback.expect("OnComplete needs a probe that is running");

        self.result.set(evaluate_response(
            resolve_error_info.error,
            &resolved_addresses,
        ));
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);

        // ResolveHost calls OnComplete asynchronously, so the callback can run
        // here.
        callback();
    }

    /// `CreateHostResolver`.
    fn create_host_resolver(&self) {
        *self.host_resolver.borrow_mut() = None;
        let network_context = (self.network_context_getter)()
            .expect("the network context getter must return a network context");
        let (pending_remote, pending_receiver) = bindings::pipe::<dyn HostResolver>(&self.queue);
        let remote = pending_remote.bind();
        network_context
            .create_host_resolver(Some(self.dns_config_overrides.clone()), pending_receiver);
        *self.host_resolver.borrow_mut() = Some(remote);
    }

    /// `OnMojoConnectionError`: the host resolver went away before it
    /// answered. The runner creates a new one, and reports a failure to
    /// resolve, which gives `UNKNOWN`.
    fn on_mojo_connection_error(&self) {
        self.create_host_resolver();
        self.on_complete(
            ResolveErrorInfo {
                error: ERR_FAILED,
                is_secure_network_error: false,
            },
            AddressList {
                addresses: Vec::new(),
                dns_aliases: Vec::new(),
            },
        );
    }
}

/// The `ResolveHostClient` of a probe. The C++ runner is the client. Here the
/// receiver holds a `Weak` to the runner.
struct ResolveHostClientTarget<N: ?Sized + CreateHostResolver + 'static> {
    runner: Weak<DnsProbeRunnerImpl<N>>,
}

impl<N: ?Sized + CreateHostResolver + 'static> ResolveHostClient for ResolveHostClientTarget<N> {
    fn on_complete(
        &self,
        _result: i32,
        resolve_error_info: ResolveErrorInfo,
        resolved_addresses: AddressList,
        _alternative_endpoints: Vec<HostResolverEndpointResult>,
    ) {
        if let Some(runner) = self.runner.upgrade() {
            runner.on_complete(resolve_error_info, resolved_addresses);
        }
    }

    fn on_text_results(&self, _text_results: Vec<String>) {
        panic!("DnsProbeRunner does not expect text results");
    }

    fn on_hostname_results(&self, _hosts: Vec<MojoHostPortPair>) {
        panic!("DnsProbeRunner does not expect hostname results");
    }
}

/// The disconnect handler of the receiver. It runs when the host resolver
/// goes away before it answers.
fn disconnect_handler<N: ?Sized + CreateHostResolver + 'static>(
    weak: &Weak<DnsProbeRunnerImpl<N>>,
) -> impl FnOnce() + 'static {
    let weak = weak.clone();
    move || {
        if let Some(runner) = weak.upgrade() {
            runner.on_mojo_connection_error();
        }
    }
}

/// `EvaluateResponse`: turns the net error and the addresses of an answer into
/// a result.
fn evaluate_response(net_error: i32, resolved_addresses: &AddressList) -> ProbeResult {
    match net_error {
        OK => {
            if resolved_addresses.addresses.is_empty() {
                ProbeResult::Incorrect
            } else {
                ProbeResult::Correct
            }
        }
        // ERR_DNS_CACHE_MISS means the host resolver did not attempt DNS, so
        // the result that DNS would give is unknown.
        ERR_FAILED | ERR_DNS_CACHE_MISS => ProbeResult::Unknown,
        // The server is working, but the answer is wrong.
        ERR_NAME_NOT_RESOLVED => ProbeResult::Incorrect,
        // The server answered, but with an error or a malformed response.
        ERR_DNS_MALFORMED_RESPONSE
        | ERR_DNS_SERVER_REQUIRES_TCP
        | ERR_DNS_FORMAT_ERROR
        | ERR_DNS_SERVER_FAILURE
        | ERR_DNS_NOT_IMPLEMENTED
        | ERR_DNS_REFUSED
        | ERR_DNS_OTHER_FAILURE
        | ERR_DNS_SORT_ERROR => ProbeResult::Failing,
        // ERR_DNS_TIMED_OUT and any other error: the server was never reached.
        _ => ProbeResult::Unreachable,
    }
}

/// `net::NetworkAnonymizationKey::CreateTransient()`: a key with a random
/// nonce.
fn transient_network_anonymization_key() -> NetworkAnonymizationKey {
    let token = UnguessableToken::create(&SystemRandom).token();
    NetworkAnonymizationKey::NonEmpty(NonEmptyNetworkAnonymizationKey {
        top_frame_site: SchemefulSite::default(),
        is_cross_site: false,
        nonce: Some(MojoUnguessableToken {
            high: token.high,
            low: token.low,
        }),
        network_isolation_partition: NetworkIsolationPartition::default(),
    })
}
