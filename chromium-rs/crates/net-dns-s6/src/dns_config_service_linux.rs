// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_config_service_linux.h` and
//! `net/dns/dns_config_service_linux.cc`.
//!
//! [`DnsConfigServiceLinux`] reads the DNS settings of Linux: the resolver
//! state (`resolv.conf`) and the "hosts:" database of `nsswitch.conf`. It also
//! watches the three files for changes. Its reads run on a [`SerialWorker`]
//! of the service's queue.
//!
//! The C++ class is the platform part of `DnsConfigService`, and here it is a
//! [`DnsConfigServicePlatform`] next to a [`DnsConfigService`] handle. Use
//! [`DnsConfigServiceLinux::create`] to make both.
//!
//! ## What the caller supplies
//!
//! The C++ default readers call `res_ninit` and read `/etc` files through the C
//! library. Safe Rust has no binding for that, so the caller passes the readers:
//! a [`LinuxResolvReader`] for the resolver state, and a factory of
//! [`FilePathWatcher`]s. The nsswitch file is read with [`SystemNsswitchFile`].
//! The C++ `CreateSystemService` is [`create_system_service`], which takes the
//! resolver reader and the watcher factory from the caller. See the crate
//! documentation.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_cert_s5::resolv_reader::get_nameservers;
use net_cert_s5::scoped_res_state::{ResState as ResStateBase, MAXNS};
use net_cert_s5::serial_worker::{
    QueueThreadPool, SerialWorker, SerialWorkerHooks, ThreadPool, WorkItem,
};
use net_dns_14::nsswitch_reader::{
    Action, NsswitchFile, NsswitchReader, Service, ServiceAction, ServiceSpecification, Status,
};
use net_dns_s2::dns_config::{DnsConfig, DNS_DEFAULT_FALLBACK_PERIOD};
use net_dns_s5::dns_config_service::{
    DnsConfigService, DnsConfigServicePlatform, Watch, Watcher, WeakDnsConfigService,
};
use third_party_api::icu::Idna;

/// `_PATH_HOSTS`, from `kFilePathHosts`.
pub const FILE_PATH_HOSTS: &str = "/etc/hosts";

/// `_PATH_RESCONF` from glibc's `<resolv.h>`, which is the file the C++ uses.
pub const FILE_PATH_RESOLV: &str = "/etc/resolv.conf";

/// `_PATH_NSSWITCH_CONF`. glibc's `<netdb.h>` defines it as this path, which was
/// checked on the machine that made this port.
pub const FILE_PATH_NSSWITCH: &str = "/etc/nsswitch.conf";

/// `MAXDNSRCH`: the search domains of a `__res_state`. The value is glibc's, from
/// `/usr/include/x86_64-linux-gnu/bits/types/res_state.h`.
pub const MAXDNSRCH: usize = 6;

/// `RES_INIT`, `RES_USEVC`, `RES_IGNTC`, `RES_RECURSE`, `RES_DEFNAMES`,
/// `RES_DNSRCH`, `RES_ROTATE` and `RES_USE_DNSSEC`. The values are glibc's, and
/// they were compared with `/usr/include/resolv.h` on the machine that made this
/// port.
pub const RES_INIT: u32 = 0x0000_0001;
pub const RES_USEVC: u32 = 0x0000_0008;
pub const RES_IGNTC: u32 = 0x0000_0020;
pub const RES_RECURSE: u32 = 0x0000_0040;
pub const RES_DEFNAMES: u32 = 0x0000_0080;
pub const RES_DNSRCH: u32 = 0x0000_0200;
pub const RES_ROTATE: u32 = 0x0000_4000;
pub const RES_USE_DNSSEC: u32 = 0x0080_0000;

/// The `__res_state` fields that this file reads. The state of
/// `net_cert_s5::scoped_res_state` has only the nameservers, so this struct
/// adds the search list and the options numbers.
///
/// Each address in `nsaddr_list` and `nsaddrs` holds the bytes of a
/// `sockaddr_in` or `sockaddr_in6`, with the family in native byte order. `None`
/// is an entry that is not set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResState {
    /// `options`.
    pub options: u32,
    /// `ndots`.
    pub ndots: i32,
    /// `retrans`: the timeout of one attempt, in seconds.
    pub retrans: i32,
    /// `retry`: the number of attempts.
    pub retry: i32,
    /// `dnsrch`: the search domains, up to the first `None`. A domain is bytes,
    /// since the C library does not check its encoding.
    pub dnsrch: [Option<Vec<u8>>; MAXDNSRCH],
    /// `nscount`.
    pub nscount: i32,
    /// `nsaddr_list`: IPv4 nameservers.
    pub nsaddr_list: [Option<Vec<u8>>; MAXNS],
    /// `_u._ext.nsaddrs`: IPv6 nameservers, which replace the IPv4 entries of
    /// the same index.
    pub nsaddrs: [Option<Vec<u8>>; MAXNS],
}

