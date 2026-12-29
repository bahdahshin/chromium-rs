// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/alternative_service_unittest.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use net_http_s8::port_util::ScopedPortException;
use net_ssl_s1::next_proto::NextProto;
use third_party_api::icu::Idna;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::alternative_service::{
    is_protocol_enabled, is_valid_alternative_service_destination,
    is_valid_alternative_service_origin, AlternativeService,
};

/// The ICU stand-in of the tests. ASCII hosts are unchanged. A host with other
/// characters gets a Punycode-like prefix, so that it does not match itself
/// after conversion, as in ICU.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        if host.iter().all(|&c| c < 0x80) {
            return Some(host.to_vec());
        }
        Some("xn--".encode_utf16().chain(host.iter().copied()).collect())
    }
}

fn origin(scheme: &str, host: &str, port: u16) -> SchemeHostPort {
    SchemeHostPort::new(&AsciiIdna, scheme.as_bytes(), host.as_bytes(), port)
}

fn service(protocol: NextProto, host: &str, port: u16) -> AlternativeService {
    AlternativeService::new(protocol, host, port)
}

fn is_origin_valid(origin: &SchemeHostPort) -> bool {
    is_valid_alternative_service_origin(
        &AsciiIdna,
        &FeatureList::default(),
        &Histograms::default(),
        origin,
    )
}

fn is_destination_valid(alternative_service: &AlternativeService) -> bool {
    is_valid_alternative_service_destination(
        &AsciiIdna,
        &FeatureList::default(),
        &Histograms::default(),
        alternative_service,
    )
}

#[test]
fn is_protocol_enabled_http11() {
    assert!(is_protocol_enabled(NextProto::ProtoHTTP11, false, false));
    assert!(is_protocol_enabled(NextProto::ProtoHTTP11, false, true));
    assert!(is_protocol_enabled(NextProto::ProtoHTTP11, true, false));
    assert!(is_protocol_enabled(NextProto::ProtoHTTP11, true, true));
}

#[test]
fn is_protocol_enabled_http2() {
    assert!(!is_protocol_enabled(NextProto::ProtoHTTP2, false, false));
    assert!(!is_protocol_enabled(NextProto::ProtoHTTP2, false, true));
    assert!(is_protocol_enabled(NextProto::ProtoHTTP2, true, false));
    assert!(is_protocol_enabled(NextProto::ProtoHTTP2, true, true));
}

#[test]
fn is_protocol_enabled_quic() {
    assert!(!is_protocol_enabled(NextProto::ProtoQUIC, false, false));
    assert!(is_protocol_enabled(NextProto::ProtoQUIC, false, true));
    assert!(!is_protocol_enabled(NextProto::ProtoQUIC, true, false));
    assert!(is_protocol_enabled(NextProto::ProtoQUIC, true, true));
}

#[test]
fn is_valid_alternative_service_origin_valid() {
    let valid_origins = [
        origin("https", "foo.test", 443),
        origin("http", "foo.test", 80),
        origin("https", "foo-bar.test", 443),
        origin("https", "foo_bar.test", 443),
        origin("https", "foo.test.", 443),
        origin("https", "localhost", 443),
        origin("https", &format!("{}.test", "a".repeat(63)), 443),
        origin("https", "foo.test", 1024),
        origin("https", "foo.test", 8080),
        origin("https", "foo.test", 65535),
        origin("https", "1.2.3.4", 443),
        // SchemeHostPort always brackets IPv6 literals.
        origin("https", "[::1]", 443),
        origin("https", "[2001:db8::1]", 444),
    ];
    for origin in &valid_origins {
        assert!(origin.is_valid());
        assert!(is_origin_valid(origin), "{origin:?}");
    }
}

#[test]
fn is_valid_alternative_service_origin_invalid_host() {
    // Hosts that SchemeHostPort accepts, but which are not valid DNS names.
    let invalid_hosts = [
        "a!b.test".to_string(),
        "a$b.test".to_string(),
        format!("{}.test", "a".repeat(64)),
    ];
    for host in &invalid_hosts {
        let origin = origin("https", host, 443);
        assert!(origin.is_valid(), "{host}");
        assert!(!is_origin_valid(&origin), "{host}");
    }
    // Invalid SchemeHostPorts are rejected too.
    assert!(!is_origin_valid(&SchemeHostPort::default()));
}

#[test]
fn is_valid_alternative_service_origin_restricted_port() {
    let invalid_origins = [
        origin("https", "foo.test", 0),
        origin("https", "foo.test", 25),
        origin("https", "foo.test", 6667),
        origin("https", "foo.test", 10080),
        origin("http", "foo.test", 25),
        origin("https", "1.2.3.4", 25),
        origin("https", "[::1]", 25),
    ];
    for origin in &invalid_origins {
        assert!(origin.is_valid());
        assert!(!is_origin_valid(origin), "{origin:?}");
    }
}

