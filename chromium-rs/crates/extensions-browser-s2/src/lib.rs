// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `extensions/browser` in this slice.
//!
//! C++ files covered, one module for each file pair:
//!
//! - `extensions/browser/activity.{h,cc}`: module [`activity`].
//! - `extensions/browser/api/declarative_net_request/rule_counts.{h,cc}`:
//!   module [`rule_counts`].
//! - `extensions/browser/api/management/management_api_constants.h`: module
//!   [`management_api_constants`].
//! - `extensions/browser/api/networking_private/network_config_dbus_constants_linux.{h,cc}`:
//!   module [`network_config_dbus_constants_linux`].
//! - `extensions/browser/api/offscreen/offscreen_document_lifetime_enforcer.{h,cc}`:
//!   module [`offscreen_document_lifetime_enforcer`].
//! - `extensions/browser/api/storage/settings_namespace.{h,cc}`: module
//!   [`settings_namespace`].
//! - `extensions/browser/api/storage/storage_area_namespace.{h,cc}`: module
//!   [`storage_area_namespace`].
//! - `extensions/browser/api/web_request/form_data_parser.{h,cc}`: module
//!   [`form_data_parser`].
//! - `extensions/browser/api/web_request/web_request_time_tracker.{h,cc}`:
//!   module [`web_request_time_tracker`].
//! - `extensions/browser/extension_dialog_auto_confirm.{h,cc}`: module
//!   [`extension_dialog_auto_confirm`].
//! - `extensions/browser/extension_install_prompt_client.h`: module
//!   [`extension_install_prompt_client`].
//! - `extensions/browser/file_highlighter.{h,cc}`: module [`file_highlighter`].
//! - `extensions/browser/pref_types.{h,cc}`: module [`pref_types`].
//! - `extensions/browser/uninstall_reason.h`: module [`uninstall_reason`].
//! - `extensions/browser/webstore_data_fetcher_delegate.{h,cc}`: module
//!   [`webstore_data_fetcher_delegate`].
//! - `extensions/renderer/extension_throttle_entry.{h,cc}`: module
//!   [`extension_throttle_entry`].
//!
//! Unit tests covered:
//!
//! - `extensions/browser/api/web_request/form_data_parser_unittest.cc`: both
//!   tests, in [`form_data_parser`].
//! - `extensions/browser/api/web_request/web_request_time_tracker_unittest.cc`:
//!   `Histograms`, in [`web_request_time_tracker`].
//! - `extensions/browser/file_highlighter_unittest.cc`: both tests, in
//!   [`file_highlighter`].
//! - `extensions/renderer/extension_throttle_unittest.cc`: the nine
//!   `ExtensionThrottleEntryTest` tests, in the test module of
//!   [`extension_throttle_entry`].
//! - `extensions/renderer/extension_throttle_simulation_unittest.cc`: both
//!   `URLRequestThrottlerSimulation` tests, `HelpsInAttack` and
//!   `PerceivedDowntimeRatio`, in `simulation_tests` of
//!   [`extension_throttle_entry`]. The simulation classes are written there
//!   against the entry, with a fake clock and a seeded generator.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `static_assert(BUILDFLAG(ENABLE_EXTENSIONS_CORE))` lines are build
//!   checks. Nothing is written for them.
//! - `FormDataParser::Create` and `CreateFromContentTypeHeader` return `None`
//!   where the C++ returns null. The C++ `SetSource` check for a null
//!   `string_view` has no counterpart, because a Rust slice is never null.
//! - `OffscreenDocumentHost`, `Extension`, `PermissionSet` and
//!   `FetchItemSnippetResponse` are not in any crate. They are type parameters
//!   or associated types of the traits here.
//! - `CrxInstallError` (`extensions-common-s2`), `SkBitmap` (the `Bitmap` of
//!   `third-party-api`) and `content::BrowserContext` (`content-public-s2`)
//!   are not dependencies of this crate. They are associated types of
//!   [`extension_install_prompt_client::ExtensionInstallPromptClient`] instead.
//! - `UNINSTALL_REASON_MAX` is kept as the variant `UninstallReason::Max`.
//!
//! ## Tests not ported
//!
//! - `extensions/renderer/extension_throttle_unittest.cc`: the eight
//!   `ExtensionThrottleManagerTest` tests. They run
//!   `ExtensionThrottleManager`, whose implementation file
//!   `extensions/renderer/extension_throttle_manager.cc` is in no slice, and
//!   this slice has only the entry class.
//! - The three unit test files of the slice, `form_data_parser_unittest.cc`,
//!   `web_request_time_tracker_unittest.cc` and `file_highlighter_unittest.cc`,
//!   are ported completely.
//!
//! ## Differences from the C++
//!
//! - Strings are bytes: `&[u8]` and `Vec<u8>`, as the C++ `std::string` may
//!   hold any bytes. Extension IDs are `&str` in the webstore delegate, and
//!   its error text is bytes.
//! - The offscreen document is held as a reference, so it cannot be null. The
//!   C++ class holds a pointer.
//! - The form data parser copies its source. The C++ keeps a `string_view`
//!   into the caller's data.
//! - The form data parser does not use RE2. Each pattern of the C++ file is
//!   a small matcher in [`form_data_parser`]. Matching is on bytes, and `.`
//!   matches any byte but `\n`. The case-insensitive match of
//!   `content-disposition:` is ASCII only. RE2 also folds the non-ASCII
//!   letters that look like `s` and `k`.
//! - `base::Value` has no binary type in `chromium-base`. The value of a
//!   name-value pair is [`form_data_parser::FormDataValue`], which is a string
//!   or a binary blob, both as bytes.
//! - The UMA macros of the web request time tracker record into a
//!   [`chromium_base::metrics::Histograms`]. The stored sample is the value
//!   before the histogram buckets are applied: milliseconds for the `TIMES`
//!   histograms, microseconds for `CUSTOM_MICROSECONDS_TIMES`, and the
//!   percentage for `PERCENTAGE`.
//! - The global variables of `ScopedTestDialogAutoConfirm` are per thread.
//! - `ExtensionThrottleEntry` borrows its policy, as
//!   `net::BackoffEntry` borrows its policy in `net-base-s3`. The default
//!   constructor uses a static policy. The virtual methods `ImplGetTimeNow`
//!   and `GetBackoffEntry` are ordinary methods, and both clocks are the
//!   clock of the back-off entry.
//! - The interface classes with pure virtual methods are traits:
//!   [`extension_install_prompt_client::ExtensionInstallPromptClient`],
//!   [`webstore_data_fetcher_delegate::WebstoreDataFetcherDelegate`],
//!   [`form_data_parser::FormDataParser`] and
//!   [`offscreen_document_lifetime_enforcer::OffscreenDocumentLifetimeEnforcer`].

pub mod activity;
pub mod extension_dialog_auto_confirm;
pub mod extension_install_prompt_client;
pub mod extension_throttle_entry;
pub mod file_highlighter;
pub mod form_data_parser;
pub mod management_api_constants;
pub mod network_config_dbus_constants_linux;
pub mod offscreen_document_lifetime_enforcer;
pub mod pref_types;
pub mod rule_counts;
pub mod settings_namespace;
pub mod storage_area_namespace;
pub mod uninstall_reason;
pub mod web_request_time_tracker;
pub mod webstore_data_fetcher_delegate;