impl ResState {
    /// The nameservers part of the state, for [`get_nameservers`].
    pub fn as_base(&self) -> ResStateBase {
        ResStateBase {
            options: self.options,
            nscount: self.nscount,
            nsaddr_list: self.nsaddr_list.clone(),
            nsaddrs: self.nsaddrs.clone(),
        }
    }
}

/// `ResolvReader` as this file uses it: it reads the resolver state, and says
/// whether the system resolver is systemd-resolved.
pub trait LinuxResolvReader {
    /// `GetResState()`: the state, or `None` if it cannot be read. The caller
    /// owns the state, and closes it by dropping it.
    fn get_res_state(&self) -> Option<ResState>;

    /// `IsLikelySystemdResolved()`: the only nameserver is 127.0.0.53:53, the
    /// systemd-resolved stub. It reads the state with [`get_res_state`].
    ///
    /// [`get_res_state`]: LinuxResolvReader::get_res_state
    fn is_likely_systemd_resolved(&self) -> bool {
        let Some(res) = self.get_res_state() else {
            return false;
        };
        let Some(nameservers) = get_nameservers(&res.as_base()) else {
            return false;
        };
        let systemd_endpoint = IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 53), 53, None);
        nameservers.len() == 1 && nameservers.first() == Some(&systemd_endpoint)
    }
}

/// `NsswitchReader::ReadAndParseHosts()`, which is virtual in C++ so that a test
/// can replace it.
pub trait NsswitchHostsReader {
    /// The services of the "hosts:" database, in order.
    fn read_and_parse_hosts(&self) -> Vec<ServiceSpecification>;
}

impl NsswitchHostsReader for NsswitchReader {
    fn read_and_parse_hosts(&self) -> Vec<ServiceSpecification> {
        NsswitchReader::read_and_parse_hosts(self)
    }
}

/// The callback of a [`FilePathWatcher`]: it gets the path, and whether the
/// watch failed.
pub type OnChange = Box<dyn Fn(&Path, bool)>;

/// `base::FilePathWatcher`: it calls `on_change` with the path and whether the
/// watch failed, for every change of the file.
pub trait FilePathWatcher {
    /// `Watch(path, kNonRecursive, callback)`. Returns true if the watch started.
    fn watch(&self, path: &Path, on_change: OnChange) -> bool;
}

/// Makes a new [`FilePathWatcher`]. The C++ class has one for each file.
pub type FilePathWatcherFactory = Rc<dyn Fn() -> Box<dyn FilePathWatcher>>;

/// `IncompatibleNsswitchReason`. Its values are the metric values of C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IncompatibleNsswitchReason {
    FilesMissing = 0,
    MultipleFiles = 1,
    BadFilesActions = 2,
    DnsMissing = 3,
    BadDnsActions = 4,
    BadMdnsMinimalActions = 5,
    BadOtherServiceActions = 6,
    UnknownService = 7,
    IncompatibleService = 8,
}

/// The histograms that this file records.
const NSSWITCH_INCOMPATIBLE_SERVICE_HISTOGRAM: &str =
    "Net.DNS.DnsConfig.Nsswitch.IncompatibleService";
const RESOLV_COMPATIBLE_HISTOGRAM: &str = "Net.DNS.DnsConfig.Resolv.Compatible";
const NSSWITCH_COMPATIBLE_HISTOGRAM: &str = "Net.DNS.DnsConfig.Nsswitch.Compatible";

