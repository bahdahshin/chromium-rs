// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/constants`, `ash/capture_mode`,
//! `ash/wm`, `ash/hud_display` and `ash/quick_pair/common`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `ash/constants/ash_extension_constants.h` -> [`ash_extension_constants`]
//! - `ash/constants/ash_login_pref_names.h` -> [`ash_login_pref_names`]
//! - `ash/constants/chrome_webui_url_constants.h` -> [`chrome_webui_url_constants`]
//! - `ash/constants/notifier_catalogs.h` -> [`notifier_catalogs`]
//! - `ash/constants/url_constants.h` -> [`url_constants`]
//! - `ash/constants/web_app_id_constants.h` -> [`web_app_id_constants`]
//! - `ash/constants/webui_url_constants.h` and `.cc` -> [`webui_url_constants`]
//! - `ash/capture_mode/capture_mode_types.h` -> [`capture_mode_types`]
//! - `ash/wm/desks/desks_histogram_enums.h` -> [`desks_histogram_enums`]
//! - `ash/wm/wm_metrics.h` and `.cc` -> [`wm_metrics`]
//! - `ash/hud_display/memory_status.h` and `.cc` -> [`memory_status`]
//! - `ash/quick_pair/common/account_key_failure.h` and `.cc` -> [`account_key_failure`]
//! - `ash/quick_pair/common/pair_failure.h` and `.cc` -> [`pair_failure`]
//!
//! ## Not ported
//!
//! Nothing in these files is left out. The C++ `DLOG` messages in
//! `memory_status.cc` are not written, because the crate has no logging.
//!
//! ## Tests not ported
//!
//! The C++ has no unit tests for these files, so the tests in this crate were
//! written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Constants keep their values and drop the leading `k`. For example
//!   `kLastLoginInputMethod` is `LAST_LOGIN_INPUT_METHOD`. The C++ `char[]`
//!   constants are `&str`. The `char16_t` constants are `&[u16]`, with the same
//!   code units as the C++ literal.
//! - Each C++ namespace is a module: `ash::prefs` is [`ash_login_pref_names`],
//!   and `ash::chrome_urls` is [`chrome_webui_url_constants`].
//! - Enums are `#[repr(i32)]` with the values of the C++ enum. The C++
//!   `kMaxValue` alias is the associated constant `MAX_VALUE`. Values that the C++
//!   marks as deprecated are left out of the enums, and the doc comment of each
//!   enum says which numbers they had.
//! - `ActionButtonRank::type` is the field `r#type`. `ActionButtonRank::operator<`
//!   is `PartialOrd::partial_cmp`.
//! - `operator<<` on the enums is `fmt::Display`, with the same text.
//! - `IsSystemWebUIHost` is a slice search, not a flat set. Both give the same
//!   answer.
//! - `kSampleSystemWebAppId` is defined only when the C++ is not an official
//!   build. Here it is always defined.
//! - `MemoryStatus` takes a [`memory_status::MemoryStatusSource`]. The
//!   `/proc` reads, the page size and the system memory calls of the C++ are
//!   methods of that trait. The logic that adds the memory up is the C++ logic.
//!   The files are read as bytes, so the command line keeps its NUL bytes. The
//!   flag `"--type=renderer\0"` is the C++ `std::string` with the NUL dropped,
//!   which is `"--type=renderer"`.
//! - Sums and products of memory sizes wrap on overflow in the Rust.

pub mod account_key_failure;
pub mod ash_extension_constants;
pub mod ash_login_pref_names;
pub mod capture_mode_types;
pub mod chrome_webui_url_constants;
pub mod desks_histogram_enums;
pub mod memory_status;
pub mod notifier_catalogs;
pub mod pair_failure;
pub mod url_constants;
pub mod web_app_id_constants;
pub mod webui_url_constants;
pub mod wm_metrics;
