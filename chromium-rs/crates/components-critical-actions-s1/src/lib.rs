// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `critical_actions`, `ttc`,
//! `page_content_annotations` and `webapps` types that are in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `components/critical_actions/core/browser/critical_action_types.h` and `.cc`:
//!   [`critical_action_types`].
//! - `components/ttc/app/public/error_codes.h` and `.cc`: [`ttc_error_codes`].
//! - `components/ttc/features.h` and `.cc`: [`ttc_features`].
//! - `components/ttc/app/public/server_journal_event.h` and `.cc`:
//!   [`ttc_server_journal_event`].
//! - `components/ttc/app/public/debug_sink.h`: [`ttc_debug_sink`].
//! - `components/ttc/app/public/page_context_types.h` and `.cc`:
//!   [`ttc_page_context_types`].
//! - `components/page_content_annotations/core/page_content_annotation_type.h`
//!   and `.cc`: [`page_content_annotation_type`].
//! - `components/page_content_annotations/core/page_content_annotations_common.h`
//!   and `.cc`: [`page_content_annotations_common`].
//! - `components/page_content_annotations/core/page_content_extraction_types.h`
//!   and `.cc`: [`page_content_extraction_types`].
//! - `components/page_content_annotations/core/page_stability_state.h` and `.cc`:
//!   [`page_stability_state`].
//! - `components/webapps/browser/navigation_capturing_log.h` and `.cc`:
//!   [`navigation_capturing_log`].
//! - `components/webapps/browser/uninstall_result_code.h` and `.cc`:
//!   [`uninstall_result_code`].
//! - `components/webapps/isolated_web_apps/key_distribution/iwa_key_distribution_histograms.h`:
//!   [`iwa_key_distribution_histograms`].
//! - `components/webapps/isolated_web_apps/types/iwa_version.h` and `.cc`:
//!   [`iwa_version`].
//! - `components/webapps/isolated_web_apps/types/update_check_and_prepare_result.h`
//!   and `.cc`: [`update_check_and_prepare_result`].
//!
//! ## Not ported
//!
//! - The generated message ids (`IDS_HISTORY_CRITICAL_ACTION_*`,
//!   `IDS_HISTORY_...`) have no numbers here. They are the [`MessageId`] names,
//!   and the text comes from [`CriticalActionStrings`].
//! - `COMPONENT_EXPORT` and the `DLOG` and `DVLOG` calls are left out.
//! - The defaulted copy, move and assignment operators of the C++ classes are the
//!   derived ones of Rust. Constructors with arguments are `new` functions.
//!
//! ## Tests not ported
//!
//! None. The 14 tests of `critical_action_types_unittest.cc`, the 2 tests of
//! `page_content_annotations_common_unittest.cc` and the tests of
//! `iwa_version_unittest.cc` are ported, with the same inputs and expected
//! values. The helper of `critical_action_test_utils.cc`
//! (`MakeJsonObjectOfSize`) is in the test module of `critical_action_types`.
//! The parameterized `iwa_version` tests are loops over the same tables.
//!
//! ## Differences from the C++
//!
//! - Labels and the list of form fill attributes use [`CriticalActionStrings`].
//!   The resource bundle is not in the tree, so the test fake returns placeholder
//!   text, except for the strings that the C++ tests compare by value.
//! - Histogram samples go to a per-thread [`chromium_base::metrics::Histograms`],
//!   see [`critical_action_types::metadata_drop_histograms`].
//! - `metadata` is a `String`, so bytes that are not UTF-8 cannot be stored in
//!   it. [`critical_action_types::is_valid_metadata`] takes bytes and refuses
//!   invalid UTF-8.
//! - `GetFormFillGroup(kUnknown)` gives `ActionType::Unknown` where the C++
//!   has `NOTREACHED()`. `AnnotationTypeToString` of the deprecated types gives
//!   `None`, and the accessors of `PageContentAnnotationsResult` give `None`
//!   for the other variant.
//! - `GenerateRapporNoisedScore` passes the probability to the recorder as `f32`.
//! - `CHECK` in `CriticalActionEntryBuilder::build` is an `assert!`.
//! - Equality of `IwaVersion` follows `base::Version`: versions that differ
//!   only in trailing zeros are equal.
//! - `FormFillTypes::put` ignores `kUnknown`, which is outside the range of the
//!   set.
//! - `GenerateRapporNoisedScore` takes the `FeatureList` as a parameter. The
//!   C++ reads the global feature state. The default noisy metrics recorder is
//!   used by [`page_content_annotations_common::generate_rappor_noised_score`].

pub mod critical_action_types;
pub mod iwa_key_distribution_histograms;
pub mod iwa_version;
pub mod navigation_capturing_log;
pub mod page_content_annotation_type;
pub mod page_content_annotations_common;
pub mod page_content_extraction_types;
pub mod page_stability_state;
pub mod ttc_debug_sink;
pub mod ttc_error_codes;
pub mod ttc_features;
pub mod ttc_page_context_types;
pub mod ttc_server_journal_event;
pub mod uninstall_result_code;
pub mod update_check_and_prepare_result;

pub use critical_action_types::{CriticalActionStrings, MessageId};

#[cfg(test)]
mod critical_action_types_test;
#[cfg(test)]
mod iwa_version_test;
#[cfg(test)]
mod page_content_annotations_common_test;
