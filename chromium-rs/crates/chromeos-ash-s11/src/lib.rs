// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components`:
//!
//! - `phonehub/notification_manager.h` and `.cc`: [`phonehub::notification_manager`]
//! - `phonehub/tether_controller.h` and `.cc`: [`phonehub::tether_controller`]
//! - `system_info/battery_health.h`: [`system_info::battery_health`]
//! - `system_info/cpu_data.h`: [`system_info::cpu_data`]
//! - `system_info/cpu_usage_data.h` and `.cc`: [`system_info::cpu_usage_data`]
//! - `tether/device_status_util.h` and `.cc`: [`tether::device_status_util`]
//! - `tether/host_connection_metrics_logger.h` and `.cc`:
//!   [`tether::host_connection_metrics_logger`]
//! - `tether/message_transfer_operation.h` and `.cc`:
//!   [`tether::message_transfer_operation`]
//! - `tether/persistent_host_scan_cache_impl.h` and `.cc`:
//!   [`tether::persistent_host_scan_cache_impl`]
//! - `tether/scanned_device_info.h` and `.cc`: [`tether::scanned_device_info`]
//! - `tether/synchronous_shutdown_object_container.h`:
//!   [`tether::synchronous_shutdown_object_container`]
//! - `tether/tether_availability_operation.h` and `.cc`:
//!   [`tether::tether_availability_operation`]
//! - `tether/tether_availability_operation_orchestrator.h` and `.cc`:
//!   [`tether::tether_availability_operation_orchestrator`]
//! - `timer_factory/timer_factory_impl.h` and `.cc`: [`timer_factory::timer_factory_impl`]
//!
//! [`default_clock`] is not a port of a C++ file. It is the operating system
//! clock that the C++ `base::DefaultClock` gives.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The logging calls (`PA_LOG`, `LOG`) in these files are left out, as
//!   logging is left out in this workspace. `GetIdStream()` in
//!   `phonehub/notification_manager.cc` is ported as
//!   [`phonehub::notification_manager::get_id_stream`], but no log line uses it.
//! - `TetherDisconnector` is not in any crate. The
//!   [`tether::synchronous_shutdown_object_container::SynchronousShutdownObjectContainer`]
//!   trait takes it as an associated type.
//! - `UMA_HISTOGRAM_*` macros in the tether operation go to the
//!   [`chromium_base::metrics::Histograms`] handle that the caller passes in.
//!
//! ## Tests not ported
//!
//! All C++ tests of the `*_unittest.cc` files are ported, except
//! `DISABLED_RecordConnectionResultFailureClientConnection_CanceledByUser` in
//! `host_connection_metrics_logger_unittest.cc`. It is disabled in the C++ too,
//! and its failure case (`CanceledByUser`) is obsolete there, so the Rust
//! enum does not have that value.
//!
//! The test helpers are in the crate, and they are not C++ tests: `test_prefs`
//! and `test_fakes` are compiled only for tests.
//!
//! ## Differences from the C++
//!
//! - `HostConnection::Factory` in `chromeos-ash-s9` has no failure callback. A
//!   failed connection attempt is reported through the disconnection callback,
//!   which ends the operation as the C++ failure path does.
//! - `TetherHostResponseRecorder` borrows the preferences, so the availability
//!   operation takes a
//!   [`tether::tether_availability_operation::TetherAvailabilityResponseRecorder`]
//!   trait that the caller implements.
//! - When a connected active host change has no new host, the Rust
//!   `HostConnectionMetricsLogger` gives the device ID as empty, and still
//!   records the duration. The device ID is not used by the duration.
//! - `NormalizeDeviceStatus()` returns its three values, where the C++ writes
//!   them through nullable pointers.
//! - `NotificationManager::GetNotification()` returns a copy of the notification,
//!   where the C++ returns a pointer that the next update may delete.
//! - `PersistentHostScanCacheImpl` skips a list item that is not a valid entry,
//!   and keeps the other items.
//! - `DeviceStatusUtil`'s signal strength product saturates at the limits of
//!   `i32`, where the C++ `int` product overflows. The Rust result is then
//!   clamped to 0 to 100.
//! - `CpuData::GetPercentUsageTotalString()` saturates where the C++ `int` sum
//!   overflows.
//! - The timers of `MessageTransferOperation` are
//!   [`timer_factory::timer_factory_impl::OneShotTimer`] values on a
//!   [`chromium_base::task::TaskQueue`].
//! - The histogram enums of `HostConnectionMetricsLogger` leave out the values
//!   that the C++ never records: failure 3 (`TetheringUnsupported`), failure 4
//!   (`NoCellData`), and client connection 1 (`CanceledByUser`). Their numbers
//!   are not reused.
//! - The `ActiveHost` of `HostConnectionMetricsLogger` is observed through its
//!   public API. Its tests use `TetherHostFetcher` from `chromeos-ash-s5`, which
//!   is a dev-dependency.
//! - `ObserverList` is [`chromium_base::observers::ObserverList`], which takes
//!   the place of the C++ `base::ObserverList`.

pub mod default_clock;

#[cfg(test)]
mod test_fakes;
#[cfg(test)]
mod test_prefs;

pub mod phonehub {
    pub mod notification_manager;
    pub mod tether_controller;
}

pub mod system_info {
    pub mod battery_health;
    pub mod cpu_data;
    pub mod cpu_usage_data;
}

pub mod timer_factory {
    pub mod timer_factory_impl;
}

pub mod tether {
    pub mod device_status_util;
    pub mod host_connection_metrics_logger;
    pub mod message_transfer_operation;
    pub mod persistent_host_scan_cache_impl;
    pub mod scanned_device_info;
    pub mod synchronous_shutdown_object_container;
    pub mod tether_availability_operation;
    pub mod tether_availability_operation_orchestrator;
}
