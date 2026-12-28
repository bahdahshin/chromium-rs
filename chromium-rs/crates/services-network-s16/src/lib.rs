// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the audio device and on-device model files of Chromium's services
//! slice 16.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/audio/device_notifier.{h,cc}`: [`device_notifier`].
//! - `services/audio/output_glitch_counter.{h,cc}`: [`output_glitch_counter`].
//! - `services/on_device_model/public/cpp/chrome_ml_types_mojom_traits.{h,cc}`:
//!   [`chrome_ml_types_mojom_traits`].
//! - `services/on_device_model/public/cpp/model_assets_mojom_traits.{h,cc}`:
//!   [`model_assets_mojom_traits`].
//!
//! ## Not ported
//!
//! - `services/network/udp_socket.{h,cc}` and
//!   `services/network/restricted_udp_socket.{h,cc}`: not ported in this
//!   crate yet.
//! - `base::SystemMonitor` (`base/system/system_monitor.cc`) is in no slice.
//!   [`system_monitor`] has only the part that `DeviceNotifier` uses. It is a
//!   stand-in, and its lines are not counted.
//! - Trace events (`TRACE_EVENT*`) and `DCHECK`s that are only compiled in
//!   debug builds. `DCHECK` is a `debug_assert!` where it guards an invariant.
//! - `base::SequencedTaskRunner::GetCurrentDefault()`. The task queue is passed
//!   to [`device_notifier::DeviceNotifier::new`].
//! - The C++ `base::SystemMonitor::Get()` singleton. The monitor is passed in.
//! - `LOG`, `DCHECK_IS_ON` and the `virtual` `ReportMissedCallback` used for
//!   testing. [`output_glitch_counter::OutputGlitchCounter`] is a concrete type.
//! - `media::AudioLatency::ToString`. It is in `media/base/audio_latency.cc`,
//!   which is in another slice. Its five strings are copied into
//!   [`output_glitch_counter`].
//!
//! ## Tests not ported
//!
//! - The C++ `services/audio/device_notifier_unittest.cc` test
//!   `DeviceNotifierTest.DeviceNotifierNotifies` is ported in
//!   [`device_notifier`].
//! - All `OutputGlitchCounterTest` and `OutputGlitchCounterNamesTest` cases of
//!   `services/audio/output_glitch_counter_unittest.cc` are ported in
//!   [`output_glitch_counter`].
//! - `services/network/udp_socket_unittest.cc` is not ported, because
//!   `udp_socket` is not ported.
//!
//! ## Differences from the C++
//!
//! - [`device_notifier::DeviceNotifier`] is always held in an `Rc`. Its mojo
//!   receivers and its monitor observer hold `Weak` references, so there is no
//!   `Rc` cycle.
//! - The mojom enum conversions are associated functions on unit structs.
//!   Matches on the closed Rust enums are exhaustive, so the C++
//!   `NOTREACHED()` is not needed.
//! - `model_assets_mojom_traits::read` returns `None` where C++ returns false.
//!   The file handles are converted by a caller-supplied `FileFromHandle`.

pub mod chrome_ml_types_mojom_traits;
pub mod device_notifier;
pub mod model_assets_mojom_traits;
pub mod output_glitch_counter;
pub mod system_monitor;
