// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_config_service.h` and `net/dns/dns_config_service.cc`.
//!
//! [`DnsConfigService`] reads the system DNS settings, on demand or when a
//! watcher reports a change. It keeps the last complete config, and withdraws
//! it (sends an empty config) when a change does not complete within
//! [`DnsConfigService::INVALIDATION_TIMEOUT`].
//!
//! The C++ class has virtual methods that a platform subclass overrides. Here
//! they are the trait [`DnsConfigServicePlatform`]. The platform gets the
//! service as an argument, and holds only a [`WeakDnsConfigService`], so the
//! service and the platform do not keep each other alive.
//!
//! The service runs on one [`TaskQueue`], which is its sequence. The
//! invalidation timer and the delayed config-change signal are tasks of that
//! queue. The HOSTS file is read by a [`HostsReader`], which is a
//! [`SerialWorker`] on the same queue.
//!
//! Everything runs on the thread of the queue, so the C++ sequence checks are
//! left out.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_cert_s5::serial_worker::{
    QueueThreadPool, SerialWorker, SerialWorkerHooks, ThreadPool, WorkItem,
};
use net_dns_s2::dns_config::DnsConfig;
use net_dns_s2::dns_hosts::{DnsHosts, DnsHostsFileParser, DnsHostsParser};
use third_party_api::icu::Idna;

/// `DnsConfigService::CallbackType`: the client's callback, which gets each new
/// config.
pub type CallbackType = Rc<dyn Fn(&DnsConfig)>;

/// `DnsConfigService::HostsReader`'s parser factory. The C++ tests replace the
/// default `DnsHostsFileParser` with one of their own.
pub type HostsParserFactory = Rc<dyn Fn() -> Box<dyn DnsHostsParser>>;

/// `DnsConfigService::Watcher`'s `Watch()`: the platform part of a watcher. The
/// base class of C++ has it as a pure virtual method.
pub trait Watch {
    /// `Watch()`: registers the system watcher. Returns true if it started.
    fn watch(&self) -> bool;
}

/// The overrides of `DnsConfigService` that a platform implements. The default
/// methods are the C++ base implementations.
pub trait DnsConfigServicePlatform {
    /// `ReadConfigNow()`: reads the configuration now. It reports the result
    /// with [`DnsConfigService::on_config_read`] or fails with
    /// [`DnsConfigService::invalidate_config`].
    fn read_config_now(&self, service: &DnsConfigService);

    /// `ReadHostsNow()`. The base implementation reads the HOSTS file with a
    /// [`HostsReader`].
    fn read_hosts_now(&self, service: &DnsConfigService) {
        service.read_hosts_now_default();
    }

    /// `StartWatching()`: registers the system watchers. Returns true if they
    /// started.
    fn start_watching(&self, service: &DnsConfigService) -> bool;

    /// `RefreshConfig()`. The base class does not support it.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does, unless a platform overrides it.
    fn refresh_config(&self, _service: &DnsConfigService) {
        panic!("RefreshConfig is not supported by this DnsConfigService");
    }
}

/// `DnsConfigService`: the system DNS settings, read on demand and on change.
#[derive(Clone)]
pub struct DnsConfigService {
    core: Rc<Core>,
}

/// `base::WeakPtr<DnsConfigService>`. It upgrades while the service is alive.
#[derive(Clone)]
pub struct WeakDnsConfigService {
    core: Weak<Core>,
}

impl WeakDnsConfigService {
    /// `get()`: the service, or `None` once it has been dropped.
    pub fn upgrade(&self) -> Option<DnsConfigService> {
        self.core.upgrade().map(|core| DnsConfigService { core })
    }
}

/// The fields of the C++ class that change.
struct State {
    /// `callback_`: set by `ReadConfig` or `WatchConfig`.
    callback: Option<CallbackType>,
    /// `dns_config_`. Its `hosts` are the last read HOSTS.
    dns_config: DnsConfig,
    /// `watch_failed_`: a watcher failed, so the config may not be accurate.
    watch_failed: bool,
    /// `have_config_`: set by `OnConfigRead`, cleared by `InvalidateConfig`.
    have_config: bool,
    /// `have_hosts_`: set by `OnHostsRead`, cleared by `InvalidateHosts`.
    have_hosts: bool,
    /// `need_update_`: the receiver must get the config when it is complete.
    need_update: bool,
    /// `last_sent_empty_`: the last config sent was the empty one.
    last_sent_empty: bool,
    /// `timer_`: the running invalidation timer, if any.
    timer: Option<TaskId>,
    /// `hosts_reader_`: created when the HOSTS file is first read.
    hosts_reader: Option<HostsReader>,
}

