// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `media/capture/content`, of
//! `media/capture/video/blob_utils`, and of the ChromeOS camera observers in
//! `media/capture/video/chromeos`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `LOG`, `VLOG` and `DLOG` output, in every file. The `VLOG(3)` line of
//!   `VideoCaptureOracle` is the only caller of `fraction_from_expected_frame_rate`,
//!   which is ported but never called.
//! - `VideoCaptureOracle::Log`. The header declares it, but no file defines it.
//! - The tracing of `SmoothEventSampler`, `AnimatedContentSampler` and
//!   `VideoCaptureOracle` (`TRACE_EVENT` and trace counters).
//! - The libyuv and Skia implementations. `blob_utils` calls them through the
//!   `Libyuv` and `SkiaCodecs` traits, and the caller supplies them.
//! - The service name constant of `chromeos::mojo_services::kCrosCameraService`.
//!   It is in `third_party/cros_system_api`, which is not in the source tree, so
//!   the caller passes it to each observer's `new`.
//!
//! ## Tests not ported
//!
//! None. The four unit-test files of the crate (`animated_content_sampler`,
//! `capture_resolution_chooser`, `smooth_event_sampler` and
//! `video_capture_oracle`) have 41 tests in C++, and the crate has the same 41
//! in `*_tests.rs`, with the same inputs and expected values. The C++ tests
//! parameterized by `TEST_P` are looped over their scenarios inside one Rust
//! `#[test]`, with a fresh fixture for each scenario. The smooth sampler replay
//! tables are generated from the C++ source. There are no C++ unit tests for
//! `blob_utils` or the ChromeOS observers.
//!
//! ## Differences from the C++
//!
//! - `VideoCaptureOracle::CompleteCapture` returns its out-parameter as
//!   `Option<TimeTicks>`, which is `None` where the C++ sets the bool to false.
//! - The C++ `kNumEvents` enumerator is the const `NUM_EVENTS` here, because
//!   `Event` is an enum of the three events only.
//! - `base::RepeatingCallback` is `Box<dyn Fn>`, and `base::OnceCallback` is
//!   `Box<dyn FnOnce>`.
//! - Ring buffer indices use `rem_euclid`. `ClampedNumeric` arithmetic is
//!   saturating arithmetic. `base::Hertz(float)` is `f32`, and the pixel
//!   comparison of `AnimatedContentSampler` is `f32` as well.
//! - `time_ext` is not in the C++. It adds `is_zero`, `is_negative`, `int_div`
//!   and `div_int` to `TimeDelta`, because `chromium-base` has none of them.
//! - `blob_utils` takes its libyuv parameters as `ConvertParams`, and its
//!   fourcc values as the `SourceFormat` enum. The rotated JPEG path ignores the
//!   result of the conversion, as the C++ does. A failed PNG encode returns
//!   `None`, where the C++ CHECK-fails.
//! - The random damage rect test evaluates its width and height arguments from
//!   left to right. The C++ order is unspecified.
//! - `gfx::Size::GetArea()` is checked in the C++ (`ValueOrDie`). Where the
//!   chooser and the oracle call it, the port uses `i32::MAX` on overflow.
//! - The service name that each ChromeOS observer takes in `new` registers the
//!   observer with the service manager. The service request itself is
//!   `ServiceManagerProxy::request_cros_camera_service`, which names the service
//!   on its own. The C++ uses one constant for both.
//!
pub mod animated_content_sampler;
pub mod blob_utils;
pub mod camera_auto_framing_state_observer;
pub mod camera_effects_observer;
pub mod camera_sw_privacy_switch_state_observer;
pub mod capture_resolution_chooser;
pub mod smooth_event_sampler;
pub mod time_ext;
pub mod video_capture_oracle;

#[cfg(test)]
mod capture_resolution_chooser_tests;
#[cfg(test)]
mod smooth_event_sampler_tests;
