// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the helpers of `proxy_config_service_linux`. The C++ unit tests of
//! the file are not ported yet; see the crate documentation.

use std::collections::HashMap;

use net_base_s2::proxy_server::Scheme;

use crate::proxy_config_service_linux::{fixup_proxy_host_scheme, host_setting_to_port_setting};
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
