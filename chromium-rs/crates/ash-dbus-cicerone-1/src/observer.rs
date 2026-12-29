// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `CiceroneClient::Observer`.

use crate::spec::CiceroneSpec;

/// Receives the service events and the signals of the Cicerone client. Every
/// method does nothing by default, as in the C++ `Observer`.
///
/// The methods take `&self`, since observers are shared with `Rc` and an
/// observer may call back into the client while it is notified. An observer
/// keeps its own state in cells.
pub trait CiceroneObserver<S: CiceroneSpec> {
    /// Called when Cicerone service exits.
    fn cicerone_service_stopped(&self) {}

    /// Called when Cicerone service is either started or restarted.
    fn cicerone_service_started(&self) {}

    /// Called by Cicerone after the long-running Lxd container startup process
    /// has been completed and the container is ready.
    fn on_container_started(&self, _signal: &S::ContainerStartedSignal) {}

    /// Called by Cicerone when a container is shutdown.
    fn on_container_shutdown(&self, _signal: &S::ContainerShutdownSignal) {}

    /// Called when the long running creation of an Lxd container is complete.
    fn on_lxd_container_created(&self, _signal: &S::LxdContainerCreatedSignal) {}

    /// Called when the long running deletion of an Lxd container is complete.
    fn on_lxd_container_deleted(&self, _signal: &S::LxdContainerDeletedSignal) {}

    /// Called with the download progress of the container.
    fn on_lxd_container_downloading(&self, _signal: &S::LxdContainerDownloadingSignal) {}

    /// Called when the Tremplin gRPC service is first connected in a VM.
    fn on_tremplin_started(&self, _signal: &S::TremplinStartedSignal) {}

    /// Called when async container startup is used.
    fn on_lxd_container_starting(&self, _signal: &S::LxdContainerStartingSignal) {}

    /// Called while a container is being exported.
    fn on_export_lxd_container_progress(&self, _signal: &S::ExportLxdContainerProgressSignal) {}

    /// Called while a container is being imported.
    fn on_import_lxd_container_progress(&self, _signal: &S::ImportLxdContainerProgressSignal) {}

    /// Called when the number of pending app list updates changes.
    fn on_pending_app_list_updates(&self, _signal: &S::PendingAppListUpdatesSignal) {}

    /// Called while LXD is starting via StartLxd.
    fn on_start_lxd_progress(&self, _signal: &S::StartLxdProgressSignal) {}

    /// Called when a file in a watched directory is changed.
    fn on_file_watch_triggered(&self, _signal: &S::FileWatchTriggeredSignal) {}

    /// Called when a container runs into low disk space.
    fn on_low_disk_space_triggered(&self, _signal: &S::LowDiskSpaceTriggeredSignal) {}

    /// Called when the VM is requesting to inhibit sleep.
    fn on_inhibit_screensaver(&self, _signal: &S::InhibitScreensaverSignal) {}

    /// Called when the VM is requesting to uninhibit sleep.
    fn on_uninhibit_screensaver(&self, _signal: &S::UninhibitScreensaverSignal) {}
}
