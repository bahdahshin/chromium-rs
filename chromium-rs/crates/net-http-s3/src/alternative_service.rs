// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/alternative_service.h` and `net/http/alternative_service.cc`.
//!
//! The C++ checks port numbers with `net/base/port_util`, which is not ported
//! yet. The checks it does here are passed in as a [`PortRestrictions`]
//! trait. The host checks use the canonicalizer of `net/base/url_util` and an
//! [`Idna`] that the caller supplies, as the other net crates do.
//!
//! The C++ logs `Net.AlternateProtocolUsage` with `UMA_HISTOGRAM_ENUMERATION`.
//! Here the sample is recorded in a [`Histograms`] that the caller passes.

use std::fmt;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use net_base_s1::url_util::{
    canonicalize_host, canonicalize_host_supports_bare_ipv6, is_canonicalized_host_compliant,
};
use net_base_s2::host_port_pair::HostPortPair;
use net_ssl_s1::next_proto::{next_proto_from_string, next_proto_to_string, NextProto};
use third_party_api::icu::Idna;
use third_party_api::quiche::{
    extract_quic_version_from_alt_svc_entry, ParsedQuicVersion, ParsedQuicVersionVector,
};
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s3::scheme_host_port::SchemeHostPort;

/// The scheme of the origins that alternative services are used for.
const HTTPS_SCHEME: &str = "https";

/// The port checks of `net/base/port_util.h`, which are not ported yet. The
/// caller supplies them.
pub trait PortRestrictions {
    /// `IsPortAllowedForScheme(port, url_scheme)`. The implementation also
    /// returns false for a port that is not valid (`IsPortValid`).
    fn is_port_allowed_for_scheme(&self, port: i32, url_scheme: &str) -> bool;
}

/// `net::IsPortValid`.
pub fn is_port_valid(port: i32) -> bool {
    (0..=i32::from(u16::MAX)).contains(&port)
}

/// The local time of a time, as `base::Time::LocalExplode` gives it. Time
/// zones are not in this tree, so the caller supplies this.
pub trait LocalExplode {
    /// `Time::LocalExplode`: year, month (1 to 12), day of the month, hour,
    /// minute and second.
    fn local_explode(&self, time: Time) -> Exploded;
}

/// `base::Time::Exploded`, the fields that the C++ code uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exploded {
    pub year: i32,
    pub month: i32,
    pub day_of_month: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

/// `spdy::SpdyAltSvcWireFormat::AlternativeService`, the fields that this
/// file reads. Quiche is not in this tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpdyAltSvcEntry {
    pub protocol_id: String,
    pub host: String,
    pub port: u16,
    pub max_age_seconds: u64,
}

/// `net::HistogramAlternateProtocolUsage`. `usage` is the value of the
/// `AlternateProtocolUsage` enum, which net-http-s4 ports.
pub fn histogram_alternate_protocol_usage(
    histograms: &Histograms,
    usage: i64,
    is_google_host: bool,
) {
    histograms.record("Net.AlternateProtocolUsage", usage);
    if is_google_host {
        histograms.record("Net.AlternateProtocolUsageGoogle", usage);
    }
}

/// `net::IsAlternateProtocolValid`.
pub fn is_alternate_protocol_valid(protocol: NextProto) -> bool {
    match protocol {
        NextProto::ProtoUnknown | NextProto::ProtoHTTP11 => false,
        NextProto::ProtoHTTP2 | NextProto::ProtoQUIC => true,
    }
}

/// `net::IsProtocolEnabled`. The C++ hits `NOTREACHED()` for an unknown
/// protocol; here that returns false.
pub fn is_protocol_enabled(
    protocol: NextProto,
    is_http2_enabled: bool,
    is_quic_enabled: bool,
) -> bool {
    match protocol {
        NextProto::ProtoUnknown => false,
        NextProto::ProtoHTTP11 => true,
        NextProto::ProtoHTTP2 => is_http2_enabled,
        NextProto::ProtoQUIC => is_quic_enabled,
    }
}

/// `net::AlternativeService`: a protocol and the host and port to use it on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AlternativeService {
    pub protocol: NextProto,
    pub host: String,
    pub port: u16,
}

impl Default for AlternativeService {
    /// The C++ default: `kProtoUnknown`, an empty host and port zero. The C++
    /// port is not initialized, so zero is a choice here.
    fn default() -> Self {
        Self {
            protocol: NextProto::ProtoUnknown,
            host: String::new(),
            port: 0,
        }
    }
}

