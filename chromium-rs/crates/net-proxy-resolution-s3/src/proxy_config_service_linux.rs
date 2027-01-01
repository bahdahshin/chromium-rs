// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_service_linux.{h,cc}`.
//!
//! The service reads the system proxy settings from environment variables,
//! from GSettings (GNOME and derivatives) or from `kioslaverc` files (KDE).
//! It is single threaded in this port. Where the C++ posts a task to the glib
//! thread, the notification thread or the main thread, the port posts it to
//! the [`SequencedTaskRunner`] that the caller passes in, so a test can run
//! the posted tasks with `TaskQueue::run_until_idle`.
//!
//! The C++ `base::OneShotTimer` of the debounced notifications runs on the
//! [`TaskQueue`] that [`ProxyConfigServiceLinux::timer_queue`] returns.
//!
//! The GIO and inotify calls are traits: [`GSettingsBackend`] and
//! [`InotifyBackend`]. Without them the GNOME and KDE settings are not read.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::SystemTime;

use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::{ProxyDeps, ProxyServer, Scheme};
use net_base_s2::proxy_string_util::{proxy_uri_to_proxy_chain, proxy_uri_to_proxy_server};
use net_base_s4::scheme_host_port_matcher_rule::{
    from_untrimmed_raw_string, SchemeHostPortMatcherHostnamePatternRule, SchemeHostPortMatcherRule,
};
use net_log_s1::network_traffic_annotation::{
    MutableNetworkTrafficAnnotationTag, NetworkTrafficAnnotationTag,
};
use net_proxy_resolution_s1::proxy_config::{ProxyConfig, ProxyRulesType};
use net_proxy_resolution_s1::proxy_config_service::{
    ConfigAvailability, ProxyConfigService, ProxyConfigServiceObserver,
};
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
use net_proxy_resolution_s1::proxy_host_matching_rules::ProxyHostMatchingRules;
use url_s2::gurl::GURL;

use crate::xdg_util::{
    get_desktop_environment, DesktopEnvironment, Environment, ProcessEnvironment,
};

/// `SettingGetter::BUFFER_SIZE`: the buffer size of the implementations that
/// read files. The tests construct inputs of this size.
pub const SETTING_GETTER_BUFFER_SIZE: usize = 512;

/// `kDebounceTimeoutMilliseconds`.
const DEBOUNCE_TIMEOUT_MILLISECONDS: i64 = 250;

/// `kProxyGSettingsSchema`.
const PROXY_GSETTINGS_SCHEMA: &str = "org.gnome.system.proxy";

/// The task runner of the C++ `base::SequencedTaskRunner` and
/// `base::SingleThreadTaskRunner`, with the calls this file makes.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask`: the task runs later, on this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

impl SequencedTaskRunner for TaskQueue {
    fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        let _: TaskId = self.post(task);
    }
}

/// `ProxyConfigServiceLinux::Delegate::StringSetting` and
/// `SettingGetter::StringSetting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StringSetting {
    ProxyMode,
    ProxyAutoconfUrl,
    ProxyHttpHost,
    ProxyHttpsHost,
    ProxyFtpHost,
    ProxySocksHost,
}

/// `SettingGetter::BoolSetting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoolSetting {
    ProxyUseHttpProxy,
    ProxyUseSameProxy,
    ProxyUseAuthentication,
}

/// `SettingGetter::IntSetting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IntSetting {
    ProxyHttpPort,
    ProxyHttpsPort,
    ProxyFtpPort,
    ProxySocksPort,
}

/// `SettingGetter::StringListSetting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StringListSetting {
    ProxyIgnoreHosts,
}

/// `SettingGetter::HostSettingToPortSetting`: the port setting of a host
/// setting. Any other key is a `NOTREACHED`.
///
/// # Panics
///
/// Panics if `host` is not one of the four host settings.
pub fn host_setting_to_port_setting(host: StringSetting) -> IntSetting {
    match host {
        StringSetting::ProxyHttpHost => IntSetting::ProxyHttpPort,
        StringSetting::ProxyHttpsHost => IntSetting::ProxyHttpsPort,
        StringSetting::ProxyFtpHost => IntSetting::ProxyFtpPort,
        StringSetting::ProxySocksHost => IntSetting::ProxySocksPort,
        StringSetting::ProxyMode | StringSetting::ProxyAutoconfUrl => {
            panic!("HostSettingToPortSetting: not a host setting")
        }
    }
}

/// `ProxyConfigServiceLinux::SettingGetter`: where the settings come from.
pub trait SettingGetter {
    /// `Init`: obtains the client or simulates one. Returns true on success.
    /// Must be called before the other methods, and on the glib thread.
    fn init(&mut self, glib_task_runner: Rc<dyn SequencedTaskRunner>) -> bool;

    /// `ShutDown`: releases the client, clears the cached directories and
    /// stops notifications.
    fn shut_down(&mut self);

    /// `SetUpNotifications`: requests the change notifications, which call
    /// `OnCheckProxyConfigSettings` on the delegate. Returns true on success.
    fn set_up_notifications(&mut self, delegate: Weak<Delegate>) -> bool;

    /// `GetNotificationTaskRunner`: the runner that the notifications run on.
    /// `None` if it does not matter.
    fn get_notification_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>>;

    /// `GetString`: stores the value in `result`. Returns false if the key is
    /// unset or on error.
    fn get_string(&self, key: StringSetting, result: &mut String) -> bool;

    /// `GetBool`.
    fn get_bool(&self, key: BoolSetting, result: &mut bool) -> bool;

    /// `GetInt`.
    fn get_int(&self, key: IntSetting, result: &mut i32) -> bool;

    /// `GetStringList`.
    fn get_string_list(&self, key: StringListSetting, result: &mut Vec<String>) -> bool;

    /// `BypassListIsReversed`: KDE-specific. True if the bypass list is a
    /// proxy allow list rather than a block list.
    fn bypass_list_is_reversed(&self) -> bool;

    /// `UseSuffixMatching`: true if bypass rules use plain string suffix
    /// matches on the host.
    fn use_suffix_matching(&self) -> bool;
}

/// `g_settings` of GIO, with the calls this file makes.
pub trait GSettingsClient {
    /// `g_settings_get_child`.
    fn get_child(&self, name: &str) -> Option<Rc<dyn GSettingsClient>>;

    /// `g_settings_get_string`. `None` if the value cannot be read.
    fn get_string(&self, key: &str) -> Option<String>;

    /// `g_settings_get_boolean`.
    fn get_boolean(&self, key: &str) -> bool;

    /// `g_settings_get_int`.
    fn get_int(&self, key: &str) -> i32;

    /// `g_settings_get_strv`. `None` if the value cannot be read.
    fn get_strv(&self, key: &str) -> Option<Vec<String>>;

    /// `g_signal_connect(..., "changed", ...)`: the callback receives the name
    /// of the changed key.
    fn connect_changed(&self, callback: Box<dyn Fn(&str)>);
}

/// `ui::GSettingsNew` and the GIO library.
pub trait GSettingsBackend {
    /// `ui::GSettingsNew(schema)`: `None` if the schema is not installed.
    fn new_client(&self, schema: &str) -> Option<Rc<dyn GSettingsClient>>;
}

/// The reads of an inotify file descriptor, with the errors this file tells
/// apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InotifyEnd {
    /// `read` failed with `EAGAIN`: no more events.
    WouldBlock,
    /// `read` returned 0, or failed with `EINVAL`: the watcher is not usable.
    Invalid,
    /// `read` failed with another error.
    Other,
}

/// The size of `struct inotify_event` before its name: `wd`, `mask`, `cookie`
/// and `len`, four 32-bit fields.
const INOTIFY_EVENT_HEADER_SIZE: usize = 16;

