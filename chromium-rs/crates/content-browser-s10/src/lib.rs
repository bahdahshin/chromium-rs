// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's content/browser (slice s10).
//!
//! ## State
//!
//! This crate has not been accepted, because the browsing data filter builder
//! and several small files are not ported.
//!
//! ## C++ files ported
//!
//! - `content/browser/loader/merkle_integrity_source_stream.{h,cc}`
//! - `content/browser/media/audible_metrics.{h,cc}`
//! - `content/browser/media/session/media_session_uma_helper.{h,cc}`
//! - `content/browser/media/session/media_players_callback_aggregator.{h,cc}`
//! - `content/browser/notifications/notification_id_generator.{h,cc}`
//! - `content/browser/preloading/prerender/prerender_navigation_utils.{h,cc}`
//! - `content/browser/renderer_host/no_op_mdns_responder.{h,cc}`
//! - `content/browser/renderer_host/randomized_confidence_utils.{h,cc}`
//! - `content/browser/renderer_host/transient_allow_popup.{h,cc}`
//! - `content/browser/renderer_host/transient_focus_source_user_activation.{h,cc}`
//!
//! ## Not ported
//!
//! These C++ files are not ported yet. Their functions are listed with
//! `missing` in `PORTED.tsv`, with the reason for each:
//!
//! - `content/browser/background_fetch/storage/image_helpers.{h,cc}`
//! - `content/browser/browsing_data/browsing_data_filter_builder_impl.{h,cc}`
//! - `content/browser/browsing_data/clear_site_data_utils_internal.h`
//! - `content/browser/devtools/cross_thread_protocol_callback.h`
//! - `content/browser/devtools/devtools_traceable_screenshot.{h,cc}`
//! - `content/browser/handwriting/handwriting_recognition_service_impl.{h,cc}`
//! - `content/browser/metrics/histograms_monitor.{h,cc}`
//! - `content/browser/payments/payment_handler_web_contents_observer.{h,cc}`
//! - `content/browser/preloading/prefetch/prefetch_cookie_listener.{h,cc}`
//! - `content/browser/preloading/resolve_host_client_impl.{h,cc}`
//! - `content/browser/renderer_host/p2p/no_op_p2p_socket_manager.{h,cc}`
//!
//! ## Tests not ported
//!
//! The C++ unit tests of the ported files are ported, except these:
//!
//! - `content/browser/media/audible_metrics_unittest.cc`: the four tests
//!   `MediaWebContentsObserver_*` drive `MediaWebContentsObserver`, which is in
//!   `content/browser/media/media_web_contents_observer.cc`. No crate has that
//!   file. The other eleven tests are ported.
//!
//! The unit tests of the files that are not ported yet are not in this crate:
//!
//! - `content/browser/background_fetch/storage/image_helpers_unittest.cc`
//! - `content/browser/browsing_data/browsing_data_filter_builder_impl_unittest.cc`
//! - `content/browser/handwriting/handwriting_recognition_service_impl_unittest.cc`
//! - `content/browser/metrics/histograms_monitor_unittest.cc`
//! - `content/browser/preloading/prefetch/prefetch_cookie_listener_unittest.cc`
//! - `content/browser/renderer_host/p2p/no_op_p2p_socket_manager_unittest.cc`
//!
//! The unit test of `transient_allow_popup` is ported as `basic`. No unit test
//! exists for `transient_focus_source_user_activation` or for
//! `prerender_navigation_utils`; the tests in those modules check the conditions
//! of the C++ code.
//!
//! ## Differences from the C++
//!
//! - `TransientAllowPopup`, `TransientFocusSourceUserActivation`,
//!   `AudibleMetrics` and `MediaSessionUmaHelper` take the current monotonic
//!   time from a `Clock` instead of the global clock. Their `new` functions
//!   take the `Histograms` that the UMA macros record into.
//! - `AudibleMetrics` identifies a web contents by a `usize` key, which stands
//!   for the C++ pointer.
//! - `ACTIVATION_LIFESPAN` of `TransientFocusSourceUserActivation` is the value
//!   of the non-MemorySanitizer build of `blink::kActivationLifespan`.
//! - Notification ids and origin serializations are byte strings (`Vec<u8>`).
//! - The URL functions of `prerender_navigation_utils` take the URL functions
//!   (`deps`) and the public suffix graph (`graph`) as parameters.
//! - CHECKs in `notification_id_generator` are `assert!`s. The `NotFatalUntil`
//!   variants are treated as fatal.
//! - `MerkleIntegritySourceStream` is a `FilterSourceStreamImpl`, built with
//!   `create_source_stream`. Its SHA-256 comes from a `Primitives` argument.
//!   Decoded bytes go to a scratch buffer and are stored with `IOBuffer::fill`.
//! - `randomized_confidence_utils` takes the random generator and the feature
//!   list as arguments. `blink::mojom::ConfidenceLevel` is written here with the
//!   two values of its mojom file, which no crate generates.
//! - `MediaPlayersCallbackAggregator` is always held in an `Rc`. Its report runs
//!   with `true` once, or with `false` when the last reference is dropped.

pub mod audible_metrics;
#[cfg(test)]
mod audible_metrics_tests;
pub mod media_players_callback_aggregator;
#[cfg(test)]
mod media_players_callback_aggregator_tests;
pub mod media_session_uma_helper;
#[cfg(test)]
mod media_session_uma_helper_tests;
pub mod merkle_integrity_source_stream;
#[cfg(test)]
mod merkle_integrity_source_stream_tests;
pub mod no_op_mdns_responder;
pub mod notification_id_generator;
pub mod prerender_navigation_utils;
pub mod randomized_confidence_utils;
#[cfg(test)]
mod randomized_confidence_utils_tests;
pub mod transient_allow_popup;
pub mod transient_focus_source_user_activation;
