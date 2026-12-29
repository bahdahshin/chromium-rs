// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_portal_RemoteDesktop.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interfaces, as constants, and
//! has no functions. Each C++ namespace is a module here, except the namespace
//! that has the name of the file, whose items are at the top of this file.

// The C++ namespace `org_freedesktop_portal_RemoteDesktop`.

/// Method `CreateSession`.
pub struct CreateSession;

impl CreateSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "CreateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(a{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `SelectDevices`.
pub struct SelectDevices;

impl SelectDevices {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "SelectDevices";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `Start`.
pub struct Start;

impl Start {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "Start";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(osa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `NotifyPointerMotion`.
pub struct NotifyPointerMotion;

impl NotifyPointerMotion {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyPointerMotion";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}dd)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyPointerMotionAbsolute`.
pub struct NotifyPointerMotionAbsolute;

impl NotifyPointerMotionAbsolute {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyPointerMotionAbsolute";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}udd)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyPointerButton`.
pub struct NotifyPointerButton;

impl NotifyPointerButton {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyPointerButton";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}iu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyPointerAxis`.
pub struct NotifyPointerAxis;

impl NotifyPointerAxis {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyPointerAxis";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}dd)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyPointerAxisDiscrete`.
pub struct NotifyPointerAxisDiscrete;

impl NotifyPointerAxisDiscrete {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyPointerAxisDiscrete";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}ui)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyKeyboardKeycode`.
pub struct NotifyKeyboardKeycode;

impl NotifyKeyboardKeycode {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyKeyboardKeycode";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}iu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyKeyboardKeysym`.
pub struct NotifyKeyboardKeysym;

impl NotifyKeyboardKeysym {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyKeyboardKeysym";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}iu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyTouchDown`.
pub struct NotifyTouchDown;

impl NotifyTouchDown {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyTouchDown";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}uudd)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyTouchMotion`.
pub struct NotifyTouchMotion;

impl NotifyTouchMotion {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyTouchMotion";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}uudd)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `NotifyTouchUp`.
pub struct NotifyTouchUp;

impl NotifyTouchUp {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "NotifyTouchUp";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv}u)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `ConnectToEIS`.
pub struct ConnectToEIS;

impl ConnectToEIS {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "ConnectToEIS";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(h)";
}

/// Property `AvailableDeviceTypes`.
pub struct AvailableDeviceTypes;

impl AvailableDeviceTypes {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const PROPERTY_NAME: &'static str = "AvailableDeviceTypes";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `version`.
pub struct Version;

impl Version {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.RemoteDesktop";
    pub const PROPERTY_NAME: &'static str = "version";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}
