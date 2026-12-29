// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_gnome_Mutter_RemoteDesktop.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interfaces, as constants, and
//! has no functions. Each C++ namespace is a module here, except the namespace
//! that has the name of the file, whose items are at the top of this file.

// The C++ namespace `org_gnome_Mutter_RemoteDesktop`.

/// Method `CreateSession`.
pub struct CreateSession;

impl CreateSession {
    pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "CreateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `CreateSession_Patched`.
pub struct CreateSessionPatched;

impl CreateSessionPatched {
    pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop";
    pub const METHOD_NAME: &'static str = "CreateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Property `SupportedDeviceTypes`.
pub struct SupportedDeviceTypes;

impl SupportedDeviceTypes {
    pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop";
    pub const PROPERTY_NAME: &'static str = "SupportedDeviceTypes";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Version`.
pub struct Version;

impl Version {
    pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop";
    pub const PROPERTY_NAME: &'static str = "Version";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "i";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// The C++ namespace `org_gnome_Mutter_RemoteDesktop_Session`.
pub mod session {

    /// Method `Start`.
    pub struct Start;

    impl Start {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "Start";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `Stop`.
    pub struct Stop;

    impl Stop {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "Stop";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyKeyboardKeycode`.
    pub struct NotifyKeyboardKeycode;

    impl NotifyKeyboardKeycode {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyKeyboardKeycode";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(ub)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyKeyboardKeysym`.
    pub struct NotifyKeyboardKeysym;

    impl NotifyKeyboardKeysym {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyKeyboardKeysym";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(ub)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyPointerButton`.
    pub struct NotifyPointerButton;

    impl NotifyPointerButton {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyPointerButton";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(ib)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyPointerAxis`.
    pub struct NotifyPointerAxis;

    impl NotifyPointerAxis {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyPointerAxis";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(ddu)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyPointerAxisDiscrete`.
    pub struct NotifyPointerAxisDiscrete;

    impl NotifyPointerAxisDiscrete {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyPointerAxisDiscrete";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(ui)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyPointerMotionRelative`.
    pub struct NotifyPointerMotionRelative;

    impl NotifyPointerMotionRelative {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyPointerMotionRelative";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(dd)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyPointerMotionAbsolute`.
    pub struct NotifyPointerMotionAbsolute;

    impl NotifyPointerMotionAbsolute {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyPointerMotionAbsolute";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(sdd)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyTouchDown`.
    pub struct NotifyTouchDown;

    impl NotifyTouchDown {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyTouchDown";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(sudd)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyTouchMotion`.
    pub struct NotifyTouchMotion;

    impl NotifyTouchMotion {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyTouchMotion";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(sudd)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `NotifyTouchUp`.
    pub struct NotifyTouchUp;

    impl NotifyTouchUp {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "NotifyTouchUp";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(u)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `EnableClipboard`.
    pub struct EnableClipboard;

    impl EnableClipboard {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "EnableClipboard";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(a{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `DisableClipboard`.
    pub struct DisableClipboard;

    impl DisableClipboard {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "DisableClipboard";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "()";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `SetSelection`.
    pub struct SetSelection;

    impl SetSelection {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "SetSelection";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(a{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `SelectionWrite`.
    pub struct SelectionWrite;

    impl SelectionWrite {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "SelectionWrite";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(u)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(h)";
    }

    /// Method `SelectionWriteDone`.
    pub struct SelectionWriteDone;

    impl SelectionWriteDone {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "SelectionWriteDone";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(ub)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "()";
    }

    /// Method `SelectionRead`.
    pub struct SelectionRead;

    impl SelectionRead {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "SelectionRead";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(s)";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(h)";
    }

    /// Method `ConnectToEIS`.
    pub struct ConnectToEIS;

    impl ConnectToEIS {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const METHOD_NAME: &'static str = "ConnectToEIS";
        /// The type of the input arguments, as a GVariant type string.
        pub const IN_TYPE: &'static str = "(a{sv})";
        /// The type of the output arguments, as a GVariant type string.
        pub const OUT_TYPE: &'static str = "(h)";
    }

    /// Property `SessionId`.
    pub struct SessionId;

    impl SessionId {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const PROPERTY_NAME: &'static str = "SessionId";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "s";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }

    /// Property `CapsLockState`.
    pub struct CapsLockState;

    impl CapsLockState {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const PROPERTY_NAME: &'static str = "CapsLockState";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "b";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }

    /// Property `NumLockState`.
    pub struct NumLockState;

    impl NumLockState {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const PROPERTY_NAME: &'static str = "NumLockState";
        /// The type of the property, as a GVariant type string.
        pub const TYPE: &'static str = "b";
        pub const READABLE: bool = true;
        pub const WRITABLE: bool = false;
    }

    /// Signal `Closed`.
    pub struct Closed;

    impl Closed {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const SIGNAL_NAME: &'static str = "Closed";
        /// The type of the arguments, as a GVariant type string.
        pub const TYPE: &'static str = "()";
    }

    /// Signal `SelectionOwnerChanged`.
    pub struct SelectionOwnerChanged;

    impl SelectionOwnerChanged {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const SIGNAL_NAME: &'static str = "SelectionOwnerChanged";
        /// The type of the arguments, as a GVariant type string.
        pub const TYPE: &'static str = "(a{sv})";
    }

    /// Signal `SelectionTransfer`.
    pub struct SelectionTransfer;

    impl SelectionTransfer {
        pub const INTERFACE_NAME: &'static str = "org.gnome.Mutter.RemoteDesktop.Session";
        pub const SIGNAL_NAME: &'static str = "SelectionTransfer";
        /// The type of the arguments, as a GVariant type string.
        pub const TYPE: &'static str = "(su)";
    }
}
