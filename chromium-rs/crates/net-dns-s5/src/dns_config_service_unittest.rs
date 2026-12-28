// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_config_service_unittest.cc`.
//!
//! The C++ `TestWithTaskEnvironment` with `MOCK_TIME` is a leaked [`TaskQueue`]
//! here, which runs everything on the test thread. The ThreadPool flushes are
//! `run_until_idle`, because the HOSTS reads of this port run on the queue.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_dns_s2::dns_config::DnsConfig;
use net_dns_s2::dns_hosts::{parse_hosts, DnsHosts, DnsHostsKey, DnsHostsParser};
use third_party_api::icu::Idna;

use crate::dns_config_service::{CallbackType, DnsConfigService, HostsParserFactory};
use crate::test_dns_config_service::{hosts_reading_service, test_service, NoIdna};

/// The queue of one test. It is leaked, because the services keep it as
/// `'static`.
fn new_queue() -> &'static TaskQueue {
    Box::leak(Box::new(TaskQueue::default()))
}

/// `MakeConfig(seed)`: a config with one nameserver.
fn make_config(seed: u32) -> DnsConfig {
    let mut config = DnsConfig::default();
    let port = (seed & 0xFFFF) as u16;
    config.nameservers.push(IPEndPoint::new(
        IPAddress::from_ipv4(1, 2, 3, 4),
        port,
        None,
    ));
    assert!(!config.nameservers.is_empty());
    config
}

/// `MakeHosts(seed)`: HOSTS with `seed` extra characters in the name.
fn make_hosts(seed: usize) -> DnsHosts {
    let mut hosts = DnsHosts::new();
    let mut content = String::from("127.0.0.1 localhost");
    content.push_str(&"1".repeat(seed));
    parse_hosts(&NoIdna, content.as_bytes(), &mut hosts);
    assert!(!hosts.is_empty());
    hosts
}

/// `CreateHostsEntry(name, family, address)`.
fn create_hosts_entry(
    name: &str,
    family: AddressFamily,
    address: IPAddress,
) -> (DnsHostsKey, IPAddress) {
    ((name.to_string(), family), address)
}

/// The script of a [`MockHostsParser`]: each read gets the next result, or every
/// read gets the same one.
enum Script {
    /// `WillRepeatedly(SetArgPointee<0>(hosts), Return(success))`.
    Repeatedly(DnsHosts, bool),
    /// `WillOnce(...).WillOnce(...)`. A read past the end fails the test.
    Once(VecDeque<(DnsHosts, bool)>),
}

/// `MockHostsParserFactory`'s parser. Every parser it makes shares one script.
struct MockHostsParser {
    script: Rc<RefCell<Script>>,
}

impl DnsHostsParser for MockHostsParser {
    fn parse_hosts(&self, _idna: &dyn Idna, hosts: &mut DnsHosts) -> bool {
        let mut script = self.script.borrow_mut();
        match &mut *script {
            Script::Repeatedly(result, success) => {
                *hosts = result.clone();
                *success
            }
            Script::Once(results) => {
                let Some((result, success)) = results.pop_front() else {
                    panic!("ParseHosts was called more often than expected");
                };
                *hosts = result;
                success
            }
        }
    }
}

/// `MockHostsParserFactory::GetFactory()`.
fn mock_hosts_parser_factory(script: Script) -> (HostsParserFactory, Rc<RefCell<Script>>) {
    let script = Rc::new(RefCell::new(script));
    let shared = Rc::clone(&script);
    let factory: HostsParserFactory = Rc::new(move || -> Box<dyn DnsHostsParser> {
        Box::new(MockHostsParser {
            script: Rc::clone(&shared),
        })
    });
    (factory, script)
}

