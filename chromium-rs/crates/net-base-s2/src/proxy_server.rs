// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/proxy_server.h` and `net/base/proxy_server.cc`.
//!
//! A [`ProxyServer`] is a scheme, a host and a port. The pickle functions of
//! the C++ (`base::Pickle`, `base::PickleIterator`) are the caller's: the
//! calls that they need are the [`PickleWriter`] and [`PickleReader`] traits.

use chromium_base::strings::trim_ascii_whitespace;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_s1::parsed::{parse_port, PORT_INVALID, PORT_UNSPECIFIED};
use url_s1::url_canon::CanonOutput;
use url_s3::url_canon_host::canonicalize_host;

use crate::host_port_pair::{HostPortPair, UrlAuthority};
use crate::proxy_string_util::proxy_server_to_pac_result_element;

/// The URL parsing and canonicalization that the proxy types need from `url/`.
pub trait ProxyDeps: UrlAuthority {
    /// The IDNA mapping that `url::CanonicalizeHost` uses.
    fn idna(&self) -> &dyn Idna;
}

/// The writing side of `base::Pickle`, with the calls that proxies use.
pub trait PickleWriter {
    fn write_int(&mut self, value: i32);
    fn write_string(&mut self, value: &str);
}

/// The reading side of `base::PickleIterator`, with the calls that proxies use.
pub trait PickleReader {
    fn read_int(&mut self) -> Option<i32>;
    /// `ReadLength`: a size, which is read as the pickle stores it.
    fn read_length(&mut self) -> Option<usize>;
    fn read_string(&mut self) -> Option<String>;
}

/// `net::ProxyServer::Scheme`. The values are bit flags, so that they can be
/// combined for `RemoveProxiesWithoutScheme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Scheme {
    #[default]
    Invalid = 1 << 0,
    // SCHEME_DIRECT (1 << 1) is no longer used or supported.
    Http = 1 << 2,
    Socks4 = 1 << 3,
    Socks5 = 1 << 4,
    Https = 1 << 5,
    /// An HTTP proxy in which QUIC is the transport, instead of TCP.
    Quic = 1 << 6,
}

/// `ProxyServer::kMaxValue`.
pub const MAX_VALUE: Scheme = Scheme::Quic;

/// `net::ProxyServer`: the scheme, host and port of a proxy. It is immutable.
/// The default is an invalid proxy.
///
/// The fields are in the order of the C++ class, so that the derived order is
/// the C++ `operator<=>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProxyServer {
    scheme: Scheme,
    host_port_pair: HostPortPair,
}

/// `ProxyServer::IsValidSchemeInt`, for the values read from a pickle.
fn scheme_from_int(scheme_int: i32) -> Option<Scheme> {
    match scheme_int {
        1 => Some(Scheme::Invalid),
        4 => Some(Scheme::Http),
        8 => Some(Scheme::Socks4),
        16 => Some(Scheme::Socks5),
        32 => Some(Scheme::Https),
        64 => Some(Scheme::Quic),
        _ => None,
    }
}

impl ProxyServer {
    /// `net::ProxyServer::ProxyServer(scheme, host_port_pair)`. An invalid
    /// scheme has no host, so the pair is cleared, as it is in C++.
    pub fn new(scheme: Scheme, host_port_pair: HostPortPair) -> ProxyServer {
        if scheme == Scheme::Invalid {
            debug_assert_eq!(host_port_pair, HostPortPair::default());
            return ProxyServer {
                scheme,
                host_port_pair: HostPortPair::default(),
            };
        }
        ProxyServer {
            scheme,
            host_port_pair,
        }
    }

