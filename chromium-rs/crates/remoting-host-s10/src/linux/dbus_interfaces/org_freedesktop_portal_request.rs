// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_portal_Request.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interface, as constants, and
//! has no functions. Each C++ struct is a unit struct here, with its constants
//! as associated constants. The C++ namespace `remoting::org_freedesktop_portal_Request` is this module.

/// Method `Close`.
pub struct Close;

impl Close {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Request";
    pub const METHOD_NAME: &'static str = "Close";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Signal `Response`.
pub struct Response;

impl Response {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.portal.Request";
    pub const SIGNAL_NAME: &'static str = "Response";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(ua{sv})";
}
