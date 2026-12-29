// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_gnome_DisplayManager.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interfaces, as constants, and
//! has no functions. Each C++ namespace is a module here, except the namespace
//! that has the name of the file, whose items are at the top of this file.

/// The C++ namespace `org_gnome_DisplayManager_Manager`.
pub mod manager {

    /// Property `Version`.
    pub struct Version;

    impl Version {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.Manager";
        pub const PROPERTY_NAME: &'static str = "Version";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "s";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }
}

/// The C++ namespace `org_gnome_DisplayManager_RemoteDisplayFactory`.
pub mod remote_display_factory {

    /// Method `CreateRemoteDisplay`.
    pub struct CreateRemoteDisplay;

    impl CreateRemoteDisplay {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.RemoteDisplayFactory";
        pub const METHOD_NAME: &'static str = "CreateRemoteDisplay";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(a{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `CreateRemoteDisplay_PreGnome50`.
    pub struct CreateRemoteDisplayPreGnome50;

    impl CreateRemoteDisplayPreGnome50 {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.RemoteDisplayFactory";
        pub const METHOD_NAME: &'static str = "CreateRemoteDisplay";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(o)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `CreateUserDisplay`.
    pub struct CreateUserDisplay;

    impl CreateUserDisplay {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.RemoteDisplayFactory";
        pub const METHOD_NAME: &'static str = "CreateUserDisplay";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(s)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `DestroyUserDisplay`.
    pub struct DestroyUserDisplay;

    impl DestroyUserDisplay {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.RemoteDisplayFactory";
        pub const METHOD_NAME: &'static str = "DestroyUserDisplay";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(s)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }
}

/// The C++ namespace `org_gnome_DisplayManager_RemoteDisplay`.
pub mod remote_display {

    /// Property `RemoteId`.
    pub struct RemoteId;

    impl RemoteId {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.RemoteDisplay";
        pub const PROPERTY_NAME: &'static str = "RemoteId";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "o";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }

    /// Property `SessionId`.
    pub struct SessionId;

    impl SessionId {
        pub const INTERFACE_NAME: &'static str = "org.gnome.DisplayManager.RemoteDisplay";
        pub const PROPERTY_NAME: &'static str = "SessionId";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "s";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }
}
