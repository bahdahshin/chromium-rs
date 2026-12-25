//! Port of `net/base/port_util_unittest.cc`, for `net_http_s8::port_util`.
//!
//! The allowed ports belong to the whole process, so every test takes the
//! same lock, and the tests that change the ports do not run at the same time.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use net_base_s1::ip_address::{convert_ipv4_to_ipv4_mapped_ipv6, IPAddress};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::features::{RESTRICT_ABUSE_PORTS, RESTRICT_ABUSE_PORTS_ON_LOCALHOST};
use net_http_s8::port_util::{
    get_count_of_explicitly_allowed_ports, is_port_allowed_for_ip_endpoint,
    is_port_allowed_for_scheme, reload_localhost_restricted_ports_for_testing,
    set_explicitly_allowed_ports, ScopedPortException,
};

/// The lock that serializes the tests, since the allowed ports are global.
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `IsPortAllowedForScheme` with no features enabled.
fn allowed(port: i32, scheme: &str) -> bool {
    is_port_allowed_for_scheme(
        &FeatureList::default(),
        &Histograms::default(),
        port,
        scheme,
    )
}

/// `IsPortAllowedForIpEndpoint` with no features enabled.
fn allowed_endpoint(endpoint: &IPEndPoint) -> bool {
    is_port_allowed_for_ip_endpoint(&FeatureList::default(), &Histograms::default(), endpoint)
}

/// The IPv4-mapped form of an IPv4 address.
fn mapped(address: &IPAddress) -> IPAddress {
    convert_ipv4_to_ipv4_mapped_ipv6(address).expect("IPv4 address")
}

#[test]
fn set_explicitly_allowed_ports_test() {
    let _guard = lock();
    let valid: [&[u16]; 5] = [&[], &[1], &[1, 2], &[1, 2, 3], &[10, 11, 12, 13]];
    for (i, ports) in valid.iter().enumerate() {
        set_explicitly_allowed_ports(ports);
        assert_eq!(i, get_count_of_explicitly_allowed_ports());
    }
    set_explicitly_allowed_ports(&[]);
    assert_eq!(0, get_count_of_explicitly_allowed_ports());
}

#[test]
fn scoped_port_exception_test() {
    let _guard = lock();
    set_explicitly_allowed_ports(&[]);
    assert!(!allowed(25, "smtp"));
    {
        let _exception1 = ScopedPortException::new(25);
        assert!(allowed(25, "smtp"));
        assert_eq!(1, get_count_of_explicitly_allowed_ports());
        {
            let _exception2 = ScopedPortException::new(25);
            assert!(allowed(25, "smtp"));
            assert_eq!(2, get_count_of_explicitly_allowed_ports());
        }
        assert!(allowed(25, "smtp"));
        assert_eq!(1, get_count_of_explicitly_allowed_ports());
    }
    assert!(!allowed(25, "smtp"));
    assert_eq!(0, get_count_of_explicitly_allowed_ports());

    // Resetting explicitly allowed ports while a ScopedPortException is active
    // should clear the exception without crashing on destruction.
    {
        let _exception = ScopedPortException::new(25);
        assert!(allowed(25, "smtp"));
        set_explicitly_allowed_ports(&[]);
        assert!(!allowed(25, "smtp"));
    }
    assert_eq!(0, get_count_of_explicitly_allowed_ports());

    // Resetting explicitly allowed ports with the same port while a
    // ScopedPortException is active should not drop that port when the
    // exception goes out of scope.
    {
        let _exception = ScopedPortException::new(25);
        assert!(allowed(25, "smtp"));
        set_explicitly_allowed_ports(&[25, 8080]);
        assert!(allowed(25, "smtp"));
    }
    assert!(allowed(25, "smtp"));
    assert_eq!(2, get_count_of_explicitly_allowed_ports());

    // A ScopedPortException created after set_explicitly_allowed_ports() should
    // still only remove its own entry on destruction.
    {
        let _exception = ScopedPortException::new(25);
        assert_eq!(3, get_count_of_explicitly_allowed_ports());
    }
    assert!(allowed(25, "smtp"));
    assert_eq!(2, get_count_of_explicitly_allowed_ports());

    set_explicitly_allowed_ports(&[]);
    assert!(!allowed(25, "smtp"));
    assert_eq!(0, get_count_of_explicitly_allowed_ports());
}

#[test]
fn restricted_abuse_ports_test() {
    let _guard = lock();
    let mut features = FeatureList::default();
    features.set_enabled(&RESTRICT_ABUSE_PORTS, true);
    features.set_param(&RESTRICT_ABUSE_PORTS, "restrict_ports", "12345,23456,34567");
    features.set_param(&RESTRICT_ABUSE_PORTS, "monitor_ports", "45678");
    let histograms = Histograms::default();

    let check = |port| is_port_allowed_for_scheme(&features, &histograms, port, "https");
    assert!(check(443));
    for port in [12345, 23456, 34567] {
        assert!(!check(port));
    }
    assert!(check(45678));

    assert_eq!(4, histograms.total("Net.RestrictedPorts"));
    assert_eq!(1, histograms.count("Net.RestrictedPorts", 12345));
    assert_eq!(1, histograms.count("Net.RestrictedPorts", 23456));
    assert_eq!(1, histograms.count("Net.RestrictedPorts", 34567));
    assert_eq!(1, histograms.count("Net.RestrictedPorts", 45678));
}