/// The fixture of `DnsConfigServiceTest`: the last config that the callback
/// received, and the notification flags of `RunLoop` quits.
struct Fixture {
    queue: &'static TaskQueue,
    last_config: Rc<RefCell<DnsConfig>>,
    /// `quit_on_config_` is set: the next notification quits the run loop.
    armed: Rc<Cell<bool>>,
    /// The run loop was quit by a notification since it was armed.
    quit_called: Rc<Cell<bool>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: new_queue(),
            last_config: Rc::new(RefCell::new(DnsConfig::default())),
            armed: Rc::new(Cell::new(false)),
            quit_called: Rc::new(Cell::new(false)),
        }
    }

    /// `OnConfigChanged(config)`: the callback of the tests.
    fn callback(&self) -> CallbackType {
        let last_config = Rc::clone(&self.last_config);
        let armed = Rc::clone(&self.armed);
        let quit_called = Rc::clone(&self.quit_called);
        Rc::new(move |config: &DnsConfig| {
            *last_config.borrow_mut() = config.clone();
            if armed.get() {
                armed.set(false);
                quit_called.set(true);
            }
        })
    }

    /// `RunLoop run_loop; quit_on_config_ = run_loop.QuitClosure();`.
    fn arm(&self) {
        self.armed.set(true);
        self.quit_called.set(false);
    }

    /// `quit_on_config_.Reset()`.
    fn disarm(&self) {
        self.armed.set(false);
    }

    fn last(&self) -> DnsConfig {
        self.last_config.borrow().clone()
    }

    fn set_last(&self, config: DnsConfig) {
        *self.last_config.borrow_mut() = config;
    }

    /// `WaitForConfig()`: runs the queue until a config arrives.
    fn wait_for_config(&self) {
        self.arm();
        self.queue.run_until_idle();
        if !self.quit_called.get() {
            self.queue.run_until_idle();
        }
        assert!(
            self.quit_called.get(),
            "no config notification was received"
        );
        self.disarm();
    }

    /// `WaitForInvalidationTimeout()`: a config notification must come with
    /// the timeout, and it must be the empty one.
    fn wait_for_invalidation_timeout(&self) {
        self.arm();
        self.queue
            .fast_forward_by(DnsConfigService::INVALIDATION_TIMEOUT);
        assert!(
            self.quit_called.get(),
            "no config notification was received"
        );
        assert!(self.last().equals(&DnsConfig::default()));
        self.disarm();
    }

    /// `ValidateNoNotification()`: no config notification may come.
    fn validate_no_notification(&self) {
        self.arm();
        self.queue.run_until_idle();
        if !self.quit_called.get() {
            self.queue.run_until_idle();
        }
        self.queue
            .fast_forward_by(DnsConfigService::INVALIDATION_TIMEOUT);
        assert!(!self.quit_called.get(), "unexpected config notification");
        self.disarm();
    }

    /// `SetUpService(service)`: starts the watch, and runs through the first
    /// notifications.
    fn set_up_service(&self, service: &DnsConfigService) {
        service.watch_config(self.callback());
        // Run through any initial config notifications triggered by starting
        // the watch.
        self.arm();
        self.queue.run_until_idle();
        self.queue.run_until_idle();
        self.queue
            .fast_forward_by(DnsConfigService::INVALIDATION_TIMEOUT);
        self.disarm();
    }

    /// `TearDown()`: no more config notifications after the test.
    fn tear_down(&self) {
        self.validate_no_notification();
    }
}

#[test]
fn first_config() {
    let f = Fixture::new();
    let (service, _platform) = test_service(f.queue);
    f.set_up_service(&service);
    assert!(f.last().equals(&DnsConfig::default()));

    let config = make_config(1);
    service.on_config_read(config.clone());
    // No hosts yet, so no config.
    assert!(f.last().equals(&DnsConfig::default()));
    service.on_hosts_read(config.hosts.clone());
    assert!(f.last().equals(&config));
    f.tear_down();
}

