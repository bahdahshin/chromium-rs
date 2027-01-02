// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/dbus/utils` and `components/dbus/properties`,
//! and of the other C++ files that this slice holds.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/dbus/utils/types.h`: [`types`].
//! - `components/dbus/utils/signature.h`: [`signature`]. The compile-time
//!   parsers are run-time parsers: [`signature::parse_dbus_signature`],
//!   [`signature::parse_dbus_signature_pack`] and
//!   [`signature::signature_literal_substring`].
//! - `components/dbus/utils/variant.h`, `variant.cc`: [`variant::Variant`].
//! - `components/dbus/properties/success_barrier_callback.h`, `.cc`:
//!   [`success_barrier_callback`].
//! - `components/dbus/properties/dbus_properties.h`, `.cc`:
//!   [`dbus_properties::DbusProperties`].
//! - `components/actor/core/task_source_info.h`, `.cc`:
//!   [`actor_task_source_info`].
//! - `components/accessibility/screen_ai/screen_ai_library_provider.h`, `.cc`:
//!   [`accessibility_screen_ai_library_provider`].
//! - `components/autofill/core/browser/ui/payments/bnpl_ui_delegate.h`:
//!   [`autofill_bnpl_ui_delegate`].
//! - `components/autofill/core/browser/ui/payments/card_unmask_otp_input_dialog_controller.h`:
//!   [`autofill_card_unmask_otp_input_dialog_controller`].
//! - `components/collaboration/public/service_status.h`, `.cc`:
//!   [`collaboration_service_status`].
//! - `components/login/localized_values_builder.h`, `.cc`:
//!   [`login_localized_values_builder`].
//! - `components/safety_check/safety_check.h`, `.cc`: [`safety_check`].
//! - `components/ui_devtools/agent_util.h`, `.cc`: [`ui_devtools_agent_util`].
//! - `components/webid/federated_identity_data_model.h`, `.cc`:
//!   [`webid_federated_identity_data_model`].
//! - `components/webui/flags/flags_ui_metrics.h`, `.cc`:
//!   [`webui_flags_flags_ui_metrics`].
//! - `components/previous_session_info/previous_session_info.h`:
//!   [`previous_session_info`], without its string constants.
//!
//! ## Not ported
//!
//! - `components/task_manager/sampling/shared_sampler_win_defines.h`: it
//!   includes `<windows.h>` and `<winternl.h>` without a condition, so it is
//!   compiled for Windows only.
//! - `components/autofill/core/browser/ui/payments/card_unmask_otp_input_dialog_controller.h`:
//!   the methods `GetExpectedOtpLength`, `IsValidOtp`, `GetFooterText`,
//!   `GetNewCodeLinkText`, `GetOkButtonLabel`, `GetProgressLabel`,
//!   `GetConfirmationMessage` and `GetWeakPtr` are under
//!   `#if BUILDFLAG(IS_ANDROID)`. `FooterText` is ported.
//! - `components/previous_session_info/previous_session_info.h`: the string
//!   constants such as `kPreviousSessionInfoApplicationState` are defined in
//!   the implementation file, which is not in the source tree. The two enums
//!   are ported, and the Objective-C class is the trait
//!   [`previous_session_info::PreviousSessionInfo`]. The class method
//!   `+sharedInstance` is not in the trait, because its implementation is not
//!   in the source tree either.
//! - `components/ui_devtools/agent_util.cc`, `OnSourceFile`: it is the reply
//!   of a thread-pool read inside a nested run loop. [`ui_devtools_agent_util::get_source_code`]
//!   reads on the calling thread and returns the result.
//! - The logging of the C++ code (`NOTIMPLEMENTED`, `DLOG`, `DVLOG`) is not
//!   ported. This crate does not log.
//!
//! ## Tests not ported
//!
//! - `components/dbus/utils/types_unittest.cc`: the positive cases are in
//!   `types::tests::is_supported_dbus_type`. The negative cases (`char`,
//!   `float`, pointers and containers of them) are static assertions that a
//!   type has no `DBusType` implementation. A Rust test cannot check that
//!   without failing to compile.
//! - Every other `TEST` of the C++ test files in this slice is ported, in the
//!   module of its file: `signature_unittest.cc`, `variant_unittest.cc`,
//!   `success_barrier_callback_unittest.cc`, `task_source_info_unittest.cc` and
//!   `screen_ai_library_provider_unittest.cc`. The death tests
//!   (`EXPECT_CHECK_DEATH`) are ported with `catch_unwind`, because a `CHECK`
//!   here is a panic.
//! - `ScreenAILibraryProviderTest` and `DBusSignatureTest.ParseDBusSignature`
//!   are static checks in C++. Here they are run-time assertions.
//!
//! ## Differences from the C++
//!
//! - The compile-time signature parsers are [`signature::parse_dbus_signature`]
//!   and [`signature::parse_dbus_signature_pack`]. They return the shape of
//!   the signature as a [`signature::ParsedType`], or `None` where the C++
//!   code does not compile. A Rust caller names the type, and
//!   [`types::DBusType::signature`] checks it.
//! - `DbusProperties` keeps its state in an `Rc<RefCell<..>>`. The method
//!   handlers and the on-exported callback hold a `Weak` to it, so they do
//!   nothing after it is dropped. Its methods take `&self`.
//! - The libdbus implementation is generic. The tests of [`variant`] use an
//!   in-memory libdbus, which is test code only.
//! - The screen AI getter is a thread-local, not a process global, and it gets
//!   the browser context as `&dyn Any`. The C++ `BrowserContext` has associated
//!   types that a function pointer cannot name.
//! - Interfaces whose types are in other crates or in generated code (BNPL,
//!   card unmask, previous session info) are traits with associated types.
//! - The localized values builder takes the text lookups as a trait. UTF-16
//!   text is stored as UTF-8, with each unpaired surrogate as U+FFFD, as
//!   `base::UTF16ToUTF8` does.
//! - `DCHECK` is `debug_assert!`, and `CHECK` is `assert!`.
//! - The source code of `ui_devtools` is bytes, so it is `Vec<u8>`.
//! - `std::map` becomes `BTreeMap`, which needs an `Ord` key. A `double` key is
//!   therefore not supported. `emplace` keeps the first of two equal keys, and
//!   the port does the same.
//! - `base::ScopedFD` is [`types::ScopedFd`], which holds a raw descriptor. It
//!   does not close it.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod accessibility_screen_ai_library_provider;
pub mod actor_task_source_info;
pub mod autofill_bnpl_ui_delegate;
pub mod autofill_card_unmask_otp_input_dialog_controller;
pub mod collaboration_service_status;
pub mod dbus_properties;
pub mod login_localized_values_builder;
pub mod previous_session_info;
pub mod safety_check;
pub mod signature;
pub mod success_barrier_callback;
pub mod types;
pub mod ui_devtools_agent_util;
pub mod variant;
#[cfg(test)]
mod variant_round_trip_libdbus;
#[cfg(test)]
mod variant_round_trip_tests;
pub mod webid_federated_identity_data_model;
pub mod webui_flags_flags_ui_metrics;
