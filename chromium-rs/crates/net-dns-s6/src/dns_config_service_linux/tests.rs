// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `dns_config_service_linux.rs`. They port
//! `net/dns/dns_config_service_linux_unittest.cc`.
//!
//! The C++ tests read through a thread pool and wait on a `RunLoop`. Here the
//! queue runs the same work on one thread, so a test runs the queue until it
//! is idle. The C++ `BlockingHelper` blocks a thread pool thread. Here a hook
//! runs inside the blocked read, and does what the test does while the read is
//! blocked.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_dns_14::nsswitch_reader::{Action, Service, ServiceAction, ServiceSpecification, Status};
use net_dns_s2::dns_config::DnsConfig;
use net_dns_s5::dns_config_service::DnsConfigService;
use third_party_api::icu::Idna;

use super::{
    DnsConfigServiceLinux, FilePathWatcher, FilePathWatcherFactory, LinuxResolvReader,
    NsswitchHostsReader, OnChange, ResState, RES_DEFNAMES, RES_DNSRCH, RES_INIT, RES_RECURSE,
    RES_ROTATE, RES_USE_DNSSEC,
};

/// `NS_DEFAULTPORT`, from glibc's `<resolv.h>`.
const NS_DEFAULTPORT: u16 = 53;

/// `MAXNS`, from glibc's `<bits/types/res_state.h>`.
const MAXNS: usize = 3;

/// `AF_INET` and `AF_INET6` on Linux.
const AF_INET: u16 = 2;
const AF_INET6: u16 = 10;

/// The IPv4 nameservers, as the C++ test lists them. Only the first `MAXNS` are
/// used.
const NAMESERVERS_IPV4: [&str; 4] = ["8.8.8.8", "192.168.1.1", "63.1.2.4", "1.0.0.1"];

/// The IPv6 nameservers. `None` is a slot without one.
const NAMESERVERS_IPV6: [Option<&str>; 4] = [
    None,
    Some("2001:db8::42"),
    None,
    Some("::FFFF:129.144.52.38"),
];

/// A `struct sockaddr_in` with `addr` and `port`, as the bytes of a
/// `__res_state` entry. The family is in native byte order, and the port in
/// network byte order.
fn sockaddr_in(addr: [u8; 4], port: u16) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(16);
    bytes.extend_from_slice(&AF_INET.to_ne_bytes());
    bytes.extend_from_slice(&port.to_be_bytes());
    bytes.extend_from_slice(&addr);
    bytes.extend_from_slice(&[0; 8]);
    bytes
}

/// A `struct sockaddr_in6` with `addr` and `port`.
fn sockaddr_in6(addr: [u8; 16], port: u16) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(28);
    bytes.extend_from_slice(&AF_INET6.to_ne_bytes());
    bytes.extend_from_slice(&port.to_be_bytes());
    bytes.extend_from_slice(&[0; 4]); // sin6_flowinfo
    bytes.extend_from_slice(&addr);
    bytes.extend_from_slice(&[0; 4]); // sin6_scope_id
    bytes
}

fn ipv4_bytes(literal: &str) -> [u8; 4] {
    literal.parse::<Ipv4Addr>().expect("IPv4 literal").octets()
}

fn ipv6_bytes(literal: &str) -> [u8; 16] {
    literal.parse::<Ipv6Addr>().expect("IPv6 literal").octets()
}

/// `InitializeResState`: a state with a sane configuration.
fn initialize_res_state() -> ResState {
    let mut res = ResState {
        options: RES_INIT | RES_RECURSE | RES_DEFNAMES | RES_DNSRCH | RES_ROTATE,
        ndots: 2,
        retrans: 4,
        retry: 7,
        ..ResState::default()
    };
    res.dnsrch[0] = Some(b"chromium.org".to_vec());
    res.dnsrch[1] = Some(b"example.com".to_vec());

    for (i, literal) in NAMESERVERS_IPV4.iter().enumerate().take(MAXNS) {
        res.nsaddr_list[i] = Some(sockaddr_in(
            ipv4_bytes(literal),
            NS_DEFAULTPORT + u16::try_from(i).expect("index"),
        ));
        res.nscount += 1;
    }

    // Install IPv6 addresses, replacing the corresponding IPv4 addresses.
    for (i, literal) in NAMESERVERS_IPV6.iter().enumerate().take(MAXNS) {
        let Some(literal) = literal else {
            continue;
        };
        res.nsaddrs[i] = Some(sockaddr_in6(
            ipv6_bytes(literal),
            NS_DEFAULTPORT - u16::try_from(i).expect("index"),
        ));
        res.nsaddr_list[i] = None;
    }
    res
}