/// The names of the events in a buffer that `read` filled from an inotify file
/// descriptor, in order. Each event is a `struct inotify_event` followed by a
/// name of `len` bytes, which is padded with NUL bytes. The name is the text up
/// to the first NUL byte.
///
/// # Panics
///
/// Panics if an event is not whole in the buffer, as the `CHECK_LE` calls of
/// `OnChangeNotification` do.
pub fn inotify_event_names(buffer: &[u8]) -> Vec<Vec<u8>> {
    let mut names = Vec::new();
    let mut pos = 0;
    while pos < buffer.len() {
        assert!(
            pos + INOTIFY_EVENT_HEADER_SIZE <= buffer.len(),
            "inotify event header is not whole in the buffer"
        );
        let header = &buffer[pos..pos + INOTIFY_EVENT_HEADER_SIZE];
        let len = u32::from_ne_bytes([header[12], header[13], header[14], header[15]]) as usize;
        let name_start = pos + INOTIFY_EVENT_HEADER_SIZE;
        let name_end = name_start
            .checked_add(len)
            .filter(|end| *end <= buffer.len());
        let Some(name_end) = name_end else {
            panic!("inotify event name is not whole in the buffer");
        };
        let name = &buffer[name_start..name_end];
        let text_len = name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(name.len());
        names.push(name[..text_len].to_vec());
        pos = name_end;
    }
    names
}

/// An inotify file descriptor that is non-blocking, with the calls of this
/// file.
pub trait InotifyWatcher {
    /// `inotify_add_watch(fd, dir, IN_MODIFY | IN_MOVED_TO)`: true on success.
    fn add_watch(&mut self, dir: &Path) -> bool;

    /// Reads events until `read` stops returning events. Returns the names of
    /// the events, in order, and why the reading stopped. An implementation
    /// passes the bytes that `read` returns to [`inotify_event_names`].
    fn read_events(&mut self) -> (Vec<Vec<u8>>, InotifyEnd);

    /// `FileDescriptorWatcher::WatchReadable`: `callback` runs when the file
    /// descriptor is readable. Replaces the earlier callback.
    fn watch_readable(&mut self, callback: Box<dyn Fn()>);
}

/// `inotify_init` and `base::SetNonBlocking`.
pub trait InotifyBackend {
    /// Creates a non-blocking inotify file descriptor. `None` if that fails.
    fn create(&self) -> Option<Box<dyn InotifyWatcher>>;
}

/// The platform services that the default setting getters use. A missing
/// service leaves its desktop without a setting getter.
#[derive(Clone, Default)]
pub struct Backends {
    /// GIO, for GNOME and its derivatives.
    pub gsettings: Option<Rc<dyn GSettingsBackend>>,
    /// inotify, for KDE.
    pub inotify: Option<Rc<dyn InotifyBackend>>,
}

/// `ProxyConfigServiceLinux::Delegate`: the substance of the service. It is
/// shared, because the notifications hold a `Weak` reference to it.
pub struct Delegate {
    env_var_getter: Rc<dyn Environment>,
    deps: Rc<dyn ProxyDeps>,
    timer: Rc<TaskQueue>,
    setting_getter: RefCell<Option<Box<dyn SettingGetter>>>,
    cached_config: RefCell<Option<ProxyConfigWithAnnotation>>,
    reference_config: RefCell<Option<ProxyConfigWithAnnotation>>,
    glib_task_runner: RefCell<Option<Rc<dyn SequencedTaskRunner>>>,
    main_task_runner: RefCell<Option<Rc<dyn SequencedTaskRunner>>>,
    observers: ObserverList<dyn ProxyConfigServiceObserver>,
    traffic_annotation: Cell<MutableNetworkTrafficAnnotationTag>,
}

impl Delegate {
    /// `Delegate(env, setting_getter, traffic_annotation)`. If `setting_getter`
    /// is `None`, the getter is chosen from the desktop environment.
    fn new(
        env_var_getter: Rc<dyn Environment>,
        setting_getter: Option<Box<dyn SettingGetter>>,
        traffic_annotation: Option<NetworkTrafficAnnotationTag>,
        deps: Rc<dyn ProxyDeps>,
        timer: Rc<TaskQueue>,
        backends: &Backends,
    ) -> Rc<Delegate> {
        let mut annotation = MutableNetworkTrafficAnnotationTag::default();
        if let Some(tag) = traffic_annotation {
            annotation = MutableNetworkTrafficAnnotationTag::from(tag);
        }
        let mut chosen = setting_getter;
        if chosen.is_none() {
            chosen = match get_desktop_environment(env_var_getter.as_ref()) {
                DesktopEnvironment::Cinnamon
                | DesktopEnvironment::Deepin
                | DesktopEnvironment::Gnome
                | DesktopEnvironment::Pantheon
                | DesktopEnvironment::Ukui
                | DesktopEnvironment::Unity
                | DesktopEnvironment::Cosmic => match &backends.gsettings {
                    Some(gsettings) => {
                        let getter = SettingGetterImplGSettings::new(
                            Rc::clone(gsettings),
                            Rc::clone(&timer),
                        );
                        if getter.check_version() {
                            Some(Box::new(getter) as Box<dyn SettingGetter>)
                        } else {
                            None
                        }
                    }
                    None => None,
                },
                DesktopEnvironment::Kde3
                | DesktopEnvironment::Kde4
                | DesktopEnvironment::Kde5
                | DesktopEnvironment::Kde6 => match &backends.inotify {
                    Some(inotify) => Some(Box::new(SettingGetterImplKDE::new(
                        Rc::clone(&env_var_getter),
                        Rc::clone(inotify),
                        Rc::clone(&timer),
                    )) as Box<dyn SettingGetter>),
                    None => None,
                },
                DesktopEnvironment::Xfce | DesktopEnvironment::Lxqt | DesktopEnvironment::Other => {
                    None
                }
            };
        }
        Rc::new(Delegate {
            env_var_getter,
            deps,
            timer,
            setting_getter: RefCell::new(chosen),
            cached_config: RefCell::new(None),
            reference_config: RefCell::new(None),
            glib_task_runner: RefCell::new(None),
            main_task_runner: RefCell::new(None),
            observers: ObserverList::default(),
            traffic_annotation: Cell::new(annotation),
        })
    }

    /// `SetUpAndFetchInitialConfig`: synchronously obtains the configuration,
    /// and sets up change notifications when `main_task_runner` is given.
    pub fn set_up_and_fetch_initial_config(
        self: &Rc<Self>,
        glib_task_runner: Rc<dyn SequencedTaskRunner>,
        main_task_runner: Option<Rc<dyn SequencedTaskRunner>>,
        traffic_annotation: NetworkTrafficAnnotationTag,
    ) {
        self.traffic_annotation
            .set(MutableNetworkTrafficAnnotationTag::from(traffic_annotation));
        *self.glib_task_runner.borrow_mut() = Some(Rc::clone(&glib_task_runner));
        *self.main_task_runner.borrow_mut() = main_task_runner.clone();
        if main_task_runner.is_none() {
            // VLOG(1): monitoring of proxy setting changes is disabled.
        }
        *self.cached_config.borrow_mut() = None;

        let init_ok = match self.setting_getter.borrow_mut().as_mut() {
            Some(getter) => getter.init(glib_task_runner),
            None => false,
        };
        if init_ok {
            let from_settings = self.get_config_from_settings();
            *self.cached_config.borrow_mut() = from_settings;
        }

        let has_cached = self.cached_config.borrow().is_some();
        if has_cached {
            // reference_config_ = cached_config_.
            let copy = self
                .cached_config
                .borrow()
                .as_ref()
                .map(|config| copy_config_with_annotation(self.deps.as_ref(), config));
            *self.reference_config.borrow_mut() = copy;
            if main_task_runner.is_some() {
                let required_loop = self.notification_task_runner();
                let runs_here = match &required_loop {
                    None => true,
                    Some(loop_) => loop_.runs_tasks_in_current_sequence(),
                };
                if runs_here {
                    self.set_up_notifications();
                } else if let Some(loop_) = required_loop {
                    let delegate = Rc::clone(self);
                    loop_.post_task(Box::new(move || delegate.set_up_notifications()));
                }
            }
        }

        if self.cached_config.borrow().is_none() {
            let from_env = self.get_config_from_env();
            *self.cached_config.borrow_mut() = from_env;
        }
    }

    /// `SetUpNotifications`: asks the getter for change notifications.
    fn set_up_notifications(self: &Rc<Self>) {
        let ok = match self.setting_getter.borrow_mut().as_mut() {
            Some(getter) => getter.set_up_notifications(Rc::downgrade(self)),
            None => false,
        };
        if !ok {
            // LOG(ERROR): unable to set up proxy configuration change
            // notifications.
        }
    }

