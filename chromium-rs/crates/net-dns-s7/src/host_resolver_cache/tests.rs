// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/dns/host_resolver_cache_unittest.cc`: the fixture, the
//! result helpers and the first group of tests. The other tests are in
//! `tests/` submodules, in the order of the C++ file.

use super::{HostResolverCache, StaleLookupResult};
use chromium_base::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};
use device_fido_s7::host_resolver_internal_result::{
    AddressHintsMap, HostResolverInternalAliasResult, HostResolverInternalDataResult,
    HostResolverInternalErrorResult, HostResolverInternalMetadataResult,
    HostResolverInternalResult, ResultFields, ResultType, Source,
};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::{IPEndPoint, InterfaceNames};
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver_source::HostResolverSource;
use third_party_api::icu::Idna;

mod aliases_and_errors;
mod eviction;
mod lookups;
mod serialization;
mod staleness;

/// `kMaxResults` of the C++ fixture.
pub(super) const MAX_RESULTS: usize = 10;

/// The names of these tests are ASCII, where UTS 46 only lowercases, and the
/// URL canonicalizer does that without ICU. Non-ASCII input is refused.
#[derive(Debug)]
pub(super) struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
    }
}

/// The interface names. The endpoints in these tests have no scope ID.
pub(super) struct NoNames;

impl InterfaceNames for NoNames {
    fn name_to_index(&self, _name: &str) -> u32 {
        0
    }

    fn index_to_name(&self, _index: u32) -> Option<String> {
        None
    }
}

/// `HostResolverCacheTest`: one clock that gives both the wall time and the
/// tick time. Caches made from it share the clock, so a test can advance it.
pub(super) struct Fixture {
    pub(super) clock: TestClock,
}

impl Fixture {
    pub(super) fn new() -> Self {
        Self {
            clock: TestClock::default(),
        }
    }

    /// A cache with `kMaxResults` entries that reads this fixture's clock.
    pub(super) fn cache(&self) -> HostResolverCache {
        self.cache_with_max(MAX_RESULTS)
    }

    pub(super) fn cache_with_max(&self, max_results: usize) -> HostResolverCache {
        HostResolverCache::new(
            max_results,
            Box::new(self.clock.clone()),
            Box::new(AsciiIdna),
        )
    }

    pub(super) fn now(&self) -> Time {
        self.clock.now()
    }

    pub(super) fn now_ticks(&self) -> TimeTicks {
        self.clock.now_ticks()
    }
}

/// The expected base fields of a result.
pub(super) struct Want<'a> {
    pub(super) name: &'a str,
    pub(super) qtype: DnsQueryType,
    pub(super) source: Source,
    pub(super) expiration: Option<TimeTicks>,
    pub(super) timed_expiration: Option<Time>,
}

pub(super) fn check_base(got: &HostResolverInternalResult, want: &Want<'_>) {
    assert_eq!(got.domain_name(), want.name);
    assert_eq!(got.query_type(), want.qtype);
    assert_eq!(got.source(), want.source);
    assert_eq!(got.expiration(), want.expiration);
    assert_eq!(got.timed_expiration(), want.timed_expiration);
}

/// `ExpectHostResolverInternalDataResult`.
pub(super) fn check_data(
    got: &HostResolverInternalResult,
    want: &Want<'_>,
    endpoints: &[IPEndPoint],
    strings: &[String],
    hosts: &[HostPortPair],
) {
    check_base(got, want);
    assert_eq!(got.result_type(), ResultType::Data);
    let data = got.as_data();
    assert_eq!(data.endpoints(), endpoints);
    assert_eq!(data.strings(), strings);
    assert_eq!(data.hosts(), hosts);
}

/// `ExpectHostResolverInternalMetadataResult`. The C++ matcher takes a
/// multimap, which is in key order, so the expected entries are sorted the same
/// way, with equal keys kept in the order given.
pub(super) fn check_metadata(
    got: &HostResolverInternalResult,
    want: &Want<'_>,
    metadatas: &[(u16, ConnectionEndpointMetadata)],
) {
    check_base(got, want);
    assert_eq!(got.result_type(), ResultType::Metadata);
    let mut expected = metadatas.to_vec();
    expected.sort_by_key(|(priority, _)| *priority);
    assert_eq!(got.as_metadata().metadatas(), expected.as_slice());
}

/// `ExpectHostResolverInternalErrorResult`.
pub(super) fn check_error(got: &HostResolverInternalResult, want: &Want<'_>, error: i32) {
    check_base(got, want);
    assert_eq!(got.result_type(), ResultType::Error);
    assert_eq!(got.as_error().error(), error);
}

/// `ExpectHostResolverInternalAliasResult`.
pub(super) fn check_alias(got: &HostResolverInternalResult, want: &Want<'_>, target: &str) {
    check_base(got, want);
    assert_eq!(got.result_type(), ResultType::Alias);
    assert_eq!(got.as_alias().alias_target(), target);
}