#[test]
fn timeout() {
    let f = Fixture::new();
    let (service, _platform) = test_service(f.queue);
    f.set_up_service(&service);

    let mut config = make_config(1);
    config.hosts = make_hosts(1);
    assert!(!config.nameservers.is_empty());
    service.on_config_read(config.clone());
    service.on_hosts_read(config.hosts.clone());
    assert!(!f.last().equals(&DnsConfig::default()));
    assert!(f.last().equals(&config));

    service.invalidate_config();
    f.wait_for_invalidation_timeout();
    assert!(!f.last().equals(&config));
    assert!(f.last().equals(&DnsConfig::default()));

    service.on_config_read(config.clone());
    assert!(!f.last().equals(&DnsConfig::default()));
    assert!(f.last().equals(&config));

    service.invalidate_hosts();
    f.wait_for_invalidation_timeout();
    assert!(!f.last().equals(&config));
    assert!(f.last().equals(&DnsConfig::default()));

    let bad_config = make_config(0xBAD);
    f.set_last(bad_config.clone());
    service.invalidate_config();
    f.validate_no_notification();
    assert!(f.last().equals(&bad_config), "Unexpected change");

    f.set_last(DnsConfig::default());
    service.on_config_read(config.clone());
    service.on_hosts_read(config.hosts.clone());
    assert!(!f.last().equals(&DnsConfig::default()));
    assert!(f.last().equals(&config));
    f.tear_down();
}

#[test]
fn same_config() {
    let f = Fixture::new();
    let (service, _platform) = test_service(f.queue);
    f.set_up_service(&service);

    let mut config = make_config(1);
    config.hosts = make_hosts(1);
    service.on_config_read(config.clone());
    service.on_hosts_read(config.hosts.clone());
    assert!(!f.last().equals(&DnsConfig::default()));
    assert!(f.last().equals(&config));

    f.set_last(DnsConfig::default());
    service.on_config_read(config.clone());
    assert!(f.last().equals(&DnsConfig::default()), "Unexpected change");
    service.on_hosts_read(config.hosts.clone());
    assert!(f.last().equals(&DnsConfig::default()), "Unexpected change");
    f.tear_down();
}

#[test]
fn different_config() {
    let f = Fixture::new();
    let (service, _platform) = test_service(f.queue);
    f.set_up_service(&service);

    let mut config1 = make_config(1);
    let mut config2 = make_config(2);
    let mut config3 = make_config(1);
    config1.hosts = make_hosts(1);
    config2.hosts = make_hosts(1);
    config3.hosts = make_hosts(2);
    assert!(config1.equals_ignore_hosts(&config3));
    assert!(!config1.equals(&config2));
    assert!(!config1.equals(&config3));
    assert!(!config2.equals(&config3));

    service.on_config_read(config1.clone());
    service.on_hosts_read(config1.hosts.clone());
    assert!(!f.last().equals(&DnsConfig::default()));
    assert!(f.last().equals(&config1));

    // It doesn't matter for this tests, but increases coverage.
    service.invalidate_config();
    service.invalidate_hosts();
    service.on_config_read(config2.clone());
    assert!(f.last().equals(&config1), "Unexpected change");
    service.on_hosts_read(config2.hosts.clone()); // Not an actual change.
    assert!(!f.last().equals(&config1));
    assert!(f.last().equals(&config2));

    service.on_config_read(config3.clone());
    assert!(f.last().equals_ignore_hosts(&config3));
    service.on_hosts_read(config3.hosts.clone());
    assert!(!f.last().equals(&config2));
    assert!(f.last().equals(&config3));
    f.tear_down();
}