/// `ConvertResStateToDnsConfig(res)`. It returns `None` when the state cannot
/// be used. It returns a config with `unhandled_options` set when the state has
/// options that the Chrome resolver does not handle.
///
/// A search domain that is not UTF-8 cannot be kept in `DnsConfig::search`, which
/// holds strings. Such a config gets `unhandled_options`, so that the system
/// resolver is used for it.
pub fn convert_res_state_to_dns_config(res: &ResState) -> Option<DnsConfig> {
    let nameservers = get_nameservers(&res.as_base())?;
    let mut dns_config = DnsConfig {
        unhandled_options: false,
        ..DnsConfig::default()
    };

    // Expected to be validated by GetNameservers().
    debug_assert!(res.options & RES_INIT != 0);

    dns_config.nameservers = nameservers;
    dns_config.search.clear();
    let mut search_is_utf8 = true;
    for search in &res.dnsrch {
        let Some(search) = search else {
            break;
        };
        match String::from_utf8(search.clone()) {
            Ok(search) => dns_config.search.push(search),
            Err(_) => search_is_utf8 = false,
        }
    }
    dns_config.unhandled_options = !search_is_utf8;

    dns_config.ndots = res.ndots;
    dns_config.fallback_period = TimeDelta::from_secs(i64::from(res.retrans));
    dns_config.attempts = res.retry;
    dns_config.rotate = res.options & RES_ROTATE != 0;

    // The current implementation assumes these options are set. They normally
    // cannot be overwritten by /etc/resolv.conf.
    let required_options = RES_RECURSE | RES_DEFNAMES | RES_DNSRCH;
    if res.options & required_options != required_options {
        dns_config.unhandled_options = true;
        return Some(dns_config);
    }

    let unhandled_options = RES_USEVC | RES_IGNTC | RES_USE_DNSSEC;
    if res.options & unhandled_options != 0 {
        dns_config.unhandled_options = true;
        return Some(dns_config);
    }

    if dns_config.nameservers.is_empty() {
        return None;
    }

    // If any name server is 0.0.0.0, assume the configuration is invalid.
    if dns_config
        .nameservers
        .iter()
        .any(|nameserver| nameserver.address().is_zero())
    {
        return None;
    }
    Some(dns_config)
}

/// The effective behaviour of each status, as C++ `std::map<Status, Action>`.
/// The keys are unique, so a vector keeps the same contents.
#[derive(Default)]
struct ParsedBehavior(Vec<(Status, Action)>);

impl ParsedBehavior {
    fn get(&self, status: Status) -> Option<Action> {
        self.0
            .iter()
            .find(|(key, _)| *key == status)
            .map(|(_, action)| *action)
    }

    /// `try_emplace`: returns true if the entry was inserted.
    fn try_emplace(&mut self, status: Status, action: Action) -> bool {
        if self.get(status).is_some() {
            return false;
        }
        self.0.push((status, action));
        true
    }
}

/// `SetActionBehavior(action, in_out_parsed_behavior)`. It adds the effective
/// result of `action`. Returns false if `action` conflicts with an action that
/// the behaviour already has for the same status.
fn set_action_behavior(
    action: &ServiceAction,
    in_out_parsed_behavior: &mut ParsedBehavior,
) -> bool {
    if action.negated {
        for status in [
            Status::Success,
            Status::NotFound,
            Status::Unavailable,
            Status::TryAgain,
        ] {
            if status != action.status {
                let effective_action = ServiceAction {
                    negated: false,
                    status,
                    action: action.action,
                };
                if !set_action_behavior(&effective_action, in_out_parsed_behavior) {
                    return false;
                }
            }
        }
    } else {
        match in_out_parsed_behavior.get(action.status) {
            None => {
                in_out_parsed_behavior.try_emplace(action.status, action.action);
            }
            Some(existing) => {
                if existing != action.action {
                    return false;
                }
            }
        }
    }

    true
}

/// `AreActionsCompatible(actions, expected_actions)`. It returns true if
/// `actions` has no unknown status or action, and the effective action of every
/// status in `expected_actions` is the expected one.
fn are_actions_compatible(
    actions: &[ServiceAction],
    expected_actions: &[(Status, Action)],
) -> bool {
    let mut parsed_behavior = ParsedBehavior::default();

    for action in actions {
        if action.status == Status::Unknown || action.action == Action::Unknown {
            return false;
        }

        if !set_action_behavior(action, &mut parsed_behavior) {
            return false;
        }
    }

    // Default behavior if not configured.
    parsed_behavior.try_emplace(Status::Success, Action::Return);
    parsed_behavior.try_emplace(Status::NotFound, Action::Continue);
    parsed_behavior.try_emplace(Status::Unavailable, Action::Continue);
    parsed_behavior.try_emplace(Status::TryAgain, Action::Continue);

    for (status, action) in expected_actions {
        if parsed_behavior.get(*status) != Some(*action) {
            return false;
        }
    }

    true
}

