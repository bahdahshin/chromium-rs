// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_service_linux_unittest.cc`: the
//! fixtures and mocks of the file, and the tests that do not read KDE
//! `kioslaverc` files. The KDE tests are in
//! `proxy_config_service_linux_kde_unittest`.
//!
//! The C++ tests run the service on threads. Here the glib and main threads
//! are [`TaskQueue`]s, run by the test, and the KDE file watch is a fake that
//! reports the events that the tests' file writes cause.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_proxy_resolution_s1::proxy_config::ProxyRules;
use net_proxy_resolution_s1::proxy_config_service::{
    ConfigAvailability, ProxyConfigService, ProxyConfigServiceObserver,
};
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
use url_s2::gurl::GURL;

use crate::proxy_config_service_common_unittest::{ProxyRulesExpectation, TestDeps};
use crate::proxy_config_service_linux::{
    inotify_event_bytes, inotify_event_names, Backends, BoolSetting, Delegate, InotifyBackend,
    InotifyEnd, InotifyWatcher, IntSetting, ProxyConfigServiceLinux, SequencedTaskRunner,
    SettingGetter, StringListSetting, StringSetting,
};
use crate::xdg_util::Environment;

/// `TEST_DESC(desc)`: the description of a table entry, with its line.
macro_rules! test_desc {
    ($desc:expr) => {
        format!("at line {} <{}>", line!(), $desc)
    };
}
pub(crate) use test_desc;

/// `TRAFFIC_ANNOTATION_FOR_TESTS`.
pub(crate) fn traffic_annotation_for_tests() -> NetworkTrafficAnnotationTag {
    NetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

/// The dependencies of the proxy code, for the service constructors.
pub(crate) fn deps() -> Rc<TestDeps> {
    Rc::new(TestDeps)
}

/// Checks `rules` against `expected`, and panics with the details if they differ.
pub(crate) fn assert_rules_match(expected: &ProxyRulesExpectation, rules: &ProxyRules) {
    if let Err(details) = expected.matches(rules) {
        panic!("{details}");
    }
}

/// `EnvVarValues`: the value of each environment variable that the service
/// reads. `None` is an unset variable. The fields are in the order of the C++
/// struct, which is the order of [`EnvVarValues::from_array`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EnvVarValues {
    pub(crate) desktop_session: Option<String>,
    pub(crate) home: Option<String>,
    pub(crate) kdehome: Option<String>,
    pub(crate) kde_session_version: Option<String>,
    pub(crate) xdg_current_desktop: Option<String>,
    pub(crate) auto_proxy: Option<String>,
    pub(crate) all_proxy: Option<String>,
    pub(crate) http_proxy: Option<String>,
    pub(crate) https_proxy: Option<String>,
    pub(crate) ftp_proxy: Option<String>,
    pub(crate) socks_server: Option<String>,
    pub(crate) socks_version: Option<String>,
    pub(crate) no_proxy: Option<String>,
    pub(crate) xdg_config_dirs: Option<String>,
}

/// The number of fields of [`EnvVarValues`].
const ENV_VAR_COUNT: usize = 14;

impl EnvVarValues {
    /// Builds the values from the positions of the C++ struct: DESKTOP_SESSION,
    /// HOME, KDEHOME, KDE_SESSION_VERSION, XDG_CURRENT_DESKTOP, auto_proxy,
    /// all_proxy, http_proxy, https_proxy, ftp_proxy, SOCKS_SERVER,
    /// SOCKS_VERSION, no_proxy, XDG_CONFIG_DIRS.
    pub(crate) fn from_array(values: [Option<&str>; ENV_VAR_COUNT]) -> EnvVarValues {
        let [desktop_session, home, kdehome, kde_session_version, xdg_current_desktop, auto_proxy, all_proxy, http_proxy, https_proxy, ftp_proxy, socks_server, socks_version, no_proxy, xdg_config_dirs] =
            values.map(|value| value.map(str::to_string));
        EnvVarValues {
            desktop_session,
            home,
            kdehome,
            kde_session_version,
            xdg_current_desktop,
            auto_proxy,
            all_proxy,
            http_proxy,
            https_proxy,
            ftp_proxy,
            socks_server,
            socks_version,
            no_proxy,
            xdg_config_dirs,
        }
    }
}

/// `MockEnvironment`: the environment of the tests. The service does not set
/// variables, so that part is not needed.
#[derive(Clone, Debug, Default)]
pub(crate) struct MockEnvironment {
    pub(crate) values: EnvVarValues,
}

