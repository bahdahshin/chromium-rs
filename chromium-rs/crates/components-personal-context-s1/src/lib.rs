// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of slice `components-personal-context-s1`.
//!
//! This slice is only partly ported. The files that are ported, with their
//! tests, are listed first; everything else is in "Not ported" below.
//!
//! ## State
//!
//! This crate has not been accepted, because the URL loader throttle, the
//! annotation job executor and several other files are not ported.
//!
//! ## C++ files covered
//!
//! - `components/system_cpu/procfs_stat_cpu_parser.h` and `.cc`:
//!   [`procfs_stat_cpu_parser`], with its tests in
//!   `procfs_stat_cpu_parser_unittest.cc` (all 14 tests are ported in
//!   `procfs_stat_cpu_parser_tests`).
//! - `components/autofill/core/browser/actor/actor_critical_action_util.h` and
//!   `.cc`: [`actor_critical_action_util`], with its 2 tests of
//!   `actor_critical_action_util_unittest.cc`.
//! - `components/private_insights/contextual_cue_log_event_helpers.h` and
//!   `.cc`: [`contextual_cue_log_event_helpers`], with all 10 `TEST`s and the
//!   12 cases of the parameterized host test of
//!   `contextual_cue_log_event_helpers_unittest.cc` in
//!   `contextual_cue_log_event_helpers_tests`. The `events::` and
//!   `CoarseSystemProfile` messages are traits, and the version strings come
//!   from the [`contextual_cue_log_event_helpers::VersionInfo`] trait.
//! - `components/sessions/core/session_id_generator.h` and `.cc`:
//!   [`session_id_generator`], with all 8 tests of
//!   `session_id_generator_unittest.cc` in `session_id_generator_tests`. The
//!   generator is one per thread. The tests use an in-memory copy of the user
//!   pref store, since the one of `components-prefs-s2` is private.
//! - `components/net_log/net_log_proxy_source.h` and `.cc`:
//!   [`net_log_proxy_source`], with 1 of the 2 tests of
//!   `net_log_proxy_source_unittest.cc` in `net_log_proxy_source_tests`. The
//!   Mojo receiver and remote are not owned by this type. The C++ code owns
//!   them, and the Rust caller holds the sink and the task queue instead.
//! - `components/personal_context/core/network/personal_context_fetcher.h` and
//!   `.cc`: [`personal_context_fetcher`], with 22 of the 24 tests of
//!   `personal_context_fetcher_unittest.cc` in `personal_context_fetcher_tests`.
//!   The identity manager, the URL loader and the shared URL loader factory
//!   are traits, and the tests use fakes of them. The variations header is
//!   written by the factory. The fake factory writes the IDs `12,34` into it,
//!   so `FetchAppendsVariationsHeader` checks that header but not the real
//!   `X-Client-Data` encoding, which `variations::ExtractVariationIds` reads
//!   and no crate has.
//!
//! ## Not ported
//!
//! These C++ files have no Rust code in this crate yet:
//!
//! - `components/personal_context/core/personal_context_prefs.h` and `.cc`
//! - `components/sync_tab_context/ephemeral_key_fetcher.h` and `.cc`
//! - `components/sync_tab_context/http_rpc_constants.h` and `.cc`
//! - `components/exo/permission.h` and `.cc`
//! - `components/exo/surface_delegate.h`
//! - `components/autofill/core/browser/ui/payments/bubble_show_options.h` and `.cc`
//! - `components/page_content_annotations/core/page_content_annotation_job_executor.h` and `.cc`
//! - `components/page_content_annotations/core/page_stability_monitor_delegate.h` and `.cc`
//! - `components/security_interstitials/content/insecure_form_tab_storage.h` and `.cc`
//! - `components/security_interstitials/core/common_string_util.h` and `.cc`
//! - `components/private_insights/fcp_log_manager.h` and `.cc`: the
//!   `fcp::client::LogManager` base class is not in the tree.
//! - `components/safe_browsing/content/renderer/renderer_url_loader_throttle.h` and `.cc`
//!
//! ## Tests not ported
//!
//! The tests of these C++ files are not ported yet:
//!
//! - `bubble_show_options_unittest.cc` (1 test)
//! - `permission_unittest.cc` (3 tests)
//! - `page_content_annotation_job_executor_unittest.cc` (1 test)
//! - `personal_context_fetcher_unittest.cc`: `FetchRequestsDefaultScopesByDefault`
//!   and `FetchRequestsWorkspaceScopesWhenFeatureEnabled` are not ported. They
//!   check the OAuth scope set of the token request, and the scope set and the
//!   `kPersonalContextWorkspaceScopes` feature are chosen by the signin token
//!   fetcher, which the fetcher does not call with any scope.
//! - `personal_context_prefs_unittest.cc` (1 test)
//! - `renderer_url_loader_throttle_unittest.cc` (1 test)
//! - `net_log_proxy_source_unittest.cc`: `OnlyProxiesEventsWhenCaptureModeSetIsNonZero`
//!   is not ported. It needs the exact times of a mock clock, but `net-log-s1`
//!   reads the real clock through its crate-private `ticks_now`. The other
//!   test, `ProxiesParamsOfLeastSensitiveCaptureMode`, is ported.
//!
//! ## Differences from the C++
//!
//! - [`procfs_stat_cpu_parser::ProcfsStatCpuParser`] has no sequence checker.
//!   `update` takes `&mut self`, so one parser is used from one place at a time.
//! - The C++ constructor reserves one entry per processor. The Rust version
//!   does not reserve anything up front.
//! - A core id that makes the core list too large to allocate makes `update`
//!   return `false`. The C++ code would abort in that case.
//! - `/proc/stat` is read as bytes. Its lines are split at `\n` and its
//!   numbers are parsed with the same rules as `base::StringToInt` and
//!   `base::StringToUint64`.

pub mod actor_critical_action_util;
pub mod contextual_cue_log_event_helpers;
pub mod net_log_proxy_source;
pub mod personal_context_fetcher;
pub mod procfs_stat_cpu_parser;
pub mod session_id_generator;

#[cfg(test)]
mod contextual_cue_log_event_helpers_tests;
#[cfg(test)]
mod net_log_proxy_source_tests;
#[cfg(test)]
mod personal_context_fetcher_tests;
#[cfg(test)]
mod procfs_stat_cpu_parser_tests;
#[cfg(test)]
mod session_id_generator_tests;