    /// The notification task runner of the getter, or `None`.
    fn notification_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
        self.setting_getter
            .borrow()
            .as_ref()
            .and_then(|getter| getter.get_notification_task_runner())
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn ProxyConfigServiceObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn ProxyConfigServiceObserver>) {
        self.observers.remove(observer);
    }

    /// `GetLatestProxyConfig`: always valid. Falls back to direct.
    pub fn get_latest_proxy_config(
        &self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        *config = get_config_or_direct(self.deps.as_ref(), self.cached_config.borrow().as_ref());
        ConfigAvailability::Valid
    }

    /// `OnCheckProxyConfigSettings`: reads the settings again. If they
    /// changed, posts `SetNewProxyConfig` to the main runner.
    pub fn on_check_proxy_config_settings(self: &Rc<Self>) {
        let new_config = self.get_config_from_settings();
        let changed = {
            let reference = self.reference_config.borrow();
            match (&new_config, reference.as_ref()) {
                (None, None) => false,
                (Some(new), Some(old)) => !new.value().equals(old.value()),
                _ => true,
            }
        };
        if changed {
            if let Some(main) = self.main_task_runner.borrow().clone() {
                let delegate = Rc::clone(self);
                let config_copy = new_config
                    .as_ref()
                    .map(|config| copy_config_with_annotation(self.deps.as_ref(), config));
                main.post_task(Box::new(move || delegate.set_new_proxy_config(config_copy)));
            }
            *self.reference_config.borrow_mut() = new_config;
        }
        // Otherwise VLOG(1): detected no-op change to proxy settings.
    }

    /// `SetNewProxyConfig`: stores the config and notifies the observers.
    fn set_new_proxy_config(self: &Rc<Self>, new_config: Option<ProxyConfigWithAnnotation>) {
        *self.cached_config.borrow_mut() = new_config;
        let config = get_config_or_direct(self.deps.as_ref(), self.cached_config.borrow().as_ref());
        self.observers.notify(|observer| {
            observer.on_proxy_config_changed(&config, ConfigAvailability::Valid);
        });
    }

    /// `PostDestroyTask`: runs `OnDestroy` on the notification runner.
    pub fn post_destroy_task(self: &Rc<Self>) {
        if self.setting_getter.borrow().is_none() {
            return;
        }
        let shutdown_loop = self.notification_task_runner();
        let runs_here = match &shutdown_loop {
            None => true,
            Some(loop_) => loop_.runs_tasks_in_current_sequence(),
        };
        if runs_here {
            self.on_destroy();
        } else if let Some(loop_) = shutdown_loop {
            let delegate = Rc::clone(self);
            loop_.post_task(Box::new(move || delegate.on_destroy()));
        }
    }

    /// `OnDestroy`: stops the change notifications.
    fn on_destroy(&self) {
        if let Some(getter) = self.setting_getter.borrow_mut().as_mut() {
            getter.shut_down();
        }
    }

    /// `GetProxyFromEnvVarForScheme`.
    fn get_proxy_from_env_var_for_scheme(
        &self,
        variable: &str,
        scheme: Scheme,
        result_chain: &mut ProxyChain,
    ) -> bool {
        let env_value = match self.env_var_getter.get_var(variable) {
            Some(value) if !value.is_empty() => value,
            _ => return false,
        };
        let fixed_host = fixup_proxy_host_scheme(scheme, env_value);
        let proxy_chain =
            proxy_uri_to_proxy_chain(self.deps.as_ref(), &fixed_host, Scheme::Http, false);
        if proxy_chain.is_valid() && (proxy_chain.is_direct() || proxy_chain.is_single_proxy()) {
            *result_chain = proxy_chain;
            return true;
        }
        // LOG(ERROR): failed to parse environment variable.
        false
    }

    /// `GetProxyFromEnvVar`: the scheme is HTTP.
    fn get_proxy_from_env_var(&self, variable: &str, result_chain: &mut ProxyChain) -> bool {
        self.get_proxy_from_env_var_for_scheme(variable, Scheme::Http, result_chain)
    }

    /// `GetConfigFromEnv`.
    fn get_config_from_env(&self) -> Option<ProxyConfigWithAnnotation> {
        let mut config = ProxyConfig::new();
        let annotation = self.traffic_annotation.get().to_tag();

        if let Some(auto_proxy) = self.env_var_getter.get_var("auto_proxy") {
            if auto_proxy.is_empty() {
                config.set_auto_detect(true);
            } else {
                config.set_pac_url(url_parse_s1::gurl(&auto_proxy));
            }
            return Some(ProxyConfigWithAnnotation::new(config, annotation));
        }

        let mut proxy_chain = ProxyChain::new();
        if self.get_proxy_from_env_var("all_proxy", &mut proxy_chain) {
            config.proxy_rules_mut().ty = ProxyRulesType::ProxyList;
            config
                .proxy_rules_mut()
                .single_proxies
                .set_single_proxy_chain(proxy_chain.clone());
        } else {
            let have_http = self.get_proxy_from_env_var("http_proxy", &mut proxy_chain);
            if have_http {
                config
                    .proxy_rules_mut()
                    .proxies_for_http
                    .set_single_proxy_chain(proxy_chain.clone());
            }
            let have_https = self.get_proxy_from_env_var("https_proxy", &mut proxy_chain);
            if have_https {
                config
                    .proxy_rules_mut()
                    .proxies_for_https
                    .set_single_proxy_chain(proxy_chain.clone());
            }
            let have_ftp = self.get_proxy_from_env_var("ftp_proxy", &mut proxy_chain);
            if have_ftp {
                config
                    .proxy_rules_mut()
                    .proxies_for_ftp
                    .set_single_proxy_chain(proxy_chain.clone());
            }
            if have_http || have_https || have_ftp {
                config.proxy_rules_mut().ty = ProxyRulesType::ProxyListPerScheme;
            }
        }

        if config.proxy_rules().empty() {
            let mut scheme = Scheme::Socks5;
            if self.env_var_getter.get_var("SOCKS_VERSION").as_deref() == Some("4") {
                scheme = Scheme::Socks4;
            }
            if self.get_proxy_from_env_var_for_scheme("SOCKS_SERVER", scheme, &mut proxy_chain) {
                config.proxy_rules_mut().ty = ProxyRulesType::ProxyList;
                config
                    .proxy_rules_mut()
                    .single_proxies
                    .set_single_proxy_chain(proxy_chain);
            }
        }

        let no_proxy = self.env_var_getter.get_var("no_proxy").unwrap_or_default();
        if config.proxy_rules().empty() {
            return if !no_proxy.is_empty() {
                Some(ProxyConfigWithAnnotation::new(config, annotation))
            } else {
                None
            };
        }

        let rules = config.proxy_rules_mut();
        let parser = |raw: &str| parse_rule(self.deps.as_ref(), raw);
        rules.bypass_rules.parse_from_string(&no_proxy, &parser);
        rewrite_rules_for_suffix_matching(&mut rules.bypass_rules);
        Some(ProxyConfigWithAnnotation::new(config, annotation))
    }

    /// `GetProxyFromSettings`.
    fn get_proxy_from_settings(
        &self,
        host_key: StringSetting,
        result_server: &mut ProxyServer,
    ) -> bool {
        let getter_guard = self.setting_getter.borrow();
        let Some(getter) = getter_guard.as_ref() else {
            return false;
        };
        let mut host = String::new();
        if !getter.get_string(host_key, &mut host) || host.is_empty() {
            return false;
        }
        let mut port = 0;
        let port_key = host_setting_to_port_setting(host_key);
        getter.get_int(port_key, &mut port);
        if port != 0 {
            host.push(':');
            host.push_str(&port.to_string());
        }
        let scheme = if host_key == StringSetting::ProxySocksHost {
            Scheme::Socks5
        } else {
            Scheme::Http
        };
        let host = fixup_proxy_host_scheme(scheme, host);
        let proxy_server =
            proxy_uri_to_proxy_server(self.deps.as_ref(), &host, Scheme::Http, false);
        if proxy_server.is_valid() {
            *result_server = proxy_server;
            return true;
        }
        false
    }

    /// `GetConfigFromSettings`.
    fn get_config_from_settings(&self) -> Option<ProxyConfigWithAnnotation> {
        let annotation = self.traffic_annotation.get().to_tag();
        let mut config = ProxyConfig::new();
        config.set_from_system(true);

        let getter_guard = self.setting_getter.borrow();
        let getter = getter_guard.as_ref()?;

        let mut mode = String::new();
        if !getter.get_string(StringSetting::ProxyMode, &mut mode) {
            return None;
        }
        if mode == "none" {
            return Some(ProxyConfigWithAnnotation::new(config, annotation));
        }
        if mode == "auto" {
            let mut pac_url_str = String::new();
            if getter.get_string(StringSetting::ProxyAutoconfUrl, &mut pac_url_str)
                && !pac_url_str.is_empty()
            {
                if pac_url_str.starts_with('/') {
                    pac_url_str = format!("file://{pac_url_str}");
                }
                let pac_url: GURL = url_parse_s1::gurl(&pac_url_str);
                if !pac_url.is_valid() {
                    return None;
                }
                config.set_pac_url(pac_url);
                return Some(ProxyConfigWithAnnotation::new(config, annotation));
            }
            config.set_auto_detect(true);
            return Some(ProxyConfigWithAnnotation::new(config, annotation));
        }
        if mode != "manual" {
            return None;
        }

        let mut use_http_proxy = false;
        if getter.get_bool(BoolSetting::ProxyUseHttpProxy, &mut use_http_proxy) && !use_http_proxy {
            return Some(ProxyConfigWithAnnotation::new(config, annotation));
        }

        let mut same_proxy = false;
        getter.get_bool(BoolSetting::ProxyUseSameProxy, &mut same_proxy);
        drop(getter_guard);

        let mut proxy_for_http = ProxyServer::default();
        let mut proxy_for_https = ProxyServer::default();
        let mut proxy_for_ftp = ProxyServer::default();
        let mut socks_proxy = ProxyServer::default();
        let mut num_proxies_specified = 0;
        if self.get_proxy_from_settings(StringSetting::ProxyHttpHost, &mut proxy_for_http) {
            num_proxies_specified += 1;
        }
        if self.get_proxy_from_settings(StringSetting::ProxyHttpsHost, &mut proxy_for_https) {
            num_proxies_specified += 1;
        }
        if self.get_proxy_from_settings(StringSetting::ProxyFtpHost, &mut proxy_for_ftp) {
            num_proxies_specified += 1;
        }
        if self.get_proxy_from_settings(StringSetting::ProxySocksHost, &mut socks_proxy) {
            num_proxies_specified += 1;
        }

        if same_proxy {
            if proxy_for_http.is_valid() {
                let rules = config.proxy_rules_mut();
                rules.ty = ProxyRulesType::ProxyList;
                rules.single_proxies.set_single_proxy_server(proxy_for_http);
            }
        } else if num_proxies_specified > 0 {
            if socks_proxy.is_valid() && num_proxies_specified == 1 {
                let rules = config.proxy_rules_mut();
                rules.ty = ProxyRulesType::ProxyList;
                rules.single_proxies.set_single_proxy_server(socks_proxy);
            } else {
                let rules = config.proxy_rules_mut();
                rules.ty = ProxyRulesType::ProxyListPerScheme;
                rules
                    .proxies_for_http
                    .set_single_proxy_server(proxy_for_http);
                rules
                    .proxies_for_https
                    .set_single_proxy_server(proxy_for_https);
                rules.proxies_for_ftp.set_single_proxy_server(proxy_for_ftp);
                rules.fallback_proxies.set_single_proxy_server(socks_proxy);
            }
        }

        if config.proxy_rules().empty() {
            return None;
        }

        let getter_guard = self.setting_getter.borrow();
        let getter = getter_guard.as_ref()?;
        let mut use_auth = false;
        getter.get_bool(BoolSetting::ProxyUseAuthentication, &mut use_auth);
        if use_auth {
            // LOG(WARNING): proxy authentication parameters ignored.
        }

        let mut ignore_hosts_list: Vec<String> = Vec::new();
        let parser = |raw: &str| parse_rule(self.deps.as_ref(), raw);
        let rules = config.proxy_rules_mut();
        rules.bypass_rules.clear();
        if getter.get_string_list(StringListSetting::ProxyIgnoreHosts, &mut ignore_hosts_list) {
            for rule in &ignore_hosts_list {
                rules.bypass_rules.add_rule_from_string(rule, &parser);
            }
        }
        if getter.use_suffix_matching() {
            rewrite_rules_for_suffix_matching(&mut rules.bypass_rules);
        }
        rules.reverse_bypass = getter.bypass_list_is_reversed();
        Some(ProxyConfigWithAnnotation::new(config, annotation))
    }
}