    /// `net::ProxyServer::FromSchemeHostAndPort` with the port as text. An
    /// empty port is the default port for the scheme. Returns an invalid proxy
    /// for a port that is not valid.
    ///
    /// `scheme` must not be `Invalid`.
    pub fn from_scheme_host_and_port_str(
        deps: &dyn ProxyDeps,
        scheme: Scheme,
        host: &str,
        port_str: &str,
    ) -> ProxyServer {
        debug_assert_ne!(scheme, Scheme::Invalid);
        let port_len = i32::try_from(port_str.len()).unwrap_or(i32::MAX);
        let port_number = parse_port(port_str.as_bytes(), &Component::new(0, port_len));
        if port_number == PORT_UNSPECIFIED {
            return ProxyServer::from_scheme_host_and_port(deps, scheme, host, None);
        }
        if port_number == PORT_INVALID {
            return ProxyServer::default();
        }
        debug_assert!(u16::try_from(port_number).is_ok());
        ProxyServer::from_scheme_host_and_port(deps, scheme, host, Some(port_number as u16))
    }

    /// `net::ProxyServer::FromSchemeHostAndPort`. Validates and canonicalizes
    /// `host`, which may have IPv6 brackets or not, and may have surrounding
    /// whitespace. A `None` port is the default port for the scheme. Returns an
    /// invalid proxy if the host is not valid.
    ///
    /// `scheme` must not be `Invalid`.
    pub fn from_scheme_host_and_port(
        deps: &dyn ProxyDeps,
        scheme: Scheme,
        host: &str,
        port: Option<u16>,
    ) -> ProxyServer {
        debug_assert_ne!(scheme, Scheme::Invalid);

        // Trim the host, which may have been pasted with whitespace.
        let host = if host.is_empty() {
            host
        } else {
            trim_ascii_whitespace(host)
        };

        // Add brackets to IPv6 literals if they are missing, as URL
        // canonicalization requires.
        let bracketed_host;
        let host = if !host.is_empty() && !host.starts_with('[') && host.contains(':') {
            bracketed_host = format!("[{host}]");
            bracketed_host.as_str()
        } else {
            host
        };

        let mut canonicalized = CanonOutput::default();
        let mut component_output = Component::default();
        let host_len = i32::try_from(host.len()).unwrap_or(i32::MAX);
        if !canonicalize_host(
            deps.idna(),
            host.as_bytes(),
            &Component::new(0, host_len),
            &mut canonicalized,
            &mut component_output,
        ) {
            return ProxyServer::default();
        }
        if component_output.is_empty() {
            return ProxyServer::default();
        }
        let canonical_host = String::from_utf8_lossy(canonicalized.view()).into_owned();

        // Remove the brackets of an IPv6 literal, as HostPortPair requires.
        let unbracketed_host = match canonical_host
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
        {
            Some(inner) => inner.to_string(),
            None => canonical_host,
        };

        // A uint16 port is always valid and canonical.
        let fixed_port = port.unwrap_or_else(|| Self::get_default_port_for_scheme(scheme) as u16);
        ProxyServer::new(scheme, HostPortPair::new(unbracketed_host, fixed_port))
    }

    /// `net::ProxyServer::CreateFromPickle`. A scheme that is not valid, or a
    /// host that cannot be read, gives an invalid proxy, as in C++.
    pub fn create_from_pickle(
        deps: &dyn ProxyDeps,
        pickle_iter: &mut dyn PickleReader,
    ) -> ProxyServer {
        let mut scheme = Scheme::Invalid;
        if let Some(scheme_int) = pickle_iter.read_int() {
            if let Some(read) = scheme_from_int(scheme_int) {
                scheme = read;
            }
        }
        let mut host_port_pair = HostPortPair::default();
        if let Some(host_port_pair_string) = pickle_iter.read_string() {
            host_port_pair = HostPortPair::from_string(&host_port_pair_string, deps);
        }
        // Damaged data can have a host with an invalid scheme. The constructor
        // asserts that there is none in debug builds, as C++ does.
        if scheme == Scheme::Invalid {
            return ProxyServer::default();
        }
        ProxyServer::new(scheme, host_port_pair)
    }

