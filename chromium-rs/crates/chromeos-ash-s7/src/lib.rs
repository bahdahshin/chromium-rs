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
//! - `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/port_locker.{h,cc}`
//!   (`port_locker`)
//! - `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/handle.h`
//!   (`handle`)
//! - `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/handle_signals_state.h`
//!   (`handle_signals_state`)
//! - `chromeos/ash/components/osauth/public/auth_parts.h` (`auth_parts`)
//!
//! ## Not ported
//! The rest of the slice is not ported yet:
//! - the mojo_core files: `mojo_proxy/mojo_core/public/cpp/platform/platform_channel_server_endpoint.{h,cc}`,
//!   `public/cpp/system/message.{h,cc}` and `message_pipe.{h,cc}`;
//! - the nearby connections manager: `nearby/common/connections_manager/`
//!   `nearby_connection`, `nearby_connections_manager`, `nearby_connection_impl`
//!   and `nearby_file_handler`, each as `.h` and `.cc`.
//!
//! ## Tests not ported
//! None of the C++ unit tests of the ported files is left out. The phonehub tests
//! are ported with the same inputs and expected values:
//! - `app_stream_launcher_data_model_unittest.cc`: `SetShouldShowMiniLauncher`,
//!   `ResetState`, `SetAppsList`, `AddAppToList`, `RemoveAppFromList` and
//!   `SetLauncherSize`, in `app_stream_launcher_data_model::tests`;
//! - `camera_roll_item_unittest.cc`: `ItemsMatch` and `ItemsDoNotMatch`, in
//!   `camera_roll_item::tests`;
//! - `mojo/public/cpp/system/tests/handle_signals_state_unittest.cc`, which tests
//!   the class of `handle_signals_state.h` (`SanityCheck`), in
//!   `handle_signals_state::tests::sanity_check`.
//!
//! `port_locker`, `handle` and `auth_parts` have no C++ unit tests in this slice.
//! The tests of `port_locker` and `handle` are written from the C++ code, with
//! expected values that the C++ gives.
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
//! - `port_locker`: the `Port` lock is the mutex of `chromeos-ash-s4`'s
//!   `SharedPort`. `PortLocker::new` takes the sequence of port references and
//!   sorts it, as the C++ does. For a port that the locker does not lock, a
//!   debug build panics, where the C++ `DCHECK` fails. A release build returns
//!   `None`, where the C++ returns the port. Locking the same port twice
//!   panics, where the C++ deadlocks. A panic while a locker is alive poisons
//!   the mutexes of its ports; the port code takes poisoned locks as they are,
//!   as the C++ has no poisoning.
//! - `handle`: the C++ destructor calls the global `MojoClose`. Here each
//!   thread installs its Mojo system with `set_mojo_system`, and a scope closes
//!   through it. Without an installed system the handle is not closed.
//!   `ScopedHandleBase::from_compatible` replaces the C++ template constructor
//!   and `From`. The compile-time check of `From` has no equivalent.
//! - `handle_signals_state`: the class is the one of `ash-mojo-proxy-mojo-core-core-4`,
//!   and the conversions from `MojoHandleSignalsState` are the trait
//!   `HandleSignalsStateFromMojo`.
//! - `auth_parts`: an interface only. Its objects are associated types, since
//!   no crate has them. `AuthFactorEngineFactory` is an associated type too,
//!   since its trait is in `chromeos-ash-s12`, which depends on this crate.
//!   `Create` and `Get` are not ported: they are defined in
//!   `osauth/impl/auth_parts_impl.cc`, which is in no slice.

pub mod app_stream_launcher_data_model;
pub mod app_stream_manager;
pub mod auth_parts;
pub mod camera_roll_download_manager;
pub mod camera_roll_item;
pub mod handle;
pub mod handle_signals_state;
pub mod notification;
pub mod port_locker;
pub mod reporting_settings;
pub mod service_constants;