/// `RecordIncompatibleNsswitchReason(reason, service_token)`. The reason is not
/// recorded: only the service is, when there is one.
fn record_incompatible_nsswitch_reason(
    histograms: &Histograms,
    _reason: IncompatibleNsswitchReason,
    service_token: Option<Service>,
) {
    if let Some(service) = service_token {
        histograms.record(
            NSSWITCH_INCOMPATIBLE_SERVICE_HISTOGRAM,
            i64::from(service.metric_value()),
        );
    }
}

/// `IsNsswitchConfigCompatible(nsswitch_hosts, resolv_reader)`. It returns true
/// when Chrome's resolver gives the same results as the nsswitch "hosts:"
/// configuration for the names it resolves itself.
fn is_nsswitch_config_compatible(
    histograms: &Histograms,
    nsswitch_hosts: &[ServiceSpecification],
    resolv_reader: &dyn LinuxResolvReader,
) -> bool {
    let mut files_found = false;
    for specification in nsswitch_hosts {
        match specification.service {
            Service::Unknown => {
                record_incompatible_nsswitch_reason(
                    histograms,
                    IncompatibleNsswitchReason::UnknownService,
                    Some(specification.service),
                );
                return false;
            }

            Service::Files => {
                if files_found {
                    record_incompatible_nsswitch_reason(
                        histograms,
                        IncompatibleNsswitchReason::MultipleFiles,
                        Some(specification.service),
                    );
                    return false;
                }
                files_found = true;
                // Chrome will use the result on HOSTS hit and otherwise continue to
                // DNS. `kFiles` entries must match that behavior to be compatible.
                if !are_actions_compatible(
                    &specification.actions,
                    &[
                        (Status::Success, Action::Return),
                        (Status::NotFound, Action::Continue),
                        (Status::Unavailable, Action::Continue),
                        (Status::TryAgain, Action::Continue),
                    ],
                ) {
                    record_incompatible_nsswitch_reason(
                        histograms,
                        IncompatibleNsswitchReason::BadFilesActions,
                        Some(specification.service),
                    );
                    return false;
                }
            }

            Service::Resolve => {
                // If /etc/resolv.conf points to systemd-resolved then treat nss-resolve
                // the same as nss-dns. If it's not then consider the nsswitch
                // configuration incompatible.
                if !resolv_reader.is_likely_systemd_resolved() {
                    record_incompatible_nsswitch_reason(
                        histograms,
                        IncompatibleNsswitchReason::IncompatibleService,
                        Some(specification.service),
                    );
                    return false;
                }
                // systemd-resolved also supports looking up records from /etc/hosts.
                files_found = true;
                // Falls through to the checks of `kDns`, as in C++.
                if !dns_check(histograms, files_found, specification) {
                    return false;
                }
                // Ignore any entries after `kDns` because Chrome will fallback to the
                // system resolver if a result was not found in DNS.
                return true;
            }

            Service::Dns => {
                if !dns_check(histograms, files_found, specification) {
                    return false;
                }
                // Ignore any entries after `kDns` because Chrome will fallback to the
                // system resolver if a result was not found in DNS.
                return true;
            }

            Service::Mdns | Service::Mdns4 | Service::Mdns6 | Service::Nis => {
                record_incompatible_nsswitch_reason(
                    histograms,
                    IncompatibleNsswitchReason::IncompatibleService,
                    Some(specification.service),
                );
                return false;
            }

            Service::MdnsMinimal | Service::Mdns4Minimal | Service::Mdns6Minimal => {
                // Always compatible as long as `kUnavailable` is `kContinue` because
                // the service is expected to always result in `kUnavailable` for any
                // names Chrome would attempt to resolve (non-*.local names because
                // Chrome always delegates *.local names to the system resolver).
                if !are_actions_compatible(
                    &specification.actions,
                    &[(Status::Unavailable, Action::Continue)],
                ) {
                    record_incompatible_nsswitch_reason(
                        histograms,
                        IncompatibleNsswitchReason::BadMdnsMinimalActions,
                        Some(specification.service),
                    );
                    return false;
                }
            }

            Service::MyHostname => {
                // Similar enough to Chrome behavior (or unlikely to matter for Chrome
                // resolutions) to be considered compatible unless the actions do
                // something very weird to skip remaining services without a result.
                if !are_actions_compatible(
                    &specification.actions,
                    &[
                        (Status::NotFound, Action::Continue),
                        (Status::Unavailable, Action::Continue),
                        (Status::TryAgain, Action::Continue),
                    ],
                ) {
                    record_incompatible_nsswitch_reason(
                        histograms,
                        IncompatibleNsswitchReason::BadOtherServiceActions,
                        Some(specification.service),
                    );
                    return false;
                }
            }
        }
    }

    record_incompatible_nsswitch_reason(histograms, IncompatibleNsswitchReason::DnsMissing, None);
    false
}