/// `InitializeExpectedConfig`.
fn initialize_expected_config(config: &mut DnsConfig) {
    config.ndots = 2;
    config.fallback_period = net_dns_s2::dns_config::DNS_DEFAULT_FALLBACK_PERIOD;
    config.attempts = 7;
    config.rotate = true;
    config.append_to_multi_label_name = true;
    config.search.clear();
    config.search.push("chromium.org".to_owned());
    config.search.push("example.com".to_owned());

    config.nameservers.clear();
    for (i, literal) in NAMESERVERS_IPV4.iter().enumerate().take(MAXNS) {
        let ip = IPAddress::from_ipv4(
            ipv4_bytes(literal)[0],
            ipv4_bytes(literal)[1],
            ipv4_bytes(literal)[2],
            ipv4_bytes(literal)[3],
        );
        config.nameservers.push(IPEndPoint::new(
            ip,
            NS_DEFAULTPORT + u16::try_from(i).expect("index"),
            None,
        ));
    }

    for (i, literal) in NAMESERVERS_IPV6.iter().enumerate().take(MAXNS) {
        let Some(literal) = literal else {
            continue;
        };
        let ip = IPAddress::from_ipv6(ipv6_bytes(literal));
        config.nameservers[i] =
            IPEndPoint::new(ip, NS_DEFAULTPORT - u16::try_from(i).expect("index"), None);
    }
}

/// The state of the fake resolver reader that a test sets and checks.
#[derive(Default)]
struct ResolvShared {
    /// `value_`: the state that the next read returns, taken by the read.
    value: RefCell<Option<ResState>>,
    /// `is_likely_systemd_resolved_`.
    is_likely_systemd_resolved: Cell<bool>,
    /// Steps that run inside the next reads, in order. They take the place of
    /// the C++ `BlockingHelper`.
    hooks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl ResolvShared {
    /// `set_value(value)`.
    fn set_value(&self, value: ResState) {
        assert!(
            self.value.borrow().is_none(),
            "set_value: a value is already set"
        );
        *self.value.borrow_mut() = Some(value);
    }

    /// `closed()`: the state has been taken, or never set.
    fn closed(&self) -> bool {
        self.value.borrow().is_none()
    }
}

/// The fake `ResolvReader`. It hands out the value that the test set.
struct FakeResolvReader(Rc<ResolvShared>);

impl LinuxResolvReader for FakeResolvReader {
    /// `GetResState()`. With no value set, the read fails.
    fn get_res_state(&self) -> Option<ResState> {
        let hook = self.0.hooks.borrow_mut().pop_front();
        if let Some(hook) = hook {
            hook();
        }
        self.0.value.borrow_mut().take()
    }

    fn is_likely_systemd_resolved(&self) -> bool {
        self.0.is_likely_systemd_resolved.get()
    }
}

/// The state of the fake nsswitch reader.
#[derive(Default)]
struct NsswitchShared {
    value: RefCell<Vec<ServiceSpecification>>,
}

/// The fake `NsswitchReader`. It returns the specifications that the test set.
struct FakeNsswitchReader(Rc<NsswitchShared>);

impl NsswitchHostsReader for FakeNsswitchReader {
    fn read_and_parse_hosts(&self) -> Vec<ServiceSpecification> {
        self.0.value.borrow().clone()
    }
}

/// A file watcher that starts, and never reports a change.
struct FakeFilePathWatcher;

impl FilePathWatcher for FakeFilePathWatcher {
    fn watch(&self, _path: &Path, _on_change: OnChange) -> bool {
        true
    }
}

/// The `Idna` of the test. It maps nothing, so the HOSTS parser is not used.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// A service with fake readers, and the test's handles on them.
struct Fixture {
    queue: &'static TaskQueue,
    service: DnsConfigService,
    platform: Rc<DnsConfigServiceLinux>,
    resolv: Rc<ResolvShared>,
    nsswitch: Rc<NsswitchShared>,
}

fn new_queue() -> &'static TaskQueue {
    Box::leak(Box::new(TaskQueue::default()))
}