/// The rule parser of the proxy host matching rules, with the URL authority
/// parser of `deps`.
fn parse_rule(deps: &dyn ProxyDeps, raw: &str) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    from_untrimmed_raw_string(&FeatureList::default(), deps, raw)
}

/// `RewriteRulesForSuffixMatching`.
fn rewrite_rules_for_suffix_matching(out: &mut ProxyHostMatchingRules) {
    for index in 0..out.rules().len() {
        let replacement = {
            let rule = &out.rules()[index];
            if !rule.is_hostname_pattern_rule() {
                continue;
            }
            suffix_matching_rule(rule.as_ref())
        };
        if let Some(replacement) = replacement {
            out.replace_rule(index, replacement);
        }
    }
}

/// `SchemeHostPortMatcherHostnamePatternRule::GenerateSuffixMatchingRule`, for
/// a rule behind the trait object. The trait has no such method, so the rule
/// is rebuilt from its text, which is `[scheme://]pattern[:port]` as its
/// `to_string` gives it. A hostname pattern has no `:`, so the port is the text
/// after the last `:`. The rule is the same, with a `*` in front of the pattern
/// if it has none.
fn suffix_matching_rule(
    rule: &dyn SchemeHostPortMatcherRule,
) -> Option<Box<dyn SchemeHostPortMatcherRule>> {
    let text = rule.to_string();
    let (scheme, rest) = match text.find("://") {
        Some(position) => (&text[..position], &text[position + 3..]),
        None => ("", text.as_str()),
    };
    let (pattern, port) = match rest.rfind(':') {
        Some(position) => {
            let port = rest[position + 1..].parse::<i32>().ok()?;
            (&rest[..position], port)
        }
        None => (rest, -1),
    };
    let generated = if pattern.starts_with('*') {
        pattern.to_string()
    } else {
        format!("*{pattern}")
    };
    Some(Box::new(SchemeHostPortMatcherHostnamePatternRule::new(
        scheme, &generated, port,
    )))
}

/// `FixupProxyHostScheme`.
pub(crate) fn fixup_proxy_host_scheme(mut scheme: Scheme, mut host: String) -> String {
    if scheme == Scheme::Socks5 && starts_with_ignore_ascii_case(&host, "socks4://") {
        scheme = Scheme::Socks4;
    }
    if let Some(colon) = host.find("://") {
        host = host[colon + 3..].to_string();
    }
    if let Some(at_sign) = host.find('@') {
        // LOG(WARNING): proxy authentication parameters ignored.
        host = host[at_sign + 1..].to_string();
    }
    if scheme == Scheme::Socks4 {
        host = format!("socks4://{host}");
    } else if scheme == Scheme::Socks5 {
        host = format!("socks5://{host}");
    }
    if host.ends_with('/') {
        host.pop();
    }
    host
}

/// `base::StartsWith(..., CompareCase::INSENSITIVE_ASCII)`.
fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// `GetConfigOrDirect`: the config, or a direct config from the system.
fn get_config_or_direct(
    deps: &dyn ProxyDeps,
    optional_config: Option<&ProxyConfigWithAnnotation>,
) -> ProxyConfigWithAnnotation {
    if let Some(config) = optional_config {
        return copy_config_with_annotation(deps, config);
    }
    let mut config = ProxyConfig::create_direct();
    config.set_from_system(true);
    ProxyConfigWithAnnotation::new(
        config,
        ProxyConfigWithAnnotation::create_direct().traffic_annotation(),
    )
}

/// A copy of a config that this file builds: the system flags, the PAC
/// settings and the proxy rules. The bypass rules are copied by their text.
fn copy_config_with_annotation(
    deps: &dyn ProxyDeps,
    source: &ProxyConfigWithAnnotation,
) -> ProxyConfigWithAnnotation {
    let src = source.value();
    let mut config = ProxyConfig::new();
    config.set_from_system(src.from_system());
    config.set_auto_detect(src.auto_detect());
    if src.has_pac_url() {
        config.set_pac_url(src.pac_url().clone());
    }
    config.set_pac_mandatory(src.pac_mandatory());
    let src_rules = src.proxy_rules();
    let rules = config.proxy_rules_mut();
    rules.ty = src_rules.ty;
    rules.single_proxies = src_rules.single_proxies.clone();
    rules.proxies_for_http = src_rules.proxies_for_http.clone();
    rules.proxies_for_https = src_rules.proxies_for_https.clone();
    rules.proxies_for_ftp = src_rules.proxies_for_ftp.clone();
    rules.fallback_proxies = src_rules.fallback_proxies.clone();
    let parser = |raw: &str| parse_rule(deps, raw);
    rules
        .bypass_rules
        .copy_from(&src_rules.bypass_rules, &parser);
    rules.reverse_bypass = src_rules.reverse_bypass;
    ProxyConfigWithAnnotation::new(config, source.traffic_annotation())
}