/// The shared part of the service. It is freed when the last handle goes.
struct Core {
    /// The sequence of the service, which runs the timer.
    queue: &'static TaskQueue,
    /// `config_change_delay_`. `None` means no delay.
    config_change_delay: Option<TimeDelta>,
    /// `hosts_file_path_`.
    hosts_file_path: PathBuf,
    /// The IDNA that the HOSTS parser uses.
    idna: Rc<dyn Idna>,
    /// The platform overrides. It is built with a weak handle to the service.
    platform: Rc<dyn DnsConfigServicePlatform>,
    state: RefCell<State>,
}

impl Drop for Core {
    fn drop(&mut self) {
        // `~DnsConfigService`: stops the HOSTS reader. The timer is destroyed
        // with the service, so its task is cancelled.
        let state = self.state.get_mut();
        if let Some(id) = state.timer.take() {
            let _ = self.queue.cancel(id);
        }
        if let Some(reader) = state.hosts_reader.take() {
            reader.cancel();
        }
    }
}

impl DnsConfigService {
    /// `kInvalidationTimeout`: DHCP and user changes take seconds, so 150 ms
    /// adds no delay. Config readers should finish within this time, except
    /// after an I/O stall or for a very large HOSTS.
    pub const INVALIDATION_TIMEOUT: TimeDelta = TimeDelta::from_millis(150);

    /// `DnsConfigService(hosts_file_path, config_change_delay)`. On detecting a
    /// config change, the service waits `config_change_delay` before it
    /// refreshes. With `None`, it refreshes at once. The C++ default delay is 50
    /// ms.
    ///
    /// `make_platform` builds the platform. It gets a weak handle to the
    /// service, which it keeps for its watchers.
    pub fn new<F>(
        queue: &'static TaskQueue,
        hosts_file_path: PathBuf,
        config_change_delay: Option<TimeDelta>,
        idna: Rc<dyn Idna>,
        make_platform: F,
    ) -> Self
    where
        F: FnOnce(WeakDnsConfigService) -> Rc<dyn DnsConfigServicePlatform>,
    {
        let core = Rc::new_cyclic(|weak: &Weak<Core>| {
            let platform = make_platform(WeakDnsConfigService { core: weak.clone() });
            Core {
                queue,
                config_change_delay,
                hosts_file_path,
                idna,
                platform,
                state: RefCell::new(State {
                    callback: None,
                    dns_config: DnsConfig::default(),
                    watch_failed: false,
                    have_config: false,
                    have_hosts: false,
                    need_update: false,
                    last_sent_empty: true,
                    timer: None,
                    hosts_reader: None,
                }),
            }
        });
        Self { core }
    }

    /// `AsWeakPtr()`: a weak handle to the service.
    pub fn downgrade(&self) -> WeakDnsConfigService {
        WeakDnsConfigService {
            core: Rc::downgrade(&self.core),
        }
    }

    /// `ReadConfig(callback)`: reads the config, and runs `callback` once it is
    /// complete. The callback can be set only once.
    pub fn read_config(&self, callback: CallbackType) {
        {
            let mut state = self.core.state.borrow_mut();
            debug_assert!(state.callback.is_none());
            state.callback = Some(callback);
        }
        self.read_config_now();
        self.read_hosts_now();
    }

    /// `WatchConfig(callback)`: registers the watchers, then reads the config.
    /// `callback` runs when the config changes or has to be withdrawn. Only
    /// the watchers that start make the service read the config again.
    pub fn watch_config(&self, callback: CallbackType) {
        {
            let mut state = self.core.state.borrow_mut();
            debug_assert!(state.callback.is_none());
            state.callback = Some(callback);
        }
        let started = self.core.platform.start_watching(self);
        self.core.state.borrow_mut().watch_failed = !started;
        self.read_config_now();
        self.read_hosts_now();
    }

