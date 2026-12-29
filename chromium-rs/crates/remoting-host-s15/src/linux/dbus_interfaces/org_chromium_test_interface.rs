// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_chromium_TestInterface.h`.
//!
//! The C++ namespace `remoting::org_chromium_TestInterface` is this module,
//! `org_chromium_test_interface`. Each C++ struct with `kInterfaceName` and
//! `kMethodName` (or `kPropertyName`, or `kSignalName`) is a unit struct that
//! implements the matching trait of `remoting-host-s9`, so that it can be used
//! as the `Spec` of a call, a property or a signal. The `gvariant::Type`
//! constants of C++ are the GVariant type strings, joined without the spaces.

use remoting_host_s9::linux::gdbus_connection_ref::{MethodSpec, PropertySpec, SignalSpec};

const INTERFACE_NAME: &str = "org.chromium.TestInterface";

/// Method `Echo`.
pub struct Echo;

impl MethodSpec for Echo {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "Echo";
    const IN_TYPE: &'static str = "(s)";
    const OUT_TYPE: &'static str = "(s)";
}

/// Method `SlowEcho`.
pub struct SlowEcho;

impl MethodSpec for SlowEcho {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "SlowEcho";
    const IN_TYPE: &'static str = "(s)";
    const OUT_TYPE: &'static str = "(s)";
}

/// Method `AsyncEcho`.
pub struct AsyncEcho;

impl MethodSpec for AsyncEcho {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "AsyncEcho";
    const IN_TYPE: &'static str = "(s)";
    const OUT_TYPE: &'static str = "(s)";
}

/// Method `BrokenMethod`. Always fails.
pub struct BrokenMethod;

impl MethodSpec for BrokenMethod {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "BrokenMethod";
    const IN_TYPE: &'static str = "r";
    const OUT_TYPE: &'static str = "()";
}

/// Method `PerformAction`.
pub struct PerformAction;

impl MethodSpec for PerformAction {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const METHOD_NAME: &'static str = "PerformAction";
    const IN_TYPE: &'static str = "(so)";
    const OUT_TYPE: &'static str = "()";
}

/// Property `Name`.
pub struct Name;

impl PropertySpec for Name {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = "Name";
    const TYPE: &'static str = "s";
    const READABLE: bool = true;
    const WRITABLE: bool = true;
}

/// Property `Version`.
pub struct Version;

impl PropertySpec for Version {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = "Version";
    const TYPE: &'static str = "n";
    const READABLE: bool = true;
    const WRITABLE: bool = false;
}

/// Property `Methods`.
pub struct Methods;

impl PropertySpec for Methods {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = "Methods";
    const TYPE: &'static str = "as";
    const READABLE: bool = true;
    const WRITABLE: bool = false;
}

/// Property `Objects`.
pub struct Objects;

impl PropertySpec for Objects {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = "Objects";
    const TYPE: &'static str = "ao";
    const READABLE: bool = true;
    const WRITABLE: bool = false;
}

/// Property `Bytes`.
pub struct Bytes;

impl PropertySpec for Bytes {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = "Bytes";
    const TYPE: &'static str = "ay";
    const READABLE: bool = true;
    const WRITABLE: bool = false;
}

/// Signal `Test`.
pub struct Test;

impl SignalSpec for Test {
    const INTERFACE_NAME: &'static str = INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = "Test";
    const TYPE: &'static str = "(s)";
}