    /// `net::ProxyServer::Persist`: the scheme as an int, then the host and port
    /// as a string.
    pub fn persist(&self, pickle: &mut dyn PickleWriter) {
        pickle.write_int(self.scheme as i32);
        pickle.write_string(&self.host_port_pair.to_string());
    }

    /// `net::ProxyServer::GetHost`: the host in URL form, with brackets around an
    /// IPv6 literal. Must not be called for an invalid proxy in C++; here it is
    /// the empty host.
    pub fn get_host(&self) -> String {
        self.host_port_pair().host_for_url()
    }

    /// `net::ProxyServer::GetPort`. Must not be called for an invalid proxy in
    /// C++; here it is 0.
    pub fn get_port(&self) -> u16 {
        self.host_port_pair().port()
    }

    /// `net::ProxyServer::is_valid`.
    pub fn is_valid(&self) -> bool {
        self.scheme != Scheme::Invalid
    }

    /// `net::ProxyServer::scheme`.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// `net::ProxyServer::is_http`.
    pub fn is_http(&self) -> bool {
        self.scheme == Scheme::Http
    }

    /// `net::ProxyServer::is_https`. Does not include QUIC proxies.
    pub fn is_https(&self) -> bool {
        self.scheme == Scheme::Https
    }

    /// `net::ProxyServer::is_socks`.
    pub fn is_socks(&self) -> bool {
        self.scheme == Scheme::Socks4 || self.scheme == Scheme::Socks5
    }

    /// `net::ProxyServer::is_quic`.
    pub fn is_quic(&self) -> bool {
        self.scheme == Scheme::Quic
    }

    /// `net::ProxyServer::is_http_like`: HTTP semantics, with CONNECT.
    pub fn is_http_like(&self) -> bool {
        self.is_http() || self.is_https() || self.is_quic()
    }

    /// `net::ProxyServer::is_secure_http_like`: HTTP semantics over a secure
    /// channel.
    pub fn is_secure_http_like(&self) -> bool {
        self.is_https() || self.is_quic()
    }

    /// `net::ProxyServer::host_port_pair`. C++ requires a valid proxy here.
    pub fn host_port_pair(&self) -> &HostPortPair {
        debug_assert!(self.is_valid());
        &self.host_port_pair
    }

    /// `net::ProxyServer::GetDefaultPortForScheme`: -1 if the scheme is not
    /// known.
    pub fn get_default_port_for_scheme(scheme: Scheme) -> i32 {
        match scheme {
            Scheme::Http => 80,
            Scheme::Socks4 | Scheme::Socks5 => 1080,
            Scheme::Https | Scheme::Quic => 443,
            Scheme::Invalid => -1,
        }
    }
}

impl std::fmt::Display for ProxyServer {
    /// `operator<<`: the PAC result element of the proxy. Empty for an invalid
    /// proxy, where C++ reaches `NOTREACHED()`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&proxy_server_to_pac_result_element(self).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::icu::Idna;

    /// A test case: scheme, host, port, port text, expected host, expected port.
    type Case = (
        Scheme,
        &'static str,
        Option<u16>,
        &'static str,
        &'static str,
        u16,
    );

    /// Deps for the tests: a parser of authorities that the tests do not need, and
    /// an IDNA mapping that leaves ASCII hosts as they are.
    struct TestDeps;

    impl UrlAuthority for TestDeps {
        fn parse_authority(&self, _spec: &str) -> crate::host_port_pair::Authority {
            crate::host_port_pair::Authority::default()
        }
    }

    impl Idna for TestDeps {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    impl ProxyDeps for TestDeps {
        fn idna(&self) -> &dyn Idna {
            self
        }
    }

    #[test]
    fn default_constructor() {
        assert!(!ProxyServer::default().is_valid());
    }