/// The `kDns` case of `IsNsswitchConfigCompatible`. It returns false if the
/// specification is not compatible. The caller then returns the result of the
/// whole check.
fn dns_check(
    histograms: &Histograms,
    files_found: bool,
    specification: &ServiceSpecification,
) -> bool {
    if !files_found {
        record_incompatible_nsswitch_reason(
            histograms,
            IncompatibleNsswitchReason::FilesMissing,
            None,
        );
        return false;
    }
    // Chrome will always stop if DNS finds a result or will otherwise fallback to
    // the system resolver (and get whatever behavior is configured in
    // nsswitch.conf), so the only compatibility requirement is that `kDns`
    // entries are configured to return on success.
    if !are_actions_compatible(&specification.actions, &[(Status::Success, Action::Return)]) {
        record_incompatible_nsswitch_reason(
            histograms,
            IncompatibleNsswitchReason::BadDnsActions,
            Some(specification.service),
        );
        return false;
    }
    true
}

/// The readers of the service. They move to the [`ConfigReader`] when it is
/// made, and the work items share them.
struct Readers {
    resolv: Box<dyn LinuxResolvReader>,
    nsswitch: Box<dyn NsswitchHostsReader>,
    histograms: Histograms,
}

/// `DnsConfigServiceLinux::Watcher`: the three file watches, which report the
/// changes to the service.
pub struct LinuxWatcher {
    service: WeakDnsConfigService,
    resolv_watcher: Box<dyn FilePathWatcher>,
    nsswitch_watcher: Box<dyn FilePathWatcher>,
    hosts_watcher: Box<dyn FilePathWatcher>,
}

impl LinuxWatcher {
    /// `Watcher(service)`. The C++ base class stores the service, and the watch
    /// callbacks report to it.
    pub fn new(
        service: WeakDnsConfigService,
        resolv_watcher: Box<dyn FilePathWatcher>,
        nsswitch_watcher: Box<dyn FilePathWatcher>,
        hosts_watcher: Box<dyn FilePathWatcher>,
    ) -> Self {
        Self {
            service,
            resolv_watcher,
            nsswitch_watcher,
            hosts_watcher,
        }
    }

    /// `OnResolvFilePathWatcherChange(path, error)`.
    fn on_resolv_file_path_watcher_change(
        service: &WeakDnsConfigService,
        _path: &Path,
        error: bool,
    ) {
        Watcher::new(service.clone()).on_config_changed(!error);
    }

    /// `OnNsswitchFilePathWatcherChange(path, error)`.
    fn on_nsswitch_file_path_watcher_change(
        service: &WeakDnsConfigService,
        _path: &Path,
        error: bool,
    ) {
        Watcher::new(service.clone()).on_config_changed(!error);
    }

    /// `OnHostsFilePathWatcherChange(path, error)`.
    fn on_hosts_file_path_watcher_change(
        service: &WeakDnsConfigService,
        _path: &Path,
        error: bool,
    ) {
        Watcher::new(service.clone()).on_hosts_changed(!error);
    }
}

impl Watch for LinuxWatcher {
    /// `Watch()`. It tries all three watches, and returns false if one failed.
    /// Each failure is logged with `LOG(ERROR)` in C++, which is not ported.
    fn watch(&self) -> bool {
        let mut success = true;

        let service = self.service.clone();
        if !self.resolv_watcher.watch(
            Path::new(FILE_PATH_RESOLV),
            Box::new(move |path, error| {
                Self::on_resolv_file_path_watcher_change(&service, path, error);
            }),
        ) {
            // LOG(ERROR) << "DNS config (resolv.conf) watch failed to start."
            success = false;
        }

        let service = self.service.clone();
        if !self.nsswitch_watcher.watch(
            Path::new(FILE_PATH_NSSWITCH),
            Box::new(move |path, error| {
                Self::on_nsswitch_file_path_watcher_change(&service, path, error);
            }),
        ) {
            // LOG(ERROR) << "DNS nsswitch.conf watch failed to start."
            success = false;
        }

        let service = self.service.clone();
        if !self.hosts_watcher.watch(
            Path::new(FILE_PATH_HOSTS),
            Box::new(move |path, error| {
                Self::on_hosts_file_path_watcher_change(&service, path, error);
            }),
        ) {
            // LOG(ERROR) << "DNS hosts watch failed to start."
            success = false;
        }
        success
    }
}

