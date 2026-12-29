// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/signin` (slice s8).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/signin/public/base/signin_prefs.{h,cc}`: [`signin_prefs`].
//!   The Android-only consent pair is not ported (see below).
//! - `components/signin/core/browser/account_metrics_id_allocator.{h,cc}`:
//!   [`account_metrics_id_allocator`].
//! - `components/signin/public/browser/signin_error_controller.{h,cc}`:
//!   [`signin_error_controller`].
//! - `components/signin/core/browser/account_preview_metrics_recorder.{h,cc}`:
//!   [`account_preview_metrics_recorder`].
//!
//! ## Not ported
//!
//! - `SigninPrefs::SetDeviceSignalsPermanentConsentReceived` and
//!   `SigninPrefs::GetDeviceSignalsPermanentConsentReceived`. They are compiled
//!   only for Android.
//!
//! ## Tests not ported
//!
//! - `DeviceSignalsPermanentConsentReceived` in `signin_prefs_unittest.cc`. It
//!   is compiled only for Android, so it does not build on Linux.
//!
//! The other tests of the four covered C++ test files are ported: all 7 of
//! `account_metrics_id_allocator_unittest.cc`, all 7 of
//! `signin_error_controller_unittest.cc`, all 20 of
//! `account_preview_metrics_recorder_unittest.cc`, and 48 of the 49 tests of
//! `signin_prefs_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded through `chromium_base::metrics::Histograms`, a
//!   stand-in for the UMA macros.
//! - `signin_prefs` reads the prefs through `components_signin_s7`, whose
//!   `SigninPrefsAccessor` and `SigninPrefsRegistry` take a `PassKey`. That
//!   crate has no other public constructor for `PassKey`, so `SigninPrefs` uses
//!   `SigninPrefsRegistry::create_pass_key_for_testing()`.
//! - Times are built on `SystemTime` (`signin_prefs::base_time_now`), because
//!   `chromium_base` has no `Time::Now()`. The recorder takes its clock as a
//!   [`chromium_base::time::Clock`] instead.
//! - `signin_error_controller` does not observe `IdentityManager` itself. The
//!   caller forwards the three `IdentityManager::Observer` notifications to
//!   `SigninErrorController`, which reads the state through the
//!   `ErrorStateSource` trait. `IdentityManager` implements that trait.
//! - `AccountPreviewMetricsRecorder` reads the identity manager through the
//!   `RecorderIdentityManager` trait, which `IdentityManager` implements. Its
//!   feature list, histograms and clock are constructor arguments, because the
//!   C++ reads `base::FeatureList`, the UMA globals and `base::Time::Now()`
//!   globally. The C++ `ProfileMetricsService` and `PrefService` are borrowed
//!   for the lifetime of the recorder.
//! - The recorder assumes the Linux build: `ENABLE_DICE_SUPPORT` is on, so the
//!   `EXTENSIONS` histogram is recorded.
//! - The recorder's `CHECK`s are `panic!`s, and the function that has one says
//!   so in a `# Panics` note.
//! - Observers are `Rc<dyn Trait>` in an `ObserverList`, and `ObserverList`
//!   holds weak references, as the C++ `base::ObserverList` does.
//! - `SigninErrorController::shutdown` only records that the controller stopped
//!   observing. Dropping the controller does not need it.
//! - A check that fails in C++ (`CHECK`, `DCHECK`) panics in Rust. The tests
//!   that expect such a death use `catch_unwind`.
//! - `base::HistogramTester::GetTotalCountsForPrefix` lists every histogram with
//!   a prefix. [`chromium_base::metrics::Histograms`] cannot list its names, so
//!   the recorder's tests check the names that the recorder can record under
//!   the prefix, and read the sample count of each one. Names outside that set
//!   are not looked at.
//! - The `HasOtherDevices` histogram (crbug.com/510760810) is not recorded,
//!   as in the C++, because the network response parsing it needs is not
//!   in the C++ yet either.

pub mod account_metrics_id_allocator;
pub mod account_preview_metrics_recorder;
pub mod signin_error_controller;
pub mod signin_prefs;

#[cfg(test)]
mod test_support;
