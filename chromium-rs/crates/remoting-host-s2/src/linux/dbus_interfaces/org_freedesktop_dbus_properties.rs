// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_DBus_Properties.h`.
//!
//! The C++ file is generated from the D-Bus XML. Each structure there is a
//! module here. The `gvariant::Type` strings are `&str`, and the C++ string
//! pieces are joined.

/// The interface name, shared by every member.
pub const INTERFACE_NAME: &str = "org.freedesktop.DBus.Properties";

/// The `Get` method.
pub mod get {
    /// `Get::kInterfaceName`.
    pub const INTERFACE_NAME: &str = super::INTERFACE_NAME;
    /// `Get::kMethodName`.
    pub const METHOD_NAME: &str = "Get";
    /// `Get::kInType`: `interface_name`, `property_name`.
    pub const IN_TYPE: &str = "(ss)";
    /// `Get::kOutType`: `value`.
    pub const OUT_TYPE: &str = "(v)";
}

/// The `GetAll` method.
pub mod get_all {
    /// `GetAll::kInterfaceName`.
    pub const INTERFACE_NAME: &str = super::INTERFACE_NAME;
    /// `GetAll::kMethodName`.
    pub const METHOD_NAME: &str = "GetAll";
    /// `GetAll::kInType`: `interface_name`.
    pub const IN_TYPE: &str = "(s)";
    /// `GetAll::kOutType`: `properties`.
    pub const OUT_TYPE: &str = "(a{sv})";
}

/// The `Set` method.
pub mod set {
    /// `Set::kInterfaceName`.
    pub const INTERFACE_NAME: &str = super::INTERFACE_NAME;
    /// `Set::kMethodName`.
    pub const METHOD_NAME: &str = "Set";
    /// `Set::kInType`: `interface_name`, `property_name`, `value`.
    pub const IN_TYPE: &str = "(ssv)";
    /// `Set::kOutType`.
    pub const OUT_TYPE: &str = "()";
}

/// The `PropertiesChanged` signal.
pub mod properties_changed {
    /// `PropertiesChanged::kInterfaceName`.
    pub const INTERFACE_NAME: &str = super::INTERFACE_NAME;
    /// `PropertiesChanged::kSignalName`.
    pub const SIGNAL_NAME: &str = "PropertiesChanged";
    /// `PropertiesChanged::kType`: `interface_name`, `changed_properties`,
    /// `invalidated_properties`.
    pub const TYPE: &str = "(sa{sv}as)";
}
