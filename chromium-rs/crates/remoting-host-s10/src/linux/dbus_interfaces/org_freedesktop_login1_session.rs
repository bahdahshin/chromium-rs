// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_login1_Session.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interface, as constants, and
//! has no functions. Each C++ struct is a unit struct here, with its constants
//! as associated constants. The C++ namespace `remoting::org_freedesktop_login1_Session` is this module.

/// Method `Terminate`.
pub struct Terminate;

impl Terminate {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "Terminate";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Activate`.
pub struct Activate;

impl Activate {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "Activate";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Lock`.
pub struct Lock;

impl Lock {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "Lock";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Unlock`.
pub struct Unlock;

impl Unlock {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "Unlock";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetIdleHint`.
pub struct SetIdleHint;

impl SetIdleHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetIdleHint";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetLockedHint`.
pub struct SetLockedHint;

impl SetLockedHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetLockedHint";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Kill`.
pub struct Kill;

impl Kill {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "Kill";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(si)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `TakeControl`.
pub struct TakeControl;

impl TakeControl {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "TakeControl";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `ReleaseControl`.
pub struct ReleaseControl;

impl ReleaseControl {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "ReleaseControl";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetType`.
pub struct SetType;

impl SetType {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetType";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetClass`.
pub struct SetClass;

impl SetClass {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetClass";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetDisplay`.
pub struct SetDisplay;

impl SetDisplay {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetDisplay";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetTTY`.
pub struct SetTTY;

impl SetTTY {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetTTY";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(h)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `TakeDevice`.
pub struct TakeDevice;

impl TakeDevice {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "TakeDevice";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(uu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(hb)";
}

/// Method `ReleaseDevice`.
pub struct ReleaseDevice;

impl ReleaseDevice {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "ReleaseDevice";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(uu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `PauseDeviceComplete`.
pub struct PauseDeviceComplete;

impl PauseDeviceComplete {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "PauseDeviceComplete";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(uu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetBrightness`.
pub struct SetBrightness;

impl SetBrightness {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const METHOD_NAME: &'static str = "SetBrightness";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ssu)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Property `Id`.
pub struct Id;

impl Id {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Id";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `User`.
pub struct User;

impl User {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "User";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "(uo)";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Name`.
pub struct Name;

impl Name {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Name";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Timestamp`.
pub struct Timestamp;

impl Timestamp {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Timestamp";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `TimestampMonotonic`.
pub struct TimestampMonotonic;

impl TimestampMonotonic {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "TimestampMonotonic";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `VTNr`.
pub struct VTNr;

impl VTNr {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "VTNr";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Seat`.
pub struct Seat;

impl Seat {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Seat";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "(so)";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `TTY`.
pub struct TTY;

impl TTY {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "TTY";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Display`.
pub struct Display;

impl Display {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Display";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Remote`.
pub struct Remote;

impl Remote {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Remote";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RemoteHost`.
pub struct RemoteHost;

impl RemoteHost {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "RemoteHost";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RemoteUser`.
pub struct RemoteUser;

impl RemoteUser {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "RemoteUser";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Service`.
pub struct Service;

impl Service {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Service";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Desktop`.
pub struct Desktop;

impl Desktop {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Desktop";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Scope`.
pub struct Scope;

impl Scope {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Scope";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Leader`.
pub struct Leader;

impl Leader {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Leader";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Audit`.
pub struct Audit;

impl Audit {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Audit";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Type`.
pub struct Type;

impl Type {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Type";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Class`.
pub struct Class;

impl Class {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Class";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Active`.
pub struct Active;

impl Active {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "Active";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `State`.
pub struct State;

impl State {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "State";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleHint`.
pub struct IdleHint;

impl IdleHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "IdleHint";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleSinceHint`.
pub struct IdleSinceHint;

impl IdleSinceHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "IdleSinceHint";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleSinceHintMonotonic`.
pub struct IdleSinceHintMonotonic;

impl IdleSinceHintMonotonic {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "IdleSinceHintMonotonic";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `CanIdle`.
pub struct CanIdle;

impl CanIdle {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "CanIdle";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `CanLock`.
pub struct CanLock;

impl CanLock {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "CanLock";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `LockedHint`.
pub struct LockedHint;

impl LockedHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const PROPERTY_NAME: &'static str = "LockedHint";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Signal `PauseDevice`.
pub struct PauseDevice;

impl PauseDevice {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const SIGNAL_NAME: &'static str = "PauseDevice";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(uus)";
}

/// Signal `ResumeDevice`.
pub struct ResumeDevice;

impl ResumeDevice {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const SIGNAL_NAME: &'static str = "ResumeDevice";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(uuh)";
}

/// Signal `LockSignal`.
pub struct LockSignal;

impl LockSignal {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const SIGNAL_NAME: &'static str = "Lock";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "()";
}

/// Signal `UnlockSignal`.
pub struct UnlockSignal;

impl UnlockSignal {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Session";
    pub const SIGNAL_NAME: &'static str = "Unlock";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "()";
}
