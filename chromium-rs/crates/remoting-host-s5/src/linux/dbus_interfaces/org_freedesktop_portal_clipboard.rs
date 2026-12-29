// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_portal_Clipboard.h`.
//!
//! The C++ header is generated from `org.freedesktop.portal.Clipboard.xml`. It
//! only declares the names and types of the interface. The proxy class that
//! calls it needs a D-Bus library, which no crate has, so it is not ported.
//!
//! The C++ spells each type string over several lines with a comment per
//! field. Here each one is the joined string, for example `(ou)` for
//! `"(" "o" "u" ")"`. The C++ struct `version` is `Version` here.

/// Method `RequestClipboard`.
pub struct RequestClipboard;

impl RequestClipboard {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const METHOD_NAME: &'static str = "RequestClipboard";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetSelection`.
pub struct SetSelection;

impl SetSelection {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const METHOD_NAME: &'static str = "SetSelection";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oa{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SelectionWrite`.
pub struct SelectionWrite;

impl SelectionWrite {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const METHOD_NAME: &'static str = "SelectionWrite";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ou)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(h)";
}

/// Method `SelectionWriteDone`.
pub struct SelectionWriteDone;

impl SelectionWriteDone {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const METHOD_NAME: &'static str = "SelectionWriteDone";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(oub)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SelectionRead`.
pub struct SelectionRead;

impl SelectionRead {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const METHOD_NAME: &'static str = "SelectionRead";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(os)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(h)";
}

/// Property `version`.
pub struct Version;

impl Version {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const PROPERTY_NAME: &'static str = "version";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Signal `SelectionOwnerChanged`.
pub struct SelectionOwnerChanged;

impl SelectionOwnerChanged {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const SIGNAL_NAME: &'static str = "SelectionOwnerChanged";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(oa{sv})";
}

/// Signal `SelectionTransfer`.
pub struct SelectionTransfer;

impl SelectionTransfer {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Clipboard";
    pub const SIGNAL_NAME: &'static str = "SelectionTransfer";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(osu)";
}
