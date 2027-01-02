// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium's extensions directories in this slice:
//!
//! - `extensions/common/manifest_constants.h`: see [`manifest_constants`].
//! - `extensions/renderer/bindings/api_invocation_errors.h` and `.cc`: see
//!   [`api_invocation_errors`].
//! - `extensions/browser/guest_view/web_view/web_view_renderer_state.h` and
//!   `.cc`: see [`web_view_renderer_state`].
//! - `extensions/browser/install/crx_install_error.h` and `.cc`: see
//!   [`crx_install_error`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in these files is left out. The C++ defaulted copy, move and
//! destructor functions are provided by `derive` or by Rust's drop glue.
//!
//! ## Tests not ported
//!
//! The one C++ test, `APIInvocationErrors.ChainedErrors`, is ported as
//! `api_invocation_errors::tests::chained_errors`. The other tests in this
//! crate were written from the C++ code, because the slice has no others.
//!
//! ## Differences from the C++
//!
//! - The `char16_t` constants of `manifest_constants` are ASCII text. They are
//!   given as `&str`, which has the same characters.
//! - The `#if BUILDFLAG(IS_CHROMEOS)` constants are defined on every
//!   platform, so that the ChromeOS text is not lost on other platforms.
//! - `WebViewRendererState` is a process-wide `OnceLock` instance, with two
//!   `Mutex` values in place of the two `base::Lock` values. Poisoned locks are
//!   used as they are.
//! - `WebViewRendererState::get_owner_info`, `get_info` and `get_partition_id`
//!   return `Option` values where C++ writes into out-parameters.
//! - Frame counts saturate instead of overflowing.
//! - `CrxInstallError` messages are `String`, where C++ uses `std::u16string`.
//! - `CrxInstallError::sandbox_failure_detail` returns `Option`, and returns
//!   `None` when no reason is stored.

pub mod api_invocation_errors;
pub mod crx_install_error;
pub mod manifest_constants;
pub mod web_view_renderer_state;