    /// `RefreshConfig()`: invalidates the current config and reads it again.
    /// Only the platforms that get the changes from outside use it.
    pub fn refresh_config(&self) {
        self.core.platform.refresh_config(self);
    }

    /// `ReadConfigNow()`: the platform reads the config.
    pub fn read_config_now(&self) {
        self.core.platform.read_config_now(self);
    }

    /// `ReadHostsNow()`: the platform reads the HOSTS file.
    pub fn read_hosts_now(&self) {
        self.core.platform.read_hosts_now(self);
    }

    /// The base `ReadHostsNow()`. It creates the [`HostsReader`] for the HOSTS
    /// file if needed, and starts it.
    pub fn read_hosts_now_default(&self) {
        let mut state = self.core.state.borrow_mut();
        if state.hosts_reader.is_none() {
            debug_assert!(!self.core.hosts_file_path.as_os_str().is_empty());
            state.hosts_reader = Some(HostsReader::new(
                self.core.queue,
                self.downgrade(),
                file_parser_factory(self.core.hosts_file_path.clone()),
                Rc::clone(&self.core.idna),
            ));
        }
        if let Some(reader) = state.hosts_reader.as_ref() {
            reader.work_now();
        }
    }

    /// `set_watch_failed_for_testing`: sets the watch-failed flag directly.
    pub fn set_watch_failed_for_testing(&self, watch_failed: bool) {
        self.core.state.borrow_mut().watch_failed = watch_failed;
    }

    /// `TriggerOnConfigChangedForTesting(succeeded)`: calls the delayed
    /// config-change hook at once, to skip the delay.
    pub fn trigger_on_config_changed_for_testing(&self, succeeded: bool) {
        self.on_config_changed_delayed(succeeded);
    }

    /// `InvalidateConfig()`: the current config (not the HOSTS) has changed.
    /// Starts the timer, which withdraws the config if it is not complete in
    /// time.
    pub fn invalidate_config(&self) {
        {
            let mut state = self.core.state.borrow_mut();
            if !state.have_config {
                return;
            }
            state.have_config = false;
        }
        self.start_timer();
    }

    /// `InvalidateHosts()`: the HOSTS have changed.
    pub fn invalidate_hosts(&self) {
        {
            let mut state = self.core.state.borrow_mut();
            if !state.have_hosts {
                return;
            }
            state.have_hosts = false;
        }
        self.start_timer();
    }

    /// `OnConfigRead(config)`: a new config was read. Its `hosts` are ignored.
    pub fn on_config_read(&self, config: DnsConfig) {
        let complete = {
            let mut state = self.core.state.borrow_mut();
            if !config.equals_ignore_hosts(&state.dns_config) {
                state.dns_config.copy_ignore_hosts(&config);
                state.need_update = true;
            }
            state.have_config = true;
            state.have_hosts || state.watch_failed
        };
        if complete {
            self.on_complete_config();
        }
    }

    /// `OnHostsRead(hosts)`: new HOSTS were read. The rest of the config is
    /// unchanged.
    pub fn on_hosts_read(&self, hosts: DnsHosts) {
        let complete = {
            let mut state = self.core.state.borrow_mut();
            if hosts != state.dns_config.hosts {
                state.dns_config.hosts = hosts;
                state.need_update = true;
            }
            state.have_hosts = true;
            state.have_config || state.watch_failed
        };
        if complete {
            self.on_complete_config();
        }
    }

    /// `OnConfigChanged(succeeded)`: a watcher saw the config change. With a
    /// delay, the signal waits for it first.
    pub fn on_config_changed(&self, succeeded: bool) {
        match self.core.config_change_delay {
            Some(delay) => {
                let weak = self.downgrade();
                let _ = self.core.queue.post_delayed(delay, move || {
                    if let Some(service) = weak.upgrade() {
                        service.on_config_changed_delayed(succeeded);
                    }
                });
            }
            None => self.on_config_changed_delayed(succeeded),
        }
    }

    /// `OnHostsChanged(succeeded)`: a watcher saw the HOSTS change.
    pub fn on_hosts_changed(&self, succeeded: bool) {
        self.invalidate_hosts();
        if succeeded {
            self.read_hosts_now();
        } else {
            self.core.state.borrow_mut().watch_failed = true;
        }
    }