fn fixture() -> Fixture {
    let queue = new_queue();
    let resolv = Rc::new(ResolvShared::default());
    let nsswitch = Rc::new(NsswitchShared::default());
    let watcher_factory: FilePathWatcherFactory =
        Rc::new(|| Box::new(FakeFilePathWatcher) as Box<dyn FilePathWatcher>);
    let (service, platform) = DnsConfigServiceLinux::create(
        queue,
        Histograms::default(),
        Rc::new(NoIdna),
        Box::new(FakeResolvReader(Rc::clone(&resolv))),
        Box::new(FakeNsswitchReader(Rc::clone(&nsswitch))),
        watcher_factory,
    );
    Fixture {
        queue,
        service,
        platform,
        resolv,
        nsswitch,
    }
}

impl Fixture {
    /// `ReadConfig(callback)`, then the queue runs until it is idle. It returns
    /// the config that the callback got, if any. This is `CallbackHelper`.
    fn read_config(&self) -> Option<DnsConfig> {
        let result: Rc<RefCell<Option<DnsConfig>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        self.service.read_config(Rc::new(move |config: &DnsConfig| {
            *sink.borrow_mut() = Some(config.clone());
        }));
        self.queue.run_until_idle();
        let config = result.borrow_mut().take();
        config
    }

    fn set_nsswitch(&self, value: Vec<ServiceSpecification>) {
        *self.nsswitch.value.borrow_mut() = value;
    }
}

/// `ServiceSpecification(service)`, with no actions.
fn spec(service: Service) -> ServiceSpecification {
    ServiceSpecification::new(service, Vec::new())
}

/// `ServiceSpecification(service, actions)`.
fn spec_with(service: Service, actions: Vec<ServiceAction>) -> ServiceSpecification {
    ServiceSpecification::new(service, actions)
}

fn action(negated: bool, status: Status, action: Action) -> ServiceAction {
    ServiceAction {
        negated,
        status,
        action,
    }
}

/// `kBasicNsswitchConfig`.
fn basic_nsswitch_config() -> Vec<ServiceSpecification> {
    vec![spec(Service::Files), spec(Service::Dns)]
}

/// A state with `dnsrch[0]` set and nameservers `addrs`, as the rejection tests
/// build them.
fn state_with_nameservers(options: u32, addrs: &[Vec<u8>]) -> ResState {
    let mut res = ResState {
        options,
        ..ResState::default()
    };
    res.dnsrch[0] = Some(b"chromium.org".to_vec());
    for (i, addr) in addrs.iter().enumerate() {
        res.nsaddr_list[i] = Some(addr.clone());
    }
    res.nscount = i32::try_from(addrs.len()).expect("count");
    res
}

/// The common options of the rejection tests, without `RES_ROTATE`.
const BASE_OPTIONS: u32 = RES_INIT | RES_RECURSE | RES_DEFNAMES | RES_DNSRCH;

/// Checks a config that is read with the given nsswitch and is handled.
fn assert_accepted(config: Option<DnsConfig>, unhandled: bool) {
    let config = config.expect("config");
    assert!(!config.nameservers.is_empty());
    assert_eq!(unhandled, config.unhandled_options);
}

// Regression test to verify crash does not occur if DnsConfigServiceLinux
// instance is destroyed without calling WatchConfig().
#[test]
fn create_and_destroy() {
    let f = fixture();
    drop(f.service);
    drop(f.platform);
    f.queue.run_until_idle();
}

#[test]
fn convert_res_state_to_dns_config() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(basic_nsswitch_config());

    let config = f.read_config().expect("config");
    assert!(!config.nameservers.is_empty());

    let mut expected = DnsConfig::default();
    assert!(!expected.equals_ignore_hosts(&config));
    initialize_expected_config(&mut expected);
    assert!(expected.equals_ignore_hosts(&config));

    assert!(f.resolv.closed());
}

#[test]
fn reject_empty_nameserver() {
    let f = fixture();
    // The C++ test assigns `s_addr = 0xCAFE1337`, which is stored in the bytes
    // of `sin_addr` in little-endian order on the machines of the test.
    let zero = sockaddr_in([0, 0, 0, 0], NS_DEFAULTPORT);
    let other = sockaddr_in([0x37, 0x13, 0xFE, 0xCA], NS_DEFAULTPORT);
    f.resolv
        .set_value(state_with_nameservers(BASE_OPTIONS, &[zero, other]));
    f.set_nsswitch(basic_nsswitch_config());

    // A nameserver of 0.0.0.0 makes the config invalid.
    assert!(f.read_config().is_none());
    assert!(f.resolv.closed());
}

