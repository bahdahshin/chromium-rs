// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/host_resolver_mdns_listener_impl.h` and
//! `net/dns/host_resolver_mdns_listener_impl.cc`.
//!
//! The C++ class checks its calls with `SEQUENCE_CHECKER`. Rust has no such
//! check here: the class is not `Send`, so it stays on one thread.
//!
//! The C++ code reads the process-wide IDNA and clock for the parse of a
//! record. Here they are given to the constructor.

use std::rc::Rc;

use chrome_updater_s3::net::dns::host_resolver_mdns_task::parse_result;
use chromium_base::time::Clock;
use device_fido_s7::host_resolver_internal_result::HostResolverInternalResult;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_UNEXPECTED, OK};
use net_dns_14::record_parsed::RecordParsed;
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver::{MdnsListener, MdnsListenerDelegate};
use net_dns_s1::mdns_listener_update_type::MdnsListenerUpdateType;
use net_dns_s4::mdns_client::{ListenerUpdateType, MDnsListener, MDnsListenerDelegate};
use third_party_api::icu::Idna;

/// `ConvertUpdateType`: the listener update type of the mDNS client, as the
/// update type of the HostResolver API.
fn convert_update_type(update: ListenerUpdateType) -> MdnsListenerUpdateType {
    match update {
        ListenerUpdateType::RecordAdded => MdnsListenerUpdateType::Added,
        ListenerUpdateType::RecordChanged => MdnsListenerUpdateType::Changed,
        ListenerUpdateType::RecordRemoved => MdnsListenerUpdateType::Removed,
    }
}

/// `HostResolverMdnsListenerImpl`: intermediary between the
/// `HostResolver::CreateMdnsListener` API and the listener of `MDnsClient`.
pub struct HostResolverMdnsListenerImpl {
    query_host: HostPortPair,
    query_type: DnsQueryType,
    idna: Rc<dyn Idna>,
    clock: Rc<dyn Clock>,
    initialization_error: i32,
    inner_listener: Option<Box<dyn MDnsListener>>,
    delegate: Option<Rc<dyn MdnsListenerDelegate>>,
}

impl HostResolverMdnsListenerImpl {
    /// `HostResolverMdnsListenerImpl(query_host, query_type)`.
    ///
    /// # Panics
    ///
    /// Panics if `query_type` is `DnsQueryType::Unspecified`.
    pub fn new(
        query_host: HostPortPair,
        query_type: DnsQueryType,
        idna: Rc<dyn Idna>,
        clock: Rc<dyn Clock>,
    ) -> Self {
        assert_ne!(
            DnsQueryType::Unspecified,
            query_type,
            "DCHECK_NE(UNSPECIFIED, query_type)"
        );
        Self {
            query_host,
            query_type,
            idna,
            clock,
            initialization_error: OK,
            inner_listener: None,
            delegate: None,
        }
    }

    /// `set_inner_listener`: the listener of the mDNS client. Only when there
    /// is no initialization error.
    pub fn set_inner_listener(&mut self, inner_listener: Box<dyn MDnsListener>) {
        debug_assert_eq!(OK, self.initialization_error);
        self.inner_listener = Some(inner_listener);
    }

    /// `set_initialization_error`: only when no listener is set.
    pub fn set_initialization_error(&mut self, error: i32) {
        debug_assert!(self.inner_listener.is_none());
        self.initialization_error = error;
    }

    /// `HostResolver::MdnsListener::Start`. Returns `OK` or a net error code.
    pub fn start_listener(&mut self, delegate: Rc<dyn MdnsListenerDelegate>) -> i32 {
        if self.initialization_error != OK {
            return self.initialization_error;
        }
        self.delegate = Some(delegate);
        match self.inner_listener.as_mut() {
            Some(inner) => {
                if inner.start() {
                    OK
                } else {
                    ERR_FAILED
                }
            }
            None => {
                debug_assert!(false, "inner listener is not set");
                ERR_UNEXPECTED
            }
        }
    }

    /// `OnRecordUpdate` of `MDnsListener::Delegate`. Parses the record for the
    /// query type and calls the HostResolver delegate.
    ///
    /// # Panics
    ///
    /// Panics on the cases where the C++ code uses `NOTREACHED()` or `CHECK`:
    /// a query type that is not `A`, `AAAA`, `TXT`, `PTR` or `SRV`, a parsed
    /// result that is not data, and an address result without exactly one
    /// endpoint.
    fn on_record_update_impl(&mut self, update: ListenerUpdateType, record: &RecordParsed) {
        let Some(delegate) = self.delegate.clone() else {
            debug_assert!(false, "OnRecordUpdate before Start");
            return;
        };
        let parsed_entry = parse_result(
            &*self.idna,
            &*self.clock,
            OK,
            self.query_host.host().to_string(),
            self.query_type,
            Some(record),
        );
        if matches!(parsed_entry, HostResolverInternalResult::Error(_)) {
            delegate.on_unhandled_result(convert_update_type(update), self.query_type);
            return;
        }
        let HostResolverInternalResult::Data(data) = &parsed_entry else {
            panic!("CHECK_EQ(parsed_entry->type(), kData) failed");
        };
        let update_type = convert_update_type(update);
        match self.query_type {
            DnsQueryType::Unspecified | DnsQueryType::Https => {
                panic!("NOTREACHED: unexpected query type for an mDNS listener");
            }
            DnsQueryType::A | DnsQueryType::Aaaa => {
                let endpoints = data.endpoints();
                assert_eq!(1, endpoints.len(), "CHECK_EQ(1u, endpoints().size())");
                let Some(endpoint) = endpoints.first() else {
                    return;
                };
                let endpoint = if endpoint.port() == 0 {
                    IPEndPoint::new(*endpoint.address(), self.query_host.port(), None)
                } else {
                    endpoint.clone()
                };
                delegate.on_address_result(update_type, self.query_type, endpoint);
            }
            DnsQueryType::Txt => {
                delegate.on_text_result(update_type, self.query_type, data.strings().to_vec());
            }
            DnsQueryType::Ptr | DnsQueryType::Srv => {
                let Some(first) = data.hosts().first() else {
                    debug_assert!(false, "DCHECK(!hosts().empty())");
                    return;
                };
                let mut host = first.clone();
                if host.port() == 0 {
                    host.set_port(self.query_host.port());
                }
                delegate.on_hostname_result(update_type, self.query_type, host);
            }
        }
    }
}

impl Drop for HostResolverMdnsListenerImpl {
    /// Destroys the inner listener first, so that it cancels listening and its
    /// callbacks to this object before anything else becomes invalid.
    fn drop(&mut self) {
        self.inner_listener = None;
    }
}

impl MdnsListener for HostResolverMdnsListenerImpl {
    /// `Start(Delegate*)` of `HostResolver::MdnsListener`.
    fn start(&mut self, delegate: Rc<dyn MdnsListenerDelegate>) -> i32 {
        self.start_listener(delegate)
    }
}

impl MDnsListenerDelegate for HostResolverMdnsListenerImpl {
    /// `OnRecordUpdate`. See [`HostResolverMdnsListenerImpl::on_record_update_impl`].
    fn on_record_update(&mut self, update: ListenerUpdateType, record: &RecordParsed) {
        self.on_record_update_impl(update, record);
    }

    /// `OnNsecRecord`: does nothing. HostResolver does not support listening
    /// for NSEC records.
    fn on_nsec_record(&mut self, _name: &str, _rtype: u32) {}

    /// `OnCachePurged`: does nothing. HostResolver does not support listening
    /// for cache purges.
    fn on_cache_purged(&mut self) {}
}
