// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/host_port_pair.h` and `net/base/host_port_pair.cc`.
//!
//! The host is kept without IPv6 brackets. `HostForURL` adds them back.

use chromium_base::value::{Dict, Value};
use url_4::component::Component;
use url_s1::parsed::parse_port;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::scheme_host_port::SchemeHostPort;
use url_s3::url_canon_ip::ipv6_address_to_number;

use crate::ip_endpoint::IPEndPoint;

const VALUE_HOST_KEY: &str = "host";
const VALUE_PORT_KEY: &str = "port";

/// `net::HostPortPair`: a host and a port.
///
/// The fields are in the order of the C++ class, so that the derived order
/// is the C++ `operator<=>`: the port first, then the host.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostPortPair {
    port: u16,
    // If `host` is an IPv6 address, it does not contain brackets.
    host: String,
}

/// The parts of a URL authority, as `url::ParseAuthority` gives them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Authority {
    pub username: Component,
    pub password: Component,
    pub hostname: Component,
    pub port: Component,
}

/// `url::ParseAuthority` (`url/third_party/mozilla/url_parse.cc`) with
/// `ParserMode::kSpecialURL`, over the whole of the input. It is the caller's:
/// no crate has the URL parser's authority code yet.
pub trait UrlAuthority {
    /// Splits `spec`, which is `[userinfo@]host[:port]`, into its components.
    /// The offsets are byte offsets into `spec`.
    fn parse_authority(&self, spec: &str) -> Authority;
}

/// `net::ParseHostAndPort` (`net/base/url_util.cc`): splits `input`, which is
/// `host[:port]`, into the host and the port. The port is -1 when there is
/// none. An IPv6 literal loses its brackets. Returns `None` if the input is not
/// valid, including input with a user name or password.
pub fn parse_host_and_port(input: &str, authority: &dyn UrlAuthority) -> Option<(String, i32)> {
    if input.is_empty() {
        return None;
    }
    let bytes = input.as_bytes();
    let auth = authority.parse_authority(input);

    // There shouldn't be a username or password.
    if auth.username.is_valid() || auth.password.is_valid() {
        return None;
    }
    if auth.hostname.is_empty() {
        return None; // Failed parsing.
    }

    let mut parsed_port_number = -1;
    if auth.port.is_nonempty() {
        parsed_port_number = parse_port(bytes, &auth.port);
        // Both failure codes are negative.
        if parsed_port_number < 0 {
            return None;
        }
    }
    // Reject inputs like "foo:".
    if auth.port.len == 0 {
        return None;
    }

    let mut host_component = auth.hostname;
    // A host that starts with a bracket is an IPv6 literal, or invalid.
    if host_component.len > 0 && bytes.get(host_component.begin as usize) == Some(&b'[') {
        let host_view = host_component.as_view_on(bytes)?;
        let last = usize::try_from(host_component.end() - 1).ok()?;
        let closes = bytes.get(last) == Some(&b']');
        let mut address = [0u8; 16];
        if !(closes && ipv6_address_to_number(host_view, &mut address)) {
            return None;
        }
        // Strip the brackets.
        host_component.begin += 1;
        host_component.len -= 2;
    }

    let host = host_component.as_view_on(bytes)?;
    Some((
        String::from_utf8_lossy(host).into_owned(),
        parsed_port_number,
    ))
}

/// Turns the host bytes of a canonical URL into a string. Canonical hosts are
/// ASCII, so nothing is lost.
fn host_from_bytes(host: &[u8]) -> String {
    String::from_utf8_lossy(host).into_owned()
}

impl HostPortPair {
    /// `net::HostPortPair::HostPortPair(host, port)`. `host` may be an IPv6
    /// address without brackets.
    pub fn new(host: impl Into<String>, port: u16) -> HostPortPair {
        HostPortPair {
            port,
            host: host.into(),
        }
    }

    /// `net::HostPortPair::FromURL`: the host without brackets and the
    /// effective port of `url`.
    pub fn from_url<D: UrlFunctions>(deps: &D, url: &GURL) -> HostPortPair {
        let port = url.effective_int_port(deps);
        HostPortPair::new(host_from_bytes(url.host_no_brackets_piece()), port as u16)
    }

