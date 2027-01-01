// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser/context_hub/record_replay`
//! and other folders of `chrome/browser` (slice s43).
//!
//! ## State
//!
//! This crate has not been accepted, because many of its files and most of its
//! tests have not been compared with the C++.
//!
//! ## C++ files ported
//!
//! - `chrome/browser/dino/dino_metrics.{h,cc}`: module [`dino_metrics`].
//! - `chrome/browser/notifications/scheduler/public/schedule_params.{h,cc}`: module
//!   [`schedule_params`].
//! - `chrome/browser/ttc/core/transcript_tracker.{h,cc}`: module
//!   [`transcript_tracker`].
//! - `chrome/browser/safe_browsing/advanced_protection/advanced_protection_status_manager.{h,cc}`:
//!   module [`advanced_protection_status_manager`].
//! - `chrome/browser/safe_browsing/download_protection/rate_limiting_key_manager.{h,cc}`:
//!   module [`rate_limiting_key_manager`].
//! - `chrome/browser/performance_manager/policies/background_tab_loading_policy_helpers.{h,cc}`:
//!   module [`background_tab_loading_policy_helpers`].
//! - `chrome/browser/devtools/serialize_host_descriptions.{h,cc}`: module
//!   [`serialize_host_descriptions`].
//! - `chrome/browser/context_hub/record_replay/record_replay_mes_client.{h,cc}`:
//!   module [`record_replay_mes_client`].
//! - `chrome/browser/nearby_sharing/tcp_socket/nearby_connections_tcp_socket_factory.{h,cc}`:
//!   module [`nearby_connections_tcp_socket_factory`].
//! - `chrome/browser/permissions/one_time_permissions_condition_tracker.{h,cc}`:
//!   module [`one_time_permissions_condition_tracker`].
//! - `chrome/browser/glic/service/glic_instance_limit_calculator.{h,cc}`: module
//!   [`glic_instance_limit_calculator`].
//! - `chrome/browser/font_pref_change_notifier.{h,cc}`: module
//!   [`font_pref_change_notifier`].
//! - `chrome/browser/glic/glic_net_log.{h,cc}`: module [`glic_net_log`].
//! - `chrome/browser/extensions/api/passwords_private/password_access_auth_timeout_handler.{h,cc}`:
//!   module [`password_access_auth_timeout_handler`].
//! - `chrome/browser/lookalikes/safety_tip_ui.h`: partly ported, module
//!   [`safety_tip_ui`]. Only `SafetyTipInteraction` is ported.
//! - `chrome/browser/extensions/api/image_writer_private/zip_extractor.{h,cc}`:
//!   partly ported, module [`zip_extractor`]. Only `ZipExtractor::IsZipFile` is
//!   ported.
//!
//! ## Not ported
//!
//! These are `missing` in PORTED.tsv, with the reason on each row:
//!
//! - `chrome/browser/glic/host/guest_util_internal.h`: declarations only. Their
//!   parameters are `content::NavigationHandle`, `content::WebContents`,
//!   `Profile` and the mojom `GuestPageType`, none of which is in the crates.
//! - `chrome/browser/extensions/api/image_writer_private/zip_extractor.{h,cc}`:
//!   `ZipExtractor::Extract` and the asynchronous extraction. They need
//!   `zip::ZipReader` and `ExtractionProperties`, which are not in the crates.
//! - `chrome/browser/lookalikes/safety_tip_ui.h`: `ShowSafetyTipDialog`, which
//!   is implemented by the platform UI.
//! - `chrome/browser/metrics/thread_watcher_report_hang.{h,cc}`: the functions
//!   only call the crash-dump and debugger functions, which have no Rust
//!   counterpart.
//!
//! ## Tests not ported
//!
//! - Every C++ unit test of the ported files is ported. Tests that are not in
//!   C++ are marked in the test file. `font_pref_change_notifier_tests.rs` has
//!   one extra test (`non_font_prefs_are_ignored`).
//! - `chrome/browser/safe_browsing/advanced_protection/advanced_protection_status_manager_unittest.cc`,
//!   `TracksUnconsentedPrimaryAccount`: it runs `AdvancedProtectionStatusManagerDesktop`,
//!   a platform class that this crate does not port.
//!
//! ## Differences from the C++
//!
//! - `base::UmaHistogram*` calls record into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in. The histogram names and the values are the same.
//! - `UmaHistogramExactLinear` with 91 buckets: a negative day count is recorded
//!   as 0 and a count of 91 or more as 91.
//! - `serialize_host_descriptions`: the roots come in input order. A node that
//!   is its own ancestor is not serialized again. Children of a representation
//!   that is not a dictionary are dropped.
//! - `rate_limiting_key_manager`: the clock, the random source and `base::FastHash`
//!   are passed in as [`chromium_base::time::Clock`], `SecureRandom` and
//!   `FastHash`. `FastHash` is not in any crate, so the caller supplies it.
//! - `background_tab_loading_policy_helpers`: the CHECKs are `assert!`s.
//! - `advanced_protection_status_manager`: `KeyedService` is not part of the port.
//! - `record_replay_mes_client`: the posted callbacks run on the [`chromium_base::task::TaskQueue`]
//!   given to the constructor, instead of `SequencedTaskRunner::GetCurrentDefault()`.
//!   Cancelling the request drops the callback, as the C++ weak pointer does.
//! - `nearby_connections_tcp_socket_factory`: `NetworkContext` has 106 methods
//!   and no defaults, so the port uses a two-method trait,
//!   `TcpSocketNetworkContext`, that `dyn NetworkContext` implements.
//! - `one_time_permissions_condition_tracker`: the `Factory` holds its
//!   callback and timers. The C++ `WeakPtr` is a `Weak` handle,
//!   [`one_time_permissions_condition_tracker::FactoryHandle`].
//! - `glic_instance_limit_calculator`: `base::MemoryLimit` is the
//!   `cc_base_s3::memory_coordinator::MemoryLimit` type, and the feature
//!   parameters are read from the [`chromium_base::feature::FeatureList`] that
//!   the caller passes in. `std::lerp` is written out as the libc++ formula.
//! - `font_pref_change_notifier`: `KeyedService` is not implemented. The owner
//!   drops the notifier at shutdown. The registrar list is an `ObserverList`.
//! - `password_access_auth_timeout_handler`: `base::RetainingOneShotTimer` is a
//!   small timer on the task queue. The constructor takes the queue, as the C++
//!   default constructor uses the current sequence.
//! - `glic_net_log`: logs to the global net log, as `NetLogWithSource::Make`
//!   does. The URL is read with lossy UTF-8 conversion.
pub mod advanced_protection_status_manager;
pub mod background_tab_loading_policy_helpers;
pub mod dino_metrics;
pub mod font_pref_change_notifier;
pub mod glic_instance_limit_calculator;
pub mod glic_net_log;
pub mod nearby_connections_tcp_socket_factory;
pub mod one_time_permissions_condition_tracker;
pub mod password_access_auth_timeout_handler;
pub mod rate_limiting_key_manager;
pub mod record_replay_mes_client;
pub mod safety_tip_ui;
pub mod schedule_params;
pub mod serialize_host_descriptions;
pub mod transcript_tracker;
pub mod zip_extractor;

#[cfg(test)]
mod dino_metrics_tests;
#[cfg(test)]
mod font_pref_change_notifier_tests;
#[cfg(test)]
mod glic_instance_limit_calculator_tests;
#[cfg(test)]
mod nearby_connections_tcp_socket_factory_tests;
#[cfg(test)]
mod one_time_permissions_condition_tracker_tests;
#[cfg(test)]
mod password_access_auth_timeout_handler_tests;
#[cfg(test)]
mod record_replay_mes_client_tests;
#[cfg(test)]
mod serialize_host_descriptions_tests;
