// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/resolve_host_request.h` and `.cc`.
//!
//! `ResolveHostRequest` manages one request of `NetworkContext::ResolveHost()`.
//! It is also the control handle of the request, so a call to `cancel` on the
//! handle cancels the request. The result goes to the response client, and then
//! to the completion callback.
//!
//! Differences from the C++:
//! - The constructor takes the `net` types of the target, which are converted from
//!   the mojom types by the typemaps. Those are not in this slice.
//! - The canonicalization of a host takes the IDNA object as a parameter, since
//!   `net::CanonicalizeHost` needs one.
//! - The results sent to the client are converted to the mojom types here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::address_list::AddressList as MojomAddressList;
use chromium_mojom::services::network::public::mojom::connection_endpoint_metadata::ConnectionEndpointMetadata as MojomMetadata;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    ResolveHostClient, ResolveHostHandle,
};
use chromium_mojom::services::network::public::mojom::host_resolver_endpoint_result::HostResolverEndpointResult as MojomEndpointResult;
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIPEndPoint;
use chromium_mojom::services::network::public::mojom::network_param::{
    HostPortPair as MojomHostPortPair, ResolveErrorInfo as MojomResolveErrorInfo,
};
use net_base_s1::url_util::canonicalize_host;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, ERR_NAME_NOT_RESOLVED, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::address_list::AddressList;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::{
    HostResolver, ResolveHostParameters, ResolveHostRequest as NetResolveHostRequest,
};
use net_dns_s1::host_resolver_results::HostResolverEndpointResult;
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source_type::NetLogSourceType;
use third_party_api::icu::Idna;
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s3::scheme_host_port::SchemeHostPort;

/// The host of a request: a host and port, or a scheme, host and port.
pub enum ResolveHostTarget {
    HostPortPair(HostPortPair),
    SchemeHostPort(SchemeHostPort),
}

/// The state of one request. It is kept in an `Rc` that the control handle and
/// the completion callback hold weakly.
struct State {
    internal_request: Option<Box<dyn NetResolveHostRequest>>,
    control_handle_receiver: Option<Receiver<dyn ResolveHostHandle>>,
    response_client: Option<Remote<dyn ResolveHostClient>>,
    callback: Option<CompletionOnceCallback>,
    cancelled: bool,
    /// The error info for a cancelled request.
    resolve_error_info: ResolveErrorInfo,
}

/// `ResolveHostRequest`: a request of `NetworkContext::ResolveHost()`.
pub struct ResolveHostRequest {
    state: Rc<RefCell<State>>,
}

/// The control handle of a request. It holds the request state weakly.
struct ControlHandle {
    state: Weak<RefCell<State>>,
}

impl ResolveHostHandle for ControlHandle {
    fn cancel(&self, result: i32) {
        if let Some(state) = self.state.upgrade() {
            cancel(&state, result);
        }
    }
}

/// `TryToCanonicalizeHost`: canonicalizes the host of the pair, if that is
/// possible. Otherwise the pair is left as it is.
fn try_to_canonicalize_host(host_port_pair: &mut HostPortPair, idna: &dyn Idna) {
    let mut info = CanonHostInfo::default();
    let canonicalized = canonicalize_host(idna, host_port_pair.host(), &mut info);
    if info.family != Family::Broken {
        host_port_pair.set_host(&canonicalized);
    }
}

/// `cancel`: the request is cancelled with `error`, and the client gets the
/// error. A second cancel does nothing.
fn cancel(state: &Rc<RefCell<State>>, error: i32) {
    debug_assert_ne!(OK, error);
    let internal = {
        let mut s = state.borrow_mut();
        if s.cancelled {
            return;
        }
        s.cancelled = true;
        s.resolve_error_info = ResolveErrorInfo::new(error, false);
        s.internal_request.take()
    };
    // The internal request is cancelled when it is dropped. That runs no
    // callback of this request, but it is done outside the borrow to be safe.
    drop(internal);
    on_complete(state, error);
}

/// `OnComplete(int error)`: the request is done. The control handle goes, the
/// text and hostname results are sent, then the final result, and last the
/// completion callback. The callback runs last, as it may delete the request.
fn on_complete(state: &Rc<RefCell<State>>, error: i32) {
    let (control, client, callback) = {
        let mut s = state.borrow_mut();
        (
            s.control_handle_receiver.take(),
            s.response_client.take(),
            s.callback.take(),
        )
    };
    drop(control);
    if let Some(client) = &client {
        signal_non_address_results(state, client);
    }
    if let Some(client) = client {
        let info = get_resolve_error_info(state);
        let addresses = get_address_results(state);
        let endpoints = get_alternative_endpoints(state);
        client.call(move |client| {
            client.on_complete(
                error,
                error_info_to_mojom(info),
                address_list_to_mojom(&addresses),
                endpoints.iter().map(endpoint_to_mojom).collect(),
            );
        });
    }
    let final_error = get_resolve_error_info(state).error;
    if let Some(callback) = callback {
        callback(final_error);
    }
}