#[test]
fn watch_failure() {
    let f = Fixture::new();
    let (service, _platform) = test_service(f.queue);
    f.set_up_service(&service);

    let mut config1 = make_config(1);
    let mut config2 = make_config(2);
    config1.hosts = make_hosts(1);
    config2.hosts = make_hosts(2);
    service.on_config_read(config1.clone());
    service.on_hosts_read(config1.hosts.clone());
    assert!(!f.last().equals(&DnsConfig::default()));
    assert!(f.last().equals(&config1));

    // Simulate watch failure.
    service.set_watch_failed_for_testing(true);
    service.invalidate_config();
    f.wait_for_invalidation_timeout();
    assert!(!f.last().equals(&config1));
    assert!(f.last().equals(&DnsConfig::default()));

    let bad_config = make_config(0xBAD);
    f.set_last(bad_config.clone());
    // Actual change in config, so expect an update, but it should be empty.
    service.on_config_read(config1.clone());
    assert!(!f.last().equals(&bad_config));
    assert!(f.last().equals(&DnsConfig::default()));

    f.set_last(bad_config.clone());
    // Actual change in config, so expect an update, but it should be empty.
    service.invalidate_config();
    service.on_config_read(config2.clone());
    assert!(!f.last().equals(&bad_config));
    assert!(f.last().equals(&DnsConfig::default()));

    f.set_last(bad_config.clone());
    // No change, so no update.
    service.invalidate_config();
    service.on_config_read(config2.clone());
    assert!(f.last().equals(&bad_config));
    f.tear_down();
}

#[test]
fn hosts_read_failure() {
    let f = Fixture::new();
    let (factory, _script) = mock_hosts_parser_factory(Script::Repeatedly(DnsHosts::new(), false));
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    service.on_config_read(make_config(1));
    // No successfully read hosts, so no config result.
    assert_eq!(f.last(), DnsConfig::default());
    // No change from retriggering read.
    platform.trigger_hosts_change_notification(true);
    f.validate_no_notification();
    assert_eq!(f.last(), DnsConfig::default());
    f.tear_down();
}

#[test]
fn read_empty_hosts() {
    let f = Fixture::new();
    let (factory, _script) = mock_hosts_parser_factory(Script::Repeatedly(DnsHosts::new(), true));
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    // Expect immediate result on reading config because HOSTS should already
    // have been read on initting watch in `set_up_service()`.
    let config = make_config(1);
    service.on_config_read(config.clone());
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, DnsHosts::new());

    // No change from retriggering read.
    platform.trigger_hosts_change_notification(true);
    f.validate_no_notification();
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, DnsHosts::new());
    f.tear_down();
}

#[test]
fn read_single_hosts() {
    let hosts: DnsHosts = [create_hosts_entry(
        "name",
        AddressFamily::Ipv4,
        IPAddress::from_ipv4(1, 2, 3, 4),
    )]
    .into_iter()
    .collect();
    let (factory, _script) = mock_hosts_parser_factory(Script::Repeatedly(hosts.clone(), true));
    let f = Fixture::new();
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    // Expect immediate result on reading config because HOSTS should already
    // have been read on initting watch in `set_up_service()`.
    let config = make_config(1);
    service.on_config_read(config.clone());
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);

    // No change from retriggering read.
    platform.trigger_hosts_change_notification(true);
    f.validate_no_notification();
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);
    f.tear_down();
}

#[test]
fn read_multiple_hosts() {
    let hosts: DnsHosts = [
        create_hosts_entry(
            "name1",
            AddressFamily::Ipv4,
            IPAddress::from_ipv4(1, 2, 3, 4),
        ),
        create_hosts_entry(
            "name2",
            AddressFamily::Ipv4,
            IPAddress::from_ipv4(1, 2, 3, 5),
        ),
        create_hosts_entry(
            "name1",
            AddressFamily::Ipv6,
            IPAddress::from_ipv6([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15]),
        ),
    ]
    .into_iter()
    .collect();
    let (factory, _script) = mock_hosts_parser_factory(Script::Repeatedly(hosts.clone(), true));
    let f = Fixture::new();
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    // Expect immediate result on reading config because HOSTS should already
    // have been read on initting watch in `set_up_service()`.
    let config = make_config(1);
    service.on_config_read(config.clone());
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);

    // No change from retriggering read.
    platform.trigger_hosts_change_notification(true);
    f.validate_no_notification();
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);
    f.tear_down();
}