/// A work item of the [`ConfigReader`]. It reads the resolver state and the
/// nsswitch configuration, and makes a [`DnsConfig`] from them. C++
/// `ConfigReader::WorkItem`.
struct ConfigWorkItem {
    readers: Rc<Readers>,
    /// `dns_config_`. The reply reads it.
    dns_config: Rc<RefCell<Option<DnsConfig>>>,
}

impl ConfigWorkItem {
    /// `WorkItem(resolv_reader, nsswitch_reader)`.
    fn new(readers: Rc<Readers>, dns_config: Rc<RefCell<Option<DnsConfig>>>) -> Self {
        Self {
            readers,
            dns_config,
        }
    }
}

impl WorkItem for ConfigWorkItem {
    /// `WorkItem::DoWork()`: makes the config. It records the UMA values of the
    /// C++ code.
    fn do_work(&mut self) {
        let mut dns_config = match self.readers.resolv.get_res_state() {
            Some(res) => convert_res_state_to_dns_config(&res),
            None => None,
        };

        if let Some(config) = dns_config.as_mut() {
            self.readers.histograms.record(
                RESOLV_COMPATIBLE_HISTOGRAM,
                i64::from(!config.unhandled_options),
            );

            // Override `fallback_period` value to match default setting on Windows.
            config.fallback_period = DNS_DEFAULT_FALLBACK_PERIOD;
        }

        if let Some(config) = dns_config.as_mut() {
            if !config.unhandled_options {
                let nsswitch_hosts = self.readers.nsswitch.read_and_parse_hosts();
                config.unhandled_options = !is_nsswitch_config_compatible(
                    &self.readers.histograms,
                    &nsswitch_hosts,
                    &*self.readers.resolv,
                );
                self.readers.histograms.record(
                    NSSWITCH_COMPATIBLE_HISTOGRAM,
                    i64::from(!config.unhandled_options),
                );
            }
        }

        *self.dns_config.borrow_mut() = dns_config;
    }

    fn followup_work(self: Box<Self>, closure: Box<dyn FnOnce(Box<dyn WorkItem>)>) {
        closure(self);
    }
}

/// The hooks of the [`ConfigReader`]: `CreateWorkItem` and `OnWorkFinished`.
struct ConfigReaderHooks {
    service: WeakDnsConfigService,
    readers: Rc<Readers>,
    /// The result of the work item made last. Work items run one at a time.
    pending: RefCell<Option<Rc<RefCell<Option<DnsConfig>>>>>,
}

impl SerialWorkerHooks for ConfigReaderHooks {
    /// `CreateWorkItem()`. The C++ code reuses one work item, so that it keeps
    /// the readers. Here the readers are shared, and each run gets a new item.
    fn create_work_item(&self) -> Box<dyn WorkItem> {
        let dns_config = Rc::new(RefCell::new(None));
        *self.pending.borrow_mut() = Some(Rc::clone(&dns_config));
        Box::new(ConfigWorkItem::new(Rc::clone(&self.readers), dns_config))
    }

    /// `OnWorkFinished(work_item)`: passes the config to the service. Returns
    /// false if no config was read.
    fn on_work_finished(&self, _work_item: Box<dyn WorkItem>) -> bool {
        let pending = self.pending.borrow_mut().take();
        let dns_config = match pending {
            Some(result) => result.borrow_mut().take(),
            None => None,
        };
        match dns_config {
            Some(config) => {
                if let Some(service) = self.service.upgrade() {
                    service.on_config_read(config);
                }
                true
            }
            // LOG(WARNING) << "Failed to read DnsConfig."
            None => false,
        }
    }
}

/// `DnsConfigServiceLinux::ConfigReader`: a [`SerialWorker`] that reads the
/// config. It reports to the service.
pub struct ConfigReader {
    worker: SerialWorker,
}