#[test]
fn accept_non_empty_nameserver() {
    let f = fixture();
    // `s_addr = 0xDEADBEEF` and `s_addr = 0xCAFE1337`, in little-endian bytes as
    // above.
    let first = sockaddr_in([0xEF, 0xBE, 0xAD, 0xDE], NS_DEFAULTPORT);
    let second = sockaddr_in([0x37, 0x13, 0xFE, 0xCA], NS_DEFAULTPORT);
    f.resolv
        .set_value(state_with_nameservers(BASE_OPTIONS, &[first, second]));
    f.set_nsswitch(basic_nsswitch_config());

    assert!(f.read_config().is_some());
    assert!(f.resolv.closed());
}

// Regression test to verify crash does not occur if DnsConfigServiceLinux
// instance is destroyed while SerialWorker jobs have posted to worker pool.
#[test]
fn destroy_while_jobs_working() {
    let f = fixture();
    // Call WatchConfig() which also tests ReadConfig().
    f.service.watch_config(Rc::new(|_: &DnsConfig| {}));
    drop(f.service);
    drop(f.platform);
    f.queue.run_until_idle();
}

// Regression test to verify crash does not occur if DnsConfigServiceLinux
// instance is destroyed on another thread. The C++ test creates the service
// on one thread and destroys it on the thread of a sequence. Here the service
// is created, watched and destroyed on a thread of its own, since the service
// is not `Send`.
#[test]
fn destroy_on_different_thread() {
    std::thread::spawn(|| {
        let f = fixture();
        f.service.watch_config(Rc::new(|_: &DnsConfig| {}));
        drop(f.service);
        drop(f.platform);
        f.queue.run_until_idle();
    })
    .join()
    .expect("the service thread finished");
}

#[test]
fn accepts_basic_nsswitch_config() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(basic_nsswitch_config());

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn ignores_basic_nsswitch_config_if_resolv_config_unhandled() {
    let f = fixture();
    let mut res = initialize_res_state();
    res.options |= RES_USE_DNSSEC; // Expect unhandled.
    f.resolv.set_value(res);
    f.set_nsswitch(basic_nsswitch_config());

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_without_files() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![spec(Service::Dns)]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_with_extra_files() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Files),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn ignores_redundant_actions() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec_with(
            Service::Files,
            vec![
                action(false, Status::Success, Action::Return),
                action(true, Status::Success, Action::Continue),
            ],
        ),
        spec_with(
            Service::Dns,
            vec![
                action(false, Status::Success, Action::Return),
                action(true, Status::Success, Action::Continue),
            ],
        ),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn rejects_inconsistent_actions() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec_with(
            Service::Dns,
            vec![
                action(false, Status::Unavailable, Action::Return),
                action(true, Status::Success, Action::Continue),
            ],
        ),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_with_bad_files_success_action() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec_with(
            Service::Files,
            vec![action(false, Status::Success, Action::Continue)],
        ),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_with_bad_files_not_found_action() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec_with(
            Service::Files,
            vec![action(false, Status::NotFound, Action::Return)],
        ),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_without_dns() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![spec(Service::Files)]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_with_bad_dns_success_action() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec_with(
            Service::Dns,
            vec![action(false, Status::Success, Action::Continue)],
        ),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_with_misordered_services() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![spec(Service::Dns), spec(Service::Files)]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn accepts_incompatible_nsswitch_services_after_dns() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Dns),
        spec(Service::Mdns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn rejects_nsswitch_mdns() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Mdns),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_mdns4() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Mdns4),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_mdns6() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Mdns6),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn accepts_nsswitch_mdns_minimal() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::MdnsMinimal),
        spec(Service::Mdns4Minimal),
        spec(Service::Mdns6Minimal),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

