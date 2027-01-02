// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium ChromeOS (ash) files that are in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `chromeos/ash/components/settings/cros_settings_waiter.{h,cc}`: [`cros_settings_waiter`].
//! - `chromeos/ash/experiences/arc/message_center/arc_notification_surface.h`: [`arc_notification_surface`].
//! - `chromeos/ash/experiences/arc/mojom/arc_gfx_mojom_traits.{h,cc}`: [`arc_gfx_mojom_traits`].
//! - `chromeos/ash/experiences/arc/net/browser_url_opener.{h,cc}`: [`browser_url_opener`].
//! - `chromeos/ash/services/boca/babelorca/cpp/tachyon_parsing_service.{h,cc}`: [`tachyon_parsing_service`].
//! - `chromeos/ash/services/cellular_setup/esim_mojo_utils.{h,cc}`: [`esim_mojo_utils`].
//! - `chromeos/ash/components/enhanced_network_tts/enhanced_network_tts_impl.{h,cc}`: [`enhanced_network_tts_impl`].
//! - `chromeos/ash/components/proximity_auth/remote_device_life_cycle_impl.{h,cc}`: [`remote_device_life_cycle_impl`].
//! - `chromeos/ash/services/device_sync/cryptauth_api_call_flow.{h,cc}`: [`cryptauth_api_call_flow`].
//! - `chromeos/ash/services/device_sync/proto/device_classifier_util.{h,cc}`: [`device_classifier_util`].
//! - `chromeos/ash/services/ime/decoder/system_engine.{h,cc}`: [`system_engine`].
//! - `chromeos/ash/services/ime/user_data/japanese_dictionary.{h,cc}`: [`japanese_dictionary`].
//! - `chromeos/ash/components/metrics_reporting/metric_report_queue.{h,cc}`: [`metric_report_queue`].
//! - `chromeos/ash/components/metrics_reporting/one_shot_collector.{h,cc}`: [`one_shot_collector`].
//! - `chromeos/ash/components/metrics_reporting/periodic_collector.{h,cc}`: [`periodic_collector`].
//! - `chromeos/ash/components/metrics_reporting/usage_telemetry_periodic_collector_base.{h,cc}`:
//!   [`usage_telemetry_periodic_collector_base`].
//!
//! ## Not ported
//!
//! Every C++ file of the slice is ported. Its functions are listed in `PORTED.tsv`.
//!
//! ## Tests not ported
//!
//! Every `TEST_F` of the C++ unit tests of the slice is ported. The tests of the
//! metrics reporting files use the fakes of `metric_test_fakes`, which stand for
//! `fakes/fake_reporting_settings`, `fake_sampler` and `fake_metric_report_queue`.
//!
//! ## Differences from the C++
//!
//! - `metric_report_queue`: the `DVLOG` messages of the enqueue and flush callbacks are not ported.
//!   The records go to the [`ReportQueue`](components_reporting_s2::report_queue::ReportQueue) trait,
//!   whose `enqueue_proto` serializes the `MetricData` as the C++ `Enqueue` does.
//!   The report queue is kept in a `RefCell`, since its `flush` takes `&mut self`. A flush that
//!   finds the queue busy, because a callback of an enqueue asked for it, runs when that enqueue
//!   returns.
//! - The collectors are handles over shared state. The sampler is an `Rc<RefCell<dyn Sampler>>`.
//!   The reporting settings, the task queue and the feature state are passed in a
//!   [`metric_report_queue::ReportingContext`] instead of the process-wide objects of C++.
//! - `UMA` samples of the no-data case go to the histograms of the report queue.
//! - The `on_data_reported` callback of [`one_shot_collector`] runs on the task queue, after the
//!   enqueue has returned, so that it never runs inside a borrow of the collector.
//! - The `base::Time::Now()` timestamp is the time of the task queue, which is the clock that the
//!   tests move.
//! - `enhanced_network_tts_impl`: the traffic annotation text is not ported; only its id is kept.
//!   The server URL is a `GURL` from `url-parse-s1`, and the download is a trait object whose drop cancels it.
//!   The API key is a constructor argument, where C++ reads `google_apis::GetReadAloudAPIKey()`.
//!   The tests of this class use a rule-based `TextBreaks` in place of the ICU break iterators, for the
//!   ASCII text of the tests. The test key is `read-aloud-test-key`.
//! - `cryptauth_api_call_flow`: when the partial annotation is unset, the default tag is returned, where C++ DCHECKs.
//! - `japanese_dictionary`: the proto and mojom types are written by hand from their `.proto` and `.mojom` sources,
//!   which are not in any crate.
//! - `remote_device_life_cycle_impl`: `get_channel` and `get_messenger` return owned `Rc`s, since the channel
//!   sits in a `RefCell`. The life cycle is not a `RemoteDeviceLifeCycle` trait impl for the same reason.
//!   The delegate and the messenger observer are separate objects that hold a `Weak` to the life cycle.
//!
//! - `ash::CrosSettings` is passed to [`cros_settings_waiter::CrosSettingsWaiter::new`] as a trait.
//!   The `base::RunLoop` is a latch that stays open, so a change before `wait` is kept.
//! - [`browser_url_opener`] keeps the singleton as a `Weak` reference. `get` returns `None`
//!   where the C++ DCHECKs. The log messages on overwrite are not ported.
//! - [`system_engine`] takes the handle of the pending receiver and the platform object as
//!   generic parameters, since the mojo pipe types are not in one crate.
//! - [`tachyon_parsing_service`] binds its receiver to a target that holds a `Weak`
//!   reference to the service. The `Status` message of `stream_body.proto` has no generated
//!   code in any crate, so it is written by hand with the wire helpers.
//!   The generated mojom trait takes the stream as a `String`, which cannot hold the binary
//!   protobuf data of the stream, so the service is bound to [`tachyon_parsing_service::TachyonParsingServiceBytes`],
//!   whose `parse` takes `Vec<u8>`. Its tests send each part through the pipe.
//!   The `StreamBody` and `Status` messages of the tests are written by hand, as the `.proto`
//!   files have no generated code in any crate.
//! - [`arc_notification_surface`] uses associated types for `aura::Window` and
//!   `views::NativeViewHost`.
//! - [`device_classifier_util`] takes the system and browser values through a trait. The first
//!   call fixes the classifier, as the C++ static does.

pub mod arc_gfx_mojom_traits;
pub mod arc_notification_surface;
pub mod browser_url_opener;
pub mod cros_settings_waiter;
pub mod cryptauth_api_call_flow;
pub mod device_classifier_util;
pub mod enhanced_network_tts_impl;
pub mod esim_mojo_utils;
pub mod japanese_dictionary;
pub mod metric_report_queue;
pub mod one_shot_collector;
pub mod periodic_collector;
pub mod remote_device_life_cycle_impl;
pub mod system_engine;
pub mod tachyon_parsing_service;
pub mod usage_telemetry_periodic_collector_base;

#[cfg(test)]
mod metric_test_fakes;

#[cfg(test)]
mod cryptauth_api_call_flow_tests;
#[cfg(test)]
mod enhanced_network_tts_impl_tests;
#[cfg(test)]
mod japanese_dictionary_tests;
#[cfg(test)]
mod metric_report_queue_tests;
#[cfg(test)]
mod one_shot_collector_tests;
#[cfg(test)]
mod periodic_collector_tests;
#[cfg(test)]
mod usage_telemetry_periodic_collector_base_tests;

#[cfg(test)]
mod remote_device_life_cycle_impl_tests;

#[cfg(test)]
mod tachyon_parsing_service_tests;