impl ConfigReader {
    /// `ConfigReader(service, resolv_reader, nsswitch_reader)`.
    fn new(queue: &'static TaskQueue, service: WeakDnsConfigService, readers: Rc<Readers>) -> Self {
        let hooks = Rc::new(ConfigReaderHooks {
            service,
            readers,
            pending: RefCell::new(None),
        });
        let pool: Rc<dyn ThreadPool> = Rc::new(QueueThreadPool::new(queue));
        Self {
            worker: SerialWorker::new(queue, pool, hooks, 0, None),
        }
    }

    /// `WorkNow()`: starts a read.
    fn work_now(&self) {
        self.worker.work_now();
    }

    /// `Cancel()`: no more reads are started.
    fn cancel(&self) {
        self.worker.cancel();
    }
}

/// The state of the service that the C++ class has as members.
struct PlatformState {
    /// `resolv_reader_`. It moves to the [`ConfigReader`].
    resolv_reader: Option<Box<dyn LinuxResolvReader>>,
    /// `nsswitch_reader_`. It moves to the [`ConfigReader`].
    nsswitch_reader: Option<Box<dyn NsswitchHostsReader>>,
    /// `config_reader_`.
    config_reader: Option<Rc<ConfigReader>>,
    /// `watcher_`.
    watcher: Option<Rc<LinuxWatcher>>,
}

/// `DnsConfigServiceLinux`: the Linux platform of [`DnsConfigService`]. It is
/// made with [`DnsConfigServiceLinux::create`].
pub struct DnsConfigServiceLinux {
    queue: &'static TaskQueue,
    histograms: Histograms,
    watcher_factory: FilePathWatcherFactory,
    state: RefCell<PlatformState>,
}

impl DnsConfigServiceLinux {
    /// `DnsConfigServiceLinux()` and `DnsConfigService(kFilePathHosts)`. It
    /// returns the service, which reads the HOSTS file at `/etc/hosts` and waits
    /// 50 ms after a change, and the platform, which the tests use to set the
    /// readers.
    ///
    /// The readers are the caller's. See the module documentation.
    pub fn create(
        queue: &'static TaskQueue,
        histograms: Histograms,
        idna: Rc<dyn Idna>,
        resolv_reader: Box<dyn LinuxResolvReader>,
        nsswitch_reader: Box<dyn NsswitchHostsReader>,
        watcher_factory: FilePathWatcherFactory,
    ) -> (DnsConfigService, Rc<DnsConfigServiceLinux>) {
        let platform = Rc::new(Self {
            queue,
            histograms,
            watcher_factory,
            state: RefCell::new(PlatformState {
                resolv_reader: Some(resolv_reader),
                nsswitch_reader: Some(nsswitch_reader),
                config_reader: None,
                watcher: None,
            }),
        });
        let handle: Rc<dyn DnsConfigServicePlatform> = platform.clone();
        let service = DnsConfigService::new(
            queue,
            PathBuf::from(FILE_PATH_HOSTS),
            Some(TimeDelta::from_millis(50)),
            idna,
            move |_service| handle,
        );
        (service, platform)
    }

    /// `set_resolv_reader_for_testing(resolv_reader)`. It must be called before
    /// the first read.
    pub fn set_resolv_reader_for_testing(&self, resolv_reader: Box<dyn LinuxResolvReader>) {
        let mut state = self.state.borrow_mut();
        debug_assert!(state.config_reader.is_none()); // Need to call before first read.
        state.resolv_reader = Some(resolv_reader);
    }

    /// `set_nsswitch_reader_for_testing(nsswitch_reader)`. It must be called
    /// before the first read.
    pub fn set_nsswitch_reader_for_testing(&self, nsswitch_reader: Box<dyn NsswitchHostsReader>) {
        let mut state = self.state.borrow_mut();
        debug_assert!(state.config_reader.is_none()); // Need to call before first read.
        state.nsswitch_reader = Some(nsswitch_reader);
    }