// mdns*_minimal is often paired with [!UNAVAIL=RETURN] or [NOTFOUND=RETURN]
// actions. Ensure that is accepted.
#[test]
fn accepts_nsswitch_mdns_minimal_with_common_actions() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec_with(
            Service::MdnsMinimal,
            vec![action(true, Status::Unavailable, Action::Return)],
        ),
        spec_with(
            Service::Mdns4Minimal,
            vec![action(false, Status::NotFound, Action::Return)],
        ),
        spec_with(
            Service::Mdns6Minimal,
            vec![action(true, Status::Unavailable, Action::Return)],
        ),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn rejects_with_bad_mdns_minimal_unavailable_action() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec_with(
            Service::MdnsMinimal,
            vec![action(false, Status::Unavailable, Action::Return)],
        ),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn accepts_nsswitch_my_hostname() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::MyHostname),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn rejects_with_bad_my_hostname_not_found_action() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec_with(
            Service::MyHostname,
            vec![action(false, Status::NotFound, Action::Return)],
        ),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_resolve() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Resolve),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn accepts_nsswitch_resolve_with_resolv_conf_redirect() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.resolv.is_likely_systemd_resolved.set(true);
    f.set_nsswitch(vec![spec(Service::Files), spec(Service::Resolve)]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn accepts_nsswitch_resolve_with_resolv_conf_redirect_no_files() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.resolv.is_likely_systemd_resolved.set(true);
    f.set_nsswitch(vec![spec(Service::Resolve)]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, false);
}

#[test]
fn rejects_nsswitch_nis() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Nis),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_with_bad_nis_not_found_action() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec_with(
            Service::Nis,
            vec![action(false, Status::NotFound, Action::Return)],
        ),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

#[test]
fn rejects_nsswitch_unknown() {
    let f = fixture();
    f.resolv.set_value(initialize_res_state());
    f.set_nsswitch(vec![
        spec(Service::Files),
        spec(Service::Unknown),
        spec(Service::Dns),
    ]);

    let config = f.read_config();
    assert!(f.resolv.closed());
    assert_accepted(config, true);
}

/// The C++ test blocks the first read in `GetResState`, and sends three config
/// changes while it is blocked. It sets a new state, and unblocks the read. The
/// second read starts at once, and is blocked the same way. The test then sets
/// the last state and unblocks it. The steps run in the hooks of the two reads.
#[test]
fn fresh_reads_after_additional_triggers() {
    let f = fixture();
    let received: Rc<RefCell<Vec<DnsConfig>>> = Rc::new(RefCell::new(Vec::new()));

    // The first read is blocked. While it is blocked, the config changes three
    // times, the state is set, and the read is unblocked.
    {
        let service = f.service.clone();
        let resolv = Rc::clone(&f.resolv);
        let nsswitch = Rc::clone(&f.nsswitch);
        let received = Rc::clone(&received);
        f.resolv.hooks.borrow_mut().push_back(Box::new(move || {
            // ASSERT_FALSE(callback_helper.GetResult()): no config yet.
            assert!(received.borrow().is_empty());
            // Signal config changes (trigger a few times to confirm only one fresh
            // read is performed).
            service.trigger_on_config_changed_for_testing(true);
            service.trigger_on_config_changed_for_testing(true);
            service.trigger_on_config_changed_for_testing(true);
            // Initial results (expect to be replaced with second read).
            resolv.set_value(initialize_res_state());
            *nsswitch.value.borrow_mut() = basic_nsswitch_config();
        }));
    }

    // The second read is blocked as well. Its state is the last one.
    {
        let resolv = Rc::clone(&f.resolv);
        let received = Rc::clone(&received);
        f.resolv.hooks.borrow_mut().push_back(Box::new(move || {
            assert!(received.borrow().is_empty());
            // EXPECT_TRUE(resolv_reader_->closed()): the first state was taken.
            assert!(resolv.closed());
            let mut res = ResState {
                options: RES_INIT | RES_RECURSE | RES_DEFNAMES | RES_DNSRCH,
                nscount: 1,
                ..ResState::default()
            };
            res.nsaddr_list[0] = Some(sockaddr_in([1, 2, 3, 4], 1000));
            resolv.set_value(res);
        }));
    }

    let sink = Rc::clone(&received);
    f.service.read_config(Rc::new(move |config: &DnsConfig| {
        sink.borrow_mut().push(config.clone());
    }));
    f.queue.run_until_idle();

    let configs = received.borrow();
    assert_eq!(1, configs.len());
    let config = &configs[0];
    assert!(!config.nameservers.is_empty());
    let expected = IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 1000, None);
    assert_eq!(vec![expected], config.nameservers);
    assert!(f.resolv.closed());
}
