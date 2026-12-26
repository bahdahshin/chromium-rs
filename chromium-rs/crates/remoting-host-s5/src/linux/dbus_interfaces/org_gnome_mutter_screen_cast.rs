// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_gnome_Mutter_ScreenCast.h`.
//!
//! The C++ header is generated from `org.gnome.Mutter.ScreenCast.xml`. It only
//! declares the names and types of the interfaces. The proxy class that calls
//! them needs a D-Bus library, which no crate has, so it is not ported.
//!
//! The C++ namespaces `org_gnome_Mutter_ScreenCast`,
//! `org_gnome_Mutter_ScreenCast_Session` and `org_gnome_Mutter_ScreenCast_Stream`
//! are the module `org_gnome_mutter_screen_cast` and its submodules `session`
//! and `stream`. The type strings are joined, as in the Clipboard module.

/// Method `CreateSession`.
pub struct CreateSession;

impl CreateSession {
    pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast";
    pub const METHOD_NAME: &'static str = "CreateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(a{sv})";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Property `Version`.
pub struct Version;

impl Version {
    pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast";
    pub const PROPERTY_NAME: &'static str = "Version";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "i";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// The interface `org.gnome.Mutter.ScreenCast.Session`.
pub mod session {
    /// Method `Start`.
    pub struct Start;

    impl Start {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const METHOD_NAME: &'static str = "Start";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `Stop`.
    pub struct Stop;

    impl Stop {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const METHOD_NAME: &'static str = "Stop";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `RecordMonitor`.
    pub struct RecordMonitor;

    impl RecordMonitor {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const METHOD_NAME: &'static str = "RecordMonitor";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(sa{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(o)";
    }

    /// Method `RecordWindow`.
    pub struct RecordWindow;

    impl RecordWindow {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const METHOD_NAME: &'static str = "RecordWindow";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(a{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(o)";
    }

    /// Method `RecordArea`.
    pub struct RecordArea;

    impl RecordArea {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const METHOD_NAME: &'static str = "RecordArea";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(iiiia{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(o)";
    }

    /// Method `RecordVirtual`.
    pub struct RecordVirtual;

    impl RecordVirtual {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const METHOD_NAME: &'static str = "RecordVirtual";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(a{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(o)";
    }

    /// Signal `Closed`.
    pub struct Closed;

    impl Closed {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Session";
        pub const SIGNAL_NAME: &'static str = "Closed";
        /// The type of the arguments, as a GVariant type string.
        pub const TYPE: &'static str = "()";
    }
}

/// The interface `org.gnome.Mutter.ScreenCast.Stream`.
pub mod stream {
    /// Method `Start`.
    pub struct Start;

    impl Start {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Stream";
        pub const METHOD_NAME: &'static str = "Start";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `Stop`.
    pub struct Stop;

    impl Stop {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Stream";
        pub const METHOD_NAME: &'static str = "Stop";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Property `Parameters`.
    pub struct Parameters;

    impl Parameters {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Stream";
        pub const PROPERTY_NAME: &'static str = "Parameters";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "a{sv}";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }

    /// Signal `PipeWireStreamAdded`.
    pub struct PipeWireStreamAdded;

    impl PipeWireStreamAdded {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.ScreenCast.Stream";
        pub const SIGNAL_NAME: &'static str = "PipeWireStreamAdded";
        /// The type of the arguments, as a GVariant type string.
        pub const TYPE: &'static str = "(u)";
    }
}
