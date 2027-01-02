// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser/ash` (app list ARC
//! metrics, app list search common strings, attestation certificates, input
//! method editor connector, and the overlay action positions).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chrome/browser/ash/app_list/arc/arc_app_metrics_data.{h,cc}` as
//!   [`arc_app_metrics_data`]
//! - `chrome/browser/ash/app_list/arc/arc_app_metrics_util.{h,cc}` as
//!   [`arc_app_metrics_util`]
//! - `chrome/browser/ash/app_list/arc/arc_app_sync_metrics_helper.{h,cc}` as
//!   [`arc_app_sync_metrics_helper`]
//! - `chrome/browser/ash/app_list/search/common/string_util.{h,cc}` as
//!   [`string_util`]
//! - `chrome/browser/ash/arc/input_overlay/actions/position.{h,cc}` as
//!   [`position`]
//! - `chrome/browser/ash/attestation/certificate_util.{h,cc}` as
//!   [`certificate_util`]
//! - `chrome/browser/ash/child_accounts/usage_time_limit_processor.{h,cc}` as
//!   [`usage_time_limit_processor`]
//! - `chrome/browser/ash/input_method/editor_client_connector.{h,cc}` as
//!   [`editor_client_connector`]
//!
//! ## Differences from the C++
//!
//! - The UMA histograms are recorded as samples in [`chromium_base::metrics`].
//!   The bucket layout (the exclusive maximum and the number of buckets) is not
//!   recorded, only the values. Times are recorded in milliseconds
//!   (`UmaHistogramLongTimes`) or in whole seconds (`latency.InSeconds()`).
//! - The histograms and the clock are passed in by `with_dependencies`. `new`
//!   uses the histograms of the current thread and the operating system's clock.
//! - The PEM reader and the X.509 parser of `certificate_util.cc` are the
//!   [`certificate_util::CertificateParser`] trait, which the caller supplies.
//!   The status logic is all here. The tests use a fake parser whose
//!   certificates carry only their expiry, not a signature, because no crate
//!   here signs certificates.
//! - The orca mojom connector is the
//!   [`editor_client_connector::EditorClientConnectorRemote`] trait. Its
//!   receiver is an opaque `Box<dyn Any + Send>` until the orca mojom is ported.
//! - `PositionProto` (from `db/proto/app_data.proto`) is written out in
//!   [`app_data_proto`], because `chromium-proto` does not have it yet.
//! - Logging (`LOG(ERROR)`, `LOG(WARNING)`) is left out in [`position`].
//! - A list item that is not a number makes the parse of the position fail in
//!   [`position`].
//! - The position with a dependent type that was not parsed returns the default
//!   position from `calculate_position`.
//! - In [`usage_time_limit_processor`], a policy entry that is malformed (a
//!   missing or invalid hour, minute, quota or timestamp, or an entry that is
//!   not a dictionary) is skipped. The C++ code checks or reads these values
//!   where the Rust code skips them.
//! - The time zone is the [`usage_time_limit_processor::IcuTimeZone`] trait,
//!   which the caller supplies. [`usage_time_limit_processor::get_state`] takes
//!   the usage timestamp, as the C++ `GetState` does, but does not use it: the
//!   current time is passed to the processor in its place, as in the C++ call.
//! - `now()` in [`usage_time_limit_processor`] reads the operating system's clock.

pub mod app_data_proto;
pub mod arc_app_metrics_data;
pub mod arc_app_metrics_util;
pub mod arc_app_sync_metrics_helper;
pub mod certificate_util;
pub mod editor_client_connector;
pub mod metrics_env;
pub mod position;
pub mod string_util;
#[cfg(test)]
mod time_limit_test_utils;
pub mod usage_time_limit_processor;
#[cfg(test)]
mod usage_time_limit_processor_tests;
