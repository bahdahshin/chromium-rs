// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `extensions/browser` in this slice.
//!
//! C++ files covered, one module for each file pair:
//!
//! - `extensions/browser/api/declarative_net_request/constants.{h,cc}`: module
//!   [`declarative_net_request_constants`].
//! - `extensions/browser/api/declarative_webrequest/webrequest_constants.{h,cc}`:
//!   module [`webrequest_constants`].
//! - `extensions/browser/api/web_request/web_request_api_constants.{h,cc}`:
//!   module [`web_request_api_constants`].
//! - `extensions/browser/bad_message.{h,cc}`: module [`bad_message`].
//! - `extensions/browser/disable_reason.{h,cc}`: module [`disable_reason`].
//! - `extensions/browser/extension_event_histogram_value.h`: module
//!   [`extension_event_histogram_value`].
//! - `extensions/browser/guest_view/web_view/web_view_constants.{h,cc}`: module
//!   [`web_view_constants`].
//! - `extensions/browser/install/sandboxed_unpacker_failure_reason.h`: module
//!   [`sandboxed_unpacker_failure_reason`].
//!
//! Unit tests covered:
//!
//! - `extensions/browser/extension_event_histogram_value_unittest.cc`: see
//!   "Tests not ported".
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Five names of `web_request_api_constants.h` are declared but have no
//!   definition in the source tree, and no code uses them: `kOnBeforeRequestEvent`,
//!   `kOnErrorOccurredEvent`, `kHeadersKey`, `kPostDataKey` and `kPostDataFormKey`.
//!   They have no Rust constant.
//! - The `static_assert(BUILDFLAG(ENABLE_EXTENSIONS_CORE))` of the webRequest
//!   header, and the `static_assert` on the size of `DisableReason`, are build
//!   checks. Nothing is written for them.
//!
//! ## Tests not ported
//!
//! - `extension_event_histogram_value_unittest.cc`, `CheckEnums`: it reads the
//!   enum list `tools/metrics/histograms/metadata/extensions/enums.xml` and
//!   compares it with the C++ header. That file is not in the source tree, so
//!   the comparison cannot be made. The Rust tests in
//!   [`extension_event_histogram_value`] check the values instead, as listed in
//!   the header.
//!
//! ## Differences from the C++
//!
//! - Enum names are in Rust style, for example `ALARMS_ON_ALARM` is
//!   `AlarmsOnAlarm`. The C++ `kFoo` constants are `FOO`, and the C++ `kMaxValue`
//!   aliases of the DNR enums are associated constants such as
//!   `UpdateDynamicRulesStatus::MAX_VALUE`.
//! - `ReceivedBadMessage` takes the [`chromium_base::metrics::Histograms`] that
//!   records the UMA sample, as a parameter. It takes any
//!   [`bad_message::BadMessageTarget`] instead of `content::RenderProcessHost`, and
//!   the lookup by render process id is a [`bad_message::RenderProcessHostRegistry`].
//! - The crash key `extension_bad_message_reason` is kept in a thread-local
//!   store, and [`bad_message::crash_key_value`] reads it back. No crash
//!   report is made.
//! - `LOG(ERROR)` writes one line to standard error, without the Chromium log
//!   prefix.
//! - `DisableReason` and `flat_set` are `BTreeSet`s.
//! - The DNR request header allowlist is a slice, searched by
//!   [`declarative_net_request_constants::request_header_append_delimiter`].

pub mod bad_message;
pub mod declarative_net_request_constants;
pub mod disable_reason;
pub mod extension_event_histogram_value;
pub mod sandboxed_unpacker_failure_reason;
pub mod web_request_api_constants;
pub mod web_view_constants;
pub mod webrequest_constants;