#[test]
fn is_valid_alternative_service_origin_explicitly_allowed_port() {
    // Port 2049 is used by no other test, since the exception is global.
    let origin = origin("https", "foo.test", 2049);
    assert!(!is_origin_valid(&origin));
    let _port_exception = ScopedPortException::new(2049);
    assert!(is_origin_valid(&origin));
}

#[test]
fn is_valid_alternative_service_destination_valid() {
    let valid_alternative_services = [
        service(NextProto::ProtoQUIC, "foo.test", 443),
        service(NextProto::ProtoHTTP2, "foo.test", 443),
        // An empty host means the origin's host.
        service(NextProto::ProtoQUIC, "", 443),
        // Hosts that are not canonical only because of their case are allowed.
        service(NextProto::ProtoQUIC, "FOO.test", 443),
        service(NextProto::ProtoQUIC, "foo-bar.test", 443),
        service(NextProto::ProtoQUIC, "foo_bar.test", 443),
        service(NextProto::ProtoQUIC, "foo.test.", 443),
        service(
            NextProto::ProtoQUIC,
            &format!("{}.test", "a".repeat(63)),
            443,
        ),
        service(NextProto::ProtoQUIC, "foo.test", 1024),
        service(NextProto::ProtoQUIC, "foo.test", 65535),
        service(NextProto::ProtoQUIC, "1.2.3.4", 443),
        // IPv6 literals may be bracketed or not.
        service(NextProto::ProtoQUIC, "[::1]", 443),
        service(NextProto::ProtoQUIC, "::1", 443),
        service(NextProto::ProtoQUIC, "[2001:db8::1]", 443),
        service(NextProto::ProtoQUIC, "2001:db8::1", 443),
        // IPv6 literals that are not canonical only because of their case.
        service(NextProto::ProtoQUIC, "[2001:DB8::1]", 443),
        service(NextProto::ProtoQUIC, "2001:DB8::1", 443),
    ];
    for alternative_service in &valid_alternative_services {
        assert!(
            is_destination_valid(alternative_service),
            "{alternative_service:?}"
        );
    }
}

#[test]
fn is_valid_alternative_service_destination_invalid_host() {
    let invalid_hosts = [
        // Hosts that the URL spec allows, but which are not valid DNS names.
        "a!b.test",
        "a*b.test",
        "a$b.test",
        // Hosts that are invalid even according to the URL spec.
        "a b.test",
        "a\r\nb.test",
        "a\0b.test",
        "bar.test/",
        "bar.test:443",
        "user@bar.test",
        // Hosts that canonicalize to something other than a case-insensitive
        // match, even if the canonical version is valid.
        "a%62.test",
        "a%21b.test",
        "f\u{00F3}o.test",
        // Malformed IPv6 literals and bracketed non-IPv6 hosts.
        "[::1",
        "::1]",
        "[::1]]",
        "[[::1]]",
        "[::1]x",
        "[bar.test]",
        "[1.2.3.4]",
        "::g",
        // IP literals that canonicalize to something other than a
        // case-insensitive match.
        "%31.2.3.4",
        "%5b%3a%3a1%5d",
        "0x7f000001",
        "127.1",
        "01.2.3.4",
        "1.2.3.4.",
        "[0:0:0:0:0:0:0:1]",
        "0:0:0:0:0:0:0:1",
        "[::ffff:1.2.3.4]",
    ];
    for host in invalid_hosts {
        assert!(
            !is_destination_valid(&service(NextProto::ProtoQUIC, host, 443)),
            "{host:?}"
        );
        assert!(
            !is_destination_valid(&service(NextProto::ProtoHTTP2, host, 443)),
            "{host:?}"
        );
    }
    // The 64 character label is too long.
    let long_label = format!("{}.test", "a".repeat(64));
    assert!(!is_destination_valid(&service(
        NextProto::ProtoQUIC,
        &long_label,
        443
    )));
}

#[test]
fn is_valid_alternative_service_destination_restricted_port() {
    let invalid_alternative_services = [
        service(NextProto::ProtoQUIC, "foo.test", 0),
        service(NextProto::ProtoQUIC, "foo.test", 25),
        service(NextProto::ProtoQUIC, "foo.test", 6667),
        service(NextProto::ProtoQUIC, "foo.test", 10080),
        service(NextProto::ProtoHTTP2, "foo.test", 25),
        // An empty host does not skip the port check.
        service(NextProto::ProtoQUIC, "", 25),
        service(NextProto::ProtoQUIC, "1.2.3.4", 25),
        service(NextProto::ProtoQUIC, "[::1]", 25),
        service(NextProto::ProtoQUIC, "::1", 25),
    ];
    for alternative_service in &invalid_alternative_services {
        assert!(
            !is_destination_valid(alternative_service),
            "{alternative_service:?}"
        );
    }
}

#[test]
fn is_valid_alternative_service_destination_explicitly_allowed_port() {
    // Port 79 is used by no other test, since the exception is global.
    let alternative_service = service(NextProto::ProtoQUIC, "foo.test", 79);
    assert!(!is_destination_valid(&alternative_service));
    let _port_exception = ScopedPortException::new(79);
    assert!(is_destination_valid(&alternative_service));
}
