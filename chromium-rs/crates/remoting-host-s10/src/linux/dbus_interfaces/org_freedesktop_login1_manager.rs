// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_login1_Manager.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods, signals and properties of the interface, as constants, and
//! has no functions. Each C++ struct is a unit struct here, with its constants
//! as associated constants. The C++ namespace `remoting::org_freedesktop_login1_Manager` is this module.

/// Method `GetSession`.
pub struct GetSession;

impl GetSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "GetSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `GetSessionByPID`.
pub struct GetSessionByPID;

impl GetSessionByPID {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "GetSessionByPID";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(u)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `GetUser`.
pub struct GetUser;

impl GetUser {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "GetUser";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(u)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `GetUserByPID`.
pub struct GetUserByPID;

impl GetUserByPID {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "GetUserByPID";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(u)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `GetSeat`.
pub struct GetSeat;

impl GetSeat {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "GetSeat";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `ListSessions`.
pub struct ListSessions;

impl ListSessions {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ListSessions";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(a(susso))";
}

/// Method `ListSessionsEx`.
pub struct ListSessionsEx;

impl ListSessionsEx {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ListSessionsEx";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(a(sussussbto))";
}

/// Method `ListUsers`.
pub struct ListUsers;

impl ListUsers {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ListUsers";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(a(uso))";
}

/// Method `ListSeats`.
pub struct ListSeats;

impl ListSeats {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ListSeats";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(a(so))";
}

/// Method `ListInhibitors`.
pub struct ListInhibitors;

impl ListInhibitors {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ListInhibitors";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(a(ssssuu))";
}

/// Method `CreateSession`.
pub struct CreateSession;

impl CreateSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CreateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(uusssssussbssa(sv))";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(soshusub)";
}

/// Method `CreateSessionWithPIDFD`.
pub struct CreateSessionWithPIDFD;

impl CreateSessionWithPIDFD {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CreateSessionWithPIDFD";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(uhsssssussbssta(sv))";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(soshusub)";
}

/// Method `ReleaseSession`.
pub struct ReleaseSession;

impl ReleaseSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ReleaseSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `ActivateSession`.
pub struct ActivateSession;

impl ActivateSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ActivateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `ActivateSessionOnSeat`.
pub struct ActivateSessionOnSeat;

impl ActivateSessionOnSeat {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ActivateSessionOnSeat";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ss)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `LockSession`.
pub struct LockSession;

impl LockSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "LockSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `UnlockSession`.
pub struct UnlockSession;

impl UnlockSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "UnlockSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `LockSessions`.
pub struct LockSessions;

impl LockSessions {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "LockSessions";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `UnlockSessions`.
pub struct UnlockSessions;

impl UnlockSessions {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "UnlockSessions";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `KillSession`.
pub struct KillSession;

impl KillSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "KillSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ssi)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `KillUser`.
pub struct KillUser;

impl KillUser {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "KillUser";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ui)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `TerminateSession`.
pub struct TerminateSession;

impl TerminateSession {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "TerminateSession";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `TerminateUser`.
pub struct TerminateUser;

impl TerminateUser {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "TerminateUser";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(u)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `TerminateSeat`.
pub struct TerminateSeat;

impl TerminateSeat {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "TerminateSeat";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetUserLinger`.
pub struct SetUserLinger;

impl SetUserLinger {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SetUserLinger";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ubb)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `AttachDevice`.
pub struct AttachDevice;

impl AttachDevice {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "AttachDevice";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ssb)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `FlushDevices`.
pub struct FlushDevices;

impl FlushDevices {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "FlushDevices";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `PowerOff`.
pub struct PowerOff;

impl PowerOff {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "PowerOff";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `PowerOffWithFlags`.
pub struct PowerOffWithFlags;

impl PowerOffWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "PowerOffWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Reboot`.
pub struct Reboot;

impl Reboot {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "Reboot";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `RebootWithFlags`.
pub struct RebootWithFlags;

impl RebootWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "RebootWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Halt`.
pub struct Halt;

impl Halt {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "Halt";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `HaltWithFlags`.
pub struct HaltWithFlags;

impl HaltWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "HaltWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Suspend`.
pub struct Suspend;

impl Suspend {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "Suspend";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SuspendWithFlags`.
pub struct SuspendWithFlags;

impl SuspendWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SuspendWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Hibernate`.
pub struct Hibernate;

impl Hibernate {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "Hibernate";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `HibernateWithFlags`.
pub struct HibernateWithFlags;

impl HibernateWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "HibernateWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `HybridSleep`.
pub struct HybridSleep;

impl HybridSleep {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "HybridSleep";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `HybridSleepWithFlags`.
pub struct HybridSleepWithFlags;

impl HybridSleepWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "HybridSleepWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SuspendThenHibernate`.
pub struct SuspendThenHibernate;

impl SuspendThenHibernate {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SuspendThenHibernate";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SuspendThenHibernateWithFlags`.
pub struct SuspendThenHibernateWithFlags;

impl SuspendThenHibernateWithFlags {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SuspendThenHibernateWithFlags";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `Sleep`.
pub struct Sleep;

impl Sleep {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "Sleep";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `CanPowerOff`.
pub struct CanPowerOff;

impl CanPowerOff {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanPowerOff";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanReboot`.
pub struct CanReboot;

impl CanReboot {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanReboot";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanHalt`.
pub struct CanHalt;

impl CanHalt {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanHalt";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanSuspend`.
pub struct CanSuspend;

impl CanSuspend {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanSuspend";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanHibernate`.
pub struct CanHibernate;

impl CanHibernate {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanHibernate";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanHybridSleep`.
pub struct CanHybridSleep;

impl CanHybridSleep {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanHybridSleep";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanSuspendThenHibernate`.
pub struct CanSuspendThenHibernate;

impl CanSuspendThenHibernate {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanSuspendThenHibernate";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `CanSleep`.
pub struct CanSleep;

impl CanSleep {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanSleep";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `ScheduleShutdown`.
pub struct ScheduleShutdown;

impl ScheduleShutdown {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "ScheduleShutdown";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(st)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `CancelScheduledShutdown`.
pub struct CancelScheduledShutdown;

impl CancelScheduledShutdown {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CancelScheduledShutdown";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(b)";
}

/// Method `Inhibit`.
pub struct Inhibit;

impl Inhibit {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "Inhibit";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(ssss)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(h)";
}

/// Method `CanRebootParameter`.
pub struct CanRebootParameter;

impl CanRebootParameter {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanRebootParameter";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `SetRebootParameter`.
pub struct SetRebootParameter;

impl SetRebootParameter {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SetRebootParameter";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `CanRebootToFirmwareSetup`.
pub struct CanRebootToFirmwareSetup;

impl CanRebootToFirmwareSetup {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanRebootToFirmwareSetup";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `SetRebootToFirmwareSetup`.
pub struct SetRebootToFirmwareSetup;

impl SetRebootToFirmwareSetup {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SetRebootToFirmwareSetup";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(b)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `CanRebootToBootLoaderMenu`.
pub struct CanRebootToBootLoaderMenu;

impl CanRebootToBootLoaderMenu {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanRebootToBootLoaderMenu";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `SetRebootToBootLoaderMenu`.
pub struct SetRebootToBootLoaderMenu;

impl SetRebootToBootLoaderMenu {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SetRebootToBootLoaderMenu";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(t)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `CanRebootToBootLoaderEntry`.
pub struct CanRebootToBootLoaderEntry;

impl CanRebootToBootLoaderEntry {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "CanRebootToBootLoaderEntry";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "()";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(s)";
}

/// Method `SetRebootToBootLoaderEntry`.
pub struct SetRebootToBootLoaderEntry;

impl SetRebootToBootLoaderEntry {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SetRebootToBootLoaderEntry";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetWallMessage`.
pub struct SetWallMessage;

impl SetWallMessage {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const METHOD_NAME: &'static str = "SetWallMessage";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(sb)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "()";
}

/// Property `EnableWallMessages`.
pub struct EnableWallMessages;

impl EnableWallMessages {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "EnableWallMessages";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = true;
}

/// Property `WallMessage`.
pub struct WallMessage;

impl WallMessage {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "WallMessage";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = true;
}

/// Property `NAutoVTs`.
pub struct NAutoVTs;

impl NAutoVTs {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "NAutoVTs";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "u";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `KillOnlyUsers`.
pub struct KillOnlyUsers;

impl KillOnlyUsers {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "KillOnlyUsers";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "as";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `KillExcludeUsers`.
pub struct KillExcludeUsers;

impl KillExcludeUsers {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "KillExcludeUsers";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "as";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `KillUserProcesses`.
pub struct KillUserProcesses;

impl KillUserProcesses {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "KillUserProcesses";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RebootParameter`.
pub struct RebootParameter;

impl RebootParameter {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RebootParameter";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RebootToFirmwareSetup`.
pub struct RebootToFirmwareSetup;

impl RebootToFirmwareSetup {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RebootToFirmwareSetup";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RebootToBootLoaderMenu`.
pub struct RebootToBootLoaderMenu;

impl RebootToBootLoaderMenu {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RebootToBootLoaderMenu";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RebootToBootLoaderEntry`.
pub struct RebootToBootLoaderEntry;

impl RebootToBootLoaderEntry {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RebootToBootLoaderEntry";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `BootLoaderEntries`.
pub struct BootLoaderEntries;

impl BootLoaderEntries {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "BootLoaderEntries";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "as";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleHint`.
pub struct IdleHint;

impl IdleHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "IdleHint";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleSinceHint`.
pub struct IdleSinceHint;

impl IdleSinceHint {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "IdleSinceHint";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleSinceHintMonotonic`.
pub struct IdleSinceHintMonotonic;

impl IdleSinceHintMonotonic {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "IdleSinceHintMonotonic";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `BlockInhibited`.
pub struct BlockInhibited;

impl BlockInhibited {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "BlockInhibited";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `BlockWeakInhibited`.
pub struct BlockWeakInhibited;

impl BlockWeakInhibited {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "BlockWeakInhibited";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `DelayInhibited`.
pub struct DelayInhibited;

impl DelayInhibited {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "DelayInhibited";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `InhibitDelayMaxUSec`.
pub struct InhibitDelayMaxUSec;

impl InhibitDelayMaxUSec {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "InhibitDelayMaxUSec";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `UserStopDelayUSec`.
pub struct UserStopDelayUSec;

impl UserStopDelayUSec {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "UserStopDelayUSec";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `SleepOperation`.
pub struct SleepOperation;

impl SleepOperation {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "SleepOperation";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "as";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandlePowerKey`.
pub struct HandlePowerKey;

impl HandlePowerKey {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandlePowerKey";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandlePowerKeyLongPress`.
pub struct HandlePowerKeyLongPress;

impl HandlePowerKeyLongPress {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandlePowerKeyLongPress";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleRebootKey`.
pub struct HandleRebootKey;

impl HandleRebootKey {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleRebootKey";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleRebootKeyLongPress`.
pub struct HandleRebootKeyLongPress;

impl HandleRebootKeyLongPress {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleRebootKeyLongPress";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleSuspendKey`.
pub struct HandleSuspendKey;

impl HandleSuspendKey {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleSuspendKey";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleSuspendKeyLongPress`.
pub struct HandleSuspendKeyLongPress;

impl HandleSuspendKeyLongPress {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleSuspendKeyLongPress";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleHibernateKey`.
pub struct HandleHibernateKey;

impl HandleHibernateKey {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleHibernateKey";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleHibernateKeyLongPress`.
pub struct HandleHibernateKeyLongPress;

impl HandleHibernateKeyLongPress {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleHibernateKeyLongPress";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleLidSwitch`.
pub struct HandleLidSwitch;

impl HandleLidSwitch {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleLidSwitch";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleLidSwitchExternalPower`.
pub struct HandleLidSwitchExternalPower;

impl HandleLidSwitchExternalPower {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleLidSwitchExternalPower";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleLidSwitchDocked`.
pub struct HandleLidSwitchDocked;

impl HandleLidSwitchDocked {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleLidSwitchDocked";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HandleSecureAttentionKey`.
pub struct HandleSecureAttentionKey;

impl HandleSecureAttentionKey {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HandleSecureAttentionKey";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HoldoffTimeoutUSec`.
pub struct HoldoffTimeoutUSec;

impl HoldoffTimeoutUSec {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "HoldoffTimeoutUSec";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleAction`.
pub struct IdleAction;

impl IdleAction {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "IdleAction";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `IdleActionUSec`.
pub struct IdleActionUSec;

impl IdleActionUSec {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "IdleActionUSec";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `PreparingForShutdown`.
pub struct PreparingForShutdown;

impl PreparingForShutdown {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "PreparingForShutdown";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `PreparingForShutdownWithMetadata`.
pub struct PreparingForShutdownWithMetadata;

impl PreparingForShutdownWithMetadata {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "PreparingForShutdownWithMetadata";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "a{sv}";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `PreparingForSleep`.
pub struct PreparingForSleep;

impl PreparingForSleep {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "PreparingForSleep";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `ScheduledShutdown`.
pub struct ScheduledShutdown;

impl ScheduledShutdown {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "ScheduledShutdown";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "(st)";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `DesignatedMaintenanceTime`.
pub struct DesignatedMaintenanceTime;

impl DesignatedMaintenanceTime {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "DesignatedMaintenanceTime";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "s";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Docked`.
pub struct Docked;

impl Docked {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "Docked";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `LidClosed`.
pub struct LidClosed;

impl LidClosed {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "LidClosed";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `OnExternalPower`.
pub struct OnExternalPower;

impl OnExternalPower {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "OnExternalPower";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RemoveIPC`.
pub struct RemoveIPC;

impl RemoveIPC {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RemoveIPC";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RuntimeDirectorySize`.
pub struct RuntimeDirectorySize;

impl RuntimeDirectorySize {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RuntimeDirectorySize";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `RuntimeDirectoryInodesMax`.
pub struct RuntimeDirectoryInodesMax;

impl RuntimeDirectoryInodesMax {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "RuntimeDirectoryInodesMax";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `InhibitorsMax`.
pub struct InhibitorsMax;

impl InhibitorsMax {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "InhibitorsMax";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `NCurrentInhibitors`.
pub struct NCurrentInhibitors;

impl NCurrentInhibitors {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "NCurrentInhibitors";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `SessionsMax`.
pub struct SessionsMax;

impl SessionsMax {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "SessionsMax";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `NCurrentSessions`.
pub struct NCurrentSessions;

impl NCurrentSessions {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "NCurrentSessions";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `StopIdleSessionUSec`.
pub struct StopIdleSessionUSec;

impl StopIdleSessionUSec {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const PROPERTY_NAME: &'static str = "StopIdleSessionUSec";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "t";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Signal `SecureAttentionKey`.
pub struct SecureAttentionKey;

impl SecureAttentionKey {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "SecureAttentionKey";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(so)";
}

/// Signal `SessionNew`.
pub struct SessionNew;

impl SessionNew {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "SessionNew";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(so)";
}

/// Signal `SessionRemoved`.
pub struct SessionRemoved;

impl SessionRemoved {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "SessionRemoved";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(so)";
}

/// Signal `UserNew`.
pub struct UserNew;

impl UserNew {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "UserNew";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(uo)";
}

/// Signal `UserRemoved`.
pub struct UserRemoved;

impl UserRemoved {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "UserRemoved";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(uo)";
}

/// Signal `SeatNew`.
pub struct SeatNew;

impl SeatNew {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "SeatNew";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(so)";
}

/// Signal `SeatRemoved`.
pub struct SeatRemoved;

impl SeatRemoved {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "SeatRemoved";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(so)";
}

/// Signal `PrepareForShutdown`.
pub struct PrepareForShutdown;

impl PrepareForShutdown {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "PrepareForShutdown";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(b)";
}

/// Signal `PrepareForShutdownWithMetadata`.
pub struct PrepareForShutdownWithMetadata;

impl PrepareForShutdownWithMetadata {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "PrepareForShutdownWithMetadata";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(ba{sv})";
}

/// Signal `PrepareForSleep`.
pub struct PrepareForSleep;

impl PrepareForSleep {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.login1.Manager";
    pub const SIGNAL_NAME: &'static str = "PrepareForSleep";
    /// The type of the arguments, as a GVariant type string.
    pub const TYPE: &'static str = "(b)";
}
