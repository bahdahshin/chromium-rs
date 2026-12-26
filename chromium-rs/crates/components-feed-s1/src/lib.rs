// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/feed/core/v2/proto_util.{h,cc}`: [`proto_util`].
//! - `components/feed/core/v2/types.{h,cc}`: [`types`].
//! - `components/feed/core/v2/feed_network.{h,cc}`: [`feed_network`].
//! - `components/feed/core/v2/feedstore_util.{h,cc}`: [`feedstore_util`].
//! - `components/feed/core/v2/protocol_translator.{h,cc}`: [`protocol_translator`].
//! - `components/feed/core/v2/ios_shared_experiments_translator.cc`:
//!   [`ios_shared_experiments_translator`]. The C++ header is in no crate, so
//!   its types are copied here.
//! - `components/crash/core/app/breakpad_linux_impl.{h,cc}`:
//!   [`breakpad_linux_impl`].
//! - `components/crash/core/app/crash_export_thunks.{h,cc}`: not ported, see
//!   below.
//!
//! The unit tests are in the `*_tests.rs` files next to each module. They are
//! compiled only for `cargo test`.
//!
//! ## Not ported
//!
//! - `crash_export_thunks.{h,cc}`: the build files are not in the source tree.
//!   The files include `<windows.h>` without any guard, take
//!   `EXCEPTION_POINTERS` and start remote threads with `CreateRemoteThread`, so
//!   they are treated as Windows-only and have no Linux code to port.
//! - The Android-only branches of `proto_util.cc`: the sync string removal flag,
//!   the wide screen single column feed for foldables, and the user feedback
//!   disabled by policy. They are compiled only for Android and are left out.
//! - `HandleCrashDump`, which `breakpad_linux_impl.h` declares. Its definition
//!   is in `breakpad_linux.cc`, which is in no crate, and `breakpad_linux_impl.cc`
//!   only defines the `BreakpadInfo` constructor. The Rust side is the trait
//!   [`breakpad_linux_impl::CrashDumpHandler`]. The `BreakpadInfo` struct and its
//!   size constants are ported.
//! - The metrics the C++ code records through `base::UmaHistogram` and the
//!   `MetricsReporter` singletons. The Rust code calls the traits
//!   [`protocol_translator::ActivityLoggingMetrics`] and
//!   [`feed_network::NetworkRequestMetrics`] instead. The histograms
//!   themselves are not in the crate.
//!
//! ## Tests not ported
//!
//! - `protocol_translator_unittest.cc`, `TranslateRealResponse`: it parses
//!   `components/test/data/feed/response.binarypb`, which is not in the source
//!   tree, and compares the output with a long text dump of the whole response.
//! - `proto_util_unittest.cc`, six tests inside `#if BUILDFLAG(IS_ANDROID)`:
//!   `SyncRestringEnabled`, `WideScreenSingleColumnFeedEnabledForFoldable`,
//!   `WideScreenSingleColumnFeedDisabledForNonFoldable`,
//!   `WideScreenSingleColumnFeedDisabledWhenFeatureDisabled`,
//!   `DisableSendFeedbackAbsentByDefault` and
//!   `DisableSendFeedbackPresentWhenFeedbackDisabled`. They test the Android-only
//!   branches listed above.
//! - `feedstore_util_unittest.cc`, `StreamTypeFromId`, has an
//!   `EXPECT_NOTREACHED_DEATH` check. The Rust test is `#[should_panic]`, so it
//!   checks the panic rather than a crash death test.
//!
//! All other C++ tests are ported: 15 of 21 in `proto_util_unittest.cc`, all 4 in
//! `feedstore_util_unittest.cc`, all 5 in `types_unittest.cc`, and 22 of 23 in
//! `protocol_translator_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - The C++ code reads global state: `base::FeatureList`, `base::SysInfo`, the
//!   current time and the per-process feed config. The Rust functions take them as
//!   parameters: `features: &FeatureList`, a `&dyn SysInfo` trait object, and
//!   `now: Time` or `TimeTicks`. The feed config is still read through
//!   `components_signin_s6::config::get_feed_config`, which is per thread.
//! - `LocalActionId` is an unsigned 32-bit id (`IdTypeU32`). The C++ type is a
//!   signed `IdType32`. The values that the feed creates are positive, so the
//!   port does not change what is stored.
//! - `CompareContentId` keeps the C++ behavior of truncating the 64-bit id to a
//!   32-bit signed value (`const int`) before comparing. Two ids that differ only
//!   above bit 31 compare as equal.
//! - `StreamKey` and `StreamPrefix` panic on an unknown stream type, which is the
//!   `NOTREACHED()` of the C++ code.
//! - The C++ strings `bless_nonce` and `load_stream_status` of
//!   `DebugStreamData` may hold any bytes. Their Rust fields are `String` (in
//!   `components_signin_s6`), so unpickling bytes that are not UTF-8 fails, and
//!   `deserialize_debug_stream_data` returns `None`. The C++ accepts such bytes.
//! - The `ActivityLoggingEnabled` histogram is not in the crate. The Rust test
//!   checks the value that the translator gives to
//!   [`protocol_translator::ActivityLoggingMetrics`], once for each state, where
//!   the C++ test checks the histogram sample.
//! - `BreakpadInfo` starts with zeroed fields, until the caller sets them.
//! - Proto `bytes` fields are `Vec<u8>` and proto `string` fields are `String`.
//!   Proto `optional` fields are `Option<T>`.
//! - The text-format and JSON comparisons of the C++ tests are replaced by
//!   comparisons of the fields, or of parsed `Value`s for JSON.
//! - `feedstore_util` keeps a private copy of `base::PersistentHash`
//!   (SuperFastHash), since no crate exports it. `types` also keeps a private
//!   copy of the `DebugStreamData` pickle functions, which
//!   `components_signin_s6` has as private functions too.
//! - `DocViewCount`, `RequestSchedule` and `Experiments` are copied from the
//!   C++ headers `view_demotion.h`, `scheduling.h` and `ios_shared_experiments`
//!   that are in no crate.
//! - The store schema constants (`FOR_YOU_STREAM_KEY`, `FOLLOW_STREAM_KEY`,
//!   `CURRENT_STREAM_SCHEMA_VERSION`) are copied from `feed_store.h`, which is in
//!   no crate.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!

pub mod breakpad_linux_impl;
pub mod feed_network;
pub mod feedstore_util;
pub mod ios_shared_experiments_translator;
pub mod proto_util;
pub mod protocol_translator;
pub mod types;
