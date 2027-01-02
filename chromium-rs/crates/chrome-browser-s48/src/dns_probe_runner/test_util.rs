// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the host resolver fakes of `chrome/browser/net/dns_probe_test_util.{h,cc}`:
//! `FakeHostResolver` and `HangingHostResolver`. The network contexts that
//! create them are written in the tests that use them. The network context
//! fakes and `FakeDnsConfigChangeManager` of the C++ file are not ported, since
//! the tests of this slice do not use them.

use std::cell::{Cell, RefCell};

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsQueryType, HostResolver, HostResolverHost, MdnsListenClient, ResolveHostClient,
    ResolveHostParameters,
};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::NetworkAnonymizationKey;
use chromium_mojom::services::network::public::mojom::network_param::{
    HostPortPair as MojoHostPortPair, ResolveErrorInfo,
};
use net_base_s2::net_error_list::{ERR_NAME_NOT_RESOLVED, OK};

/// `net::ResolveErrorInfo(error)`.
pub fn resolve_error_info(error: i32) -> ResolveErrorInfo {
    ResolveErrorInfo {
        error,
        is_secure_network_error: false,
    }
}

/// `FakeHostResolver::Response`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    NoResponse,
    OneAddressResponse,
}

/// `FakeHostResolver::SingleResult`.
#[derive(Clone, Debug)]
pub struct SingleResult {
    pub result: i32,
    pub resolve_error_info: ResolveErrorInfo,
    pub response: Response,
}

impl SingleResult {
    /// `SingleResult(result, resolve_error_info, response)`.
    pub fn new(result: i32, resolve_error_info: ResolveErrorInfo, response: Response) -> Self {
        debug_assert!(result == OK || result == ERR_NAME_NOT_RESOLVED);
        Self {
            result,
            resolve_error_info,
            response,
        }
    }
}

/// `AddressListForResponse`.
fn address_list_for_response(response: Response) -> AddressList {
    match response {
        Response::NoResponse => AddressList {
            addresses: Vec::new(),
            dns_aliases: Vec::new(),
        },
        // net::IPAddress(192, 168, 1, 1) on port 0.
        Response::OneAddressResponse => AddressList {
            addresses: vec![IPEndPoint {
                address: IPAddress {
                    address_bytes: vec![192, 168, 1, 1],
                },
                port: 0,
            }],
            dns_aliases: Vec::new(),
        },
    }
}

/// `network_anonymization_key.IsTransient()`: the key has a nonce.
pub fn is_transient(key: &NetworkAnonymizationKey) -> bool {
    match key {
        NetworkAnonymizationKey::Empty(_) => false,
        NetworkAnonymizationKey::NonEmpty(key) => key.nonce.is_some(),
    }
}

/// `FakeHostResolver`: answers each resolution with the next result of its
/// list. The last result repeats.
pub struct FakeHostResolver {
    result_list: Vec<SingleResult>,
    next_result: Cell<usize>,
}

impl FakeHostResolver {
    /// `FakeHostResolver(receiver, result_list)`. The receiver is bound by the
    /// caller, which keeps the receiver alive.
    pub fn new(result_list: Vec<SingleResult>) -> Self {
        assert!(!result_list.is_empty(), "the fake needs a result");
        Self {
            result_list,
            next_result: Cell::new(0),
        }
    }
}

impl HostResolver for FakeHostResolver {
    fn resolve_host(
        &self,
        _host: HostResolverHost,
        network_anonymization_key: NetworkAnonymizationKey,
        _optional_parameters: Option<ResolveHostParameters>,
        pending_response_client: PendingRemote<dyn ResolveHostClient>,
    ) {
        assert!(
            is_transient(&network_anonymization_key),
            "the probe uses a transient network anonymization key"
        );
        let index = self.next_result.get();
        let current = &self.result_list[index];
        if index + 1 < self.result_list.len() {
            self.next_result.set(index + 1);
        }
        let result = current.result;
        let resolve_error_info = current.resolve_error_info.clone();
        let addresses = address_list_for_response(current.response);

        let response_client = pending_response_client.bind();
        response_client.call(move |client| {
            client.on_complete(result, resolve_error_info, addresses, Vec::new());
        });
    }

    fn mdns_listen(
        &self,
        _host: MojoHostPortPair,
        _query_type: DnsQueryType,
        _response_client: PendingRemote<dyn MdnsListenClient>,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        panic!("mdns_listen is not expected by the DNS probe tests");
    }
}

/// `HangingHostResolver`: takes the response client, and never answers. The
/// client sees a disconnect when this resolver is dropped.
#[derive(Default)]
pub struct HangingHostResolver {
    response_client: RefCell<Option<Remote<dyn ResolveHostClient>>>,
}

impl HostResolver for HangingHostResolver {
    fn resolve_host(
        &self,
        _host: HostResolverHost,
        network_anonymization_key: NetworkAnonymizationKey,
        _optional_parameters: Option<ResolveHostParameters>,
        response_client: PendingRemote<dyn ResolveHostClient>,
    ) {
        assert!(
            is_transient(&network_anonymization_key),
            "the probe uses a transient network anonymization key"
        );
        // Dropping the client also reports a disconnect to the probe, so it is
        // kept here until this resolver is dropped.
        *self.response_client.borrow_mut() = Some(response_client.bind());
    }

    fn mdns_listen(
        &self,
        _host: MojoHostPortPair,
        _query_type: DnsQueryType,
        _response_client: PendingRemote<dyn MdnsListenClient>,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        panic!("mdns_listen is not expected by the DNS probe tests");
    }
}
