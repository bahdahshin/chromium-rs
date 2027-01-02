// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base/nix/xdg_util.{h,cc}` that `proxy_config_service_linux`
//! uses: `base::nix::GetDesktopEnvironment`, and the `base::Environment`
//! interface it reads the variables through.
//!
//! The other functions of `xdg_util.cc` (XDG directories, the app sandbox and
//! the activation token) are not ported in this crate.

use std::ffi::OsString;

/// `base::Environment`: reads the process environment variables.
pub trait Environment {
    /// `GetVar`: the value of the variable, or `None` if it is not set.
    fn get_var(&self, name: &str) -> Option<String>;

    /// `HasVar`: true if `get_var` has a value.
    fn has_var(&self, name: &str) -> bool {
        self.get_var(name).is_some()
    }
}

/// `base::Environment::Create()` on Linux: reads the real process environment.
///
/// A variable whose value is not valid UTF-8 is reported as not set, since
/// `Environment::get_var` returns a `String`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn get_var(&self, name: &str) -> Option<String> {
        std::env::var_os(name).and_then(value_as_string)
    }
}

/// The value of a variable as a `String`: a value that is not valid UTF-8 is
/// reported as not set.
fn value_as_string(value: OsString) -> Option<String> {
    value.into_string().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn utf8_value_is_kept() {
        assert_eq!(
            value_as_string(OsString::from("proxy.example:3128")),
            Some("proxy.example:3128".to_string())
        );
    }

    #[test]
    fn non_utf8_value_is_unset() {
        let value = OsString::from_vec(b"http://proxy\xff.example:3128".to_vec());
        assert_eq!(value_as_string(value), None);
    }
}

/// `base::nix::DesktopEnvironment`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopEnvironment {
    Other = 0,
    Cinnamon = 1,
    Deepin = 2,
    Gnome = 3,
    Kde3 = 4,
    Kde4 = 5,
    Kde5 = 6,
    Pantheon = 7,
    Ukui = 8,
    Unity = 9,
    Xfce = 10,
    Lxqt = 11,
    Kde6 = 12,
    Cosmic = 13,
}

/// `kXdgCurrentDesktopEnvVar`.
const XDG_CURRENT_DESKTOP_ENV_VAR: &str = "XDG_CURRENT_DESKTOP";
/// `kKDESessionEnvVar`.
const KDE_SESSION_ENV_VAR: &str = "KDE_SESSION_VERSION";

/// `base::nix::GetDesktopEnvironment`.
///
/// The names in `XDG_CURRENT_DESKTOP` are checked first, in order. Then the
/// legacy `DESKTOP_SESSION` and the marker variables are checked.
pub fn get_desktop_environment(env: &dyn Environment) -> DesktopEnvironment {
    if let Some(xdg_current_desktop) = env.get_var(XDG_CURRENT_DESKTOP_ENV_VAR) {
        // SplitStringPiece(..., ":", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY).
        for raw in xdg_current_desktop.split(':') {
            let value = chromium_base::strings::trim_ascii_whitespace(raw);
            if value.is_empty() {
                continue;
            }
            match value {
                "Unity" => {
                    let desktop_session = env.get_var("DESKTOP_SESSION").unwrap_or_default();
                    if desktop_session.contains("gnome-fallback") {
                        return DesktopEnvironment::Gnome;
                    }
                    return DesktopEnvironment::Unity;
                }
                "Deepin" => return DesktopEnvironment::Deepin,
                "GNOME" => return DesktopEnvironment::Gnome,
                "X-Cinnamon" => return DesktopEnvironment::Cinnamon,
                "KDE" => {
                    let kde_session = env.get_var(KDE_SESSION_ENV_VAR).unwrap_or_default();
                    if kde_session == "5" {
                        return DesktopEnvironment::Kde5;
                    }
                    if kde_session == "6" {
                        return DesktopEnvironment::Kde6;
                    }
                    return DesktopEnvironment::Kde4;
                }
                "Pantheon" => return DesktopEnvironment::Pantheon,
                "XFCE" => return DesktopEnvironment::Xfce,
                "UKUI" => return DesktopEnvironment::Ukui,
                "LXQt" => return DesktopEnvironment::Lxqt,
                "COSMIC" => return DesktopEnvironment::Cosmic,
                _ => {}
            }
        }
    }

    let desktop_session = env.get_var("DESKTOP_SESSION").unwrap_or_default();
    if desktop_session == "deepin" {
        return DesktopEnvironment::Deepin;
    }
    if desktop_session == "gnome" || desktop_session == "mate" {
        return DesktopEnvironment::Gnome;
    }
    if desktop_session == "kde4" || desktop_session == "kde-plasma" {
        return DesktopEnvironment::Kde4;
    }
    if desktop_session == "kde" {
        if env.has_var(KDE_SESSION_ENV_VAR) {
            return DesktopEnvironment::Kde4;
        }
        return DesktopEnvironment::Kde3;
    }
    if desktop_session.contains("xfce") || desktop_session == "xubuntu" {
        return DesktopEnvironment::Xfce;
    }
    if desktop_session == "ukui" {
        return DesktopEnvironment::Ukui;
    }
    if env.has_var("GNOME_DESKTOP_SESSION_ID") {
        return DesktopEnvironment::Gnome;
    }
    if env.has_var("KDE_FULL_SESSION") {
        if env.has_var(KDE_SESSION_ENV_VAR) {
            return DesktopEnvironment::Kde4;
        }
        return DesktopEnvironment::Kde3;
    }
    DesktopEnvironment::Other
}
