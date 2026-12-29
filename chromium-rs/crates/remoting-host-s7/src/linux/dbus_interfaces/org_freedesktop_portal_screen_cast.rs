// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_portal_ScreenCast.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interfaces, as constants, and
//! has no functions. Each C++ namespace is a module here, except the namespace
//! that has the name of the file, whose items are at the top of this file.

// The C++ namespace `org_freedesktop_portal_ScreenCast`.

/// Method `CreateSession`.
pub struct CreateSession;

impl CreateSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const METHOD_NAME: &'static str = "CreateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(a{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `SelectSources`.
pub struct SelectSources;

impl SelectSources {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const METHOD_NAME: &'static str = "SelectSources";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `Start`.
pub struct Start;

impl Start {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const METHOD_NAME: &'static str = "Start";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(osa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `OpenPipeWireRemote`.
pub struct OpenPipeWireRemote;

impl OpenPipeWireRemote {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const METHOD_NAME: &'static str = "OpenPipeWireRemote";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(h)";
}

/// Property `AvailableSourceTypes`.
pub struct AvailableSourceTypes;

impl AvailableSourceTypes {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const PROPERTY_NAME: &'static str = "AvailableSourceTypes";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `AvailableCursorModes`.
pub struct AvailableCursorModes;

impl AvailableCursorModes {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const PROPERTY_NAME: &'static str = "AvailableCursorModes";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `version`.
pub struct Version;

impl Version {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.ScreenCast";
    pub const PROPERTY_NAME: &'static str = "version";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}