impl Environment for MockEnvironment {
    fn get_var(&self, name: &str) -> Option<String> {
        let value = match name {
            "DESKTOP_SESSION" => &self.values.desktop_session,
            "HOME" => &self.values.home,
            "KDEHOME" => &self.values.kdehome,
            "KDE_SESSION_VERSION" => &self.values.kde_session_version,
            "XDG_CURRENT_DESKTOP" => &self.values.xdg_current_desktop,
            "auto_proxy" => &self.values.auto_proxy,
            "all_proxy" => &self.values.all_proxy,
            "http_proxy" => &self.values.http_proxy,
            "https_proxy" => &self.values.https_proxy,
            "ftp_proxy" => &self.values.ftp_proxy,
            "SOCKS_SERVER" => &self.values.socks_server,
            "SOCKS_VERSION" => &self.values.socks_version,
            "no_proxy" => &self.values.no_proxy,
            "XDG_CONFIG_DIRS" => &self.values.xdg_config_dirs,
            _ => return None,
        };
        value.clone()
    }
}

/// `BoolSettingValue`: a GSettings boolean, which may be unset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BoolSettingValue {
    #[default]
    Unset,
    True,
    False,
}

/// `GSettingsValues`: the values that the GSettings mock returns. `None` is an
/// unset string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct GSettingsValues {
    pub(crate) mode: Option<String>,
    pub(crate) autoconfig_url: Option<String>,
    pub(crate) http_host: Option<String>,
    pub(crate) secure_host: Option<String>,
    pub(crate) ftp_host: Option<String>,
    pub(crate) socks_host: Option<String>,
    pub(crate) http_port: i32,
    pub(crate) secure_port: i32,
    pub(crate) ftp_port: i32,
    pub(crate) socks_port: i32,
    pub(crate) use_proxy: BoolSettingValue,
    pub(crate) same_proxy: BoolSettingValue,
    pub(crate) use_auth: BoolSettingValue,
    pub(crate) ignore_hosts: Vec<String>,
}

/// Builds GSettings values from the positions of the C++ struct: mode,
/// autoconfig_url, the four hosts, the four ports, the three booleans and the
/// ignore list.
pub(crate) fn gsettings_values(
    mode: Option<&str>,
    autoconfig_url: Option<&str>,
    hosts: [Option<&str>; 4],
    ports: [i32; 4],
    bools: [BoolSettingValue; 3],
    ignore_hosts: &[&str],
) -> GSettingsValues {
    let [http_host, secure_host, ftp_host, socks_host] = hosts.map(|host| host.map(str::to_string));
    let [http_port, secure_port, ftp_port, socks_port] = ports;
    let [use_proxy, same_proxy, use_auth] = bools;
    GSettingsValues {
        mode: mode.map(str::to_string),
        autoconfig_url: autoconfig_url.map(str::to_string),
        http_host,
        secure_host,
        ftp_host,
        socks_host,
        http_port,
        secure_port,
        ftp_port,
        socks_port,
        use_proxy,
        same_proxy,
        use_auth,
        ignore_hosts: ignore_hosts.iter().map(|host| host.to_string()).collect(),
    }
}

/// `MockSettingGetter`: the settings of the tests. The values are shared, so a
/// test can change them after the service owns the getter.
pub(crate) struct MockSettingGetter {
    values: Rc<RefCell<GSettingsValues>>,
    task_runner: Option<Rc<dyn SequencedTaskRunner>>,
}

impl MockSettingGetter {
    pub(crate) fn new(values: Rc<RefCell<GSettingsValues>>) -> MockSettingGetter {
        MockSettingGetter {
            values,
            task_runner: None,
        }
    }
}

impl SettingGetter for MockSettingGetter {
    fn init(&mut self, glib_task_runner: Rc<dyn SequencedTaskRunner>) -> bool {
        self.task_runner = Some(glib_task_runner);
        true
    }

    fn shut_down(&mut self) {}

    fn set_up_notifications(&mut self, _delegate: Weak<Delegate>) -> bool {
        true
    }