impl AlternativeService {
    /// `AlternativeService(protocol, host, port)`.
    pub fn new(protocol: NextProto, host: impl Into<String>, port: u16) -> Self {
        Self {
            protocol,
            host: host.into(),
            port,
        }
    }

    /// `AlternativeService(protocol, host_port_pair)`.
    pub fn from_host_port_pair(protocol: NextProto, host_port_pair: &HostPortPair) -> Self {
        Self::new(protocol, host_port_pair.host(), host_port_pair.port())
    }

    /// `GetHostPortPair()`.
    pub fn get_host_port_pair(&self) -> HostPortPair {
        HostPortPair::new(self.host.clone(), self.port)
    }

    /// `ToString()`: "protocol host:port", e.g. "h2 www.google.com:1234".
    pub fn to_string_form(&self) -> String {
        format!(
            "{} {}:{}",
            next_proto_to_string(self.protocol),
            self.host,
            self.port
        )
    }
}

impl fmt::Display for AlternativeService {
    /// `operator<<`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_form())
    }
}

/// `net::AlternativeServiceInfo`: an alternative service, when it expires, and
/// the QUIC versions it advertised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlternativeServiceInfo {
    alternative_service: AlternativeService,
    expiration: Time,
    /// Lists all the QUIC versions that are advertised by the server and
    /// supported by Chrome. If empty, defaults to versions used by the current
    /// instance of the netstack. Sorted by transport version. Only set for QUIC.
    advertised_versions: ParsedQuicVersionVector,
}

impl Default for AlternativeServiceInfo {
    /// `AlternativeServiceInfo()`.
    fn default() -> Self {
        Self {
            alternative_service: AlternativeService::default(),
            expiration: Time::default(),
            advertised_versions: Vec::new(),
        }
    }
}

/// `AlternativeServiceInfoVector`.
pub type AlternativeServiceInfoVector = Vec<AlternativeServiceInfo>;

impl AlternativeServiceInfo {
    /// `CreateHttp2AlternativeServiceInfo`. The C++ DCHECKs the protocol; here
    /// it is not checked.
    pub fn create_http2_alternative_service_info(
        alternative_service: AlternativeService,
        expiration: Time,
    ) -> Self {
        Self::new_private(alternative_service, expiration, Vec::new())
    }

    /// `CreateQuicAlternativeServiceInfo`. The C++ DCHECKs the protocol; here
    /// it is not checked.
    pub fn create_quic_alternative_service_info(
        alternative_service: AlternativeService,
        expiration: Time,
        advertised_versions: &ParsedQuicVersionVector,
    ) -> Self {
        Self::new_private(alternative_service, expiration, advertised_versions.clone())
    }

    /// The private constructor: the advertised versions are kept only for QUIC.
    fn new_private(
        alternative_service: AlternativeService,
        expiration: Time,
        advertised_versions: ParsedQuicVersionVector,
    ) -> Self {
        let advertised_versions = if alternative_service.protocol == NextProto::ProtoQUIC {
            advertised_versions
        } else {
            Vec::new()
        };
        Self {
            alternative_service,
            expiration,
            advertised_versions,
        }
    }

    /// `set_alternative_service`.
    pub fn set_alternative_service(&mut self, alternative_service: AlternativeService) {
        self.alternative_service = alternative_service;
    }

    /// `set_protocol`.
    pub fn set_protocol(&mut self, protocol: NextProto) {
        self.alternative_service.protocol = protocol;
    }

    /// `set_host`.
    pub fn set_host(&mut self, host: impl Into<String>) {
        self.alternative_service.host = host.into();
    }

    /// `set_port`.
    pub fn set_port(&mut self, port: u16) {
        self.alternative_service.port = port;
    }

    /// `set_expiration`.
    pub fn set_expiration(&mut self, expiration: Time) {
        self.expiration = expiration;
    }

    /// `SetAdvertisedVersions`: sets a sorted copy of `advertised_versions`, for
    /// QUIC only. The sort is stable, so versions with the same transport keep
    /// their order. The C++ uses `std::ranges::sort`, which is not stable.
    pub fn set_advertised_versions(&mut self, advertised_versions: &ParsedQuicVersionVector) {
        if self.alternative_service.protocol != NextProto::ProtoQUIC {
            return;
        }
        let mut sorted = advertised_versions.clone();
        sorted.sort_by_key(|version| version.transport_version);
        self.advertised_versions = sorted;
    }

    /// `alternative_service()`.
    pub fn alternative_service(&self) -> &AlternativeService {
        &self.alternative_service
    }

    /// `protocol()`.
    pub fn protocol(&self) -> NextProto {
        self.alternative_service.protocol
    }

