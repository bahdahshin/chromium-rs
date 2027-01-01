// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the helpers of `proxy_config_service_linux`. The C++ unit tests of
//! the file are not ported yet; see the crate documentation.

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_base_s2::proxy_server::Scheme;

use crate::proxy_config_service_linux::{
    fixup_proxy_host_scheme, host_setting_to_port_setting, InotifyBackend, InotifyEnd,
    InotifyWatcher, SettingGetter, SettingGetterImplKDE,
};
use crate::proxy_config_service_linux::{IntSetting, StringSetting};
use crate::xdg_util::{get_desktop_environment, DesktopEnvironment, Environment};

/// An environment from a fixed table of variables.
struct FakeEnvironment(HashMap<&'static str, &'static str>);

impl Environment for FakeEnvironment {
    fn get_var(&self, name: &str) -> Option<String> {
        self.0.get(name).map(|value| value.to_string())
    }
}

fn env(pairs: &[(&'static str, &'static str)]) -> FakeEnvironment {
    FakeEnvironment(pairs.iter().copied().collect())
}

#[test]
fn fixup_strips_scheme_and_authentication() {
    assert_eq!(
        fixup_proxy_host_scheme(Scheme::Http, "http://user:pw@proxy:8080/".to_string()),
        "proxy:8080"
    );
    assert_eq!(
        fixup_proxy_host_scheme(Scheme::Http, "proxy:8080".to_string()),
        "proxy:8080"
    );
}

#[test]
fn fixup_adds_socks_scheme() {
    assert_eq!(
        fixup_proxy_host_scheme(Scheme::Socks4, "host:1080".to_string()),
        "socks4://host:1080"
    );
    assert_eq!(
        fixup_proxy_host_scheme(Scheme::Socks5, "host:1080".to_string()),
        "socks5://host:1080"
    );
    // A socks4:// prefix turns a SOCKS5 default into SOCKS4.
    assert_eq!(
        fixup_proxy_host_scheme(Scheme::Socks5, "SOCKS4://host:1080".to_string()),
        "socks4://host:1080"
    );
}

#[test]
fn host_settings_map_to_port_settings() {
    assert_eq!(
        host_setting_to_port_setting(StringSetting::ProxyHttpHost),
        IntSetting::ProxyHttpPort
    );
    assert_eq!(
        host_setting_to_port_setting(StringSetting::ProxySocksHost),
        IntSetting::ProxySocksPort
    );
}

#[test]
fn desktop_environment_from_xdg_current_desktop() {
    assert_eq!(
        get_desktop_environment(&env(&[("XDG_CURRENT_DESKTOP", "GNOME")])),
        DesktopEnvironment::Gnome
    );
    assert_eq!(
        get_desktop_environment(&env(&[
            ("XDG_CURRENT_DESKTOP", "KDE"),
            ("KDE_SESSION_VERSION", "6")
        ])),
        DesktopEnvironment::Kde6
    );
    assert_eq!(
        get_desktop_environment(&env(&[("DESKTOP_SESSION", "kde")])),
        DesktopEnvironment::Kde3
    );
    assert_eq!(
        get_desktop_environment(&env(&[])),
        DesktopEnvironment::Other
    );
}

/// An inotify descriptor that reports no events and accepts every directory.
struct NoWatcher;

impl InotifyWatcher for NoWatcher {
    fn add_watch(&mut self, _dir: &Path) -> bool {
        true
    }

    fn read_events(&mut self) -> (Vec<Vec<u8>>, InotifyEnd) {
        (Vec::new(), InotifyEnd::WouldBlock)
    }

    fn watch_readable(&mut self, _callback: Box<dyn Fn()>) {}
}

/// An environment whose values are built at run time.
struct OwnedEnvironment(HashMap<&'static str, String>);

impl Environment for OwnedEnvironment {
    fn get_var(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }
}

struct NoInotify;

impl InotifyBackend for NoInotify {
    fn create(&self) -> Option<Box<dyn InotifyWatcher>> {
        Some(Box::new(NoWatcher))
    }
}

#[test]
fn kde6_reads_kioslaverc_from_each_xdg_config_dir() {
    // The second entry of XDG_CONFIG_DIRS holds the kioslaverc. The directories
    // are separated by ':', as in base::SplitString.
    let base = std::env::temp_dir().join(format!(
        "net-proxy-resolution-s3-xdg-{}",
        std::process::id()
    ));
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    std::fs::create_dir_all(&dir_a).expect("create dir a");
    std::fs::create_dir_all(&dir_b).expect("create dir b");
    std::fs::write(
        dir_b.join("kioslaverc"),
        "[Proxy Settings]\nProxyType=1\nhttpProxy=host.example 8080\n",
    )
    .expect("write kioslaverc");
    let config_dirs = format!("{}:{}", dir_a.display(), dir_b.display());
    let home = base.join("home").display().to_string();
    let values: HashMap<&'static str, String> = HashMap::from([
        ("XDG_CURRENT_DESKTOP", "KDE".to_string()),
        ("KDE_SESSION_VERSION", "6".to_string()),
        ("HOME", home),
        ("XDG_CONFIG_DIRS", config_dirs),
    ]);

    let mut getter = SettingGetterImplKDE::new(
        Rc::new(OwnedEnvironment(values)),
        Rc::new(NoInotify),
        Rc::new(TaskQueue::default()),
    );
    assert!(getter.init(Rc::new(TaskQueue::default())));

    let mut mode = String::new();
    assert!(getter.get_string(StringSetting::ProxyMode, &mut mode));
    assert_eq!(mode, "manual");
    let mut http_host = String::new();
    assert!(getter.get_string(StringSetting::ProxyHttpHost, &mut http_host));
    assert_eq!(http_host, "host.example:8080");

    let _ = std::fs::remove_dir_all(&base);
}