    /// `CreateReader()`: makes the [`ConfigReader`], which takes the readers.
    /// Returns the reader that exists afterwards, or `None` if the readers are
    /// gone, which the C++ `DCHECK`s.
    fn create_reader(
        &self,
        state: &mut PlatformState,
        service: &DnsConfigService,
    ) -> Option<Rc<ConfigReader>> {
        if let Some(reader) = &state.config_reader {
            return Some(Rc::clone(reader));
        }
        let (Some(resolv), Some(nsswitch)) =
            (state.resolv_reader.take(), state.nsswitch_reader.take())
        else {
            debug_assert!(false, "CreateReader without readers");
            return None;
        };
        let readers = Rc::new(Readers {
            resolv,
            nsswitch,
            histograms: self.histograms.clone(),
        });
        let reader = Rc::new(ConfigReader::new(self.queue, service.downgrade(), readers));
        state.config_reader = Some(Rc::clone(&reader));
        Some(reader)
    }
}

impl DnsConfigServicePlatform for DnsConfigServiceLinux {
    /// `ReadConfigNow()`.
    fn read_config_now(&self, service: &DnsConfigService) {
        let reader = {
            let mut state = self.state.borrow_mut();
            self.create_reader(&mut state, service)
        };
        if let Some(reader) = reader {
            reader.work_now();
        }
    }

    /// `StartWatching()`: creates the reader, and starts the three watches.
    fn start_watching(&self, service: &DnsConfigService) -> bool {
        let watcher = {
            let mut state = self.state.borrow_mut();
            // The C++ code `CreateReader()`s here, and `DCHECK`s that no reader
            // exists yet.
            self.create_reader(&mut state, service);
            let watcher = Rc::new(LinuxWatcher::new(
                service.downgrade(),
                (self.watcher_factory)(),
                (self.watcher_factory)(),
                (self.watcher_factory)(),
            ));
            state.watcher = Some(Rc::clone(&watcher));
            watcher
        };
        watcher.watch()
    }
}

impl Drop for DnsConfigServiceLinux {
    /// `~DnsConfigServiceLinux()`: cancels the reader.
    fn drop(&mut self) {
        let state = self.state.get_mut();
        if let Some(reader) = state.config_reader.take() {
            reader.cancel();
        }
    }
}

/// The real `/etc/nsswitch.conf`, read with `std::fs`. It is the default
/// `NsswitchReader` of the C++ `DnsConfigServiceLinux()` constructor.
pub struct SystemNsswitchFile;

impl NsswitchFile for SystemNsswitchFile {
    /// `base::ReadFileToStringWithMaxSize(kNsswitchPath, ..., max_size)`. It
    /// returns false with no contents if the file cannot be opened or read. It
    /// returns false with the first `max_size` bytes if the file is larger.
    fn read_with_max_size(&self, max_size: usize) -> (bool, Vec<u8>) {
        read_file_with_max_size(Path::new(FILE_PATH_NSSWITCH), max_size)
    }
}

/// `ReadFileToStringWithMaxSize` for a path. It reads at most `max_size + 1`
/// bytes, so that a larger file is seen without reading all of it.
fn read_file_with_max_size(path: &Path, max_size: usize) -> (bool, Vec<u8>) {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return (false, Vec::new());
    };
    let mut contents = Vec::new();
    let limit = (max_size as u64).saturating_add(1);
    if file.take(limit).read_to_end(&mut contents).is_err() {
        return (false, Vec::new());
    }
    if contents.len() > max_size {
        contents.truncate(max_size);
        return (false, contents);
    }
    (true, contents)
}

/// `DnsConfigService::CreateSystemService()` on Linux. The C++ code returns
/// `std::make_unique<DnsConfigServiceLinux>()`, whose default readers call
/// glibc `res_ninit` and read `/etc` through the C library. Safe Rust has no
/// binding for `res_ninit`, so the caller supplies the resolver state reader
/// and the file watcher factory. The nsswitch file is read with
/// [`SystemNsswitchFile`].
///
/// The service reads `/etc/hosts`, as [`DnsConfigServiceLinux::create`] does.
/// The return value is the same pair as [`DnsConfigServiceLinux::create`].
pub fn create_system_service(
    queue: &'static TaskQueue,
    histograms: Histograms,
    idna: Rc<dyn Idna>,
    resolv_reader: Box<dyn LinuxResolvReader>,
    watcher_factory: FilePathWatcherFactory,
) -> (DnsConfigService, Rc<DnsConfigServiceLinux>) {
    let nsswitch = NsswitchReader::new(SystemNsswitchFile, histograms.clone());
    DnsConfigServiceLinux::create(
        queue,
        histograms,
        idna,
        resolv_reader,
        Box::new(nsswitch),
        watcher_factory,
    )
}

#[cfg(test)]
mod tests;
