// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/page_content_annotations/content`,
//! `components/page_content_annotations/core`, `components/stream_transport`,
//! `components/feedback/redaction_tool` and `components/ownership`.
//!
//! The Linux and ChromeOS side is ported. Android, iOS and Windows branches of
//! the constant defaults are not separate functions, and they are not ported.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/page_content_annotations/content/page_context_fetcher_metrics.{h,cc}`:
//!   [`page_context_fetcher_metrics`].
//! - `components/page_content_annotations/core/page_content_annotations_switches.{h,cc}`:
//!   [`page_content_annotations_switches`].
//! - `components/page_content_annotations/core/page_content_annotations_features.{h,cc}`:
//!   [`page_content_annotations_features`].
//! - `components/stream_transport/internal/features.{h,cc}`: [`stream_transport_features`].
//! - `components/stream_transport/public/common.h`: [`stream_transport_common`].
//! - `components/stream_transport/internal/metrics_utils.h`:
//!   [`stream_transport_metrics_utils`].
//! - `components/feedback/redaction_tool/url_parse.h`: [`redaction_url_parse`].
//! - `components/feedback/redaction_tool/url_canon.h`: [`redaction_url_canon`].
//! - `components/ownership/owner_key_util.{h,cc}`: [`owner_key_util`].
//! - `components/ownership/owner_settings_service.{h,cc}`: [`owner_settings_service`].
//!
//! ## Not ported
//!
//! - The thread checks of `OwnerSettingsService` are not ported. The service is held
//!   in an `Rc`, which is not `Send`, so it stays on the thread that created it.
//! - The copy of `url_parse.cc` is not in the source tree. `Parsed::Length`,
//!   `Parsed::CountCharactersBefore` and `Parsed::GetContent` are ported from
//!   `url/third_party/mozilla/url_parse.cc`, which has the same logic for the
//!   fields of this copy.
//!
//! ## Tests not ported
//!
//! None. The tests of `page_content_annotations_features_unittest.cc` and
//! `stream_transport/public/common_unittest.cc` are ported under the same names,
//! in their modules. `MAYBE_ShouldExecutePageVisibilityModelOnPageContent` is
//! compiled only when the target is not 32-bit ARM, as the C++ disables it on
//! `ARCH_CPU_ARMEL`.
//!
//! ## Differences from the C++
//!
//! - The global state of the C++ is passed in: a [`chromium_base::metrics::Histograms`]
//!   for the histograms, a [`chromium_base::command_line::CommandLine`] for the
//!   switches, and a [`chromium_base::feature::FeatureList`] for the features.
//! - `ShouldLogPageContentAnnotationsInput` reads the command line on every call.
//!   The C++ reads it once, into a static.
//! - `LanguageTag` stands in for `base::i18n::LanguageTag`. Its language subtag is
//!   lower-cased. A locale matches a supported list by its language subtag.
//! - `ShouldExecutePageVisibilityModelOnPageContent` returns false when
//!   `target_arch` is `arm`, where the C++ tests `ARCH_CPU_ARMEL`.
//! - `MaxRelatedSearchesCacheSize` converts a negative parameter to `usize` by
//!   two's complement, as the C++ implicit conversion does.
//! - `NoiseProbabilityForRAPPORMetrics` gives 1.0 for NaN, as `std::min` and
//!   `std::max` do in the C++ expression.
//! - `RecordPdfBytesExtraction` records the size in kilobytes as `i64`.
//! - `UpstreamRequestLog` takes an `Rc<dyn Clock>` in place of
//!   `base::TimeTicks::Now()`.
//! - The C++ `NOTREACHED()` cases are `unreachable!`, and are documented with
//!   `# Panics`.
//! - `PublicKey::as_string` returns the key as bytes, `&[u8]`, and not as text.
//! - `OwnerSettingsService::ReloadKeypair` is [`owner_settings_service::reload_keypair`]
//!   and `as_weak_ptr` is [`owner_settings_service::as_weak_ptr`]: the service is
//!   held in an `Rc<RefCell<S>>`, and the keypair callback keeps only a `Weak`.
//! - `AssembleAndSignPolicyAsync` is
//!   `OwnerSettingsService::assemble_and_sign_policy_async`. Its key handles are
//!   `Arc`s, so the keys must be `Send` and `Sync`, and the callback is `Send`.
//!   The feature flag is read on the calling thread, not on the background thread.
//! - `OwnerSettingsService` is a struct with its state, and the pure virtual
//!   methods are the required methods of the trait [`owner_settings_service::OwnerSettings`].
//!   Its setters are default methods of that trait. `OnKeypairLoaded` is the
//!   trait method `on_keypair_loaded`, without the weak binding.
//! - Replacements: a `None` source is the C++ `nullptr`, and an empty slice is the
//!   placeholder that a `Clear...` call sets.
//! - `CanonOutputT::at` returns `None` past the capacity, and `set` does nothing
//!   there.
//! - `Component::end` wraps on overflow.
//! - `CanonOutputT` and `RawCanonOutputT` are one struct, because the resize is the
//!   only virtual function and the raw output is its only implementation.
//! - `base::Value(double)` stores 0.0 for NaN and the infinities, and so does
//!   `OwnerSettings::set_double`.

pub mod owner_key_util;
pub mod owner_settings_service;
pub mod page_content_annotations_features;
pub mod page_content_annotations_switches;
pub mod page_context_fetcher_metrics;
pub mod redaction_url_canon;
pub mod redaction_url_parse;
pub mod stream_transport_common;
pub mod stream_transport_features;
pub mod stream_transport_metrics_utils;
