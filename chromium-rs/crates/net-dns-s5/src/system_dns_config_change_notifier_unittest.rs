// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/system_dns_config_change_notifier_unittest.cc`.
//!
//! The C++ notifier runs on a thread-pool sequence, and the observers on the
//! test thread. Here both sequences are [`TaskQueue`]s that the test thread
//! runs. A wait runs both queues, and moves the mock time forward when the
//! invalidation timer has to fire.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_dns_s2::dns_config::DnsConfig;
use net_dns_s2::dns_hosts::DnsHosts;

use crate::dns_config_service::DnsConfigService;
use crate::system_dns_config_change_notifier::{Observer, SystemDnsConfigChangeNotifier};
use crate::test_dns_config_service::{test_service, TestPlatform};

/// The queue of one test. It is leaked, because the notifier keeps it as
/// `'static`.
fn new_queue() -> &'static TaskQueue {
    Box::leak(Box::new(TaskQueue::default()))
}

fn nameservers() -> Vec<IPEndPoint> {
    vec![IPEndPoint::new(IPAddress::from_ipv4(1, 2, 3, 4), 95, None)]
}

fn nameservers2() -> Vec<IPEndPoint> {
    vec![IPEndPoint::new(IPAddress::from_ipv4(2, 3, 4, 5), 195, None)]
}

fn config() -> DnsConfig {
    DnsConfig::new(nameservers())
}

fn config2() -> DnsConfig {
    DnsConfig::new(nameservers2())
}

/// `TestObserver`: records every notification. Its state is shared, so the
/// test can read it after the observer is added.
#[derive(Default)]
struct TestObserver {
    configs_received: RefCell<Vec<DnsConfig>>,
}

impl Observer for TestObserver {
    fn on_system_dns_config_changed(&self, config: &DnsConfig) {
        self.configs_received.borrow_mut().push(config.clone());
    }
}

/// The fixture of `SystemDnsConfigChangeNotifierTest`.
struct Fixture {
    /// `notifier_task_runner_`: the queue of the notifier and its service.
    notifier_queue: &'static TaskQueue,
    /// The queue of the observers, which is the test thread.
    test_queue: &'static TaskQueue,
    notifier: SystemDnsConfigChangeNotifier,
    /// `test_config_service_`: owned by the notifier.
    test_config_service: DnsConfigService,
    test_platform: Rc<TestPlatform>,
}

impl Fixture {
    /// Sets up a change notifier, owned on its own queue, with a faked
    /// underlying `DnsConfigService`.
    fn new() -> Self {
        let notifier_queue = new_queue();
        let test_queue = new_queue();
        let (service, platform) = test_service(notifier_queue);
        // The first task reads empty HOSTS, as the C++ fixture does.
        let read_hosts = service.clone();
        let _ = notifier_queue.post(move || read_hosts.on_hosts_read(DnsHosts::new()));
        let notifier = SystemDnsConfigChangeNotifier::new(notifier_queue, Some(service.clone()));
        Self {
            notifier_queue,
            test_queue,
            notifier,
            test_config_service: service,
            test_platform: platform,
        }
    }

    /// Posts `TestDnsConfigService::OnConfigRead(config)` to the notifier queue.
    fn post_on_config_read(&self, config: DnsConfig) {
        let service = self.test_config_service.clone();
        let _ = self
            .notifier_queue
            .post(move || service.on_config_read(config));
    }

    /// Posts `TestDnsConfigService::InvalidateConfig()` to the notifier queue.
    fn post_invalidate_config(&self) {
        let service = self.test_config_service.clone();
        let _ = self
            .notifier_queue
            .post(move || service.invalidate_config());
    }

    /// Runs both queues until nothing is due.
    fn run_queues(&self) {
        self.notifier_queue.run_until_idle();
        self.test_queue.run_until_idle();
    }

    /// `WaitForNotifications(n)`: waits for `n` more notifications to reach
    /// `observer`. Time moves forward for the invalidation timer, if needed.
    fn wait_for_notifications(&self, observer: &TestObserver, n: usize) {
        let target = observer.configs_received.borrow().len() + n;
        for _ in 0..10 {
            self.run_queues();
            if observer.configs_received.borrow().len() >= target {
                return;
            }
            self.notifier_queue
                .fast_forward_by(DnsConfigService::INVALIDATION_TIMEOUT);
        }
        assert!(
            observer.configs_received.borrow().len() >= target,
            "expected {n} notifications"
        );
    }

    fn wait_for_notification(&self, observer: &TestObserver) {
        self.wait_for_notifications(observer, 1);
    }

    /// `ExpectNoMoreNotifications()`: clears the received configs, and checks
    /// that none arrive.
    fn expect_no_more_notifications(&self, observer: &TestObserver) {
        observer.configs_received.borrow_mut().clear();
        self.run_queues();
        assert!(observer.configs_received.borrow().is_empty());
    }

    /// `LoadConfig(config, already_loaded)`: loads `config`, and waits until
    /// the notifier receives it.
    fn load_config(&self, config: DnsConfig, already_loaded: bool) {
        let observer = Rc::new(TestObserver::default());
        let shared: Rc<dyn Observer> = observer.clone();
        self.notifier
            .add_observer(self.test_queue, Rc::clone(&shared));
        // If the notifier already has a config loaded, the observer first gets
        // a notification for that initial config.
        if already_loaded {
            self.wait_for_notification(&observer);
        }
        self.post_on_config_read(config);
        self.wait_for_notification(&observer);
        self.notifier.remove_observer(&shared);
    }
}

