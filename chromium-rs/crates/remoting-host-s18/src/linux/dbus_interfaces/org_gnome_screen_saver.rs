// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_gnome_ScreenSaver.h`, which
//! is generated from the interface description of `org.gnome.ScreenSaver`.
//!
//! The C++ namespace `remoting::org_gnome_ScreenSaver` is this module,
//! `org_gnome_screen_saver`. Each struct implements the matching trait of
//! `remoting-host-s9`, as `org_freedesktop_screen_saver` in `remoting-host-s15`.
//! The GVariant types are strings here.

use remoting_host_s9::linux::gdbus_connection_ref::{MethodSpec, SignalSpec};

const INTERFACE_NAME: &str = "org.gnome.ScreenSaver";

/// Method `Lock`.
pub struct Lock;

impl MethodSpec for Lock {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "Lock";
    const IN_TYPE: &'static str = "()";
    const OUT_TYPE: &'static str = "()";
}

/// Method `GetActive`.
pub struct GetActive;

impl MethodSpec for GetActive {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "GetActive";
    const IN_TYPE: &'static str = "()";
    /// `active`.
    const OUT_TYPE: &'static str = "(b)";
}

/// Method `SetActive`.
pub struct SetActive;

impl MethodSpec for SetActive {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "SetActive";
    /// `value`.
    const IN_TYPE: &'static str = "(b)";
    const OUT_TYPE: &'static str = "()";
}

/// Method `GetActiveTime`.
pub struct GetActiveTime;

impl MethodSpec for GetActiveTime {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "GetActiveTime";
    const IN_TYPE: &'static str = "()";
    /// `value`.
    const OUT_TYPE: &'static str = "(u)";
}

/// Signal `ActiveChanged`.
pub struct ActiveChanged;

impl SignalSpec for ActiveChanged {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = "ActiveChanged";
    /// `new_value`.
    const TYPE: &'static str = "(b)";
}

/// Signal `WakeUpScreen`.
pub struct WakeUpScreen;

impl SignalSpec for WakeUpScreen {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = "WakeUpScreen";
    const TYPE: &'static str = "()";
}

#[cfg(test)]
mod tests {
    use remoting_host_s9::linux::gdbus_connection_ref::{MethodSpec, SignalSpec};

    use super::{ActiveChanged, GetActive, GetActiveTime, Lock, SetActive, WakeUpScreen};

    #[test]
    fn method_names_and_types() {
        assert_eq!(Lock::INTERFACE_NAME, "org.gnome.ScreenSaver");
        assert_eq!(Lock::METHOD_NAME, "Lock");
        assert_eq!((Lock::IN_TYPE, Lock::OUT_TYPE), ("()", "()"));
        assert_eq!((GetActive::IN_TYPE, GetActive::OUT_TYPE), ("()", "(b)"));
        assert_eq!((SetActive::IN_TYPE, SetActive::OUT_TYPE), ("(b)", "()"));
        assert_eq!(
            (GetActiveTime::IN_TYPE, GetActiveTime::OUT_TYPE),
            ("()", "(u)")
        );
        assert_eq!(GetActiveTime::METHOD_NAME, "GetActiveTime");
    }

    #[test]
    fn signal_names_and_types() {
        assert_eq!(ActiveChanged::SIGNAL_NAME, "ActiveChanged");
        assert_eq!(ActiveChanged::TYPE, "(b)");
        assert_eq!(WakeUpScreen::SIGNAL_NAME, "WakeUpScreen");
        assert_eq!(WakeUpScreen::TYPE, "()");
        assert_eq!(WakeUpScreen::INTERFACE_NAME, "org.gnome.ScreenSaver");
    }
}