    /// `GetHostPortPair()`.
    pub fn get_host_port_pair(&self) -> HostPortPair {
        self.alternative_service.get_host_port_pair()
    }

    /// `expiration()`.
    pub fn expiration(&self) -> Time {
        self.expiration
    }

    /// `advertised_versions()`.
    pub fn advertised_versions(&self) -> &ParsedQuicVersionVector {
        &self.advertised_versions
    }

    /// `ToString()`: the service, then "expires" and the local time of the
    /// expiration, with `local` as the time zone.
    pub fn to_string_with_local_time(&self, local: &dyn LocalExplode) -> String {
        let e = local.local_explode(self.expiration);
        format!(
            "{}, expires {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.alternative_service.to_string_form(),
            e.year,
            e.month,
            e.day_of_month,
            e.hour,
            e.minute,
            e.second
        )
    }
}

/// `IsValidAlternativeServiceHost`: true if `host` is an IP literal (with or
/// without brackets for IPv6), or a valid DNS name. Rejects names that do not
/// follow `IsCanonicalizedHostCompliant`, and any host that is not canonical
/// except for case (and brackets, for IPv6).
fn is_valid_alternative_service_host(idna: &dyn Idna, host: &str) -> bool {
    let mut host_info = CanonHostInfo::default();
    // SchemeHostPort hosts and hosts from Alt-Svc headers bracket IPv6
    // literals, but AlternativeServices made from HostPortPairs do not, so both
    // forms are handled.
    let canonical_host = if host.starts_with('[') {
        canonicalize_host(idna, host, &mut host_info)
    } else {
        canonicalize_host_supports_bare_ipv6(idna, host, &mut host_info)
    };
    if host_info.is_ip_address() {
        // Canonical IPv6 literals are always bracketed, so the brackets are
        // stripped before the comparison with an unbracketed host.
        let mut expected_host = canonical_host.as_str();
        if host_info.family == Family::Ipv6
            && !host.starts_with('[')
            && expected_host.len() >= 2
            && expected_host.starts_with('[')
            && expected_host.ends_with(']')
        {
            expected_host = &expected_host[1..expected_host.len() - 1];
        }
        return expected_host.eq_ignore_ascii_case(host);
    }
    host_info.family != Family::Broken
        && canonical_host.eq_ignore_ascii_case(host)
        && is_canonicalized_host_compliant(&canonical_host)
}

/// `net::ProcessAlternativeServices`. The `now` is `base::Time::Now()`.
pub fn process_alternative_services(
    now: Time,
    alternative_service_vector: &[SpdyAltSvcEntry],
    is_http2_enabled: bool,
    is_quic_enabled: bool,
    supported_quic_versions: &ParsedQuicVersionVector,
) -> AlternativeServiceInfoVector {
    let mut alternative_service_info_vector = Vec::new();
    for entry in alternative_service_vector {
        if !is_port_valid(i32::from(entry.port)) {
            continue;
        }
        let mut protocol = next_proto_from_string(&entry.protocol_id);
        let mut advertised_versions: ParsedQuicVersionVector = Vec::new();
        if protocol == NextProto::ProtoQUIC {
            // Legacy QUIC alt-svc advertisements are ignored.
            continue;
        } else if !is_alternate_protocol_valid(protocol) {
            let version = extract_quic_version_from_alt_svc_entry(
                &entry.protocol_id,
                supported_quic_versions,
            );
            if version == ParsedQuicVersion::unsupported() {
                continue;
            }
            protocol = NextProto::ProtoQUIC;
            advertised_versions = vec![version];
        }
        if !is_alternate_protocol_valid(protocol)
            || !is_protocol_enabled(protocol, is_http2_enabled, is_quic_enabled)
        {
            continue;
        }

        let alternative_service = AlternativeService::new(protocol, entry.host.clone(), entry.port);
        // `base::Seconds(uint64)` converts to int64 as the C++ does, and
        // `base::Seconds` saturates.
        let expiration = now + TimeDelta::from_secs(entry.max_age_seconds as i64);
        let info = if protocol == NextProto::ProtoQUIC {
            AlternativeServiceInfo::create_quic_alternative_service_info(
                alternative_service,
                expiration,
                &advertised_versions,
            )
        } else {
            AlternativeServiceInfo::create_http2_alternative_service_info(
                alternative_service,
                expiration,
            )
        };
        alternative_service_info_vector.push(info);
    }
    alternative_service_info_vector
}

