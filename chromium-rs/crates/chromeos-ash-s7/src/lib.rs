// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's chromeos/ash/components (slice s7).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//! - `chromeos/ash/components/login/auth/recovery/service_constants.{h,cc}`
//! - `chromeos/ash/components/metrics_reporting/reporting_settings.h`
//! - `chromeos/ash/components/phonehub/notification.{h,cc}`
//! - `chromeos/ash/components/phonehub/app_stream_launcher_data_model.{h,cc}`
//! - `chromeos/ash/components/phonehub/app_stream_manager.{h,cc}`
//! - `chromeos/ash/components/phonehub/camera_roll_download_manager.h`
//! - `chromeos/ash/components/phonehub/camera_roll_item.{h,cc}`
//!
//! ## Not ported
//! The rest of the slice is not ported yet:
//! - the mojo_core files: `mojo_proxy/mojo_core/core/ports/port_locker.{h,cc}`,
//!   `public/cpp/platform/platform_channel_server_endpoint.{h,cc}`,
//!   `public/cpp/system/handle.h`, `handle_signals_state.h`, `message.{h,cc}` and
//!   `message_pipe.{h,cc}`;
//! - the nearby connections manager: `nearby/common/connections_manager/`
//!   `nearby_connection`, `nearby_connections_manager`, `nearby_connection_impl`
//!   and `nearby_file_handler`, each as `.h` and `.cc`;
//! - `osauth/public/auth_parts.h`.
//!
//! ## Tests not ported
//! None of the C++ unit tests of the ported files is left out. The phonehub tests
//! are ported with the same inputs and expected values:
//! - `app_stream_launcher_data_model_unittest.cc`: `SetShouldShowMiniLauncher`,
//!   `ResetState`, `SetAppsList`, `AddAppToList`, `RemoveAppFromList` and
//!   `SetLauncherSize`, in `app_stream_launcher_data_model::tests`;
//! - `camera_roll_item_unittest.cc`: `ItemsMatch` and `ItemsDoNotMatch`, in
//!   `camera_roll_item::tests`.
//!
//! ## Differences from the C++
//! - `service_constants`: the functions take the `CommandLine` they read, since
//!   there is no process-wide command line.
//! - Phone Hub names (`std::u16string`) are `String`, as in the other Phone Hub
//!   ports. See `notification` and `app_stream_launcher_data_model` for the
//!   sorting and the `FromValue` behaviour.
//! - `AppStreamLauncherDataModel` has no logging and sorts with the standard
//!   library's stable sort. See its module documentation.
//! - `camera_roll_download_manager` and `app_stream_manager` are traits and
//!   types without an implementation here.

pub mod app_stream_launcher_data_model;
pub mod app_stream_manager;
pub mod camera_roll_download_manager;
pub mod camera_roll_item;
pub mod notification;
pub mod reporting_settings;
pub mod service_constants;