/// `base::Environment`, in the `Rc` that the delegate and the getters share.
pub type SharedEnvironment = Rc<dyn Environment>;

/// Restarts the debounce timer: cancels the pending run and posts `fire`
/// after the debounce delay.
fn restart_debounce(
    timer: &TaskQueue,
    slot: &RefCell<Option<TaskId>>,
    fire: impl FnOnce() + 'static,
) {
    if let Some(id) = slot.borrow_mut().take() {
        timer.cancel(id);
    }
    let id = timer.post_delayed(TimeDelta::from_millis(DEBOUNCE_TIMEOUT_MILLISECONDS), fire);
    *slot.borrow_mut() = Some(id);
}

/// `SettingGetterImplGSettings`.
pub struct SettingGetterImplGSettings {
    backend: Rc<dyn GSettingsBackend>,
    core: Rc<GSettingsCore>,
}

/// The state that the GSettings change callbacks reach.
struct GSettingsCore {
    timer: Rc<TaskQueue>,
    debounce: RefCell<Option<TaskId>>,
    notify_delegate: RefCell<Weak<Delegate>>,
    task_runner: RefCell<Option<Rc<dyn SequencedTaskRunner>>>,
    client: RefCell<Option<Rc<dyn GSettingsClient>>>,
    http_client: RefCell<Option<Rc<dyn GSettingsClient>>>,
    https_client: RefCell<Option<Rc<dyn GSettingsClient>>>,
    ftp_client: RefCell<Option<Rc<dyn GSettingsClient>>>,
    socks_client: RefCell<Option<Rc<dyn GSettingsClient>>>,
}

impl GSettingsCore {
    /// `OnDebouncedNotification`.
    fn on_debounced_notification(&self) {
        let delegate = self.notify_delegate.borrow().upgrade();
        match delegate {
            Some(delegate) => delegate.on_check_proxy_config_settings(),
            None => panic!("CHECK(notify_delegate_) failed"),
        }
    }
}

/// `OnChangeNotification` of the GSettings getter.
fn gsettings_on_change_notification(core: &Rc<GSettingsCore>) {
    let weak = Rc::downgrade(core);
    restart_debounce(&core.timer, &core.debounce, move || {
        if let Some(core) = weak.upgrade() {
            core.on_debounced_notification();
        }
    });
}

impl SettingGetterImplGSettings {
    /// `SettingGetterImplGSettings()`.
    pub fn new(
        backend: Rc<dyn GSettingsBackend>,
        timer: Rc<TaskQueue>,
    ) -> SettingGetterImplGSettings {
        SettingGetterImplGSettings {
            backend,
            core: Rc::new(GSettingsCore {
                timer,
                debounce: RefCell::new(None),
                notify_delegate: RefCell::new(Weak::new()),
                task_runner: RefCell::new(None),
                client: RefCell::new(None),
                http_client: RefCell::new(None),
                https_client: RefCell::new(None),
                ftp_client: RefCell::new(None),
                socks_client: RefCell::new(None),
            }),
        }
    }

    /// `CheckVersion`: true if the GSettings schema can be opened.
    pub fn check_version(&self) -> bool {
        if self.backend.new_client(PROXY_GSETTINGS_SCHEMA).is_none() {
            // VLOG(1): cannot create gsettings client.
            return false;
        }
        // VLOG(1): will get proxy config from gsettings.
        true
    }

    /// `GetStringByPath`.
    fn get_string_by_path(
        client: &Option<Rc<dyn GSettingsClient>>,
        key: &str,
        result: &mut String,
    ) -> bool {
        let Some(client) = client else {
            return false;
        };
        match client.get_string(key) {
            Some(value) => {
                *result = value;
                true
            }
            None => false,
        }
    }

    /// `GetBoolByPath`.
    fn get_bool_by_path(
        client: &Option<Rc<dyn GSettingsClient>>,
        key: &str,
        result: &mut bool,
    ) -> bool {
        let Some(client) = client else {
            return false;
        };
        *result = client.get_boolean(key);
        true
    }

    /// `GetIntByPath`.
    fn get_int_by_path(
        client: &Option<Rc<dyn GSettingsClient>>,
        key: &str,
        result: &mut i32,
    ) -> bool {
        let Some(client) = client else {
            return false;
        };
        *result = client.get_int(key);
        true
    }

    /// `GetStringListByPath`: appends the values to `result`.
    fn get_string_list_by_path(
        client: &Option<Rc<dyn GSettingsClient>>,
        key: &str,
        result: &mut Vec<String>,
    ) -> bool {
        let Some(client) = client else {
            return false;
        };
        match client.get_strv(key) {
            Some(list) => {
                result.extend(list);
                true
            }
            None => false,
        }
    }
}

impl Drop for SettingGetterImplGSettings {
    fn drop(&mut self) {
        // The C++ destructor calls ShutDown if the client exists. This port is
        // single threaded, so the C++ branch that leaks the client on another
        // thread is not needed.
        self.shut_down();
    }
}

impl SettingGetter for SettingGetterImplGSettings {
    fn init(&mut self, glib_task_runner: Rc<dyn SequencedTaskRunner>) -> bool {
        if self.core.client.borrow().is_some() {
            return false;
        }
        let Some(client) = self.backend.new_client(PROXY_GSETTINGS_SCHEMA) else {
            // LOG(ERROR): unable to create a gsettings client.
            return false;
        };
        *self.core.task_runner.borrow_mut() = Some(glib_task_runner);
        let http = client.get_child("http");
        let https = client.get_child("https");
        let ftp = client.get_child("ftp");
        let socks = client.get_child("socks");
        let (Some(http), Some(https), Some(ftp), Some(socks)) = (http, https, ftp, socks) else {
            *self.core.task_runner.borrow_mut() = None;
            return false;
        };
        *self.core.http_client.borrow_mut() = Some(http);
        *self.core.https_client.borrow_mut() = Some(https);
        *self.core.ftp_client.borrow_mut() = Some(ftp);
        *self.core.socks_client.borrow_mut() = Some(socks);
        *self.core.client.borrow_mut() = Some(client);
        true
    }

    fn shut_down(&mut self) {
        if self.core.client.borrow().is_some() {
            *self.core.socks_client.borrow_mut() = None;
            *self.core.ftp_client.borrow_mut() = None;
            *self.core.https_client.borrow_mut() = None;
            *self.core.http_client.borrow_mut() = None;
            *self.core.client.borrow_mut() = None;
            *self.core.task_runner.borrow_mut() = None;
        }
        if let Some(id) = self.core.debounce.borrow_mut().take() {
            self.core.timer.cancel(id);
        }
    }

    fn set_up_notifications(&mut self, delegate: Weak<Delegate>) -> bool {
        if self.core.client.borrow().is_none() {
            return false;
        }
        *self.core.notify_delegate.borrow_mut() = delegate;
        let clients = [
            self.core.client.borrow().clone(),
            self.core.http_client.borrow().clone(),
            self.core.https_client.borrow().clone(),
            self.core.ftp_client.borrow().clone(),
            self.core.socks_client.borrow().clone(),
        ];
        for client in clients.iter().flatten() {
            let weak = Rc::downgrade(&self.core);
            client.connect_changed(Box::new(move |_key: &str| {
                // VLOG(1): gsettings change notification for key.
                if let Some(core) = weak.upgrade() {
                    gsettings_on_change_notification(&core);
                }
            }));
        }
        gsettings_on_change_notification(&self.core);
        true
    }