/// `net::IsValidAlternativeServiceOrigin`.
pub fn is_valid_alternative_service_origin(
    idna: &dyn Idna,
    ports: &dyn PortRestrictions,
    origin: &SchemeHostPort,
) -> bool {
    if !origin.is_valid() {
        return false;
    }
    let (Ok(host), Ok(scheme)) = (
        std::str::from_utf8(origin.host()),
        std::str::from_utf8(origin.scheme()),
    ) else {
        return false;
    };
    is_valid_alternative_service_host(idna, host)
        && ports.is_port_allowed_for_scheme(i32::from(origin.port()), scheme)
}

/// `net::IsValidAlternativeServiceDestination`.
pub fn is_valid_alternative_service_destination(
    idna: &dyn Idna,
    ports: &dyn PortRestrictions,
    alternative_service: &AlternativeService,
) -> bool {
    // An empty host means the origin's host, which
    // IsValidAlternativeServiceOrigin() checks.
    if !alternative_service.host.is_empty()
        && !is_valid_alternative_service_host(idna, &alternative_service.host)
    {
        return false;
    }
    // Alternative services are only used for HTTPS origins.
    ports.is_port_allowed_for_scheme(i32::from(alternative_service.port), HTTPS_SCHEME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The ICU stand-in of the tests: ASCII lowercase, no punycode.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    struct AllowAll;

    impl PortRestrictions for AllowAll {
        fn is_port_allowed_for_scheme(&self, port: i32, _scheme: &str) -> bool {
            is_port_valid(port)
        }
    }

    fn quic_version() -> ParsedQuicVersion {
        ParsedQuicVersion::rfc_v1()
    }

    #[test]
    fn protocol_validity_and_enablement() {
        assert!(!is_alternate_protocol_valid(NextProto::ProtoUnknown));
        assert!(!is_alternate_protocol_valid(NextProto::ProtoHTTP11));
        assert!(is_alternate_protocol_valid(NextProto::ProtoHTTP2));
        assert!(is_alternate_protocol_valid(NextProto::ProtoQUIC));
        assert!(is_protocol_enabled(NextProto::ProtoHTTP11, false, false));
        assert!(!is_protocol_enabled(NextProto::ProtoHTTP2, false, true));
        assert!(is_protocol_enabled(NextProto::ProtoQUIC, false, true));
        assert!(!is_protocol_enabled(NextProto::ProtoQUIC, true, false));
    }

    #[test]
    fn alternative_service_to_string_and_host_port_pair() {
        let service = AlternativeService::new(NextProto::ProtoHTTP2, "www.google.com", 1234);
        assert_eq!("h2 www.google.com:1234", service.to_string_form());
        assert_eq!("h2 www.google.com:1234", format!("{service}"));
        assert_eq!(
            HostPortPair::new("www.google.com", 1234),
            service.get_host_port_pair()
        );
        let unknown = AlternativeService::default();
        assert_eq!("unknown :0", unknown.to_string_form());
    }

    #[test]
    fn alternative_services_order_by_protocol_then_host_then_port() {
        let a = AlternativeService::new(NextProto::ProtoHTTP2, "b", 1);
        let b = AlternativeService::new(NextProto::ProtoQUIC, "a", 1);
        let c = AlternativeService::new(NextProto::ProtoHTTP2, "a", 2);
        assert!(c < a);
        assert!(a < b);
    }

    struct FixedLocal;

    impl LocalExplode for FixedLocal {
        fn local_explode(&self, _time: Time) -> Exploded {
            Exploded {
                year: 2026,
                month: 3,
                day_of_month: 4,
                hour: 5,
                minute: 6,
                second: 7,
            }
        }
    }

    #[test]
    fn info_to_string_shows_the_local_expiration() {
        let service = AlternativeService::new(NextProto::ProtoHTTP2, "h", 443);
        let info =
            AlternativeServiceInfo::create_http2_alternative_service_info(service, Time::default());
        assert_eq!(
            "h2 h:443, expires 2026-03-04 05:06:07",
            info.to_string_with_local_time(&FixedLocal)
        );
    }

    #[test]
    fn advertised_versions_are_kept_for_quic_only() {
        let versions = vec![ParsedQuicVersion::draft29(), ParsedQuicVersion::rfc_v1()];
        let quic = AlternativeServiceInfo::create_quic_alternative_service_info(
            AlternativeService::new(NextProto::ProtoQUIC, "h", 443),
            Time::default(),
            &versions,
        );
        assert_eq!(2, quic.advertised_versions().len());
        let h2 = AlternativeServiceInfo::create_http2_alternative_service_info(
            AlternativeService::new(NextProto::ProtoHTTP2, "h", 443),
            Time::default(),
        );
        assert!(h2.advertised_versions().is_empty());
    }

    #[test]
    fn set_advertised_versions_sorts_for_quic_and_ignores_others() {
        let unsorted = vec![ParsedQuicVersion::rfc_v1(), ParsedQuicVersion::draft29()];
        let mut quic = AlternativeServiceInfo::default();
        quic.set_protocol(NextProto::ProtoQUIC);
        quic.set_advertised_versions(&unsorted);
        assert_eq!(
            vec![ParsedQuicVersion::draft29(), ParsedQuicVersion::rfc_v1()],
            *quic.advertised_versions()
        );
        let mut h2 = AlternativeServiceInfo::default();
        h2.set_protocol(NextProto::ProtoHTTP2);
        h2.set_advertised_versions(&unsorted);
        assert!(h2.advertised_versions().is_empty());
    }

    #[test]
    fn process_skips_legacy_quic_unknown_versions_and_disabled_protocols() {
        let supported = vec![quic_version()];
        let entries = vec![
            SpdyAltSvcEntry {
                protocol_id: "quic".into(),
                host: "a".into(),
                port: 443,
                max_age_seconds: 10,
            },
            SpdyAltSvcEntry {
                protocol_id: "h3-99".into(),
                host: "a".into(),
                port: 443,
                max_age_seconds: 10,
            },
            SpdyAltSvcEntry {
                protocol_id: "h2".into(),
                host: "b".into(),
                port: 443,
                max_age_seconds: 10,
            },
            SpdyAltSvcEntry {
                protocol_id: "h3".into(),
                host: "c".into(),
                port: 8443,
                max_age_seconds: 20,
            },
        ];
        let now = Time::default();
        let out = process_alternative_services(now, &entries, false, true, &supported);
        assert_eq!(1, out.len());
        assert_eq!(NextProto::ProtoQUIC, out[0].protocol());
        assert_eq!("c", out[0].alternative_service().host);
        assert_eq!(8443, out[0].alternative_service().port);
        assert_eq!(now + TimeDelta::from_secs(20), out[0].expiration());
        assert_eq!(vec![quic_version()], *out[0].advertised_versions());
    }

    #[test]
    fn process_keeps_http2_when_enabled() {
        let entries = vec![SpdyAltSvcEntry {
            protocol_id: "h2".into(),
            host: "b".into(),
            port: 443,
            max_age_seconds: 0,
        }];
        let out = process_alternative_services(Time::default(), &entries, true, false, &Vec::new());
        assert_eq!(1, out.len());
        assert_eq!(NextProto::ProtoHTTP2, out[0].protocol());
        assert!(out[0].advertised_versions().is_empty());
    }

    #[test]
    fn valid_destination_hosts() {
        let ok = AlternativeService::new(NextProto::ProtoHTTP2, "www.example.com", 443);
        assert!(is_valid_alternative_service_destination(
            &AsciiIdna, &AllowAll, &ok
        ));
        let empty_host = AlternativeService::new(NextProto::ProtoHTTP2, "", 443);
        assert!(is_valid_alternative_service_destination(
            &AsciiIdna,
            &AllowAll,
            &empty_host
        ));
        let upper = AlternativeService::new(NextProto::ProtoHTTP2, "WWW.example.com", 443);
        assert!(is_valid_alternative_service_destination(
            &AsciiIdna, &AllowAll, &upper
        ));
        let bad = AlternativeService::new(NextProto::ProtoHTTP2, "a!b.test", 443);
        assert!(!is_valid_alternative_service_destination(
            &AsciiIdna, &AllowAll, &bad
        ));
    }

    #[test]
    fn port_checks_come_from_the_caller() {
        struct DenyAll {
            seen: RefCell<Vec<(i32, String)>>,
        }
        impl PortRestrictions for DenyAll {
            fn is_port_allowed_for_scheme(&self, port: i32, scheme: &str) -> bool {
                self.seen.borrow_mut().push((port, scheme.to_string()));
                false
            }
        }
        let deny = DenyAll {
            seen: RefCell::new(Vec::new()),
        };
        let service = AlternativeService::new(NextProto::ProtoHTTP2, "", 99);
        assert!(!is_valid_alternative_service_destination(
            &AsciiIdna, &deny, &service
        ));
        assert_eq!(vec![(99, "https".to_string())], *deny.seen.borrow());
    }

    #[test]
    fn invalid_ports_are_not_valid() {
        assert!(is_port_valid(0));
        assert!(is_port_valid(65535));
        assert!(!is_port_valid(-1));
        assert!(!is_port_valid(65536));
    }
}