    fn get_notification_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
        self.task_runner.clone()
    }

    fn get_string(&self, key: StringSetting, result: &mut String) -> bool {
        let values = self.values.borrow();
        let value = match key {
            StringSetting::ProxyMode => &values.mode,
            StringSetting::ProxyAutoconfUrl => &values.autoconfig_url,
            StringSetting::ProxyHttpHost => &values.http_host,
            StringSetting::ProxyHttpsHost => &values.secure_host,
            StringSetting::ProxyFtpHost => &values.ftp_host,
            StringSetting::ProxySocksHost => &values.socks_host,
        };
        match value {
            Some(value) => {
                *result = value.clone();
                true
            }
            None => false,
        }
    }

    fn get_bool(&self, key: BoolSetting, result: &mut bool) -> bool {
        let values = self.values.borrow();
        let value = match key {
            BoolSetting::ProxyUseHttpProxy => values.use_proxy,
            BoolSetting::ProxyUseSameProxy => values.same_proxy,
            BoolSetting::ProxyUseAuthentication => values.use_auth,
        };
        match value {
            BoolSettingValue::Unset => false,
            BoolSettingValue::True => {
                *result = true;
                true
            }
            BoolSettingValue::False => {
                *result = false;
                true
            }
        }
    }

    fn get_int(&self, key: IntSetting, result: &mut i32) -> bool {
        // The mock does not distinguish an unset port from 0.
        let values = self.values.borrow();
        *result = match key {
            IntSetting::ProxyHttpPort => values.http_port,
            IntSetting::ProxyHttpsPort => values.secure_port,
            IntSetting::ProxyFtpPort => values.ftp_port,
            IntSetting::ProxySocksPort => values.socks_port,
        };
        true
    }

    fn get_string_list(&self, key: StringListSetting, result: &mut Vec<String>) -> bool {
        let values = self.values.borrow();
        match key {
            StringListSetting::ProxyIgnoreHosts => *result = values.ignore_hosts.clone(),
        }
        // The mock does not distinguish an unset list from an empty one.
        !result.is_empty()
    }

    fn bypass_list_is_reversed(&self) -> bool {
        false
    }

    fn use_suffix_matching(&self) -> bool {
        false
    }
}

/// The observer of the service in [`SyncConfigGetter`]. It notes when the
/// configuration changes to the PAC URL that a test waits for.
#[derive(Default)]
pub(crate) struct ConfigObserver {
    expected_pac_url: RefCell<Option<GURL>>,
    matched: Cell<bool>,
}

impl ProxyConfigServiceObserver for ConfigObserver {
    fn on_proxy_config_changed(
        &self,
        config: &ProxyConfigWithAnnotation,
        _availability: ConfigAvailability,
    ) {
        let mut expected = self.expected_pac_url.borrow_mut();
        if config.value().has_pac_url() && Some(config.value().pac_url()) == expected.as_ref() {
            *expected = Some(GURL::default());
            self.matched.set(true);
        }
    }
}

/// `SyncConfigGetter`: runs the service's calls on the queues of the test and
/// gives the results back synchronously. The glib and main "threads" are task
/// queues; the main one is run before a result is read, as the C++ main thread
/// runs the posted calls first.
pub(crate) struct SyncConfigGetter {
    config_service: Option<ProxyConfigServiceLinux>,
    observer: Rc<ConfigObserver>,
    observer_dyn: Rc<dyn ProxyConfigServiceObserver>,
    glib: TaskQueue,
    main: TaskQueue,
    timer: Rc<TaskQueue>,
}

impl SyncConfigGetter {
    /// Takes the service and adds this getter as its observer.
    pub(crate) fn new(mut config_service: ProxyConfigServiceLinux) -> SyncConfigGetter {
        let observer = Rc::new(ConfigObserver::default());
        let observer_dyn: Rc<dyn ProxyConfigServiceObserver> = observer.clone();
        config_service.add_observer(Rc::clone(&observer_dyn));
        SyncConfigGetter {
            timer: config_service.timer_queue(),
            config_service: Some(config_service),
            observer,
            observer_dyn,
            glib: TaskQueue::default(),
            main: TaskQueue::default(),
        }
    }

    fn service(&self) -> &ProxyConfigServiceLinux {
        self.config_service
            .as_ref()
            .expect("the service lives until the getter is dropped")
    }

    /// Does the settings setup and the initial fetch, on the glib queue.
    pub(crate) fn setup_and_initial_fetch(&self) {
        let glib: Rc<dyn SequencedTaskRunner> = Rc::new(self.glib.clone());
        let main: Rc<dyn SequencedTaskRunner> = Rc::new(self.main.clone());
        self.service().setup_and_fetch_initial_config(
            glib,
            Some(main),
            traffic_annotation_for_tests(),
        );
    }

    /// Runs the main queue, then gets the latest configuration.
    pub(crate) fn sync_get_latest_proxy_config(
        &mut self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        self.main.run_until_idle();
        let service = self
            .config_service
            .as_mut()
            .expect("the service lives until the getter is dropped");
        service.get_latest_proxy_config(config)
    }

    /// `OnCheckProxyConfigSettings` on the service, as the test calls it.
    pub(crate) fn on_check_proxy_config_settings(&self) {
        self.service().on_check_proxy_config_settings();
    }