#[test]
fn receive_notification() {
    let f = Fixture::new();
    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.post_on_config_read(config());
    f.wait_for_notification(&observer);
    assert_eq!(*observer.configs_received.borrow(), vec![config()]);
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

#[test]
fn receive_notification_multiple() {
    let f = Fixture::new();
    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.post_on_config_read(config());
    f.post_on_config_read(config2());
    f.wait_for_notifications(&observer, 2);
    assert_eq!(
        *observer.configs_received.borrow(),
        vec![config(), config2()]
    );
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

/// If the notifier already has a config loaded, a new observer should receive an
/// initial notification for that config.
#[test]
fn receive_initial_notification() {
    let f = Fixture::new();
    f.load_config(config(), false);

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.wait_for_notification(&observer);
    assert_eq!(*observer.configs_received.borrow(), vec![config()]);
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

/// If multiple configs have been read before adding an Observer, should notify
/// it only of the most recent.
#[test]
fn receive_initial_notification_multiple() {
    let f = Fixture::new();
    f.load_config(config(), false);
    f.load_config(config2(), true);

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.wait_for_notification(&observer);
    assert_eq!(*observer.configs_received.borrow(), vec![config2()]);
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

#[test]
fn notifications_stop_after_removal() {
    let f = Fixture::new();
    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.notifier.remove_observer(&shared);

    f.load_config(config(), false);
    f.load_config(config2(), true);
    assert!(observer.configs_received.borrow().is_empty());
    f.expect_no_more_notifications(&observer);
}

#[test]
fn unchanged_configs() {
    let f = Fixture::new();
    f.load_config(config(), false);

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.wait_for_notification(&observer);

    // Expect no notifications from duplicate configs.
    f.post_on_config_read(config());
    f.post_on_config_read(config());
    f.expect_no_more_notifications(&observer);

    // Notification on new config.
    f.post_on_config_read(config2());
    f.wait_for_notification(&observer);
    assert_eq!(*observer.configs_received.borrow(), vec![config2()]);
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

#[test]
fn receive_notification_empty_nameservers() {
    let f = Fixture::new();
    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    let empty_nameservers_config = DnsConfig {
        search: vec!["example.com".to_string()],
        ..DnsConfig::default()
    };
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.post_on_config_read(empty_nameservers_config.clone());
    f.wait_for_notification(&observer);
    assert_eq!(
        *observer.configs_received.borrow(),
        vec![empty_nameservers_config]
    );
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

#[test]
fn unloaded_config() {
    let f = Fixture::new();
    f.load_config(config(), false);

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    // Initial config.
    f.wait_for_notification(&observer);

    f.post_invalidate_config();
    f.wait_for_notification(&observer);
    assert_eq!(
        *observer.configs_received.borrow(),
        vec![config(), DnsConfig::default()]
    );
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

/// All invalid/empty configs are considered the same for notifications, so only
/// expect a single notification on multiple config invalidations.
#[test]
fn unloaded_config_multiple() {
    let f = Fixture::new();
    f.load_config(config(), false);

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    // Initial config.
    f.wait_for_notification(&observer);

    f.post_invalidate_config();
    f.post_invalidate_config();
    // Only 1 notification expected.
    f.wait_for_notification(&observer);
    assert_eq!(
        *observer.configs_received.borrow(),
        vec![config(), DnsConfig::default()]
    );
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

#[test]
fn initial_config_empty() {
    let f = Fixture::new();
    // Add and invalidate a config (using an extra observer to wait for
    // invalidation to complete).
    f.load_config(config(), false);
    let setup_observer = Rc::new(TestObserver::default());
    let setup_shared: Rc<dyn Observer> = setup_observer.clone();
    f.notifier
        .add_observer(f.test_queue, Rc::clone(&setup_shared));
    f.wait_for_notification(&setup_observer);
    f.post_invalidate_config();
    f.wait_for_notification(&setup_observer);
    f.notifier.remove_observer(&setup_shared);

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));

    // Initial notification receives DnsConfig().
    f.wait_for_notification(&observer);
    assert_eq!(
        *observer.configs_received.borrow(),
        vec![DnsConfig::default()]
    );

    // Notification on new config.
    f.post_on_config_read(config());
    f.wait_for_notification(&observer);
    assert_eq!(
        *observer.configs_received.borrow(),
        vec![DnsConfig::default(), config()]
    );
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}

#[test]
fn refresh_config() {
    let f = Fixture::new();
    f.test_platform.set_config_for_refresh(config());

    let observer = Rc::new(TestObserver::default());
    let shared: Rc<dyn Observer> = observer.clone();
    f.notifier.add_observer(f.test_queue, Rc::clone(&shared));
    f.notifier.refresh_config();
    f.wait_for_notification(&observer);
    assert_eq!(*observer.configs_received.borrow(), vec![config()]);
    f.expect_no_more_notifications(&observer);
    f.notifier.remove_observer(&shared);
}