    #[test]
    fn from_scheme_host_and_port() {
        // (scheme, input host, input port, input port text, expected host, expected port)
        let cases: [Case; 18] = [
            (Scheme::Http, "foopy", Some(80), "80", "foopy", 80),
            (Scheme::Http, "foopy", Some(10), "10", "foopy", 10),
            (Scheme::Http, "foopy", Some(0), "0", "foopy", 0),
            (Scheme::Http, "FoOpY", Some(80), "80", "foopy", 80),
            (Scheme::Http, "1.2.3.4", Some(80), "80", "1.2.3.4", 80),
            (
                Scheme::Http,
                "[3ffe:2a00:100:7031::1]",
                Some(80),
                "80",
                "[3ffe:2a00:100:7031::1]",
                80,
            ),
            (
                Scheme::Http,
                "3ffe:2a00:100:7031::1",
                Some(80),
                "80",
                "[3ffe:2a00:100:7031::1]",
                80,
            ),
            (
                Scheme::Http,
                "::192.9.5.5",
                Some(80),
                "80",
                "[::c009:505]",
                80,
            ),
            (Scheme::Https, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Quic, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Socks4, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Socks5, "foopy", Some(111), "111", "foopy", 111),
            (Scheme::Https, " foopy \n", Some(111), "111", "foopy", 111),
            (Scheme::Http, "foopy", None, "", "foopy", 80),
            (Scheme::Https, "foopy", None, "", "foopy", 443),
            (Scheme::Quic, "foopy", None, "", "foopy", 443),
            (Scheme::Socks4, "foopy", None, "", "foopy", 1080),
            (Scheme::Socks5, "foopy", None, "", "foopy", 1080),
        ];
        for (scheme, host, port, port_str, expected_host, expected_port) in cases {
            let proxy = ProxyServer::from_scheme_host_and_port(&TestDeps, scheme, host, port);
            assert!(proxy.is_valid(), "{host}");
            assert_eq!(proxy.scheme(), scheme);
            assert_eq!(proxy.get_host(), expected_host);
            assert_eq!(proxy.get_port(), expected_port);
            let from_string =
                ProxyServer::from_scheme_host_and_port_str(&TestDeps, scheme, host, port_str);
            assert!(from_string.is_valid());
            assert_eq!(proxy, from_string);
        }
    }

    #[test]
    fn invalid_hostname() {
        for host in [
            "",
            "[]",
            "[foo]",
            "foo:",
            "foo:80",
            ":",
            "http://foo",
            "3ffe:2a00:100:7031::1]",
            "[3ffe:2a00:100:7031::1",
            "foo.80",
        ] {
            let proxy =
                ProxyServer::from_scheme_host_and_port(&TestDeps, Scheme::Http, host, Some(80));
            assert!(!proxy.is_valid(), "{host}");
        }
    }

    #[test]
    fn invalid_port() {
        for port in ["-1", "65536", "foo", "0x35"] {
            let proxy =
                ProxyServer::from_scheme_host_and_port_str(&TestDeps, Scheme::Http, "foopy", port);
            assert!(!proxy.is_valid(), "{port}");
        }
    }

    #[test]
    fn properties() {
        let http = ProxyServer::from_scheme_host_and_port(&TestDeps, Scheme::Http, "foo", None);
        assert!(http.is_valid() && http.is_http() && !http.is_https());
        assert!(http.is_http_like() && !http.is_secure_http_like());

        let https = ProxyServer::from_scheme_host_and_port(&TestDeps, Scheme::Https, "foo", None);
        assert!(https.is_valid() && !https.is_http() && https.is_https());
        assert!(https.is_http_like() && https.is_secure_http_like());

        let quic = ProxyServer::from_scheme_host_and_port(&TestDeps, Scheme::Quic, "foo", None);
        assert!(quic.is_valid() && !quic.is_http() && !quic.is_https());
        assert!(quic.is_http_like() && quic.is_secure_http_like());

        let socks5 = ProxyServer::from_scheme_host_and_port(&TestDeps, Scheme::Socks5, "foo", None);
        assert!(socks5.is_valid() && !socks5.is_http() && !socks5.is_https());
        assert!(!socks5.is_http_like() && !socks5.is_secure_http_like());
    }
}
