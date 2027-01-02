// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/page_load_metrics/browser`
//! and of the files of the same slice in `components/critical_actions`,
//! `components/page_content_annotations`, `components/user_manager`,
//! `components/account_manager_core`, `components/private_insights` and
//! `components/fuchsia_component_support`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `components/page_load_metrics/browser/features.{h,cc}`: [`features`].
//! - `components/page_load_metrics/browser/observers/ad_metrics/time_weighted_univariate_stats.{h,cc}`:
//!   [`time_weighted_univariate_stats`].
//! - `components/page_load_metrics/browser/observers/ad_metrics/page_ad_density_tracker.{h,cc}`:
//!   [`page_ad_density_tracker`]. All 35 C++ tests are in its `tests` module.
//! - `components/page_load_metrics/google/browser/search_preload_process_data.{h,cc}`:
//!   [`search_preload_process_data`].
//! - `components/critical_actions/core/browser/features.{h,cc}`:
//!   [`critical_actions_features`].
//! - `components/critical_actions/core/browser/critical_action_metrics.{h,cc}`:
//!   [`critical_action_metrics`].
//! - `components/page_content_annotations/content/annotate_page_content_request_metrics.{h,cc}`:
//!   [`annotate_page_content_request_metrics`].
//! - `components/page_content_annotations/core/page_content_annotation_job.{h,cc}`:
//!   [`page_content_annotation_job`].
//! - `components/private_insights/event_queue.h`: [`event_queue`].
//! - `components/private_insights/populations/pending_events_batch.h`:
//!   [`pending_events_batch`].
//! - `components/user_manager/account_id_util.{h,cc}`: [`account_id_util`].
//! - `components/user_manager/user_names.{h,cc}`: [`user_names`].
//! - `components/account_manager_core/account_manager_facade.{h,cc}`:
//!   [`account_manager_facade`].
//! - `components/account_manager_core/account_upsertion_result.{h,cc}`:
//!   [`account_upsertion_result`].
//! - `components/account_manager_core/account_manager_metrics.{h,cc}`:
//!   [`account_manager_metrics`].
//! - `components/fuchsia_component_support/annotations_manager.{h,cc}`:
//!   [`annotations_manager`]. The FIDL protocol is not in the tree, so the
//!   types are plain Rust types with the same names and behaviour.
//!
//! ## Not ported
//!
//! - The proto events of `components/private_insights/events`: they are
//!   protobuf messages that are not in the tree. [`event_queue`] is generic
//!   over [`event_queue::EventProto`].
//! - The `fcp` query result type of `components/private_insights/populations`
//!   is not in the tree. [`pending_events_batch`] takes a sink trait instead.
//! - The ICU and i18n path of `base::TimeFormatAsIso8601`. The caller passes a
//!   formatting function.
//! - The `DCHECK_CALLED_ON_VALID_SEQUENCE` checks of the event queue. The
//!   queue is not `Send`, so it stays on the thread that made it.
//! - `VLOG` and `DVLOG` output. `log_ad_density_stats` returns `None` while
//!   the `VLOG(2)` output is off, which it always is in this crate.
//! - Zircon and FIDL headers for the Fuchsia annotations. The binding close
//!   reason is an enum, not a zircon status number.
//!
//! ## Tests not ported
//!
//! - `components/fuchsia_component_support/annotations_manager_unittest.cc`
//!   is ported in [`annotations_manager`]'s `tests` module.
//! - `components/user_manager/account_id_util_unittest.cc`: the
//!   `LoadUnknownAccount` test is `DISABLED_` in C++, and it is ported as a
//!   `#[should_panic]` test.
//!
//! The tests of `time_weighted_univariate_stats_unittest.cc`,
//! `components/critical_actions/core/browser/features_unittest.cc`,
//! `critical_action_metrics_unittest.cc`, `page_content_annotation_job_unittest.cc`
//! and `event_queue_unittest.cc` are ported in the modules' test code, with the
//! same inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - The clock of `TimeWeightedUnivariateStats` is an `Rc<dyn Clock>`, and
//!   `None` gives the system clock. The C++ takes a raw `base::TickClock`
//!   pointer, and the default is `base::DefaultTickClock`.
//! - `FeatureList` is passed to the parameter getters and to
//!   `is_chat_linkouts_enabled`; there is no global feature list.
//! - The histogram functions take a `&Histograms` to record into.
//! - `SearchPreloadProcessData` is stored through the
//!   [`search_preload_process_data::RenderProcessHostUserData`] trait, keyed by
//!   `TypeId`, instead of `base::SupportsUserData`.
//! - `AccountManagerFacade` is a trait with associated types for the OAuth2
//!   token consumer and fetcher. Its observers are `Weak` references.
//! - `PageContentAnnotationJob` reports the batch results through a boxed
//!   `FnOnce` callback. Its histograms are recorded on drop.

pub mod account_id_util;
pub mod account_manager_facade;
pub mod account_manager_metrics;
pub mod account_upsertion_result;
pub mod annotate_page_content_request_metrics;
pub mod annotations_manager;
pub mod critical_action_metrics;
pub mod critical_actions_features;
pub mod event_queue;
pub mod features;
pub mod page_ad_density_tracker;
pub mod page_content_annotation_job;
pub mod pending_events_batch;
pub mod search_preload_process_data;
pub mod time_weighted_univariate_stats;
pub mod user_names;
