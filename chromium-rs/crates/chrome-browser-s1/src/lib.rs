// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of small files of Chromium's `chrome/browser`: the actor policy
//! checker, the local image search helpers, the Kiosk app types, the ARC input
//! overlay constants, the ARC CPU and value tracing events, and the guest OS
//! preference names.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/actor/enterprise_policy_checker.h` and `.cc`, in
//!   [`enterprise_policy_checker`].
//! - `chrome/browser/ash/app_list/search/local_image_search/file_search_result.h`
//!   and `.cc`, in [`file_search_result`].
//! - `chrome/browser/ash/app_list/search/local_image_search/search_utils.h` and
//!   `.cc`, in [`search_utils`]. The English stop word list is in the same
//!   module.
//! - `chrome/browser/ash/app_mode/kiosk_app_types.h` and `.cc`, in
//!   [`kiosk_app_types`].
//! - `chrome/browser/ash/arc/input_overlay/constants.h`, in
//!   [`input_overlay_constants`].
//! - `chrome/browser/ash/arc/tracing/arc_cpu_event.h` and `.cc`, in
//!   [`arc_cpu_event`].
//! - `chrome/browser/ash/arc/tracing/arc_value_event.h` and `.cc`, in
//!   [`arc_value_event`].
//! - `chrome/browser/ash/arc/tracing/arc_value_event_trimmer.h` and `.cc`, in
//!   [`arc_value_event_trimmer`].
//! - `chrome/browser/ash/guest_os/guest_os_pref_names.h` and `.cc`, in
//!   [`guest_os_pref_names`].
//!
//! ## Not ported
//!
//! - `content::RenderFrameHost` is not ported by any crate in this tree. The
//!   enterprise policy checker only passes the frame on, so the trait
//!   [`enterprise_policy_checker::RenderFrameHost`] is an empty stand-in.
//! - `LOG(ERROR)` messages of the ARC tracing code are not written. The code
//!   that they guard is ported.
//! - `DUMP_WILL_BE_CHECK` in `kiosk_app_types` reports a crash dump in C++.
//!   The Rust port has no crash reporting, so it does nothing there and the
//!   functions continue.
//!
//! ## Tests not ported
//!
//! None. Every `TEST_F` of the two unit test files is ported:
//!
//! - `arc_cpu_event_unittest.cc`: `ArcCpuEventTest.Generic` is
//!   `arc_cpu_event::tests::generic`.
//! - `arc_value_event_unittest.cc`: `ArcValueEventTest.Trimmer`,
//!   `TrimmerResetConstant` and `Serialize` are
//!   `arc_value_event_trimmer::tests::trimmer`,
//!   `arc_value_event_trimmer::tests::trimmer_reset_constant` and
//!   `arc_value_event::tests::serialize`.
//!
//! The other modules have no unit test file in the C++ tree. Their tests were
//! written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Names: the nested `ArcCpuEvent::Type` and `ArcValueEvent::Type` are the
//!   top-level enums [`arc_cpu_event::ArcCpuEventType`] and
//!   [`arc_value_event::ArcValueEventType`]. `KioskAppId::type` is the field
//!   `r#type`. The enumerators have Rust names without the `k` prefix, and the
//!   `kMaxValue` enumerators are associated constants `MAX_VALUE`.
//! - Histograms: `LogIcaUma` takes the [`chromium_base::metrics::Histograms`]
//!   to record into, since the C++ records into the global histogram system.
//! - `IsStopWord` takes bytes (`&[u8]`), so that the word is compared exactly
//!   as the C++ `std::string` is. The list is a sorted `&str` slice, and the
//!   lookup is a binary search. The `CHECK` on the first letter is an
//!   `assert!`, and it panics on an uppercase first letter.
//! - `KioskAppId` has a `Default` that gives type `ChromeApp`, no app id and an
//!   empty account id. The `CHECK` of `KioskAppId::for_arcvm_app` is an
//!   `assert!` with a `# Panics` note.
//! - The `ValidateContentSentToRenderer` frame is an `Option`, as the C++
//!   pointer may be null. The content is a `&str`.
//! - `ArcValueEventTrimmer` holds a mutable borrow of the list. The C++
//!   pointer is read through [`arc_value_event_trimmer::ArcValueEventTrimmer::events`]
//!   while the trimmer lives.
//! - Timestamps in the loaders are converted with `as`. A negative or very
//!   large number saturates, where the C++ conversion is not defined. A
//!   timestamp of the value events is stored as `u64` as in C++.
//! - `AddAllCpuEvent` extends the list to `cpu_id + 1` entries as in C++. When
//!   that allocation fails, the list is left as it was and the function
//!   returns false.
//! - None of these files has a platform branch (`#if` or `BUILDFLAG`), so all
//!   of their code is ported.

pub mod arc_cpu_event;
pub mod arc_value_event;
pub mod arc_value_event_trimmer;
pub mod enterprise_policy_checker;
pub mod file_search_result;
pub mod guest_os_pref_names;
pub mod input_overlay_constants;
pub mod kiosk_app_types;
pub mod search_utils;