    /// `SetExpectedPacUrl`. Must be called before the settings change.
    pub(crate) fn set_expected_pac_url(&self, pac_url: &str) {
        *self.observer.expected_pac_url.borrow_mut() = Some(url_parse_s1::gurl(pac_url));
    }

    /// `WaitUntilPacUrlMatchesExpectation`. Runs the debounce timer of the
    /// notifications and the posted calls, and checks that the configuration
    /// changed to the expected PAC URL. The C++ waits for it instead.
    pub(crate) fn wait_until_pac_url_matches_expectation(&self) {
        self.timer.fast_forward_by(TimeDelta::from_secs(1));
        self.main.run_until_idle();
        assert!(
            self.observer.matched.replace(false),
            "the configuration did not change to the expected PAC URL"
        );
    }
}

impl Drop for SyncConfigGetter {
    fn drop(&mut self) {
        // The C++ destructor removes the observer and destroys the service on
        // the main thread, then runs that thread until it is idle.
        if let Some(mut service) = self.config_service.take() {
            service.remove_observer(&self.observer_dyn);
            drop(service);
        }
        self.main.run_until_idle();
    }
}

/// `base::Environment` and the inotify file descriptor of the tests. The
/// watcher reports only the events that the tests report with
/// [`FakeInotify::report`], in order. Its `add_watch` succeeds for a directory
/// that exists, as `inotify_add_watch` does.
#[derive(Clone, Default)]
pub(crate) struct FakeInotify(Rc<RefCell<FakeInotifyState>>);

#[derive(Default)]
struct FakeInotifyState {
    pending_events: Vec<Vec<u8>>,
    readable: Option<Rc<dyn Fn()>>,
}

impl FakeInotify {
    /// Reports an event for `name` in a watched directory. The readable
    /// callback runs after the event is queued, outside the borrow of the
    /// state, since it reads the events back.
    pub(crate) fn report(&self, name: &str) {
        self.0
            .borrow_mut()
            .pending_events
            .push(name.as_bytes().to_vec());
        let readable = self.0.borrow().readable.clone();
        if let Some(readable) = readable {
            readable();
        }
    }
}

impl InotifyBackend for FakeInotify {
    fn create(&self) -> Option<Box<dyn InotifyWatcher>> {
        Some(Box::new(FakeInotifyWatcher(Rc::clone(&self.0))))
    }
}

struct FakeInotifyWatcher(Rc<RefCell<FakeInotifyState>>);

impl InotifyWatcher for FakeInotifyWatcher {
    fn add_watch(&mut self, dir: &Path) -> bool {
        dir.is_dir()
    }

    fn read_events(&mut self) -> (Vec<Vec<u8>>, InotifyEnd) {
        // The reads return the bytes of `struct inotify_event`, as the kernel
        // writes them, and the names come from the parser of those bytes.
        let pending = std::mem::take(&mut self.0.borrow_mut().pending_events);
        let mut buffer = Vec::new();
        for name in &pending {
            buffer.extend(inotify_event_bytes(name));
        }
        (inotify_event_names(&buffer), InotifyEnd::WouldBlock)
    }

    fn watch_readable(&mut self, callback: Box<dyn Fn()>) {
        self.0.borrow_mut().readable = Some(Rc::from(callback));
    }
}

/// The backends of a service in the tests: only the inotify file descriptor,
/// which is the fake.
pub(crate) fn backends_with_inotify(inotify: &FakeInotify) -> Backends {
    Backends {
        gsettings: None,
        inotify: Some(Rc::new(inotify.clone())),
    }
}

/// A directory of the test user's home, removed when the fixture is dropped.
/// This is `ProxyConfigServiceLinuxTest`: the paths of KDE3, KDE4 and KDE5.
pub(crate) struct ProxyConfigServiceLinuxTest {
    pub(crate) user_home: PathBuf,
    pub(crate) config_home: PathBuf,
    pub(crate) config_xdg_home: PathBuf,
    pub(crate) config_kdedefaults_home: PathBuf,
    // KDE3 paths.
    pub(crate) kde_home: PathBuf,
    pub(crate) kioslaverc: PathBuf,
    // KDE4 paths.
    pub(crate) kde4_home: PathBuf,
    pub(crate) kde4_config: PathBuf,
    pub(crate) kioslaverc4: PathBuf,
    // KDE5 paths.
    pub(crate) kioslaverc5: PathBuf,
    pub(crate) kioslaverc5_xdg: PathBuf,
    pub(crate) kioslaverc5_kdedefaults: PathBuf,
}

