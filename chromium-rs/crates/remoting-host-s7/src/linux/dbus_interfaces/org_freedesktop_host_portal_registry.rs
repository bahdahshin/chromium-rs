// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_host_portal_Registry.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interfaces, as constants, and
//! has no functions. Each C++ namespace is a module here, except the namespace
//! that has the name of the file, whose items are at the top of this file.

// The C++ namespace `org_freedesktop_host_portal_Registry`.

/// Method `Register`.
pub struct Register;

impl Register {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.host.portal.Registry";
    pub const METHOD_NAME: &'static str = "Register";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(sa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Property `version`.
pub struct Version;

impl Version {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.host.portal.Registry";
    pub const PROPERTY_NAME: &'static str = "version";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}
