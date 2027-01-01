// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash` components, and of the ARC
//! experience files that use them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/audio/cros_audio_config.h` and `.cc`
//! - `chromeos/ash/components/dbus/services/cros_dbus_service.h` and `.cc`
//! - `chromeos/ash/components/drivefs/drivefs_bootstrap.h` and `.cc`
//! - `chromeos/ash/components/drivefs/drivefs_mojom_traits.h` and `.cc`
//! - `chromeos/ash/components/settings/user_login_permission_tracker.h` and `.cc`
//! - `chromeos/ash/experiences/arc/arc_prefs.h` and `.cc`
//! - `chromeos/ash/experiences/arc/compat_mode/metrics.h` and `.cc`
//! - `chromeos/ash/experiences/arc/keymaster/cert_store_bridge.h` and `.cc`
//! - `chromeos/ash/experiences/arc/keymint/cert_store_bridge_keymint.h` and `.cc`
//! - `chromeos/ash/experiences/arc/message_center/arc_notification_surface_manager.h` and `.cc`
//! - `chromeos/ash/experiences/arc/metrics/arc_daily_metrics.h` and `.cc`
//! - `chromeos/ash/experiences/arc/metrics/arc_metrics_constants.h`
//! - `chromeos/ash/experiences/arc/metrics/psi_memory_parser.h` and `.cc`
//! - `chromeos/ash/experiences/arc/session/arc_management_transition.h` and `.cc`
//! - `chromeos/ash/experiences/arc/session/arc_vm_data_migration_status.h` and `.cc`
//! - `chromeos/ash/experiences/arc/session/file_system_status.h` and `.cc`
//! - `chromeos/ash/experiences/settings_ui/settings_app_manager.h` and `.cc`
//! - `chromeos/ash/experiences/system_web_apps/types/system_web_app_background_task_info.h` and `.cc`
//!
//! The modules have the names of the files. `uma` is the histogram and user action
//! recorder that the C++ `base/metrics` provides, `mojo_invitation` is the part of
//! `mojo::OutgoingInvitation` that the ports use, and `singleton` holds the process-wide
//! instances. None of them is a C++ file.
//!
//! ## Not ported
//!
//! - Logging (`LOG`, `VLOG`, `PLOG`) and `ScopedBlockingCall`, which are left out.
//!
//! ## Tests not ported
//!
//! None. Every test of the C++ unit tests listed above is ported.
//!
//! ## Differences from the C++
//!
//! - The process-wide instances of `ArcNotificationSurfaceManager` and `SettingsAppManager`
//!   are in `singleton`. They are per thread, as the other state of this crate, and each
//!   instance is held weakly, so it is no longer found once its owner drops it.
//! - `uma::uma_histogram_exact_linear` clamps a sample to the range of the histogram,
//!   so a sample below 1 goes to the underflow bucket, and one at or above the maximum
//!   goes to the overflow bucket.
//! - `FileSystemStatus` checks whether the host root is writable by reading the mount
//!   options of `/` in `/proc/self/mounts`, since `statvfs` is not in `std`. A missing
//!   entry for `/` gives `false`.
//! - `ArcDailyMetrics` adds kill counts with saturation, so a count that would pass
//!   `i32::MAX` stays at that value.
//! - `PsiMemoryParser` converts a value that is out of range to the nearest `i32` by
//!   saturating, and `string_to_double` accepts the decimal numbers that
//!   `base::StringToDouble` accepts. Infinite values are refused.
//! - `PsiMemoryParser` takes the content as bytes, as the C++ takes a `string_view`.
//! - `CertStoreBridge::new` and `CertStoreBridgeKeyMint::new` do not take the
//!   `BrowserContext`, which the C++ does not use.
//! - `keymaster::mojom::CertStoreInstance`, `keymint::mojom::CertStoreInstance` and
//!   their key type are not in `chromium-mojom`. They are the trait `CertStoreInstance`
//!   and the type parameter `K`. A bridge reports that its proxy is bound while the pipe
//!   is connected, which replaces the C++ disconnect handler that resets the proxy.
//! - `CrosAudioConfig` holds the current state in a type that implements
//!   `AudioStateSource`. The subclass implements `mojom::CrosAudioConfig` and forwards
//!   `ObserveAudioSystemProperties` to `observe_audio_system_properties`. `bind_pending_receiver`
//!   takes the target of the receiver, which must not own the `CrosAudioConfig`.
//!   Observers that are disconnected are dropped before each notification.
//! - `DriveFsConnection::connect` takes the task queue for the mojo pipes, and copies the
//!   configuration that the C++ moves out. The listener takes the invitation and the
//!   `is_broker_process` flag, and `OutgoingInvitation::send` sends it.
//! - `CrosDBusService` works with any `CrosBus`. `dbus_s2::bus::Bus` implements it. The
//!   C++ `CrosDBusServiceStubImpl` is the `CrosDBusService` without a bus.
//! - `UserLoginPermissionTracker::new` takes `is_test`, and asserts it when a second
//!   tracker is created, as `CHECK_IS_TEST()` does. Its `get` returns the first tracker
//!   that is still alive.
//! - `SystemWebAppBackgroundTaskInfo::default` sets `open_immediately` to `false`.
//! - `arc_prefs::register_profile_prefs` takes the registration of the guest OS
//!   engagement prefs, which is in `components/guest_os`, as a parameter.
//! - `compat_mode_metrics::record_resize_lock_state_histogram` takes the number of the
//!   `mojom::ArcResizeLockState` value, which is not in `chromium-mojom`.
//! - `arc_daily_metrics` takes the VM types of a concierge response as `VmType`. The
//!   caller maps every other type to `VmType::Unknown`, as the C++ does.
//! - `settings_app_manager::OpenParams` is generic over the setting type, since
//!   `chromeos::settings::mojom::Setting` is not in `chromium-mojom`.
//! - `keymaster`, `keymint` and `drivefs` take the mojo interfaces that are not in
//!   `chromium-mojom`, and the mojo invitation, as traits.
//! - The `drivefs_bootstrap` tests use the process-wide manager of `chromeos-components-s2`
//!   for this thread. Their fake `DriveFsBootstrap` keeps the delegate pipe's remote in
//!   place of `mojo::FusePipes`, and keeps the DriveFS receiver unbound, since the C++
//!   mock expects no call on it. The channel is opened with a descriptor, which the
//!   fake invitation ignores.

pub mod arc_daily_metrics;
pub mod arc_management_transition;
pub mod arc_metrics_constants;
pub mod arc_notification_surface_manager;
pub mod arc_prefs;
pub mod arc_vm_data_migration_status;
pub mod compat_mode_metrics;
pub mod cros_audio_config;
pub mod cros_dbus_service;
pub mod drivefs_bootstrap;
pub mod drivefs_mojom_traits;
pub mod file_system_status;
pub mod keymaster_cert_store_bridge;
pub mod keymint_cert_store_bridge;
pub mod mojo_invitation;
pub mod psi_memory_parser;
pub mod settings_app_manager;
pub mod singleton;
pub mod system_web_app_background_task_info;
pub mod uma;
pub mod user_login_permission_tracker;