    /// `net::HostPortPair::FromSchemeHostPort`. The brackets of an IPv6
    /// literal are removed.
    pub fn from_scheme_host_port(scheme_host_port: &SchemeHostPort) -> HostPortPair {
        debug_assert!(scheme_host_port.is_valid());
        let host = scheme_host_port.host();
        let host = match host {
            [b'[', inner @ .., b']'] => inner,
            _ => host,
        };
        HostPortPair::new(host_from_bytes(host), scheme_host_port.port())
    }

    /// `net::HostPortPair::FromIPEndPoint`.
    pub fn from_ip_endpoint(ipe: &IPEndPoint) -> HostPortPair {
        HostPortPair::new(ipe.to_string_without_port(), ipe.port())
    }

    /// `net::HostPortPair::FromString`. Parses the form of `ToString`.
    /// Returns an empty pair for input that is not valid.
    pub fn from_string(input: &str, authority: &dyn UrlAuthority) -> HostPortPair {
        // Input with more than one ':' is ambiguous unless it contains an IPv6
        // literal, which starts with '['.
        if input.split(':').count() > 2 && !input.starts_with('[') {
            return HostPortPair::default();
        }
        let Some((host, port)) = parse_host_and_port(input, authority) else {
            return HostPortPair::default();
        };
        // Require a valid port.
        if port == -1 {
            return HostPortPair::default();
        }
        debug_assert!(u16::try_from(port).is_ok());
        HostPortPair::new(host, port as u16)
    }

    /// `net::HostPortPair::FromValue`. Returns `None` if `value` is malformed.
    pub fn from_value(value: &Value) -> Option<HostPortPair> {
        let dict = value.as_dict()?;
        let host = dict.get(VALUE_HOST_KEY)?.as_str()?;
        let port = dict.get(VALUE_PORT_KEY).and_then(Value::as_int)?;
        let port = u16::try_from(port).ok()?;
        Some(HostPortPair::new(host, port))
    }

    /// `net::HostPortPair::IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.host.is_empty() && self.port == 0
    }

    /// `net::HostPortPair::host`: without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// `net::HostPortPair::port`.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// `net::HostPortPair::set_host`.
    pub fn set_host(&mut self, host: &str) {
        self.host = host.to_string();
    }

    /// `net::HostPortPair::set_port`.
    pub fn set_port(&mut self, port: u16) {
        self.port = port;
    }

    /// `net::HostPortPair::HostForURL`: the host, with brackets if it is an
    /// IPv6 address. A host with a NUL character is not logged here, since
    /// logging is not ported.
    pub fn host_for_url(&self) -> String {
        if self.host.contains(':') {
            return format!("[{}]", self.host);
        }
        self.host.clone()
    }

    /// `net::HostPortPair::ToValue`: a dictionary with `host` and `port`.
    pub fn to_value(&self) -> Value {
        let mut dict = Dict::new();
        dict.insert(VALUE_HOST_KEY.to_string(), Value::String(self.host.clone()));
        dict.insert(VALUE_PORT_KEY.to_string(), Value::Int(i32::from(self.port)));
        Value::Dict(dict)
    }
}

impl std::fmt::Display for HostPortPair {
    /// `net::HostPortPair::ToString`: `host:port`, with brackets around an IPv6
    /// host.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.host_for_url(), self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases of the C++ test `tests[]`.
    const CASES: [(&str, u16, &str, &str); 6] = [
        ("www.google.com", 80, "www.google.com:80", "www.google.com"),
        (
            "www.google.com",
            443,
            "www.google.com:443",
            "www.google.com",
        ),
        ("127.0.0.1", 80, "127.0.0.1:80", "127.0.0.1"),
        ("192.168.1.1", 80, "192.168.1.1:80", "192.168.1.1"),
        ("::1", 80, "[::1]:80", "[::1]"),
        ("2001:db8::42", 80, "[2001:db8::42]:80", "[2001:db8::42]"),
    ];