/// `SignalNonAddressResults()`: sends the text and hostname results, when there
/// are some.
fn signal_non_address_results(state: &Rc<RefCell<State>>, client: &Remote<dyn ResolveHostClient>) {
    let (texts, hosts) = {
        let s = state.borrow();
        if s.cancelled {
            return;
        }
        let Some(internal) = s.internal_request.as_ref() else {
            return;
        };
        (
            internal.get_text_results().to_vec(),
            internal.get_hostname_results().to_vec(),
        )
    };
    if !texts.is_empty() {
        client.call(move |client| client.on_text_results(texts));
    }
    if !hosts.is_empty() {
        let hosts: Vec<MojomHostPortPair> = hosts.iter().map(host_port_pair_to_mojom).collect();
        client.call(move |client| client.on_hostname_results(hosts));
    }
}

/// `GetResolveErrorInfo()`.
fn get_resolve_error_info(state: &Rc<RefCell<State>>) -> ResolveErrorInfo {
    let s = state.borrow();
    if s.cancelled {
        return s.resolve_error_info;
    }
    match s.internal_request.as_ref() {
        Some(internal) => internal.get_resolve_error_info(),
        None => ResolveErrorInfo::new(ERR_FAILED, false),
    }
}

/// `GetAddressResults()`.
fn get_address_results(state: &Rc<RefCell<State>>) -> AddressList {
    let s = state.borrow();
    if s.cancelled {
        return AddressList::new();
    }
    match s.internal_request.as_ref() {
        Some(internal) => internal.get_address_results().clone(),
        None => AddressList::new(),
    }
}

/// `GetAlternativeEndpoints()`. The endpoints of the request contain the
/// alternative endpoints, from HTTPS and SVCB, and the authority endpoints, from
/// A and AAAA. The authority endpoints are the same as the address list, so only
/// the alternative endpoints are returned.
fn get_alternative_endpoints(state: &Rc<RefCell<State>>) -> Vec<HostResolverEndpointResult> {
    let s = state.borrow();
    if s.cancelled {
        return Vec::new();
    }
    match s.internal_request.as_ref() {
        Some(internal) => internal
            .get_endpoint_results()
            .iter()
            .filter(|endpoint| endpoint.metadata.is_alternative())
            .cloned()
            .collect(),
        None => Vec::new(),
    }
}

impl ResolveHostRequest {
    /// `ResolveHostRequest(...)`. The request is created with `resolver`, for the
    /// canonical host of the target, and `net_log` gets its events.
    pub fn new(
        resolver: &dyn HostResolver,
        host: ResolveHostTarget,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        optional_parameters: &Option<ResolveHostParameters>,
        net_log: &NetLog,
        idna: &dyn Idna,
    ) -> Self {
        let log =
            NetLogWithSource::make(Some(net_log), NetLogSourceType::NetworkServiceHostResolver);
        let internal_request = match host {
            ResolveHostTarget::HostPortPair(mut host_port_pair) => {
                // net::HostResolver expects canonicalized hostnames.
                try_to_canonicalize_host(&mut host_port_pair, idna);
                resolver.create_request_for_host_port(
                    &host_port_pair,
                    network_anonymization_key,
                    target_network,
                    &log,
                    optional_parameters,
                )
            }
            ResolveHostTarget::SchemeHostPort(scheme_host_port) => resolver.create_request(
                scheme_host_port,
                network_anonymization_key.clone(),
                target_network,
                log,
                *optional_parameters,
            ),
        };
        Self {
            state: Rc::new(RefCell::new(State {
                internal_request: Some(internal_request),
                control_handle_receiver: None,
                response_client: None,
                callback: None,
                cancelled: false,
                resolve_error_info: ResolveErrorInfo::new(OK, false),
            })),
        }
    }

