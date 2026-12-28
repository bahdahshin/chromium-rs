// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/test_dns_config_service.h` and
//! `net/dns/test_dns_config_service.cc`: a [`DnsConfigService`] for tests, with
//! no system reads. The C++ subclasses are platforms here: [`TestPlatform`] and
//! [`HostsReadingPlatform`].
//!
//! This module is for the tests of this crate only, so it is compiled only for
//! them.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_dns_s2::dns_config::DnsConfig;
use third_party_api::icu::Idna;

use crate::dns_config_service::{
    DnsConfigService, DnsConfigServicePlatform, HostsParserFactory, HostsReader, Watch, Watcher,
    WeakDnsConfigService,
};

/// An [`Idna`] that converts nothing. The tests use only ASCII hostnames, which
/// need no conversion.
pub struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The platform of `TestDnsConfigService`. Reads do nothing, and watching
/// succeeds.
#[derive(Default)]
pub struct TestPlatform {
    /// `config_for_refresh_`: the config that `RefreshConfig` installs.
    config_for_refresh: RefCell<Option<DnsConfig>>,
}

impl TestPlatform {
    /// `SetConfigForRefresh(config)`. It can be set only while no refresh is
    /// waiting.
    pub fn set_config_for_refresh(&self, config: DnsConfig) {
        let mut slot = self.config_for_refresh.borrow_mut();
        debug_assert!(slot.is_none());
        *slot = Some(config);
    }
}

impl DnsConfigServicePlatform for TestPlatform {
    fn read_config_now(&self, _service: &DnsConfigService) {}

    fn read_hosts_now(&self, _service: &DnsConfigService) {}

    /// `StartWatching()`: always succeeds.
    fn start_watching(&self, _service: &DnsConfigService) -> bool {
        true
    }

    /// `RefreshConfig()`: installs the config of `set_config_for_refresh`, and
    /// reports it as a complete read.
    fn refresh_config(&self, service: &DnsConfigService) {
        let config = self.config_for_refresh.borrow_mut().take();
        let Some(config) = config else {
            panic!("RefreshConfig without SetConfigForRefresh");
        };
        service.invalidate_config();
        service.invalidate_hosts();
        service.on_config_read(config.clone());
        service.on_hosts_read(config.hosts);
    }
}

/// `TestDnsConfigService()`: a service with [`TestPlatform`]. Its
/// `hosts_file_path` is empty and it has no config-change delay. The platform
/// is returned too, for `set_config_for_refresh`.
pub fn test_service(queue: &'static TaskQueue) -> (DnsConfigService, Rc<TestPlatform>) {
    let platform = Rc::new(TestPlatform::default());
    let shared: Rc<dyn DnsConfigServicePlatform> = platform.clone();
    let service = DnsConfigService::new(
        queue,
        PathBuf::new(),
        None,
        Rc::new(NoIdna),
        move |_weak: WeakDnsConfigService| shared,
    );
    (service, platform)
}

/// The `Watcher` of `HostsReadingTestDnsConfigService`. Its `Watch()` records
/// that it started, and the test triggers HOSTS changes through it.
pub struct HostsWatcher {
    base: Watcher,
    watch_started: Cell<bool>,
}

impl HostsWatcher {
    /// `Watcher(service)`.
    pub fn new(service: WeakDnsConfigService) -> Self {
        Self {
            base: Watcher::new(service),
            watch_started: Cell::new(false),
        }
    }

    /// `TriggerHostsChangeNotification(success)`. It requires that `watch` ran.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `CHECK` does, if the watch did not start.
    pub fn trigger_hosts_change_notification(&self, success: bool) {
        assert!(self.watch_started.get(), "the watch did not start");
        self.base.on_hosts_changed(success);
    }
}

impl Watch for HostsWatcher {
    fn watch(&self) -> bool {
        self.watch_started.set(true);
        true
    }
}

/// The platform of `HostsReadingTestDnsConfigService`: the HOSTS are read with
/// the parser that the test gives, and the watch is a [`HostsWatcher`].
pub struct HostsReadingPlatform {
    hosts_reader: HostsReader,
    watcher: HostsWatcher,
}

impl HostsReadingPlatform {
    /// `HostsReadingTestDnsConfigService(hosts_parser_factory)`.
    pub fn new(
        queue: &'static TaskQueue,
        service: WeakDnsConfigService,
        hosts_parser_factory: HostsParserFactory,
    ) -> Self {
        Self {
            hosts_reader: HostsReader::new(
                queue,
                service.clone(),
                hosts_parser_factory,
                Rc::new(NoIdna),
            ),
            watcher: HostsWatcher::new(service),
        }
    }

    /// `TriggerHostsChangeNotification(success)`.
    pub fn trigger_hosts_change_notification(&self, success: bool) {
        self.watcher.trigger_hosts_change_notification(success);
    }
}

impl DnsConfigServicePlatform for HostsReadingPlatform {
    fn read_config_now(&self, _service: &DnsConfigService) {}

    /// `ReadHostsNow()`: starts the reader of the test.
    fn read_hosts_now(&self, _service: &DnsConfigService) {
        self.hosts_reader.work_now();
    }

    /// `StartWatching()`: starts the watch, and succeeds.
    fn start_watching(&self, _service: &DnsConfigService) -> bool {
        self.watcher.watch()
    }
}

/// `HostsReadingTestDnsConfigService(hosts_parser_factory)`.
pub fn hosts_reading_service(
    queue: &'static TaskQueue,
    hosts_parser_factory: HostsParserFactory,
) -> (DnsConfigService, Rc<HostsReadingPlatform>) {
    let made: RefCell<Option<Rc<HostsReadingPlatform>>> = RefCell::new(None);
    let service = DnsConfigService::new(
        queue,
        PathBuf::new(),
        None,
        Rc::new(NoIdna),
        |weak: WeakDnsConfigService| {
            let platform = Rc::new(HostsReadingPlatform::new(queue, weak, hosts_parser_factory));
            *made.borrow_mut() = Some(Rc::clone(&platform));
            platform as Rc<dyn DnsConfigServicePlatform>
        },
    );
    let platform = made.borrow_mut().take();
    let Some(platform) = platform else {
        panic!("the platform was not made");
    };
    (service, platform)
}
