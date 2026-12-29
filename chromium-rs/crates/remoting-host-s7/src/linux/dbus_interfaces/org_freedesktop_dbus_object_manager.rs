// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_DBus_ObjectManager.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interfaces, as constants, and
//! has no functions. Each C++ namespace is a module here, except the namespace
//! that has the name of the file, whose items are at the top of this file.

// The C++ namespace `org_freedesktop_DBus_ObjectManager`.

/// Method `GetManagedObjects`.
pub struct GetManagedObjects;

impl GetManagedObjects {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.DBus.ObjectManager";
    pub const METHOD_NAME: &'static str = "GetManagedObjects";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(a{oa{sa{sv}}})";
}

/// Signal `InterfacesAdded`.
pub struct InterfacesAdded;

impl InterfacesAdded {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.DBus.ObjectManager";
    pub const SIGNAL_NAME: &'static str = "InterfacesAdded";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(oa{sa{sv}})";
}

/// Signal `InterfacesRemoved`.
pub struct InterfacesRemoved;

impl InterfacesRemoved {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.DBus.ObjectManager";
    pub const SIGNAL_NAME: &'static str = "InterfacesRemoved";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(oas)";
}