    #[test]
    fn to_string_and_host_for_url() {
        for (host, port, to_string, host_for_url) in CASES {
            let foo = HostPortPair::new(host, port);
            assert_eq!(to_string, foo.to_string());
            assert_eq!(host_for_url, foo.host_for_url());
        }
        assert_eq!(":10", HostPortPair::new("", 10).to_string());
    }

    #[test]
    fn emptiness() {
        let mut foo = HostPortPair::default();
        assert!(foo.is_empty());
        foo = HostPortPair::new("foo.com", 8080);
        assert!(!foo.is_empty());
    }

    #[test]
    fn less_than() {
        let a_10 = HostPortPair::new("a.com", 10);
        let a_11 = HostPortPair::new("a.com", 11);
        let b_10 = HostPortPair::new("b.com", 10);
        let b_11 = HostPortPair::new("b.com", 11);
        assert!(!(a_10 < a_10));
        assert!(a_10 < a_11);
        assert!(a_10 < b_10);
        assert!(a_10 < b_11);
        assert!(!(a_11 < a_10));
        assert!(!(a_11 < b_10));
        assert!(!(b_10 < a_10));
        assert!(b_10 < a_11);
        assert!(!(b_11 < a_10));
    }

    #[test]
    fn equals() {
        let a_10 = HostPortPair::new("a.com", 10);
        let a_11 = HostPortPair::new("a.com", 11);
        let b_10 = HostPortPair::new("b.com", 10);
        let new_a_10 = HostPortPair::new("a.com", 10);
        assert_eq!(new_a_10, a_10);
        assert_ne!(new_a_10, a_11);
        assert_ne!(new_a_10, b_10);
    }

    /// IDNA of an ASCII host is the host itself, lower case.
    struct AsciiIdna;

    impl third_party_api::icu::Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    #[test]
    fn from_scheme_host_port_strips_brackets() {
        let plain = SchemeHostPort::new(&AsciiIdna, b"ws", b"bar.test", 111);
        assert_eq!(
            HostPortPair::from_scheme_host_port(&plain),
            HostPortPair::new("bar.test", 111)
        );
        let v6 = SchemeHostPort::new(&AsciiIdna, b"wss", b"[::1022]", 112);
        assert_eq!(
            HostPortPair::from_scheme_host_port(&v6),
            HostPortPair::new("::1022", 112)
        );
    }

    /// An authority parser that finds no hostname, so every input is invalid.
    struct NoAuthority;

    impl UrlAuthority for NoAuthority {
        fn parse_authority(&self, _spec: &str) -> Authority {
            Authority::default()
        }
    }

    #[test]
    fn from_string_rejects_bad_input_without_a_parser() {
        // More than one ':' without a leading '[' is rejected before parsing.
        assert!(HostPortPair::from_string("2001:db8::42:100", &NoAuthority).is_empty());
        assert!(HostPortPair::from_string("foo.com:2:3", &NoAuthority).is_empty());
    }

    #[test]
    fn value_round_trip() {
        let pair = HostPortPair::new("foo.test", 1456);
        assert_eq!(HostPortPair::from_value(&pair.to_value()), Some(pair));
    }

    #[test]
    fn deserialize_garbage_and_malformed_values() {
        assert_eq!(HostPortPair::from_value(&Value::Int(43)), None);
        let valid = HostPortPair::new("foo.test", 123).to_value();
        assert!(HostPortPair::from_value(&valid).is_some());
        let Value::Dict(dict) = valid else { return };

        let mut missing_host = dict.clone();
        missing_host.remove(VALUE_HOST_KEY);
        assert_eq!(HostPortPair::from_value(&Value::Dict(missing_host)), None);

        let mut missing_port = dict.clone();
        missing_port.remove(VALUE_PORT_KEY);
        assert_eq!(HostPortPair::from_value(&Value::Dict(missing_port)), None);

        let mut negative_port = dict.clone();
        negative_port.insert(VALUE_PORT_KEY.to_string(), Value::Int(-1));
        assert_eq!(HostPortPair::from_value(&Value::Dict(negative_port)), None);

        let mut large_port = dict;
        large_port.insert(VALUE_PORT_KEY.to_string(), Value::Int(66000));
        assert_eq!(HostPortPair::from_value(&Value::Dict(large_port)), None);
    }
}
