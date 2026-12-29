// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The port checks of `net/base/port_util.{h,cc}`.
//!
//! The feature list and the histograms are parameters. The C++ parses the port
//! lists of the features once and keeps them, which here happens on every call.
//! The explicitly allowed ports belong to the whole process, as in C++.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use net_base_s1::ip_address::{convert_ipv4_mapped_ipv6_to_ipv4, IPAddress};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s3::features::{
    RESTRICT_ABUSE_PORTS, RESTRICT_ABUSE_PORTS_ON_LOCALHOST, RESTRICT_PROXY_PORTS,
};
use net_http_s1::parse_number::{parse_int32, ParseIntFormat};

/// The ports that are blocked unless they are explicitly allowed. All but port 0
/// are in <https://fetch.spec.whatwg.org/#port-blocking>.
const RESTRICTED_PORTS: [i32; 81] = [
    0,     // Not in Fetch Spec.
    1,     // tcpmux
    7,     // echo
    9,     // discard
    11,    // systat
    13,    // daytime
    15,    // netstat
    17,    // qotd
    19,    // chargen
    20,    // ftp data
    21,    // ftp access
    22,    // ssh
    23,    // telnet
    25,    // smtp
    37,    // time
    42,    // name
    43,    // nicname
    53,    // domain
    69,    // tftp
    77,    // priv-rjs
    79,    // finger
    87,    // ttylink
    95,    // supdup
    101,   // hostriame
    102,   // iso-tsap
    103,   // gppitnp
    104,   // acr-nema
    109,   // pop2
    110,   // pop3
    111,   // sunrpc
    113,   // auth
    115,   // sftp
    117,   // uucp-path
    119,   // nntp
    123,   // NTP
    135,   // loc-srv /epmap
    137,   // netbios
    139,   // netbios
    143,   // imap2
    161,   // snmp
    179,   // BGP
    389,   // ldap
    427,   // SLP (Also used by Apple Filing Protocol)
    465,   // smtp+ssl
    512,   // print / exec
    513,   // login
    514,   // shell
    515,   // printer
    526,   // tempo
    530,   // courier
    531,   // chat
    532,   // netnews
    540,   // uucp
    548,   // AFP (Apple Filing Protocol)
    554,   // rtsp
    556,   // remotefs
    563,   // nntp+ssl
    587,   // smtp (rfc6409)
    601,   // syslog-conn (rfc3195)
    636,   // ldap+ssl
    989,   // ftps-data
    990,   // ftps
    993,   // ldap+ssl
    995,   // pop3+ssl
    1719,  // h323gatestat
    1720,  // h323hostcall
    1723,  // pptp
    2049,  // nfs
    3659,  // apple-sasl / PasswordServer
    4045,  // lockd
    5060,  // sip
    5061,  // sips
    6000,  // X11
    6566,  // sane-port
    6665,  // Alternate IRC [Apple addition]
    6666,  // Alternate IRC [Apple addition]
    6667,  // Standard IRC [Apple addition]
    6668,  // Alternate IRC [Apple addition]
    6669,  // Alternate IRC [Apple addition]
    6697,  // IRC + TLS
    10080, // Amanda
];

/// `kAllowablePorts`: restricted ports that a policy may allow. There are none.
const ALLOWABLE_PORTS: [i32; 0] = [];

/// `GetExplicitlyAllowedPorts` and its generation. A port can be there twice.
struct AllowedPorts {
    ports: Vec<i32>,
    generation: u64,
}

static ALLOWED_PORTS: Mutex<AllowedPorts> = Mutex::new(AllowedPorts {
    ports: Vec::new(),
    generation: 0,
});

thread_local! {
    /// `g_scoped_allowable_port`, which is only for tests. It is per thread, so
    /// that tests do not affect each other.
    static SCOPED_ALLOWABLE_PORT: Cell<i32> = const { Cell::new(0) };
}

/// Takes the lock of `GetExplicitlyAllowedPortsLock`.
fn allowed_ports() -> MutexGuard<'static, AllowedPorts> {
    // No code panics while it holds the lock, and the data is always valid.
    ALLOWED_PORTS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_explicitly_allowed_port(port: i32) -> bool {
    allowed_ports().ports.contains(&port)
}

/// `ParseRestrictedPortsFromFeatureParam`. Ports that are not numbers are left
/// out.
fn parse_restricted_ports_from_feature_param(
    features: &FeatureList,
    feature: &Feature,
    param_name: &str,
) -> Vec<i32> {
    features
        .param(feature, param_name)
        .unwrap_or_default()
        .split(',')
        .map(|port| port.trim_matches(is_whitespace_ascii))
        .filter_map(|port| parse_int32(port.as_bytes(), ParseIntFormat::StrictNonNegative).ok())
        .collect()
}

