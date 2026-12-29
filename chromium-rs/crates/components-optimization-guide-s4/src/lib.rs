// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the slice of Chromium's optimization guide, bookmarks, trusted
//! vault, history and printing headers listed below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! Each C++ file has a module with the same name in this crate, except where a
//! file has no module of its own (see the table in `PORTED.tsv`).
//!
//! - `components/bookmarks/browser/bookmark_form_factor.h`: [`bookmark_form_factor`].
//! - `components/bookmarks/browser/titled_url_node_sorter.h`: [`titled_url_node_sorter`].
//! - `components/bookmarks/common/bookmark_bar_visibility_state.h`:
//!   [`bookmark_bar_visibility_state`].
//! - `components/bookmarks/common/bookmark_pref_names.h`: [`bookmark_pref_names`].
//! - `components/history/core/browser/top_sites_observer.h`: [`top_sites_observer`].
//! - `components/optimization_guide/content/browser/media_transcript_provider.h`, `.cc`:
//!   [`media_transcript_provider`].
//! - `components/optimization_guide/core/delivery/prediction_model_fetcher.h`:
//!   [`prediction_model_fetcher`].
//! - `components/optimization_guide/core/delivery/prefs.h`, `.cc`: [`prefs`].
//! - `components/optimization_guide/core/delivery/profile_download_service_tracker.h`:
//!   [`profile_download_service_tracker`].
//! - `components/optimization_guide/core/feature_registry/mqls_feature_registry.h`, `.cc`:
//!   [`mqls_feature_registry`].
//! - `components/optimization_guide/core/inference/execution_status.h`, `.cc`:
//!   [`execution_status`].
//! - `components/optimization_guide/core/inference/model_executor.h`:
//!   [`model_executor`].
//! - `components/optimization_guide/core/model_execution/broker_init.h`, `.cc`:
//!   [`broker_init`].
//! - `components/optimization_guide/core/model_execution/manifest_broker/manifest.h`, `.cc`:
//!   [`manifest`].
//! - `components/optimization_guide/core/model_execution/on_device_model_execution_proto_value_utils.h`,
//!   `.cc`: [`on_device_model_execution_proto_value_utils`].
//! - `components/optimization_guide/core/model_execution/repetition_checker.h`, `.cc`:
//!   [`repetition_checker`].
//! - `components/trusted_vault/command_line_switches.h`, `.cc`:
//!   [`command_line_switches`].
//! - `printing/backend/cups_ipp_constants.h`, `.cc`: [`cups_ipp_constants`].
//! - `printing/backend/ipp_handler_map.h`: [`ipp_handler_map`].
//!
//! Every function of these files has a row in `PORTED.tsv`, and each row says
//! what the Rust is.
//!
//! ## Not ported
//!
//! - `GenerateHandlers` in `ipp_handler_map.h` has no definition in the source
//!   tree. Its implementation is generated from the IANA list by a script
//!   (`printing/backend/tools/code_generator.py` in the C++ comment), and that
//!   script is not in the tree either, so there is nothing to port from. The
//!   [`ipp_handler_map::HandlerMap`] type is ported, but no table is built.
//! - The `IS_ANDROID` block of `bookmark_pref_names.h` (the Android-only
//!   preference names) is compiled only for Android, which this port does not
//!   target. Those names are not in [`bookmark_pref_names`].
//! - `PredictionModelFetcher` is ported as a trait. The implementation
//!   (`prediction_model_fetcher_impl.cc`) is not in this slice, and so its
//!   behaviour is not ported here.
//! - [`media_transcript_provider::RenderFrameHost`] is an empty trait: no
//!   crate in the tree has the render frame host type, and the provider only
//!   passes it through.
//! - [`ipp_handler_map::CupsOptionProvider`] is an empty trait: the methods of
//!   the C++ option provider are not in any crate in the tree.
//!
//! ## Tests not ported
//!
//! - `prediction_model_fetcher_unittest.cc`: all 5 `TEST_F`s
//!   (`FetchOptimizationGuideServiceModels`, `FetchReturned404`, `FetchReturned400`,
//!   `FetchReturnBadResponse`, `EmptyModelInfo`). They drive
//!   `PredictionModelFetcherImpl`, whose source
//!   `prediction_model_fetcher_impl.cc` is in the source tree but has no row in
//!   `crates/INDEX.tsv` yet. They belong to the crate that ports that file, and
//!   test no code of this slice.
//!
//! All other tests of the slice's unit-test files are ported: `broker_init`
//! (8), `mqls_feature_registry` (5), `on_device_model_execution_proto_value_utils`
//! (7), `repetition_checker` (4), `media_transcript_provider` (5) and
//! `manifest` (24). Their names are in the `tests` modules.
//!
//! ## Differences from the C++
//!
//! - Histograms are passed in by reference (`&Histograms`) instead of the
//!   global histogram functions. `Manifest::create`, `Manifest::load` and
//!   `BrokerInit::new` take the histogram sink as a parameter.
//! - Feature flags are read from a `&FeatureList` passed in, not from a process
//!   wide list. The same holds for `MqlsFeatureMetadata::logging_enabled_via_field_trial`.
//! - `MqlsFeatureRegistry::GetInstance` is a thread-local registry
//!   (`MqlsFeatureRegistry::with_instance`). It is per thread, so tests on
//!   different threads do not share it.
//! - `BrokerInit` queues tasks on a `TaskQueue` and reads time from a `Clock`.
//!   Pending tasks run in FIFO order on the queue. A destroyed `BrokerInit`
//!   drops its pending tasks.
//! - `FeatureCase` is a plain field number (`FeatureCase(u32)`), not an enum,
//!   so unknown field numbers are kept as they are.
//! - `EnterprisePolicyPref` is `Copy`.
//! - `ToString` of `DeviceCategory` and of the other enums is their `Display`
//!   implementation. Overloaded C++ functions have distinct Rust names (for
//!   example `has_repeating_suffix` and `has_repeating_suffix_with`).
//! - `number_to_string` implements the layout of `base::NumberToString(double)`
//!   itself. The thresholds (-6 and 12), the exponent form and the empty result
//!   for non-finite values were compared with `double-to-string.cc`. The shortest
//!   digits come from Rust's `{:e}` formatting, and are not compared with the
//!   library's digit generation (see the module docs of
//!   [`on_device_model_execution_proto_value_utils`]).
//! - The CUPS macro values in `cups_ipp_constants.rs` (copies, media, print colour
//!   mode, sides) were typed from memory. The CUPS header is not in the source
//!   tree, so these values are not compared with it.
//! - `Version` wildcard comparison (`version_wildcard`) is written in this crate
//!   as an extension of `components_update_client_s1::version::Version`, which
//!   has no wildcard support.
//! - `Manifest` reads the manifest file with the same result as the C++ when it
//!   can read it. Every read error is reported as a missing file, as the C++
//!   `ReadFileToString` failure is.

pub mod bookmark_bar_visibility_state;
pub mod bookmark_form_factor;
pub mod bookmark_pref_names;
pub mod broker_init;
pub mod command_line_switches;
pub mod cups_ipp_constants;
pub mod execution_status;
pub mod ipp_handler_map;
pub mod manifest;
pub mod media_transcript_provider;
pub mod model_executor;
pub mod mqls_feature_registry;
pub mod on_device_model_execution_proto_value_utils;
pub mod prediction_model_fetcher;
pub mod prefs;
pub mod profile_download_service_tracker;
pub mod repetition_checker;
pub mod titled_url_node_sorter;
pub mod top_sites_observer;
pub mod version_wildcard;