/// `IsNotStale(...)`: neither expired nor stale by generation.
pub(super) fn check_not_stale(got: &StaleLookupResult<'_>) {
    assert!(!got.is_stale());
    assert!(got.expired_by.is_none());
    assert!(!got.stale_by_generation);
}

/// `IsStale(expired_by, stale_by_generation)`.
pub(super) fn check_stale(
    got: &StaleLookupResult<'_>,
    expired_by: Option<TimeDelta>,
    stale_by_generation: bool,
) {
    assert!(got.is_stale());
    assert_eq!(got.expired_by, expired_by);
    assert_eq!(got.stale_by_generation, stale_by_generation);
}

pub(super) fn endpoint(a: u8, b: u8, c: u8, d: u8) -> IPEndPoint {
    IPEndPoint::new(IPAddress::from_ipv4(a, b, c, d), 0, None)
}

pub(super) fn ipv6_endpoint(text: &str) -> IPEndPoint {
    IPEndPoint::new(
        IPAddress::from_ip_literal(text).expect("a valid IPv6 literal"),
        0,
        None,
    )
}

/// A data result that is ready for [`HostResolverCache::set`].
pub(super) fn data_box(
    name: &str,
    qtype: DnsQueryType,
    expiration: TimeTicks,
    timed_expiration: Time,
    source: Source,
    endpoints: Vec<IPEndPoint>,
) -> Box<HostResolverInternalResult> {
    Box::new(HostResolverInternalResult::Data(
        HostResolverInternalDataResult::new(
            &AsciiIdna,
            name.to_owned(),
            qtype,
            Some(expiration),
            timed_expiration,
            source,
            endpoints,
            Vec::new(),
            Vec::new(),
        ),
    ))
}

pub(super) fn metadata_box(
    name: &str,
    qtype: DnsQueryType,
    expiration: TimeTicks,
    timed_expiration: Time,
    source: Source,
    metadatas: Vec<(u16, ConnectionEndpointMetadata)>,
) -> Box<HostResolverInternalResult> {
    Box::new(HostResolverInternalResult::Metadata(
        HostResolverInternalMetadataResult::new(
            &AsciiIdna,
            name.to_owned(),
            qtype,
            Some(expiration),
            timed_expiration,
            source,
            metadatas,
            AddressHintsMap::new(),
        ),
    ))
}

pub(super) fn alias_box(
    name: &str,
    qtype: DnsQueryType,
    expiration: TimeTicks,
    timed_expiration: Time,
    source: Source,
    target: &str,
) -> Box<HostResolverInternalResult> {
    Box::new(HostResolverInternalResult::Alias(
        HostResolverInternalAliasResult::new(
            &AsciiIdna,
            name.to_owned(),
            qtype,
            Some(expiration),
            timed_expiration,
            source,
            target.to_owned(),
        ),
    ))
}

/// An error result. `timed_expiration` is `None` for errors that are not
/// cached.
pub(super) fn error_box(
    name: &str,
    qtype: DnsQueryType,
    expiration: Option<TimeTicks>,
    timed_expiration: Option<Time>,
    source: Source,
    error: i32,
) -> Box<HostResolverInternalResult> {
    Box::new(HostResolverInternalResult::Error(
        HostResolverInternalErrorResult::new(
            &AsciiIdna,
            name.to_owned(),
            qtype,
            expiration,
            timed_expiration,
            source,
            error,
        ),
    ))
}

pub(super) fn metadata(alpns: &[&str], name: &str) -> ConnectionEndpointMetadata {
    ConnectionEndpointMetadata::new(
        alpns.iter().map(|alpn| (*alpn).to_owned()).collect(),
        Vec::new(),
        name.to_owned(),
    )
}

pub(super) fn ttl() -> TimeDelta {
    TimeDelta::from_minutes(2)
}

pub(super) fn anonymous() -> NetworkAnonymizationKey {
    NetworkAnonymizationKey::new()
}

pub(super) const NO_NETWORK: NetworkHandle = INVALID_NETWORK_HANDLE;

pub(super) const DNS: HostResolverSource = HostResolverSource::Dns;
pub(super) const ANY: HostResolverSource = HostResolverSource::Any;
pub(super) const SYSTEM: HostResolverSource = HostResolverSource::System;
pub(super) const A: DnsQueryType = DnsQueryType::A;
pub(super) const AAAA: DnsQueryType = DnsQueryType::Aaaa;
pub(super) const HTTPS: DnsQueryType = DnsQueryType::Https;
pub(super) const UNSPECIFIED: DnsQueryType = DnsQueryType::Unspecified;

/// Returns the same `NetworkHandle` as the C++ `handles::kNetwork*` constants
/// used in the tests.
pub(super) const NETWORK_100: NetworkHandle = 100;
pub(super) const NETWORK_200: NetworkHandle = 200;

/// `TimeDeltaIsApproximately`: within 3 milliseconds either way.
pub(super) fn check_approx(got: Option<TimeDelta>, want: TimeDelta) {
    let got = got.expect("an expiry is recorded");
    let slack = TimeDelta::from_millis(3);
    assert!(
        got - slack <= want && got + slack >= want,
        "{got:?} is not close to {want:?}"
    );
}
