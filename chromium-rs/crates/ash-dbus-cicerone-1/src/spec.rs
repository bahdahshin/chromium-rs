// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The names and signal messages of the Cicerone service.
//!
//! In C++ these come from generated code: the D-Bus names from
//! `third_party/cros_system_api/dbus/vm_cicerone/dbus-constants.h`, and the
//! signal messages from the `cicerone_service.proto` file. Neither is in this
//! checkout, so the caller supplies them through [`CiceroneSpec`].

use chromium_proto::wire::Message as WireMessage;

use crate::method::Method;
use crate::signals::SignalKind;

/// What the client needs from the caller: the D-Bus names, and the protobuf
/// types of the 15 signals.
pub trait CiceroneSpec: 'static {
    /// `vm_tools::cicerone::ContainerStartedSignal`.
    type ContainerStartedSignal: WireMessage;
    /// `vm_tools::cicerone::ContainerShutdownSignal`.
    type ContainerShutdownSignal: WireMessage;
    /// `vm_tools::cicerone::LxdContainerCreatedSignal`.
    type LxdContainerCreatedSignal: WireMessage;
    /// `vm_tools::cicerone::LxdContainerDeletedSignal`.
    type LxdContainerDeletedSignal: WireMessage;
    /// `vm_tools::cicerone::LxdContainerDownloadingSignal`.
    type LxdContainerDownloadingSignal: WireMessage;
    /// `vm_tools::cicerone::TremplinStartedSignal`.
    type TremplinStartedSignal: WireMessage;
    /// `vm_tools::cicerone::LxdContainerStartingSignal`.
    type LxdContainerStartingSignal: WireMessage;
    /// `vm_tools::cicerone::ExportLxdContainerProgressSignal`.
    type ExportLxdContainerProgressSignal: WireMessage;
    /// `vm_tools::cicerone::ImportLxdContainerProgressSignal`.
    type ImportLxdContainerProgressSignal: WireMessage;
    /// `vm_tools::cicerone::PendingAppListUpdatesSignal`.
    type PendingAppListUpdatesSignal: WireMessage;
    /// `vm_tools::cicerone::StartLxdProgressSignal`.
    type StartLxdProgressSignal: WireMessage;
    /// `vm_tools::cicerone::FileWatchTriggeredSignal`.
    type FileWatchTriggeredSignal: WireMessage;
    /// `vm_tools::cicerone::LowDiskSpaceTriggeredSignal`.
    type LowDiskSpaceTriggeredSignal: WireMessage;
    /// `vm_tools::cicerone::InhibitScreensaverSignal`.
    type InhibitScreensaverSignal: WireMessage;
    /// `vm_tools::cicerone::UninhibitScreensaverSignal`.
    type UninhibitScreensaverSignal: WireMessage;

    /// `vm_tools::cicerone::kVmCiceroneInterface`.
    fn interface_name() -> &'static str;
    /// `vm_tools::cicerone::kVmCiceroneServiceName`.
    fn service_name() -> &'static str;
    /// `vm_tools::cicerone::kVmCiceroneServicePath`.
    fn service_path() -> &'static str;
    /// The D-Bus member name of `method`.
    fn method_name(method: Method) -> &'static str;
    /// The D-Bus member name of `signal`.
    fn signal_name(signal: SignalKind) -> &'static str;
}
