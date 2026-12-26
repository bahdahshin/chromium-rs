// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/synchronous_shutdown_object_container.h`.
//!
//! The C++ class is an interface. `TetherDisconnector` is not in any crate, so
//! it is an associated type here.

use chromeos_ash_s9::tether::active_host::ActiveHost;
use chromeos_ash_s9::tether::host_scan_cache::HostScanCache;
use chromeos_ash_s9::tether::host_scan_scheduler::HostScanScheduler;

/// `SynchronousShutdownObjectContainer`: the objects that are shut down in the
/// order of the calls, and that the caller reaches through this trait.
pub trait SynchronousShutdownObjectContainer {
    /// The type of `TetherDisconnector`, which is not in any crate.
    type TetherDisconnector: ?Sized;

    fn active_host(&self) -> &ActiveHost<'_>;

    fn host_scan_cache(&self) -> &dyn HostScanCache;

    fn host_scan_scheduler(&self) -> &dyn HostScanScheduler;

    fn tether_disconnector(&self) -> &Self::TetherDisconnector;
}