/// `base::kWhitespaceASCII`.
fn is_whitespace_ascii(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ')
}

/// `MayConnectToLocalhost`: also true for the unspecified address, which many
/// systems route to the local host, and for IPv4 addresses mapped to IPv6.
fn may_connect_to_localhost(address: &IPAddress) -> bool {
    let unmapped = if address.is_ipv4_mapped_ipv6() {
        convert_ipv4_mapped_ipv6_to_ipv4(address)
    } else {
        None
    };
    let address = unmapped.as_ref().unwrap_or(address);
    address.is_loopback() || address.is_zero()
}

/// `IsPortValid`.
pub fn is_port_valid(port: i32) -> bool {
    u16::try_from(port).is_ok()
}

/// `IsWellKnownPort`.
pub fn is_well_known_port(port: i32) -> bool {
    (0..1024).contains(&port)
}

/// `IsPortAllowedForScheme`. The scheme makes no difference, as in C++.
pub fn is_port_allowed_for_scheme(
    features: &FeatureList,
    histograms: &Histograms,
    port: i32,
    _url_scheme: &str,
) -> bool {
    if !is_port_valid(port) {
        return false;
    }
    if is_explicitly_allowed_port(port) {
        return true;
    }
    if RESTRICTED_PORTS.contains(&port) {
        return false;
    }
    if features.is_enabled(&RESTRICT_ABUSE_PORTS) {
        let listed = |param| {
            parse_restricted_ports_from_feature_param(features, &RESTRICT_ABUSE_PORTS, param)
                .contains(&port)
        };
        if listed("restrict_ports") {
            histograms.record("Net.RestrictedPorts", port.into());
            return false;
        }
        if listed("monitor_ports") {
            histograms.record("Net.RestrictedPorts", port.into());
        }
    }
    true
}

/// `IsProxyPortAllowed`.
pub fn is_proxy_port_allowed(features: &FeatureList, histograms: &Histograms, port: i32) -> bool {
    !features.is_enabled(&RESTRICT_PROXY_PORTS)
        || is_port_allowed_for_scheme(features, histograms, port, "")
}

/// `IsProxyChainPortAllowed`.
pub fn is_proxy_chain_port_allowed(
    features: &FeatureList,
    histograms: &Histograms,
    proxy_chain: &ProxyChain,
) -> bool {
    !proxy_chain
        .any_proxy(|server| !is_proxy_port_allowed(features, histograms, server.get_port().into()))
}

/// `IsPortAllowedForIpEndpoint`. Restricts only ports of the local host.
pub fn is_port_allowed_for_ip_endpoint(
    features: &FeatureList,
    histograms: &Histograms,
    endpoint: &IPEndPoint,
) -> bool {
    if !features.is_enabled(&RESTRICT_ABUSE_PORTS_ON_LOCALHOST)
        || !may_connect_to_localhost(endpoint.address())
    {
        return true;
    }
    let port = i32::from(endpoint.port());
    if is_explicitly_allowed_port(port) {
        return true;
    }
    let restricted = parse_restricted_ports_from_feature_param(
        features,
        &RESTRICT_ABUSE_PORTS_ON_LOCALHOST,
        "localhost_restrict_ports",
    );
    if restricted.contains(&port) {
        histograms.record("Net.RestrictedLocalhostPorts", port.into());
        return false;
    }
    true
}

/// `GetCountOfExplicitlyAllowedPorts`.
pub fn get_count_of_explicitly_allowed_ports() -> usize {
    allowed_ports().ports.len()
}

/// `SetExplicitlyAllowedPorts`: replaces the ports, for the whole process.
pub fn set_explicitly_allowed_ports(ports: &[u16]) {
    let mut allowed = allowed_ports();
    allowed.ports = ports.iter().map(|port| i32::from(*port)).collect();
    allowed.generation = allowed.generation.wrapping_add(1);
}

/// `IsAllowablePort`: whether a policy may allow the port.
pub fn is_allowable_port(port: i32) -> bool {
    ALLOWABLE_PORTS.contains(&port) || port == SCOPED_ALLOWABLE_PORT.get()
}

/// `ReloadLocalhostRestrictedPortsForTesting`. Nothing to do, since no list is
/// kept.
pub fn reload_localhost_restricted_ports_for_testing() {}

/// `ScopedPortException`: allows a port while it exists.
#[derive(Debug)]
pub struct ScopedPortException {
    port: i32,
    generation: u64,
}

impl ScopedPortException {
    /// `ScopedPortException(port)`.
    pub fn new(port: i32) -> Self {
        let mut allowed = allowed_ports();
        allowed.ports.push(port);
        Self {
            port,
            generation: allowed.generation,
        }
    }
}