static FIXTURE_COUNT: AtomicU64 = AtomicU64::new(0);

impl ProxyConfigServiceLinuxTest {
    /// `SetUp`: a new temporary home, with the `.kde/share/config` directory.
    /// The `.kde4` and `.config` directories are not created.
    pub(crate) fn new() -> ProxyConfigServiceLinuxTest {
        let count = FIXTURE_COUNT.fetch_add(1, Ordering::Relaxed);
        let user_home = std::env::temp_dir().join(format!(
            "net-proxy-resolution-s3-user-home-{}-{count}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&user_home);
        std::fs::create_dir_all(&user_home).expect("create the temporary home");

        let config_home = user_home.join(".config");
        let config_xdg_home = user_home.join("xdg");
        let config_kdedefaults_home = config_home.join("kdedefaults");

        let kde_home = user_home.join(".kde");
        let path = kde_home.join("share").join("config");
        std::fs::create_dir_all(&path).expect("create the KDE3 config directory");
        let kioslaverc = path.join("kioslaverc");

        let kde4_home = user_home.join(".kde4");
        let kde4_config = kde4_home.join("share").join("config");
        let kioslaverc4 = kde4_config.join("kioslaverc");

        let kioslaverc5 = config_home.join("kioslaverc");
        let kioslaverc5_xdg = config_xdg_home.join("kioslaverc");
        let kioslaverc5_kdedefaults = config_kdedefaults_home.join("kioslaverc");

        ProxyConfigServiceLinuxTest {
            user_home,
            config_home,
            config_xdg_home,
            config_kdedefaults_home,
            kde_home,
            kioslaverc,
            kde4_home,
            kde4_config,
            kioslaverc4,
            kioslaverc5,
            kioslaverc5_xdg,
            kioslaverc5_kdedefaults,
        }
    }

    /// The home directory as the text that the environment holds.
    pub(crate) fn home_text(&self) -> String {
        self.user_home.display().to_string()
    }
}

impl Drop for ProxyConfigServiceLinuxTest {
    fn drop(&mut self) {
        // TearDown: deletes the temporary home.
        let _ = std::fs::remove_dir_all(&self.user_home);
    }
}

/// `base::WriteFile`: true if the file was written.
pub(crate) fn write_file(path: &Path, contents: &str) -> bool {
    std::fs::write(path, contents).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_g_settings_test() {
        let empty_ignores: &[&str] = &[];
        let google_ignores: &[&str] = &["*.google.com"];
        let no_bools = [BoolSettingValue::False; 3];

        // Inspired from proxy_config_service_win_unittest.cc.
        // Very neat, but harder to track down failures though.
        struct Case {
            description: String,
            values: GSettingsValues,
            availability: ConfigAvailability,
            auto_detect: bool,
            pac_url: GURL,
            proxy_rules: ProxyRulesExpectation,
        }
        let tests = vec![
            Case {
                description: test_desc!("No proxying"),
                values: gsettings_values(
                    Some("none"),
                    Some(""),
                    [Some(""), Some(""), Some(""), Some("")],
                    [0, 0, 0, 0],
                    no_bools,
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Auto detect"),
                values: gsettings_values(
                    Some("auto"),
                    Some(""),
                    [Some(""), Some(""), Some(""), Some("")],
                    [0, 0, 0, 0],
                    no_bools,
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: true,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Valid PAC URL"),
                values: gsettings_values(
                    Some("auto"),
                    Some("http://wpad/wpad.dat"),
                    [Some(""), Some(""), Some(""), Some("")],
                    [0, 0, 0, 0],
                    no_bools,
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: url_parse_s1::gurl("http://wpad/wpad.dat"),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Invalid PAC URL"),
                values: gsettings_values(
                    Some("auto"),
                    Some("wpad.dat"),
                    [Some(""), Some(""), Some(""), Some("")],
                    [0, 0, 0, 0],
                    no_bools,
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Single-host in proxy list"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [Some("www.google.com"), Some(""), Some(""), Some("")],
                    [80, 0, 0, 0],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("www.google.com:80", ""),
            },
            Case {
                description: test_desc!("use_http_proxy is honored"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [Some("www.google.com"), Some(""), Some(""), Some("")],
                    [80, 0, 0, 0],
                    [
                        BoolSettingValue::False,
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("use_http_proxy and use_same_proxy are optional"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [Some("www.google.com"), Some(""), Some(""), Some("")],
                    [80, 0, 0, 0],
                    [
                        BoolSettingValue::Unset,
                        BoolSettingValue::Unset,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", ""),
            },
            Case {
                description: test_desc!("Single-host, different port"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [Some("www.google.com"), Some(""), Some(""), Some("")],
                    [88, 0, 0, 0],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("www.google.com:88", ""),
            },
            Case {
                description: test_desc!("Per-scheme proxy rules"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [
                        Some("www.google.com"),
                        Some("www.foo.com"),
                        Some("ftp.foo.com"),
                        Some(""),
                    ],
                    [88, 110, 121, 0],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::per_scheme(
                    "www.google.com:88",
                    "www.foo.com:110",
                    "ftp.foo.com:121",
                    "",
                ),
            },
            Case {
                description: test_desc!("socks"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [Some(""), Some(""), Some(""), Some("socks.com")],
                    [0, 0, 0, 99],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("socks5://socks.com:99", ""),
            },
            Case {
                description: test_desc!("Per-scheme proxy rules with fallback to SOCKS"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [
                        Some("www.google.com"),
                        Some("www.foo.com"),
                        Some("ftp.foo.com"),
                        Some("foobar.net"),
                    ],
                    [88, 110, 121, 99],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::per_scheme_with_socks(
                    "www.google.com:88",
                    "www.foo.com:110",
                    "ftp.foo.com:121",
                    "socks5://foobar.net:99",
                    "",
                ),
            },
            Case {
                description: test_desc!(
                    "Per-scheme proxy rules (just HTTP) with fallback to SOCKS"
                ),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [
                        Some("www.google.com"),
                        Some(""),
                        Some(""),
                        Some("foobar.net"),
                    ],
                    [88, 0, 0, 99],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                        BoolSettingValue::False,
                    ],
                    empty_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::per_scheme_with_socks(
                    "www.google.com:88",
                    "",
                    "",
                    "socks5://foobar.net:99",
                    "",
                ),
            },
            Case {
                description: test_desc!("Bypass *.google.com"),
                values: gsettings_values(
                    Some("manual"),
                    Some(""),
                    [Some("www.google.com"), Some(""), Some(""), Some("")],
                    [80, 0, 0, 0],
                    [
                        BoolSettingValue::True,
                        BoolSettingValue::True,
                        BoolSettingValue::False,
                    ],
                    google_ignores,
                ),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("www.google.com:80", "*.google.com"),
            },
        ];

        for case in &tests {
            let getter = MockSettingGetter::new(Rc::new(RefCell::new(case.values.clone())));
            let service = ProxyConfigServiceLinux::with_setting_getter(
                Rc::new(MockEnvironment::default()),
                Box::new(getter),
                traffic_annotation_for_tests(),
                deps(),
            );
            let mut sync_config_getter = SyncConfigGetter::new(service);
            let mut config = ProxyConfigWithAnnotation::default();
            sync_config_getter.setup_and_initial_fetch();
            let availability = sync_config_getter.sync_get_latest_proxy_config(&mut config);
            assert_eq!(case.availability, availability, "{}", case.description);

            if availability == ConfigAvailability::Valid {
                assert!(config.value().from_system(), "{}", case.description);
                assert_eq!(
                    case.auto_detect,
                    config.value().auto_detect(),
                    "{}",
                    case.description
                );
                assert_eq!(
                    &case.pac_url,
                    config.value().pac_url(),
                    "{}",
                    case.description
                );
                assert_rules_match(&case.proxy_rules, config.value().proxy_rules());
            }
        }
    }

    #[test]
    fn basic_env_test() {
        // Inspired from proxy_config_service_win_unittest.cc.
        struct Case {
            description: String,
            values: EnvVarValues,
            availability: ConfigAvailability,
            auto_detect: bool,
            pac_url: GURL,
            proxy_rules: ProxyRulesExpectation,
        }
        let tests = vec![
            Case {
                description: test_desc!("No proxying"),
                values: EnvVarValues::from_array([
                    None, // DESKTOP_SESSION
                    None, // HOME
                    None, // KDEHOME
                    None, // KDE_SESSION_VERSION
                    None, // XDG_CURRENT_DESKTOP
                    None, // auto_proxy
                    None, // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None,      // SOCKS
                    Some("*"), // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Auto detect"),
                values: EnvVarValues::from_array([
                    None,     // DESKTOP_SESSION
                    None,     // HOME
                    None,     // KDEHOME
                    None,     // KDE_SESSION_VERSION
                    None,     // XDG_CURRENT_DESKTOP
                    Some(""), // auto_proxy
                    None,     // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: true,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Valid PAC URL"),
                values: EnvVarValues::from_array([
                    None,                         // DESKTOP_SESSION
                    None,                         // HOME
                    None,                         // KDEHOME
                    None,                         // KDE_SESSION_VERSION
                    None,                         // XDG_CURRENT_DESKTOP
                    Some("http://wpad/wpad.dat"), // auto_proxy
                    None,                         // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: url_parse_s1::gurl("http://wpad/wpad.dat"),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Invalid PAC URL"),
                values: EnvVarValues::from_array([
                    None,             // DESKTOP_SESSION
                    None,             // HOME
                    None,             // KDEHOME
                    None,             // KDE_SESSION_VERSION
                    None,             // XDG_CURRENT_DESKTOP
                    Some("wpad.dat"), // auto_proxy
                    None,             // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::empty(),
            },
            Case {
                description: test_desc!("Single-host in proxy list"),
                values: EnvVarValues::from_array([
                    None,                   // DESKTOP_SESSION
                    None,                   // HOME
                    None,                   // KDEHOME
                    None,                   // KDE_SESSION_VERSION
                    None,                   // XDG_CURRENT_DESKTOP
                    None,                   // auto_proxy
                    Some("www.google.com"), // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("www.google.com:80", ""),
            },
            Case {
                description: test_desc!("Single-host, different port"),
                values: EnvVarValues::from_array([
                    None,                      // DESKTOP_SESSION
                    None,                      // HOME
                    None,                      // KDEHOME
                    None,                      // KDE_SESSION_VERSION
                    None,                      // XDG_CURRENT_DESKTOP
                    None,                      // auto_proxy
                    Some("www.google.com:99"), // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("www.google.com:99", ""),
            },
            Case {
                description: test_desc!("Tolerate a scheme"),
                values: EnvVarValues::from_array([
                    None,                             // DESKTOP_SESSION
                    None,                             // HOME
                    None,                             // KDEHOME
                    None,                             // KDE_SESSION_VERSION
                    None,                             // XDG_CURRENT_DESKTOP
                    None,                             // auto_proxy
                    Some("http://www.google.com:99"), // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("www.google.com:99", ""),
            },
            Case {
                description: test_desc!("Per-scheme proxy rules"),
                values: EnvVarValues::from_array([
                    None, // DESKTOP_SESSION
                    None, // HOME
                    None, // KDEHOME
                    None, // KDE_SESSION_VERSION
                    None, // XDG_CURRENT_DESKTOP
                    None, // auto_proxy
                    None, // all_proxy
                    Some("www.google.com:80"),
                    Some("www.foo.com:110"),
                    Some("ftp.foo.com:121"), // per-proto
                    None,
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::per_scheme(
                    "www.google.com:80",
                    "www.foo.com:110",
                    "ftp.foo.com:121",
                    "",
                ),
            },
            Case {
                description: test_desc!("socks"),
                values: EnvVarValues::from_array([
                    None,     // DESKTOP_SESSION
                    None,     // HOME
                    None,     // KDEHOME
                    None,     // KDE_SESSION_VERSION
                    None,     // XDG_CURRENT_DESKTOP
                    None,     // auto_proxy
                    Some(""), // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    Some("socks.com:888"),
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("socks5://socks.com:888", ""),
            },
            Case {
                description: test_desc!("socks4"),
                values: EnvVarValues::from_array([
                    None,     // DESKTOP_SESSION
                    None,     // HOME
                    None,     // KDEHOME
                    None,     // KDE_SESSION_VERSION
                    None,     // XDG_CURRENT_DESKTOP
                    None,     // auto_proxy
                    Some(""), // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    Some("socks.com:888"),
                    Some("4"), // SOCKS
                    None,      // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("socks4://socks.com:888", ""),
            },
            Case {
                description: test_desc!("socks default port"),
                values: EnvVarValues::from_array([
                    None,     // DESKTOP_SESSION
                    None,     // HOME
                    None,     // KDEHOME
                    None,     // KDE_SESSION_VERSION
                    None,     // XDG_CURRENT_DESKTOP
                    None,     // auto_proxy
                    Some(""), // all_proxy
                    None,
                    None,
                    None, // per-proto proxies
                    Some("socks.com"),
                    None, // SOCKS
                    None, // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single("socks5://socks.com:1080", ""),
            },
            Case {
                description: test_desc!("bypass"),
                values: EnvVarValues::from_array([
                    None,                   // DESKTOP_SESSION
                    None,                   // HOME
                    None,                   // KDEHOME
                    None,                   // KDE_SESSION_VERSION
                    None,                   // XDG_CURRENT_DESKTOP
                    None,                   // auto_proxy
                    Some("www.google.com"), // all_proxy
                    None,
                    None,
                    None, // per-proto
                    None,
                    None,                                                     // SOCKS
                    Some(".google.com, foo.com:99, 1.2.3.4:22, 127.0.0.1/8"), // no_proxy
                    None,
                ]),
                availability: ConfigAvailability::Valid,
                auto_detect: false,
                pac_url: GURL::default(),
                proxy_rules: ProxyRulesExpectation::single(
                    "www.google.com:80",
                    "*.google.com,*foo.com:99,1.2.3.4:22,127.0.0.1/8",
                ),
            },
        ];

        for case in &tests {
            let env = MockEnvironment {
                values: case.values.clone(),
            };
            // The setting getter has no values, so the settings are unset.
            let getter = MockSettingGetter::new(Rc::new(RefCell::new(GSettingsValues::default())));
            let mut sync_config_getter =
                SyncConfigGetter::new(ProxyConfigServiceLinux::with_setting_getter(
                    Rc::new(env),
                    Box::new(getter),
                    traffic_annotation_for_tests(),
                    deps(),
                ));
            let mut config = ProxyConfigWithAnnotation::default();
            sync_config_getter.setup_and_initial_fetch();
            let availability = sync_config_getter.sync_get_latest_proxy_config(&mut config);
            assert_eq!(case.availability, availability, "{}", case.description);

            if availability == ConfigAvailability::Valid {
                assert!(!config.value().from_system(), "{}", case.description);
                assert_eq!(
                    case.auto_detect,
                    config.value().auto_detect(),
                    "{}",
                    case.description
                );
                assert_eq!(
                    &case.pac_url,
                    config.value().pac_url(),
                    "{}",
                    case.description
                );
                assert_rules_match(&case.proxy_rules, config.value().proxy_rules());
            }
        }
    }

    #[test]
    fn g_settings_notification() {
        let values = Rc::new(RefCell::new(GSettingsValues::default()));
        let getter = MockSettingGetter::new(Rc::clone(&values));
        let mut sync_config_getter =
            SyncConfigGetter::new(ProxyConfigServiceLinux::with_setting_getter(
                Rc::new(MockEnvironment::default()),
                Box::new(getter),
                traffic_annotation_for_tests(),
                deps(),
            ));
        let mut config = ProxyConfigWithAnnotation::default();

        // Start with no proxy.
        values.borrow_mut().mode = Some("none".to_string());
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config)
        );
        assert!(!config.value().auto_detect());

        // Now set to auto-detect.
        values.borrow_mut().mode = Some("auto".to_string());
        // Simulate setting change notification callback.
        sync_config_getter.on_check_proxy_config_settings();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config)
        );
        assert!(config.value().auto_detect());

        // Simulate two settings changes, where PROXY_MODE is missing. This will make
        // the settings be interpreted as DIRECT.
        //
        // Trigering the check a *second* time is a regression test for
        // https://crbug.com/848237, where a comparison is done between two nullopts.
        for _ in 0..2 {
            values.borrow_mut().mode = None;
            sync_config_getter.on_check_proxy_config_settings();
            assert_eq!(
                ConfigAvailability::Valid,
                sync_config_getter.sync_get_latest_proxy_config(&mut config)
            );
            assert!(config.value().from_system());
            assert!(!config.value().auto_detect());
            assert!(config.value().proxy_rules().empty());
        }
    }

    #[test]
    fn unset_desktop_marks_from_system() {
        let fixture = ProxyConfigServiceLinuxTest::new();
        let inotify = FakeInotify::default();
        for desktop in ["sway", "KDE"] {
            let env = MockEnvironment {
                values: EnvVarValues {
                    xdg_current_desktop: Some(desktop.to_string()),
                    kde_session_version: Some("6".to_string()),
                    home: Some(fixture.home_text()),
                    ..EnvVarValues::default()
                },
            };
            let mut sync_config_getter =
                SyncConfigGetter::new(ProxyConfigServiceLinux::with_environment(
                    Rc::new(env),
                    traffic_annotation_for_tests(),
                    deps(),
                    &backends_with_inotify(&inotify),
                ));
            let mut config = ProxyConfigWithAnnotation::default();
            sync_config_getter.setup_and_initial_fetch();
            assert_eq!(
                ConfigAvailability::Valid,
                sync_config_getter.sync_get_latest_proxy_config(&mut config),
                "{desktop}"
            );
            assert!(config.value().from_system(), "{desktop}");
            assert!(!config.value().auto_detect(), "{desktop}");
            assert!(config.value().proxy_rules().empty(), "{desktop}");
        }
    }
}