    fn get_notification_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
        self.core.task_runner.borrow().clone()
    }

    fn get_string(&self, key: StringSetting, result: &mut String) -> bool {
        let core = &self.core;
        match key {
            StringSetting::ProxyMode => {
                Self::get_string_by_path(&core.client.borrow(), "mode", result)
            }
            StringSetting::ProxyAutoconfUrl => {
                Self::get_string_by_path(&core.client.borrow(), "autoconfig-url", result)
            }
            StringSetting::ProxyHttpHost => {
                Self::get_string_by_path(&core.http_client.borrow(), "host", result)
            }
            StringSetting::ProxyHttpsHost => {
                Self::get_string_by_path(&core.https_client.borrow(), "host", result)
            }
            StringSetting::ProxyFtpHost => {
                Self::get_string_by_path(&core.ftp_client.borrow(), "host", result)
            }
            StringSetting::ProxySocksHost => {
                Self::get_string_by_path(&core.socks_client.borrow(), "host", result)
            }
        }
    }

    fn get_bool(&self, key: BoolSetting, result: &mut bool) -> bool {
        match key {
            BoolSetting::ProxyUseHttpProxy => false,
            BoolSetting::ProxyUseSameProxy => false,
            BoolSetting::ProxyUseAuthentication => Self::get_bool_by_path(
                &self.core.http_client.borrow(),
                "use-authentication",
                result,
            ),
        }
    }

    fn get_int(&self, key: IntSetting, result: &mut i32) -> bool {
        let core = &self.core;
        match key {
            IntSetting::ProxyHttpPort => {
                Self::get_int_by_path(&core.http_client.borrow(), "port", result)
            }
            IntSetting::ProxyHttpsPort => {
                Self::get_int_by_path(&core.https_client.borrow(), "port", result)
            }
            IntSetting::ProxyFtpPort => {
                Self::get_int_by_path(&core.ftp_client.borrow(), "port", result)
            }
            IntSetting::ProxySocksPort => {
                Self::get_int_by_path(&core.socks_client.borrow(), "port", result)
            }
        }
    }

    fn get_string_list(&self, key: StringListSetting, result: &mut Vec<String>) -> bool {
        match key {
            StringListSetting::ProxyIgnoreHosts => {
                Self::get_string_list_by_path(&self.core.client.borrow(), "ignore-hosts", result)
            }
        }
    }

    fn bypass_list_is_reversed(&self) -> bool {
        false
    }

    fn use_suffix_matching(&self) -> bool {
        false
    }
}

/// `ProxyConfigServiceLinux::Delegate`'s setting getter for KDE: the
/// `kioslaverc` files of the KDE configuration directories.
pub struct SettingGetterImplKDE {
    core: Rc<KdeCore>,
}

/// The state that the inotify callbacks reach.
struct KdeCore {
    env_var_getter: Rc<dyn Environment>,
    inotify_backend: Rc<dyn InotifyBackend>,
    timer: Rc<TaskQueue>,
    debounce: RefCell<Option<TaskId>>,
    inotify: RefCell<Option<Box<dyn InotifyWatcher>>>,
    notify_delegate: RefCell<Weak<Delegate>>,
    file_task_runner: RefCell<Option<Rc<dyn SequencedTaskRunner>>>,
    kde_config_dirs: Vec<PathBuf>,
    indirect_manual: Cell<bool>,
    auto_no_pac: Cell<bool>,
    reversed_bypass_list: Cell<bool>,
    string_table: RefCell<BTreeMap<StringSetting, String>>,
    strings_table: RefCell<BTreeMap<StringListSetting, Vec<String>>>,
}

/// `KDEHomeToConfigPath`: `<kde_home>/share/config`.
fn kde_home_to_config_path(kde_home: &Path) -> PathBuf {
    kde_home.join("share").join("config")
}

/// `base::StringToIntOrDefault`.
fn string_to_int_or_default(value: &str, default_value: i32) -> i32 {
    string_to_int::<i32>(value).unwrap_or(default_value)
}

/// The modification time of a file, if it can be stat'ed.
fn file_last_modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
}

impl SettingGetterImplKDE {
    /// `SettingGetterImplKDE(env_var_getter)`: finds the configuration
    /// directories.
    pub fn new(
        env_var_getter: Rc<dyn Environment>,
        inotify_backend: Rc<dyn InotifyBackend>,
        timer: Rc<TaskQueue>,
    ) -> SettingGetterImplKDE {
        let mut kde_config_dirs: Vec<PathBuf> = Vec::new();
        let mut home = env_var_getter.get_var("KDEHOME").unwrap_or_default();
        if !home.is_empty() {
            kde_config_dirs.push(kde_home_to_config_path(Path::new(&home)));
        } else {
            home = env_var_getter.get_var("HOME").unwrap_or_default();
            if !home.is_empty() {
                let desktop = get_desktop_environment(env_var_getter.as_ref());
                if desktop == DesktopEnvironment::Kde3 {
                    let kde_path = Path::new(&home).join(".kde");
                    kde_config_dirs.push(kde_home_to_config_path(&kde_path));
                } else if desktop == DesktopEnvironment::Kde4 {
                    let kde3_path = Path::new(&home).join(".kde");
                    let kde3_config = kde_home_to_config_path(&kde3_path);
                    let kde4_path = Path::new(&home).join(".kde4");
                    let kde4_config = kde_home_to_config_path(&kde4_path);
                    let mut use_kde4 = false;
                    if kde4_path.is_dir() {
                        if let Some(kde4_modified) = file_last_modified(&kde4_config) {
                            match file_last_modified(&kde3_config) {
                                Some(kde3_modified) => use_kde4 = kde4_modified >= kde3_modified,
                                None => use_kde4 = true,
                            }
                        }
                    }
                    if use_kde4 {
                        kde_config_dirs.push(kde_home_to_config_path(&kde4_path));
                    } else {
                        kde_config_dirs.push(kde_home_to_config_path(&kde3_path));
                    }
                } else if desktop == DesktopEnvironment::Kde5 || desktop == DesktopEnvironment::Kde6
                {
                    kde_config_dirs.push(Path::new(&home).join(".config"));
                    let config_dirs = env_var_getter
                        .get_var("XDG_CONFIG_DIRS")
                        .unwrap_or_default();
                    if !config_dirs.is_empty() {
                        // base::SplitString(config_dirs, ":", KEEP_WHITESPACE,
                        // SPLIT_WANT_NONEMPTY)
                        for dir in config_dirs.split(':').filter(|dir| !dir.is_empty()) {
                            kde_config_dirs.push(PathBuf::from(dir));
                        }
                    }
                    kde_config_dirs.reverse();
                }
            }
        }
        SettingGetterImplKDE {
            core: Rc::new(KdeCore {
                env_var_getter,
                inotify_backend,
                timer,
                debounce: RefCell::new(None),
                inotify: RefCell::new(None),
                notify_delegate: RefCell::new(Weak::new()),
                file_task_runner: RefCell::new(None),
                kde_config_dirs,
                indirect_manual: Cell::new(false),
                auto_no_pac: Cell::new(false),
                reversed_bypass_list: Cell::new(false),
                string_table: RefCell::new(BTreeMap::new()),
                strings_table: RefCell::new(BTreeMap::new()),
            }),
        }
    }
}

impl KdeCore {
    /// `ResetCachedSettings`.
    fn reset_cached_settings(&self) {
        self.string_table.borrow_mut().clear();
        self.strings_table.borrow_mut().clear();
        self.indirect_manual.set(false);
        self.auto_no_pac.set(false);
        self.reversed_bypass_list.set(false);
    }

    /// `AddProxy`.
    fn add_proxy(&self, host_key: StringSetting, value: &str) {
        if value.is_empty() || value.starts_with("//:") {
            return;
        }
        if let Some(space) = value.find(' ') {
            let mut fixed = value.to_string();
            fixed.replace_range(space..space + 1, ":");
            self.string_table.borrow_mut().insert(host_key, fixed);
        } else {
            self.string_table
                .borrow_mut()
                .insert(host_key, value.to_string());
        }
    }

    /// `AddHostList`: splits on `", "`, drops empty tokens.
    fn add_host_list(&self, key: StringListSetting, value: &str) {
        let tokens: Vec<String> = value
            .split([',', ' '])
            .filter(|token| !token.is_empty())
            .map(str::to_string)
            .collect();
        self.strings_table.borrow_mut().insert(key, tokens);
    }