    /// `Start(...)`. It starts the internal request. If it finishes at once, the
    /// client gets the result and `rv` is returned. Otherwise the control handle
    /// and the client are kept, `callback` is run when the request is done, and
    /// `ERR_IO_PENDING` is returned.
    pub fn start(
        &mut self,
        control_handle_receiver: Option<PendingReceiver<dyn ResolveHostHandle>>,
        pending_response_client: PendingRemote<dyn ResolveHostClient>,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let weak = Rc::downgrade(&self.state);
        // The request is taken out of the state while it starts, so that no
        // borrow is held during the call.
        let internal = self.state.borrow_mut().internal_request.take();
        let Some(mut internal) = internal else {
            return ERR_FAILED;
        };
        // The request is not cancelled before its completion, as the C++ holds
        // `this` unretained for the same reason.
        let rv = internal.start(Box::new(move |error| {
            if let Some(state) = weak.upgrade() {
                on_complete(&state, error);
            }
        }));
        self.state.borrow_mut().internal_request = Some(internal);

        let response_client = pending_response_client.bind();
        if rv != ERR_IO_PENDING {
            let info = get_resolve_error_info(&self.state);
            let addresses = get_address_results(&self.state);
            let endpoints = get_alternative_endpoints(&self.state);
            response_client.call(move |client| {
                client.on_complete(
                    rv,
                    error_info_to_mojom(info),
                    address_list_to_mojom(&addresses),
                    endpoints.iter().map(endpoint_to_mojom).collect(),
                );
            });
            return rv;
        }

        let mut s = self.state.borrow_mut();
        if let Some(receiver) = control_handle_receiver {
            let handle = Rc::new(ControlHandle {
                state: Rc::downgrade(&self.state),
            });
            s.control_handle_receiver = Some(receiver.bind(handle));
        }
        let state = Rc::downgrade(&self.state);
        response_client.set_disconnect_handler(move || {
            if let Some(state) = state.upgrade() {
                cancel(&state, ERR_FAILED);
            }
        });
        s.response_client = Some(response_client);
        s.callback = Some(callback);
        ERR_IO_PENDING
    }

    /// `Cancel(int error)` of the control handle. The request is cancelled once.
    pub fn cancel(&self, error: i32) {
        cancel(&self.state, error);
    }

    /// `ResolveHostRequest::~ResolveHostRequest()`. The control handle is
    /// released. If the client is still bound, it gets `ERR_NAME_NOT_RESOLVED`.
    /// It has no addresses or endpoints.
    fn drop_client(&mut self) {
        let (control, client) = {
            let mut s = self.state.borrow_mut();
            (s.control_handle_receiver.take(), s.response_client.take())
        };
        drop(control);
        if let Some(client) = client {
            client.call(move |client| {
                client.on_complete(
                    ERR_NAME_NOT_RESOLVED,
                    error_info_to_mojom(ResolveErrorInfo::new(ERR_FAILED, false)),
                    MojomAddressList::default(),
                    Vec::new(),
                );
            });
        }
    }
}

impl Drop for ResolveHostRequest {
    fn drop(&mut self) {
        self.drop_client();
    }
}

fn error_info_to_mojom(info: ResolveErrorInfo) -> MojomResolveErrorInfo {
    MojomResolveErrorInfo {
        error: info.error,
        is_secure_network_error: info.is_secure_network_error,
    }
}

fn address_list_to_mojom(list: &AddressList) -> MojomAddressList {
    MojomAddressList {
        addresses: list.endpoints().iter().map(ip_endpoint_to_mojom).collect(),
        dns_aliases: list.dns_aliases().to_vec(),
    }
}

fn ip_endpoint_to_mojom(endpoint: &IPEndPoint) -> MojomIPEndPoint {
    MojomIPEndPoint {
        address: MojomIPAddress {
            address_bytes: {
                let bytes = endpoint.address().bytes();
                bytes.data().iter().take(bytes.size()).copied().collect()
            },
        },
        port: endpoint.port(),
    }
}

fn endpoint_to_mojom(endpoint: &HostResolverEndpointResult) -> MojomEndpointResult {
    MojomEndpointResult {
        ip_endpoints: endpoint
            .ip_endpoints
            .iter()
            .map(ip_endpoint_to_mojom)
            .collect(),
        metadata: MojomMetadata {
            supported_protocol_alpns: endpoint.metadata.supported_protocol_alpns.clone(),
            ech_config_list: endpoint.metadata.ech_config_list.clone(),
            target_name: endpoint.metadata.target_name.clone(),
        },
    }
}

fn host_port_pair_to_mojom(pair: &HostPortPair) -> MojomHostPortPair {
    MojomHostPortPair {
        host: pair.host().to_string(),
        port: pair.port(),
    }
}