#[test]
fn hosts_read_subsequent_failure() {
    let hosts: DnsHosts = [create_hosts_entry(
        "name",
        AddressFamily::Ipv4,
        IPAddress::from_ipv4(1, 2, 3, 4),
    )]
    .into_iter()
    .collect();
    let (factory, _script) = mock_hosts_parser_factory(Script::Once(VecDeque::from(vec![
        (hosts.clone(), true),
        (DnsHosts::new(), false),
    ])));
    let f = Fixture::new();
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    // Expect immediate result on reading config because HOSTS should already
    // have been read on initting watch in `set_up_service()`.
    let config = make_config(1);
    service.on_config_read(config.clone());
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);

    // Config cleared after subsequent read.
    platform.trigger_hosts_change_notification(true);
    f.wait_for_invalidation_timeout();
    assert_eq!(f.last(), DnsConfig::default());
    f.tear_down();
}

#[test]
fn hosts_read_subsequent_success() {
    let hosts: DnsHosts = [create_hosts_entry(
        "name",
        AddressFamily::Ipv4,
        IPAddress::from_ipv4(1, 2, 3, 4),
    )]
    .into_iter()
    .collect();
    let (factory, _script) = mock_hosts_parser_factory(Script::Once(VecDeque::from(vec![
        (DnsHosts::new(), false),
        (hosts.clone(), true),
    ])));
    let f = Fixture::new();
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    let config = make_config(1);
    service.on_config_read(config.clone());
    // No successfully read hosts, so no config result.
    assert_eq!(f.last(), DnsConfig::default());

    // Expect success after subsequent read.
    platform.trigger_hosts_change_notification(true);
    f.wait_for_config();
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);
    f.tear_down();
}

#[test]
fn config_read_during_hosts_re_read() {
    let hosts: DnsHosts = [create_hosts_entry(
        "name",
        AddressFamily::Ipv4,
        IPAddress::from_ipv4(1, 2, 3, 4),
    )]
    .into_iter()
    .collect();
    let (factory, _script) = mock_hosts_parser_factory(Script::Repeatedly(hosts.clone(), true));
    let f = Fixture::new();
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    // Expect immediate result on reading config because HOSTS should already
    // have been read on initting watch in `set_up_service()`.
    let config1 = make_config(1);
    service.on_config_read(config1.clone());
    assert!(f.last().equals_ignore_hosts(&config1));
    assert_eq!(f.last().hosts, hosts);

    // Trigger HOSTS read, and expect no new-config notification yet.
    platform.trigger_hosts_change_notification(true);
    assert!(f.last().equals_ignore_hosts(&config1));
    assert_eq!(f.last().hosts, hosts);

    // Simulate completion of a Config read. Expect no new-config notification
    // while HOSTS read still in progress.
    let config2 = make_config(2);
    service.on_config_read(config2.clone());
    assert!(f.last().equals_ignore_hosts(&config1));
    assert_eq!(f.last().hosts, hosts);

    // Expect new config on completion of HOSTS read.
    f.wait_for_config();
    assert!(f.last().equals_ignore_hosts(&config2));
    assert_eq!(f.last().hosts, hosts);
    f.tear_down();
}

#[test]
fn hosts_watcher_failure() {
    let hosts: DnsHosts = [create_hosts_entry(
        "name",
        AddressFamily::Ipv4,
        IPAddress::from_ipv4(1, 2, 3, 4),
    )]
    .into_iter()
    .collect();
    let (factory, _script) =
        mock_hosts_parser_factory(Script::Once(VecDeque::from(vec![(hosts.clone(), true)])));
    let f = Fixture::new();
    let (service, platform) = hosts_reading_service(f.queue, factory);
    f.set_up_service(&service);

    // Expect immediate result on reading config because HOSTS should already
    // have been read on initting watch in `set_up_service()`.
    let config = make_config(1);
    service.on_config_read(config.clone());
    assert!(f.last().equals_ignore_hosts(&config));
    assert_eq!(f.last().hosts, hosts);

    // Simulate watcher failure.
    platform.trigger_hosts_change_notification(false);
    f.wait_for_invalidation_timeout();
    assert_eq!(f.last(), DnsConfig::default());
    f.tear_down();
}