    /// `AddKDESetting`.
    fn add_kde_setting(&self, key: &str, value: &str) {
        if key == "ProxyType" {
            let mut mode = "none";
            self.indirect_manual.set(false);
            self.auto_no_pac.set(false);
            let int_value = string_to_int_or_default(value, 0);
            match int_value {
                1 => mode = "manual",
                2 => mode = "auto",
                3 => {
                    mode = "auto";
                    self.auto_no_pac.set(true);
                }
                4 => {
                    mode = "manual";
                    self.indirect_manual.set(true);
                }
                _ => {}
            }
            self.string_table
                .borrow_mut()
                .insert(StringSetting::ProxyMode, mode.to_string());
        } else if key == "Proxy Config Script" {
            self.string_table
                .borrow_mut()
                .insert(StringSetting::ProxyAutoconfUrl, value.to_string());
        } else if key == "httpProxy" {
            self.add_proxy(StringSetting::ProxyHttpHost, value);
        } else if key == "httpsProxy" {
            self.add_proxy(StringSetting::ProxyHttpsHost, value);
        } else if key == "ftpProxy" {
            self.add_proxy(StringSetting::ProxyFtpHost, value);
        } else if key == "socksProxy" {
            self.add_proxy(StringSetting::ProxySocksHost, value);
        } else if key == "ReversedException" {
            self.reversed_bypass_list
                .set(value == "true" || string_to_int_or_default(value, 0) != 0);
        } else if key == "NoProxyFor" {
            self.add_host_list(StringListSetting::ProxyIgnoreHosts, value);
        } else if key == "AuthMode" {
            let mode = string_to_int_or_default(value, 0);
            if mode != 0 {
                // LOG(WARNING): proxy authentication parameters ignored.
            }
        }
    }

    /// `ResolveIndirect`: replaces a host setting by the value of the
    /// environment variable that it names.
    fn resolve_indirect(&self, key: StringSetting) {
        let current = self.string_table.borrow().get(&key).cloned();
        let Some(name) = current else {
            return;
        };
        match self.env_var_getter.get_var(&name) {
            Some(value) if !value.is_empty() => {
                self.string_table.borrow_mut().insert(key, value);
            }
            _ => {
                self.string_table.borrow_mut().remove(&key);
            }
        }
    }

    /// `ResolveIndirectList`: the first entry names the variable.
    fn resolve_indirect_list(&self, key: StringListSetting) {
        let first = self
            .strings_table
            .borrow()
            .get(&key)
            .map(|list| list.first().cloned());
        let Some(first) = first else {
            return;
        };
        let value = first
            .filter(|name| !name.is_empty())
            .and_then(|name| self.env_var_getter.get_var(&name))
            .filter(|value| !value.is_empty());
        match value {
            Some(value) => self.add_host_list(key, &value),
            None => {
                self.strings_table.borrow_mut().remove(&key);
            }
        }
    }

    /// `ResolveModeEffects`.
    fn resolve_mode_effects(&self) {
        if self.indirect_manual.get() {
            self.resolve_indirect(StringSetting::ProxyHttpHost);
            self.resolve_indirect(StringSetting::ProxyHttpsHost);
            self.resolve_indirect(StringSetting::ProxyFtpHost);
            self.resolve_indirect(StringSetting::ProxySocksHost);
            self.resolve_indirect_list(StringListSetting::ProxyIgnoreHosts);
        }
        if self.auto_no_pac.get() {
            self.string_table
                .borrow_mut()
                .remove(&StringSetting::ProxyAutoconfUrl);
        }
    }

    /// `UpdateCachedSettings`: reads every `kioslaverc` in the directories.
    fn update_cached_settings(&self) {
        let mut at_least_one_kioslaverc_opened = false;
        for kde_config_dir in &self.kde_config_dirs {
            let kioslaverc = kde_config_dir.join("kioslaverc");
            let Ok(data) = std::fs::read(&kioslaverc) else {
                continue;
            };
            if !at_least_one_kioslaverc_opened {
                self.reset_cached_settings();
            }
            at_least_one_kioslaverc_opened = true;
            self.parse_kioslaverc(&data);
        }
        if at_least_one_kioslaverc_opened {
            self.resolve_mode_effects();
        }
    }

    /// The body of the loop in `UpdateCachedSettings`, over the bytes of one
    /// file. The lines are read as `fgets` with a buffer of
    /// `SETTING_GETTER_BUFFER_SIZE` reads them: a line longer than the buffer
    /// is skipped.
    fn parse_kioslaverc(&self, data: &[u8]) {
        let mut in_proxy_settings = false;
        let mut line_too_long = false;
        let mut pos = 0;
        while pos < data.len() {
            // fgets: at most size - 1 bytes, up to and including a newline.
            let max_end = (pos + SETTING_GETTER_BUFFER_SIZE - 1).min(data.len());
            let mut end = pos;
            while end < max_end {
                let byte = data[end];
                end += 1;
                if byte == b'\n' {
                    break;
                }
            }
            let chunk = &data[pos..end];
            pos = end;

            // strlen: the line ends at the first NUL byte.
            let mut length = chunk.iter().position(|&b| b == 0).unwrap_or(chunk.len());
            if length == 0 {
                continue;
            }
            if chunk[length - 1] != b'\n' {
                line_too_long = true;
                continue;
            }
            if line_too_long {
                // LOG(WARNING): skipped very long line.
                line_too_long = false;
                continue;
            }
            // line[--length] = '\0': the newline goes.
            length -= 1;
            if length > 0 && chunk[length - 1] == b'\r' {
                length -= 1;
            }
            let line = &chunk[..length];

            if line.first() == Some(&b'[') {
                in_proxy_settings = line.starts_with(b"[Proxy Settings]");
            } else if in_proxy_settings {
                let Some(split) = line.iter().position(|&b| b == b'=') else {
                    continue;
                };
                let key_bytes = &line[..split];
                let value_bytes = &line[split + 1..];
                let mut key =
                    trim_ascii_whitespace(&String::from_utf8_lossy(key_bytes)).to_string();
                let value =
                    trim_ascii_whitespace(&String::from_utf8_lossy(value_bytes)).to_string();
                if key.is_empty() {
                    continue;
                }
                if key.ends_with(']') {
                    let Some(bracket) = key.rfind('[') else {
                        continue;
                    };
                    key.truncate(bracket);
                    let key_trimmed = key
                        .trim_end_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C'])
                        .to_string();
                    key = key_trimmed;
                    if key.is_empty() {
                        continue;
                    }
                }
                self.add_kde_setting(&key, &value);
            }
        }
    }

    /// `OnChangeNotification` of the KDE getter: reads the inotify events and
    /// restarts the debounce timer if `kioslaverc` was touched.
    fn on_change_notification(self: &Rc<Self>) {
        let (names, end) = {
            let mut guard = self.inotify.borrow_mut();
            let Some(watcher) = guard.as_mut() else {
                return;
            };
            watcher.read_events()
        };
        let kioslaverc_touched = names.iter().any(|name| name.as_slice() == b"kioslaverc");
        match end {
            InotifyEnd::WouldBlock => {}
            InotifyEnd::Invalid => {
                // LOG(ERROR): inotify failure; no longer watching kioslaverc!
                // The watcher is dropped, which stops the watching.
                *self.inotify.borrow_mut() = None;
            }
            InotifyEnd::Other => {
                // PLOG(WARNING): error reading inotify file descriptor.
            }
        }
        if kioslaverc_touched {
            let weak = Rc::downgrade(self);
            restart_debounce(&self.timer, &self.debounce, move || {
                if let Some(core) = weak.upgrade() {
                    core.on_debounced_notification();
                }
            });
        }
    }

    /// `OnDebouncedNotification` of the KDE getter.
    fn on_debounced_notification(&self) {
        self.update_cached_settings();
        let delegate = self.notify_delegate.borrow().upgrade();
        match delegate {
            Some(delegate) => delegate.on_check_proxy_config_settings(),
            None => panic!("CHECK(notify_delegate_) failed"),
        }
    }
}

impl Drop for SettingGetterImplKDE {
    fn drop(&mut self) {
        self.shut_down();
    }
}

impl SettingGetter for SettingGetterImplKDE {
    fn init(&mut self, _glib_task_runner: Rc<dyn SequencedTaskRunner>) -> bool {
        // The KDE getter does not use the glib thread: its file I/O runs on
        // the file task runner below.
        if self.core.inotify.borrow().is_some() {
            return false;
        }
        let Some(watcher) = self.core.inotify_backend.create() else {
            // PLOG(ERROR): inotify_init failed.
            return false;
        };
        *self.core.inotify.borrow_mut() = Some(watcher);
        *self.core.file_task_runner.borrow_mut() =
            Some(Rc::clone(&self.core.timer) as Rc<dyn SequencedTaskRunner>);
        self.core.update_cached_settings();
        true
    }