    /// `StartTimer()`. If the empty config was sent, there is nothing to
    /// withdraw. Otherwise the timer restarts.
    fn start_timer(&self) {
        if self.core.state.borrow().last_sent_empty {
            debug_assert!(self.core.state.borrow().timer.is_none());
            return;
        }
        self.stop_timer();
        let weak = self.downgrade();
        let id = self
            .core
            .queue
            .post_delayed(Self::INVALIDATION_TIMEOUT, move || {
                if let Some(service) = weak.upgrade() {
                    service.on_timeout();
                }
            });
        self.core.state.borrow_mut().timer = Some(id);
    }

    /// `timer_.Stop()`.
    fn stop_timer(&self) {
        let id = self.core.state.borrow_mut().timer.take();
        if let Some(id) = id {
            let _ = self.core.queue.cancel(id);
        }
    }

    /// `OnTimeout()`: the config did not complete in time, so the empty config
    /// is sent.
    fn on_timeout(&self) {
        let callback = {
            let mut state = self.core.state.borrow_mut();
            // The timer has fired, so it is not running any more.
            state.timer = None;
            debug_assert!(!state.last_sent_empty);
            // Even with no change in `OnConfigRead`, the receiver must be
            // updated once the config is complete.
            state.need_update = true;
            // An empty config is not valid.
            state.last_sent_empty = true;
            state.callback.clone()
        };
        if let Some(callback) = callback {
            callback(&DnsConfig::default());
        }
    }

    /// `OnCompleteConfig()`: the config is complete, so the timer stops, and the
    /// receiver gets the config if it has changed.
    fn on_complete_config(&self) {
        self.stop_timer();
        let (callback, config) = {
            let mut state = self.core.state.borrow_mut();
            if !state.need_update {
                return;
            }
            state.need_update = false;
            state.last_sent_empty = false;
            // If a watch failed, the config may not be accurate, so the
            // receiver gets an empty config.
            let config = if state.watch_failed {
                DnsConfig::default()
            } else {
                state.dns_config.clone()
            };
            (state.callback.clone(), config)
        };
        if let Some(callback) = callback {
            callback(&config);
        }
    }

    /// `OnConfigChangedDelayed(succeeded)`: the delay is over, so the config is
    /// read again.
    fn on_config_changed_delayed(&self, succeeded: bool) {
        self.invalidate_config();
        if succeeded {
            self.read_config_now();
        } else {
            self.core.state.borrow_mut().watch_failed = true;
        }
    }
}

/// The default parser factory: a `DnsHostsFileParser` for `path`.
pub fn file_parser_factory(path: PathBuf) -> HostsParserFactory {
    Rc::new(move || -> Box<dyn DnsHostsParser> { Box::new(DnsHostsFileParser::new(path.clone())) })
}

/// `DnsConfigService::Watcher`: the base of a watcher. It reports the changes to
/// the service, which it only holds weakly.
pub struct Watcher {
    service: WeakDnsConfigService,
}

impl Watcher {
    /// `Watcher(service)`. The service owns the watcher, so the watcher keeps
    /// only a weak handle.
    pub fn new(service: WeakDnsConfigService) -> Self {
        Self { service }
    }

    /// `OnConfigChanged(succeeded)`: the config changed.
    pub fn on_config_changed(&self, succeeded: bool) {
        if let Some(service) = self.service.upgrade() {
            service.on_config_changed(succeeded);
        }
    }

    /// `OnHostsChanged(succeeded)`: the HOSTS changed.
    pub fn on_hosts_changed(&self, succeeded: bool) {
        if let Some(service) = self.service.upgrade() {
            service.on_hosts_changed(succeeded);
        }
    }

    /// `CheckOnCorrectSequence()`. It only checks the sequence in C++, and the
    /// Rust service runs on one thread, so this does nothing.
    pub fn check_on_correct_sequence(&self) {}
}

/// `DnsConfigService::HostsReader::WorkItem`: reads the HOSTS for one run.
///
/// The C++ `ReadHosts` and `AddAdditionalHostsTo` are virtual, so a platform
/// can change them. No platform in this slice does, so they are methods here.
pub struct HostsWorkItem {
    parser: Box<dyn DnsHostsParser>,
    idna: Rc<dyn Idna>,
    /// The result that `HostsReaderHooks` reads. `None` on failure.
    result: Rc<RefCell<Option<DnsHosts>>>,
}