impl Drop for ScopedPortException {
    fn drop(&mut self) {
        let mut allowed = allowed_ports();
        // `set_explicitly_allowed_ports` has removed the port already.
        if self.generation != allowed.generation {
            return;
        }
        if let Some(at) = allowed.ports.iter().position(|port| *port == self.port) {
            allowed.ports.swap_remove(at);
        }
    }
}

/// `ScopedAllowablePortForTesting`: adds a port to those that a policy may
/// allow. Cannot be nested.
#[derive(Debug)]
pub struct ScopedAllowablePortForTesting(());

impl ScopedAllowablePortForTesting {
    /// `ScopedAllowablePortForTesting(port)`.
    pub fn new(port: i32) -> Self {
        debug_assert_eq!(SCOPED_ALLOWABLE_PORT.get(), 0);
        SCOPED_ALLOWABLE_PORT.set(port);
        Self(())
    }
}

impl Drop for ScopedAllowablePortForTesting {
    fn drop(&mut self) {
        SCOPED_ALLOWABLE_PORT.set(0);
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::ip_address::convert_ipv4_to_ipv4_mapped_ipv6;
    use net_base_s2::proxy_server::Scheme;

    use super::*;

    /// The allowed ports belong to the process, so the tests that change or
    /// need them take turns.
    static TURN: Mutex<()> = Mutex::new(());

    fn turn() -> MutexGuard<'static, ()> {
        TURN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn allowed(port: i32) -> bool {
        is_port_allowed_for_scheme(
            &FeatureList::default(),
            &Histograms::default(),
            port,
            "smtp",
        )
    }

    #[test]
    fn set_explicitly_allowed_ports_test() {
        let _turn = turn();
        let valid: [&[u16]; 5] = [&[], &[1], &[1, 2], &[1, 2, 3], &[10, 11, 12, 13]];
        for (count, ports) in valid.iter().enumerate() {
            set_explicitly_allowed_ports(ports);
            assert_eq!(get_count_of_explicitly_allowed_ports(), count);
        }
        set_explicitly_allowed_ports(&[]);
        assert_eq!(get_count_of_explicitly_allowed_ports(), 0);
    }

    #[test]
    fn scoped_port_exception() {
        let _turn = turn();
        let check = |is_allowed, count| {
            assert_eq!(allowed(25), is_allowed);
            assert_eq!(get_count_of_explicitly_allowed_ports(), count);
        };
        set_explicitly_allowed_ports(&[]);
        check(false, 0);
        {
            let _exception1 = ScopedPortException::new(25);
            check(true, 1);
            {
                let _exception2 = ScopedPortException::new(25);
                check(true, 2);
            }
            check(true, 1);
        }
        check(false, 0);
        // Setting the ports clears the exception.
        {
            let _exception = ScopedPortException::new(25);
            check(true, 1);
            set_explicitly_allowed_ports(&[]);
            check(false, 0);
        }
        check(false, 0);
        // The same port stays if it was set after the exception.
        {
            let _exception = ScopedPortException::new(25);
            set_explicitly_allowed_ports(&[25, 8080]);
            check(true, 2);
        }
        check(true, 2);
        // An exception that is made later removes only its own entry.
        {
            let _exception = ScopedPortException::new(25);
            check(true, 3);
        }
        check(true, 2);
        set_explicitly_allowed_ports(&[]);
        check(false, 0);
    }

    #[test]
    fn restricted_abuse_ports() {
        let _turn = turn();
        let mut features = FeatureList::default();
        features.set_enabled(&RESTRICT_ABUSE_PORTS, true);
        let ports = "12345,23456,34567";
        features.set_param(&RESTRICT_ABUSE_PORTS, "restrict_ports", ports);
        features.set_param(&RESTRICT_ABUSE_PORTS, "monitor_ports", "45678");
        let histograms = Histograms::default();
        let allowed = |port| is_port_allowed_for_scheme(&features, &histograms, port, "https");
        assert!(allowed(443));
        for port in [12345, 23456, 34567] {
            assert!(!allowed(port));
        }
        assert!(allowed(45678));
        let samples = histograms.samples("Net.RestrictedPorts");
        assert_eq!(samples, [12345, 23456, 34567, 45678]);
    }

    fn localhost_addresses() -> Vec<IPAddress> {
        let mapped = |address| convert_ipv4_to_ipv4_mapped_ipv6(&address).expect("IPv4");
        vec![
            IPAddress::ipv4_localhost(),
            IPAddress::new(&[127, 0, 0, 2]),
            IPAddress::ipv4_all_zeros(),
            IPAddress::ipv6_localhost(),
            IPAddress::ipv6_all_zeros(),
            mapped(IPAddress::ipv4_localhost()),
            mapped(IPAddress::ipv4_all_zeros()),
        ]
    }

    /// `RestrictedAbusePortsLocalhostTest`, and the same without the parameter.
    #[test]
    fn restricted_abuse_ports_localhost() {
        let _turn = turn();
        for has_param in [true, false] {
            let mut features = FeatureList::default();
            features.set_enabled(&RESTRICT_ABUSE_PORTS_ON_LOCALHOST, true);
            if has_param {
                features.set_param(
                    &RESTRICT_ABUSE_PORTS_ON_LOCALHOST,
                    "localhost_restrict_ports",
                    "12345,23456,34567",
                );
            }
            reload_localhost_restricted_ports_for_testing();
            let histograms = Histograms::default();
            let allowed = |address: &IPAddress, port| {
                let endpoint = IPEndPoint::new(*address, port, None);
                is_port_allowed_for_ip_endpoint(&features, &histograms, &endpoint)
            };
            let public = IPAddress::new(&[8, 8, 8, 8]);
            assert!(allowed(&public, 12345));
            let mapped = convert_ipv4_to_ipv4_mapped_ipv6(&public).expect("IPv4");
            assert!(allowed(&mapped, 12345));
            assert!(allowed(&public, 443));
            assert!(allowed(&IPAddress::ipv4_localhost(), 443));
            assert!(allowed(&IPAddress::ipv6_localhost(), 443));
            assert_eq!(histograms.total("Net.RestrictedLocalhostPorts"), 0);
            for port in [12345, 23456, 34567] {
                for address in localhost_addresses() {
                    assert_eq!(allowed(&address, port), !has_param);
                }
                let expected = if has_param { 7 } else { 0 };
                let count = histograms.count("Net.RestrictedLocalhostPorts", port.into());
                assert_eq!(count, expected);
            }
        }
    }

    #[test]
    fn multi_threaded_explicitly_allowed_ports() {
        let _turn = turn();
        let start = std::sync::Barrier::new(8);
        let run = |operation: &dyn Fn(usize)| {
            start.wait();
            (0..1000).for_each(operation);
        };
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    run(&|i| {
                        let ports: &[u16] = if i % 2 == 0 {
                            &[80, 443, 8080, 8443, 9000, 9001]
                        } else {
                            &[21, 22, 25, 110, 143, 993, 995]
                        };
                        set_explicitly_allowed_ports(ports);
                    })
                });
                scope.spawn(|| {
                    run(&|_| {
                        let _exception = ScopedPortException::new(79);
                        allowed(79);
                    })
                });
            }
            for _ in 0..4 {
                scope.spawn(|| {
                    run(&|_| {
                        assert!(allowed(80));
                        allowed(25);
                        assert!(allowed(443));
                        assert!(!allowed(7));
                        let features = FeatureList::default();
                        let endpoint = IPEndPoint::new(IPAddress::ipv4_localhost(), 80, None);
                        assert!(is_port_allowed_for_ip_endpoint(
                            &features,
                            &Histograms::default(),
                            &endpoint
                        ));
                        get_count_of_explicitly_allowed_ports();
                    })
                });
            }
        });
        set_explicitly_allowed_ports(&[]);
        assert_eq!(get_count_of_explicitly_allowed_ports(), 0);
    }

    // Tests that are not in the C++.

    #[test]
    fn valid_and_well_known_ports() {
        let cases = [(-1, false, false), (0, true, true), (1023, true, true)];
        let more = [
            (1024, true, false),
            (65535, true, false),
            (65536, false, false),
        ];
        for (port, valid, well_known) in cases.into_iter().chain(more) {
            assert_eq!(is_port_valid(port), valid);
            assert_eq!(is_well_known_port(port), well_known);
        }
    }

    #[test]
    fn proxy_ports() {
        let _turn = turn();
        let chain = ProxyChain::from_scheme_and_host(
            Scheme::Http,
            net_base_s2::host_port_pair::HostPortPair::new("foo", 25),
        );
        for enabled in [true, false] {
            let mut features = FeatureList::default();
            features.set_enabled(&RESTRICT_PROXY_PORTS, enabled);
            let histograms = Histograms::default();
            assert_eq!(is_proxy_port_allowed(&features, &histograms, 25), !enabled);
            assert_eq!(
                is_proxy_chain_port_allowed(&features, &histograms, &chain),
                !enabled
            );
            let direct = ProxyChain::direct();
            assert!(is_proxy_chain_port_allowed(&features, &histograms, &direct));
        }
    }

    #[test]
    fn allowable_port() {
        assert!(!is_allowable_port(25));
        {
            let _scoped = ScopedAllowablePortForTesting::new(25);
            assert!(is_allowable_port(25));
        }
        assert!(!is_allowable_port(25));
    }
}
