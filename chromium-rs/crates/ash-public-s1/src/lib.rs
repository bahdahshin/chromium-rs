// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/public/cpp`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `ash/public/cpp/accelerator_actions.h`, `.cc`: [`accelerator_actions`]
//! - `ash/public/cpp/accessibility_controller_enums.h`: [`accessibility_controller_enums`]
//! - `ash/public/cpp/ambient/ambient_ui_model.h`, `.cc`: [`ambient_ui_model`]
//! - `ash/public/cpp/ambient/common/ambient_settings.h`, `.cc`: [`ambient_settings`]
//! - `ash/public/cpp/ash_view_ids.h`: [`ash_view_ids`]
//! - `ash/public/cpp/capture_mode/capture_mode_delegate.h`: [`capture_mode_delegate`]
//! - `ash/public/cpp/new_window_delegate.h`, `.cc`: [`new_window_delegate`]
//! - `ash/public/cpp/session/session_controller.h`, `.cc`: [`session_controller`]
//! - `ash/public/cpp/shelf_types.h`, `.cc`: [`shelf_types`]
//! - `ash/public/cpp/shell_window_ids.h`, `.cc`: [`shell_window_ids`]
//! - `ash/public/cpp/smartlock_state.h`, `.cc`: [`smartlock_state`]
//!
//! ## Not ported
//!
//! - `ash/public/cpp/ash_public_export.h`: there is no export in Rust.
//! - `ash/public/cpp/ambient/common/ambient_settings.h` uses
//!   `personalization_app::mojom::TopicSource`, which no crate has yet. The enum is
//!   written out in [`ambient_settings::TopicSource`], with the same values.
//! - `ash/public/cpp/new_window_delegate.h` includes `ash/webui/settings/public/
//!   constants/setting.mojom-shared.h` and `ui/display/types/display_constants.h`,
//!   but does not use them. They are not ported.
//! - The session types of `ash/public/cpp/session/` (`SessionInfo`, `UserSession`,
//!   `SessionControllerClient`, `SessionObserver`, `SessionActivationObserver`) are
//!   not in any crate. The session controller takes them as `&dyn Any` or as
//!   marker traits, see [`session_controller`].
//! - `aura::Window` and `ui::OSExchangeData` are not in any crate. The new window
//!   delegate takes them as `&dyn Any`, see [`new_window_delegate`].
//! - The video conference, capture mode result, web view, mojo pipe and
//!   recording service types of the capture mode delegate are associated types of
//!   [`capture_mode_delegate::CaptureModeDelegate`].
//! - `base::ReadEnumFromEnumsXml` and the histogram file it reads are not in the
//!   source tree, so the check that the accelerator names match enums.xml is not
//!   ported. The names are in [`accelerator_actions`].
//!
//! ## Tests not ported
//!
//! - `ash/public/cpp/accelerator_actions_unittest.cc`, `CheckHistogramEnum` (in all
//!   four parameter sets): it reads `tools/metrics/histograms/metadata/chromeos/
//!   enums.xml`, which is not in the source tree.
//! - `ash/public/cpp/accelerator_actions_unittest.cc`, `AcceleratorActionsHash`:
//!   ported as `accelerator_actions::tests::accelerator_actions_hash`. The four
//!   parameter sets of the C++ fixture only add command line switches before the
//!   fixture starts. The two checks call only `GetAcceleratorActionsForTest` and
//!   `GetAcceleratorActionName`, which do not read the switches, so the check runs
//!   once.
//!
//! ## Differences from the C++
//!
//! - The singletons (`AmbientUiModel`, `NewWindowDelegate`, `SessionController`)
//!   are per thread. `AmbientUiModel::new` returns an `Rc`, and `get` returns
//!   `Option<Rc<_>>`. The delegates are registered with a guard that ends the
//!   registration on drop.
//! - Enums and unscoped C++ enums are Rust enums, or `i32` constants where the C++
//!   enum has values that are aliases (`ash_view_ids`, `shell_window_ids`).
//! - Default arguments of C++ functions are passed explicitly.
//! - Callbacks are `Box<dyn FnOnce>` or `Box<dyn FnMut>`. Out parameters of
//!   `GetDriveFsMountPointPath` are kept as `&mut PathBuf`.
//! - `std::ostream` operators are `Display` implementations, with the same text.
//! - `flat_set` results are `BTreeSet`.

pub mod accelerator_actions;
pub mod accessibility_controller_enums;
pub mod ambient_settings;
pub mod ambient_ui_model;
pub mod ash_view_ids;
pub mod capture_mode_delegate;
pub mod new_window_delegate;
pub mod session_controller;
pub mod shelf_types;
pub mod shell_window_ids;
pub mod smartlock_state;