impl HostsWorkItem {
    /// `WorkItem(dns_hosts_parser)`.
    pub fn new(
        parser: Box<dyn DnsHostsParser>,
        idna: Rc<dyn Idna>,
        result: Rc<RefCell<Option<DnsHosts>>>,
    ) -> Self {
        Self {
            parser,
            idna,
            result,
        }
    }

    /// `ReadHosts()`: parses the HOSTS. `None` if they could not be read.
    pub fn read_hosts(&self) -> Option<DnsHosts> {
        let mut dns_hosts = DnsHosts::new();
        if !self.parser.parse_hosts(self.idna.as_ref(), &mut dns_hosts) {
            return None;
        }
        Some(dns_hosts)
    }

    /// `AddAdditionalHostsTo(hosts)`. The base implementation adds nothing and
    /// succeeds.
    pub fn add_additional_hosts_to(&self, _dns_hosts: &mut DnsHosts) -> bool {
        true
    }
}

impl WorkItem for HostsWorkItem {
    /// `DoWork()`: reads the HOSTS. The result is `None` if the read failed.
    fn do_work(&mut self) {
        let Some(mut hosts) = self.read_hosts() else {
            *self.result.borrow_mut() = None;
            return;
        };
        if !self.add_additional_hosts_to(&mut hosts) {
            *self.result.borrow_mut() = None;
            return;
        }
        *self.result.borrow_mut() = Some(hosts);
    }

    fn followup_work(self: Box<Self>, closure: Box<dyn FnOnce(Box<dyn WorkItem>)>) {
        closure(self);
    }
}

/// The hooks of [`HostsReader`]: `CreateWorkItem` and `OnWorkFinished`.
struct HostsReaderHooks {
    service: WeakDnsConfigService,
    idna: Rc<dyn Idna>,
    parser_factory: HostsParserFactory,
    /// The result of the work item made last. Work items run one at a time.
    pending: RefCell<Option<Rc<RefCell<Option<DnsHosts>>>>>,
}

impl SerialWorkerHooks for HostsReaderHooks {
    fn create_work_item(&self) -> Box<dyn WorkItem> {
        let result = Rc::new(RefCell::new(None));
        *self.pending.borrow_mut() = Some(Rc::clone(&result));
        Box::new(HostsWorkItem::new(
            (self.parser_factory)(),
            Rc::clone(&self.idna),
            result,
        ))
    }

    /// `OnWorkFinished(work_item)`: passes the HOSTS to the service. Returns
    /// false if they could not be read.
    fn on_work_finished(&self, _work_item: Box<dyn WorkItem>) -> bool {
        let pending = self.pending.borrow_mut().take();
        let hosts = match pending {
            Some(result) => {
                let taken = result.borrow_mut().take();
                taken
            }
            None => None,
        };
        match hosts {
            Some(hosts) => {
                if let Some(service) = self.service.upgrade() {
                    service.on_hosts_read(hosts);
                }
                true
            }
            // `LOG(WARNING) << "Failed to read DnsHosts."`
            None => false,
        }
    }
}

/// `DnsConfigService::HostsReader`: reads the HOSTS file on a [`SerialWorker`].
/// Its result goes to the service.
pub struct HostsReader {
    worker: SerialWorker,
}

impl HostsReader {
    /// `HostsReader(hosts_file_path, service)`. `parser_factory` makes the parser
    /// for each read. The C++ subclasses replace the factory with their own.
    pub fn new(
        queue: &'static TaskQueue,
        service: WeakDnsConfigService,
        parser_factory: HostsParserFactory,
        idna: Rc<dyn Idna>,
    ) -> Self {
        let hooks = Rc::new(HostsReaderHooks {
            service,
            idna,
            parser_factory,
            pending: RefCell::new(None),
        });
        let pool: Rc<dyn ThreadPool> = Rc::new(QueueThreadPool::new(queue));
        Self {
            worker: SerialWorker::new(queue, pool, hooks, 0, None),
        }
    }

    /// `WorkNow()`: starts a read.
    pub fn work_now(&self) {
        self.worker.work_now();
    }

    /// `Cancel()`: no more reads are started.
    pub fn cancel(&self) {
        self.worker.cancel();
    }
}