    fn shut_down(&mut self) {
        if self.core.inotify.borrow().is_some() {
            self.core.reset_cached_settings();
            *self.core.inotify.borrow_mut() = None;
        }
        if let Some(id) = self.core.debounce.borrow_mut().take() {
            self.core.timer.cancel(id);
        }
    }

    fn set_up_notifications(&mut self, delegate: Weak<Delegate>) -> bool {
        let core = &self.core;
        let mut guard = core.inotify.borrow_mut();
        let Some(watcher) = guard.as_mut() else {
            return false;
        };
        let mut failed_dirs = 0;
        for kde_config_dir in &core.kde_config_dirs {
            if !watcher.add_watch(kde_config_dir) {
                failed_dirs += 1;
            }
        }
        if failed_dirs == core.kde_config_dirs.len() {
            return false;
        }
        *core.notify_delegate.borrow_mut() = delegate;
        let weak = Rc::downgrade(core);
        watcher.watch_readable(Box::new(move || {
            if let Some(core) = weak.upgrade() {
                core.on_change_notification();
            }
        }));
        drop(guard);
        core.on_change_notification();
        true
    }

    fn get_notification_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
        self.core.file_task_runner.borrow().clone()
    }

    fn get_string(&self, key: StringSetting, result: &mut String) -> bool {
        match self.core.string_table.borrow().get(&key) {
            Some(value) => {
                *result = value.clone();
                true
            }
            None => false,
        }
    }

    fn get_bool(&self, _key: BoolSetting, _result: &mut bool) -> bool {
        false
    }

    fn get_int(&self, _key: IntSetting, _result: &mut i32) -> bool {
        false
    }

    fn get_string_list(&self, key: StringListSetting, result: &mut Vec<String>) -> bool {
        match self.core.strings_table.borrow().get(&key) {
            Some(value) => {
                *result = value.clone();
                true
            }
            None => false,
        }
    }

    fn bypass_list_is_reversed(&self) -> bool {
        self.core.reversed_bypass_list.get()
    }

    fn use_suffix_matching(&self) -> bool {
        true
    }
}

/// `ProxyConfigServiceLinux`: the proxy configuration of a Linux desktop. A thin
/// shell around [`Delegate`].
pub struct ProxyConfigServiceLinux {
    delegate: Rc<Delegate>,
}

impl ProxyConfigServiceLinux {
    /// `ProxyConfigServiceLinux()`: the process environment and the default
    /// traffic annotation. The desktop decides the setting getter.
    pub fn new(deps: Rc<dyn ProxyDeps>, backends: &Backends) -> ProxyConfigServiceLinux {
        let timer = Rc::new(TaskQueue::default());
        ProxyConfigServiceLinux {
            delegate: Delegate::new(
                Rc::new(ProcessEnvironment),
                None,
                None,
                deps,
                timer,
                backends,
            ),
        }
    }

    /// `ProxyConfigServiceLinux(env_var_getter, traffic_annotation)`: for
    /// tests, with an alternate environment.
    pub fn with_environment(
        env_var_getter: Rc<dyn Environment>,
        traffic_annotation: NetworkTrafficAnnotationTag,
        deps: Rc<dyn ProxyDeps>,
        backends: &Backends,
    ) -> ProxyConfigServiceLinux {
        let timer = Rc::new(TaskQueue::default());
        ProxyConfigServiceLinux {
            delegate: Delegate::new(
                env_var_getter,
                None,
                Some(traffic_annotation),
                deps,
                timer,
                backends,
            ),
        }
    }

    /// `ProxyConfigServiceLinux(env_var_getter, setting_getter,
    /// traffic_annotation)`: for tests, with alternate settings.
    pub fn with_setting_getter(
        env_var_getter: Rc<dyn Environment>,
        setting_getter: Box<dyn SettingGetter>,
        traffic_annotation: NetworkTrafficAnnotationTag,
        deps: Rc<dyn ProxyDeps>,
    ) -> ProxyConfigServiceLinux {
        let timer = Rc::new(TaskQueue::default());
        ProxyConfigServiceLinux {
            delegate: Delegate::new(
                env_var_getter,
                Some(setting_getter),
                Some(traffic_annotation),
                deps,
                timer,
                &Backends::default(),
            ),
        }
    }

    /// The queue that the debounce timers and the default task runners use.
    /// The caller runs the posted tasks with `run_until_idle`.
    pub fn timer_queue(&self) -> Rc<TaskQueue> {
        Rc::clone(&self.delegate.timer)
    }

    /// `SetupAndFetchInitialConfig`.
    pub fn setup_and_fetch_initial_config(
        &self,
        glib_task_runner: Rc<dyn SequencedTaskRunner>,
        main_task_runner: Option<Rc<dyn SequencedTaskRunner>>,
        traffic_annotation: NetworkTrafficAnnotationTag,
    ) {
        self.delegate.set_up_and_fetch_initial_config(
            glib_task_runner,
            main_task_runner,
            traffic_annotation,
        );
    }

    /// `OnCheckProxyConfigSettings`.
    pub fn on_check_proxy_config_settings(&self) {
        self.delegate.on_check_proxy_config_settings();
    }
}

impl ProxyConfigService for ProxyConfigServiceLinux {
    fn add_observer(&mut self, observer: Rc<dyn ProxyConfigServiceObserver>) {
        self.delegate.add_observer(&observer);
    }

    fn remove_observer(&mut self, observer: &Rc<dyn ProxyConfigServiceObserver>) {
        self.delegate.remove_observer(observer);
    }

    fn get_latest_proxy_config(
        &mut self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        self.delegate.get_latest_proxy_config(config)
    }
}

impl Drop for ProxyConfigServiceLinux {
    fn drop(&mut self) {
        self.delegate.post_destroy_task();
    }
}

/// One `struct inotify_event` for `name`, as the kernel writes it: the name is
/// NUL-terminated and padded to a multiple of four bytes.
#[cfg(test)]
pub(crate) fn inotify_event_bytes(name: &[u8]) -> Vec<u8> {
    let mut padded = name.to_vec();
    padded.push(0);
    while !padded.len().is_multiple_of(4) {
        padded.push(0);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&1i32.to_ne_bytes()); // wd
    out.extend_from_slice(&0x80u32.to_ne_bytes()); // mask: IN_MOVED_TO
    out.extend_from_slice(&0u32.to_ne_bytes()); // cookie
    out.extend_from_slice(&(padded.len() as u32).to_ne_bytes()); // len
    out.extend_from_slice(&padded);
    out
}

#[cfg(test)]
mod inotify_event_tests {
    use super::*;

    #[test]
    fn names_of_whole_events_in_order() {
        let mut buffer = inotify_event_bytes(b"kioslaverc");
        buffer.extend(inotify_event_bytes(b"kioslaverc.new"));
        assert_eq!(
            inotify_event_names(&buffer),
            vec![b"kioslaverc".to_vec(), b"kioslaverc.new".to_vec()]
        );
    }

    #[test]
    fn empty_buffer_has_no_events() {
        assert!(inotify_event_names(&[]).is_empty());
    }

    #[test]
    fn name_is_cut_at_the_first_nul() {
        // A name of eight bytes, where the text ends after three of them.
        let mut buffer = inotify_event_bytes(b"abc");
        buffer.truncate(INOTIFY_EVENT_HEADER_SIZE);
        buffer[12..16].copy_from_slice(&8u32.to_ne_bytes());
        buffer.extend_from_slice(b"abc\0\0\0\0\0");
        assert_eq!(inotify_event_names(&buffer), vec![b"abc".to_vec()]);
    }

    #[test]
    #[should_panic(expected = "header is not whole")]
    fn truncated_header_panics() {
        let mut buffer = inotify_event_bytes(b"kioslaverc");
        buffer.truncate(10);
        inotify_event_names(&buffer);
    }

    #[test]
    #[should_panic(expected = "name is not whole")]
    fn name_past_the_end_panics() {
        let mut buffer = inotify_event_bytes(b"kioslaverc");
        buffer.truncate(buffer.len() - 4);
        inotify_event_names(&buffer);
    }
}
