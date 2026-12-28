// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_ScreenSaver.h`,
//! which is generated from `org_freedesktop_ScreenSaver.xml`.
//!
//! The C++ namespace `remoting::org_freedesktop_ScreenSaver` is this module,
//! `org_freedesktop_screen_saver`. Each struct implements the matching trait of
//! `remoting-host-s9`. See the module `org_chromium_test_interface` for the
//! convention.

use remoting_host_s9::linux::gdbus_connection_ref::{MethodSpec, SignalSpec};

const INTERFACE_NAME: &str = "org.freedesktop.ScreenSaver";

/// Method `Lock`.
pub struct Lock;

impl MethodSpec for Lock {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "Lock";
    const IN_TYPE: &'static str = "()";
    const OUT_TYPE: &'static str = "()";
}

/// Method `SimulateUserActivity`.
pub struct SimulateUserActivity;

impl MethodSpec for SimulateUserActivity {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "SimulateUserActivity";
    const IN_TYPE: &'static str = "()";
    const OUT_TYPE: &'static str = "()";
}

/// Method `GetActive`.
pub struct GetActive;

impl MethodSpec for GetActive {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "GetActive";
    const IN_TYPE: &'static str = "()";
    const OUT_TYPE: &'static str = "(b)";
}

/// Method `GetActiveTime`.
pub struct GetActiveTime;

impl MethodSpec for GetActiveTime {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "GetActiveTime";
    const IN_TYPE: &'static str = "()";
    const OUT_TYPE: &'static str = "(u)";
}

/// Method `GetSessionIdleTime`.
pub struct GetSessionIdleTime;

impl MethodSpec for GetSessionIdleTime {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "GetSessionIdleTime";
    const IN_TYPE: &'static str = "()";
    const OUT_TYPE: &'static str = "(u)";
}

/// Method `SetActive`.
pub struct SetActive;

impl MethodSpec for SetActive {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "SetActive";
    const IN_TYPE: &'static str = "(b)";
    const OUT_TYPE: &'static str = "(b)";
}

/// Method `Inhibit`.
pub struct Inhibit;

impl MethodSpec for Inhibit {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "Inhibit";
    const IN_TYPE: &'static str = "(ss)";
    const OUT_TYPE: &'static str = "(u)";
}

/// Method `UnInhibit`.
pub struct UnInhibit;

impl MethodSpec for UnInhibit {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "UnInhibit";
    const IN_TYPE: &'static str = "(u)";
    const OUT_TYPE: &'static str = "()";
}

/// Method `Throttle`.
pub struct Throttle;

impl MethodSpec for Throttle {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "Throttle";
    const IN_TYPE: &'static str = "(ss)";
    const OUT_TYPE: &'static str = "(u)";
}

/// Method `UnThrottle`.
pub struct UnThrottle;

impl MethodSpec for UnThrottle {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "UnThrottle";
    const IN_TYPE: &'static str = "(u)";
    const OUT_TYPE: &'static str = "()";
}

/// Signal `ActiveChanged`.
pub struct ActiveChanged;

impl SignalSpec for ActiveChanged {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = "ActiveChanged";
    const TYPE: &'static str = "(b)";
}
