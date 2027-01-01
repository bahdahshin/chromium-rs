// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/public/mojom` and the `ash/` and
//! `ash/webui/` files near them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `ash/public/mojom/accelerator_actions_mojom_traits.h`, `.cc`:
//!   [`accelerator_actions_mojom_traits`]
//! - `ash/ash_element_identifiers.h`, `.cc`: [`ash_element_identifiers`]
//! - `ash/shell_delegate.h`, `.cc`: [`shell_delegate`]
//! - `ash/webui/eche_app_ui/feature_status.h`, `.cc`: [`feature_status`]
//! - `ash/webui/eche_app_ui/eche_connection_status_handler.h`, `.cc`:
//!   [`eche_connection_status_handler`]
//! - `ash/webui/diagnostics_ui/backend/common/routine_properties.h`, `.cc`:
//!   [`routine_properties`]
//! - `ash/webui/diagnostics_ui/backend/common/histogram_util.h`, `.cc`:
//!   [`histogram_util`]
//!
//! ## Tests ported
//!
//! - `ash/public/mojom/accelerator_actions_mojom_traits_unittest.cc`:
//!   `AcceleratorActionsTraitsTest.SerializeAndDeserialize`, in
//!   [`accelerator_actions_mojom_traits`].
//! - `ash/webui/diagnostics_ui/backend/common/routine_properties_unittest.cc`:
//!   `RoutineTypeUtilTtest.RoutinePropertiesListUpToDate`, in [`routine_properties`].
//! - `ash/webui/eche_app_ui/eche_connection_status_handler_unittest.cc`: the six
//!   `EcheConnectionStatusHandlerTest` tests, in [`eche_connection_status_handler`].
//!
//! ## Not ported
//!
//! - `ASH_EXPORT` and the other export macros: there is no export in Rust.
//! - `PA_LOG` and `LOG(WARNING)`: logging is not ported.
//! - `EcheConnectionStatusHandler::TriggerBackgroundConnectionIfNecessary` is
//!   declared in the header but has no definition in the `.cc`, so there is
//!   nothing to port.
//! - The mojom types that no crate has yet are written out in [`mojom_enums`]:
//!   `ash::mojom::AcceleratorAction`, `mojom::RoutineType`,
//!   `mojom::StandardRoutineResult` and `healthd::DiagnosticRoutineEnum`. The
//!   generated types should replace them when those `.mojom` files are generated.
//! - The header `ash/webui/diagnostics_ui/mojom/system_routine_controller.mojom.h`
//!   is not in any crate; only its enums are written out.
//!
//! ## Differences from the C++
//!
//! - The C++ process-wide histogram recorder is passed to each function of
//!   [`histogram_util`] as a `&Histograms`.
//! - The `base::Time::Now()` of the handler is the clock of the `TaskQueue` it is
//!   given, and its delayed timer is a task of that queue.
//! - `ShellDelegate` is a trait with an associated type for each object that
//!   its `Create...` functions return. Those objects are `Box`ed.
//! - Bytes that the C++ keeps in `std::string` are `&[u8]` or `Vec<u8>`: the
//!   feedback texts and the image of `SendSpecializedFeatureFeedback`.
//! - `GetRoutineProperties` finds the entry by its routine type. The table has
//!   one entry for each value, in enum order.

pub mod accelerator_actions_mojom_traits;
pub mod ash_element_identifiers;
pub mod eche_connection_status_handler;
pub mod feature_status;
pub mod histogram_util;
pub mod mojom_enums;
pub mod routine_properties;
pub mod shell_delegate;