#[test]
fn restricted_abuse_ports_localhost_test() {
    let _guard = lock();
    let mut features = FeatureList::default();
    features.set_enabled(&RESTRICT_ABUSE_PORTS_ON_LOCALHOST, true);
    features.set_param(
        &RESTRICT_ABUSE_PORTS_ON_LOCALHOST,
        "localhost_restrict_ports",
        "12345,23456,34567",
    );
    reload_localhost_restricted_ports_for_testing();
    let histograms = Histograms::default();
    let check =
        |endpoint: &IPEndPoint| is_port_allowed_for_ip_endpoint(&features, &histograms, endpoint);

    let public_address = IPAddress::from_ipv4(8, 8, 8, 8);
    assert!(check(&IPEndPoint::new(public_address, 12345, None)));
    assert!(check(&IPEndPoint::new(
        mapped(&public_address),
        12345,
        None
    )));
    assert!(check(&IPEndPoint::new(public_address, 443, None)));
    assert!(check(&IPEndPoint::new(
        IPAddress::ipv4_localhost(),
        443,
        None
    )));
    assert!(check(&IPEndPoint::new(
        IPAddress::ipv6_localhost(),
        443,
        None
    )));
    assert_eq!(0, histograms.total("Net.RestrictedLocalhostPorts"));

    let localhost_addresses = [
        IPAddress::ipv4_localhost(),
        IPAddress::from_ipv4(127, 0, 0, 2),
        IPAddress::ipv4_all_zeros(),
        IPAddress::ipv6_localhost(),
        IPAddress::ipv6_all_zeros(),
        mapped(&IPAddress::ipv4_localhost()),
        mapped(&IPAddress::ipv4_all_zeros()),
    ];
    let mut expected_count = 0;
    for port in [12345, 23456, 34567] {
        for address in &localhost_addresses {
            assert!(!check(&IPEndPoint::new(*address, port, None)));
            expected_count += 1;
        }
    }
    assert_eq!(
        expected_count,
        histograms.total("Net.RestrictedLocalhostPorts")
    );
    for port in [12345, 23456, 34567] {
        assert_eq!(
            localhost_addresses.len(),
            histograms.count("Net.RestrictedLocalhostPorts", port.into())
        );
    }
}

#[test]
fn restricted_abuse_ports_localhost_test_no_param_set() {
    let _guard = lock();
    let mut features = FeatureList::default();
    features.set_enabled(&RESTRICT_ABUSE_PORTS_ON_LOCALHOST, true);
    reload_localhost_restricted_ports_for_testing();
    let histograms = Histograms::default();
    let check =
        |endpoint: &IPEndPoint| is_port_allowed_for_ip_endpoint(&features, &histograms, endpoint);

    let public_address = IPAddress::from_ipv4(8, 8, 8, 8);
    assert!(check(&IPEndPoint::new(public_address, 12345, None)));
    assert!(check(&IPEndPoint::new(
        mapped(&public_address),
        12345,
        None
    )));
    assert!(check(&IPEndPoint::new(public_address, 443, None)));
    assert!(check(&IPEndPoint::new(
        IPAddress::ipv4_localhost(),
        443,
        None
    )));
    assert!(check(&IPEndPoint::new(
        IPAddress::ipv6_localhost(),
        443,
        None
    )));
    assert_eq!(0, histograms.total("Net.RestrictedLocalhostPorts"));

    let localhost_addresses = [
        IPAddress::ipv4_localhost(),
        IPAddress::from_ipv4(127, 0, 0, 2),
        IPAddress::ipv4_all_zeros(),
        IPAddress::ipv6_localhost(),
        IPAddress::ipv6_all_zeros(),
        mapped(&IPAddress::ipv4_localhost()),
        mapped(&IPAddress::ipv4_all_zeros()),
    ];
    for port in [12345, 23456, 34567] {
        for address in &localhost_addresses {
            assert!(check(&IPEndPoint::new(*address, port, None)));
        }
    }
    assert_eq!(0, histograms.total("Net.RestrictedLocalhostPorts"));
}

#[test]
fn multi_threaded_explicitly_allowed_ports() {
    let _guard = lock();
    const ITERATIONS: usize = 1000;

    // Every thread waits for the others, so that they all start together.
    let start = std::sync::Barrier::new(2 + 4 + 2);
    thread::scope(|scope| {
        for _ in 0..2 {
            // Writers.
            scope.spawn(|| {
                start.wait();
                for i in 0..ITERATIONS {
                    if i % 2 == 0 {
                        set_explicitly_allowed_ports(&[80, 443, 8080, 8443, 9000, 9001]);
                    } else {
                        set_explicitly_allowed_ports(&[21, 22, 25, 110, 143, 993, 995]);
                    }
                }
            });
        }
        for _ in 0..4 {
            // Readers.
            scope.spawn(|| {
                start.wait();
                for _ in 0..ITERATIONS {
                    assert!(allowed(80, "http"));
                    allowed(25, "smtp");
                    assert!(allowed(443, "https"));
                    assert!(!allowed(7, "http"));
                    assert!(allowed_endpoint(&IPEndPoint::new(
                        IPAddress::ipv4_localhost(),
                        80,
                        None
                    )));
                    allowed_endpoint(&IPEndPoint::new(IPAddress::ipv4_localhost(), 25, None));
                    get_count_of_explicitly_allowed_ports();
                }
            });
        }
        for _ in 0..2 {
            // Scoped exceptions. Their result is not checked, since concurrent
            // `set_explicitly_allowed_ports()` calls can reset active exceptions.
            scope.spawn(|| {
                start.wait();
                for _ in 0..ITERATIONS {
                    // Port 79 is restricted by default and is not in the sample
                    // lists of the writers.
                    let _exception = ScopedPortException::new(79);
                    allowed(79, "http");
                }
            });
        }
    });

    // Restore clean state.
    set_explicitly_allowed_ports(&[]);
    assert_eq!(0, get_count_of_explicitly_allowed_ports());
}
