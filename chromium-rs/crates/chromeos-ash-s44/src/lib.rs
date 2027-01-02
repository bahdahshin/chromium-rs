// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash` tree (slice 44).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chromeos/ash/components/enhanced_network_tts/enhanced_network_tts_utils.{h,cc}`
//!   in [`enhanced_network_tts_utils`], with the tests of its unit test file.
//!   `FindTextBreaks` takes the break provider as a `TextBreaks`, and its test
//!   uses a rule-based stand-in for ICU.
//! - `chromeos/ash/experiences/arc/session/arc_instance_mode.{h,cc}` in
//!   [`arc_instance_mode`].
//! - `chromeos/ash/experiences/arc/session/arc_stop_reason.{h,cc}` in [`arc_stop_reason`].
//! - `chromeos/ash/experiences/arc/metrics/stability_metrics_manager.{h,cc}` in
//!   [`stability_metrics_manager`].
//! - `chromeos/ash/experiences/arc/session/mojo_init_data.{h,cc}` in [`mojo_init_data`].
//! - `chromeos/ash/services/quick_pair/public/cpp/account_key_filter.{h,cc}` in
//!   [`account_key_filter`].
//! - `chromeos/ash/services/quick_pair/quick_pair_process_shutdown_controller.{h,cc}`
//!   in [`quick_pair_process_shutdown_controller`].
//! - The other files of this slice, each in a module named after its file.
//!
//! ## Not ported
//!
//! - The `CarrierPortalHandler` mojom interface of `ota_activator` is not in
//!   `chromium-mojom`, so its one method is a trait in [`ota_activator`].
//! - The `arc::mojom` notification data (`ArcNotificationData`) and the
//!   `cryptauthv2` protos (`ClientMetadata`, `ClientAppMetadata`,
//!   `ClientDirective`, `RequestContext`) have no Rust bindings in this
//!   workspace. Their types are the associated or generic parameters of the
//!   traits in [`arc_notification_item`], [`cryptauth_device_syncer`],
//!   [`cryptauth_feature_status_getter`] and [`cryptauth_v2_device_manager`].
//!
//! ## Tests not ported
//!
//! - `ArcInstanceModeTest.TestLogging`: only its last case, which streams
//!   `static_cast<ArcInstanceMode>(-1)`. A Rust enum cannot hold such a value.
//!
//! ## Differences from the C++
//!
//! - `FindTextBreaks` takes the word and sentence boundary provider as a
//!   `&dyn TextBreaks` argument, not an ICU break iterator.
//! - `FindTextBreaks` panics where the C++ `checked_cast<uint16_t>` fails a
//!   CHECK. `DCHECK`s become `debug_assert!`.
//! - `UnpackJsonResponse` returns `kReceivedUnexpectedData` where the C++
//!   `GetDict()` checks the type with a CHECK: when an entry of `list_data[1]`,
//!   a timing info entry, or `list_data[2]` is not a dictionary.
//! - `ClientConnectionParametersImpl::Factory::CreateInstance` returns a
//!   [`client_connection_parameters_impl::ClientConnectionParametersImpl`], not
//!   the base `ClientConnectionParameters`, whose methods are generic. The test
//!   factory is kept per thread in a `thread_local!`, since an `Rc` is not
//!   `Send` and cannot be a process-wide static.
//! - Logging (`DVLOG`) is not ported.
//! - Timing offsets are summed with wrapping arithmetic, and the result is
//!   converted to `u32` as the C++ implicit conversion does.
//! - `StabilityMetricsManager` maps an out-of-range native bridge type number
//!   to `NativeBridgeType::Unknown`; the C++ code keeps the number.
//! - `UMA_STABILITY_HISTOGRAM_ENUMERATION` records its sample with
//!   `chromeos_ash_s38::uma::uma_histogram_enumeration`, which has no stability
//!   flag, so the sample is not put in the stability log.
//! - `AccountKeyFilter::is_account_key_in_filter` takes the `Primitives` that
//!   compute SHA-256 as a parameter, since there is no global crypto object.
//!   On an empty account key the first byte is not replaced, and the key is
//!   tested as it is.
//! - `ArcInstanceMode` and `ArcStopReason` are Rust enums, so the C++
//!   out-of-range values are not representable.
//! - `ScreenshotArea` keeps its window as `Option<&W>`, with `W` the window type,
//!   since `aura::Window` is not in any crate.
//! - `OneShotEvent` posts to a `TaskQueue` instead of a `TaskRunner`.

pub mod account_key_filter;
pub mod arc_instance_mode;
pub mod arc_notification_item;
pub mod arc_stop_reason;
pub mod assistant_browser_delegate;
pub mod ble_weave_packet_generator;
pub mod bluetooth_device_status_notifier;
pub mod client_connection_parameters_impl;
pub mod cryptauth_device_syncer;
pub mod cryptauth_feature_status_getter;
pub mod cryptauth_gcm_manager;
pub mod cryptauth_v2_device_manager;
pub mod decoder_engine;
pub mod discovery_session_status_notifier;
pub mod enhanced_network_tts_utils;
pub mod gif_file_writer;
pub mod host_verifier;
pub mod mojo_init_data;
pub mod one_shot_event;
pub mod ota_activator;
pub mod quick_pair_process_shutdown_controller;
pub mod remote_device_provider;
pub mod screenshot_area;
pub mod stability_metrics_manager;
