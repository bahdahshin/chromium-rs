// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the feature flags, utilities and TFLite resolver of
//! `components/optimization_guide/core`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//! - `components/optimization_guide/core/optimization_guide_features.h`
//! - `components/optimization_guide/core/optimization_guide_features.cc`, in
//!   [`optimization_guide_features`]
//! - `components/optimization_guide/core/optimization_guide_util.h`
//! - `components/optimization_guide/core/optimization_guide_util.cc`, in
//!   [`optimization_guide_util`]
//! - `components/optimization_guide/core/tflite_op_resolver.h`
//! - `components/optimization_guide/core/tflite_op_resolver.cc`, in
//!   [`tflite_op_resolver`]
//!
//! ## Not ported
//! - `components/version_info/android/channel_getter.h`: only for Android. The
//!   Android branch of `GetOptimizationGuideServiceAPIKey()` is left out.
//! - `optimization_guide_permissions_util.h` and `.cc`: the function
//!   `IsUserPermittedToFetchFromRemoteOptimizationGuide()` is taken as the trait
//!   [`optimization_guide_util::RemoteFetchPermissions`].
//! - `google_apis/common/api_key_request_util.h`: `AddAPIKeyToRequest()` is taken
//!   as the trait [`optimization_guide_util::AddApiKeyToRequest`].
//! - The TFLite kernels (`tflite::ops::builtin::Register_*`) and the XNNPACK
//!   delegate creator: see [`tflite_op_resolver`].
//! - The Windows, Apple, Android and Fuchsia branches of the platform and
//!   feature functions.
//!
//! ## Tests not ported
//! - `ModelQualityLoggingDefault` and `ComposeModelQualityLoggingDisabled` in
//!   `optimization_guide_features_unittest.cc`. They expect the Model Quality
//!   Logging registry to hold the Compose and WallpaperSearch features, which
//!   `RegisterGenAiFeatures()` adds. That function is in
//!   `components/optimization_guide/core/feature_registry/feature_registration.cc`.
//!   INDEX.tsv lists that file as planned for `components-optimization-guide-s5`,
//!   and this crate does not depend on that slice.
//! - `ModelQualityLoggingDisabled` is ported with no metadata (`None`) in place
//!   of the registry's Compose entry, because this crate does not fill the
//!   registry. The C++ returns false before it reads the metadata, so the
//!   expected value is the same. The test does not show the registry path.
//!
//! ## Differences from the C++
//! - `base::FeatureList` is process-wide in C++. Here it is passed to every
//!   function that reads a feature.
//! - `MaxResultsForSRPFetch()` keeps its value in a per-thread cache, as C++
//!   keeps it in a static.
//! - The platform functions take `is_chromeos`, and give the ChromeOS or the
//!   Linux value. The feature defaults are the Linux ones. The release value of
//!   the model execution watchdog is used.
//! - `base::SysInfo::NumberOfProcessors()` is
//!   `std::thread::available_parallelism`.
//! - `base::RandTimeDelta` and `base::RandGenerator` take the random source as a
//!   parameter, and use rejection sampling of 64-bit numbers.
//! - Feature names are the C++ names without the leading `k`.
//! - `IsModelQualityLoggingEnabledForFeature()` takes `Option` for the
//!   metadata, and gives false for `None`.
//! - `OPTIMIZATION_GUIDE_LOG` is the macro [`optimization_guide_log`]. It takes
//!   the time as an argument, and reports the source location of the Rust file.
//! - `CHECK` is an `assert!`, documented with `# Panics`.
//! - `TFLiteOpResolver` records the `AddBuiltin` calls. It does not register
//!   kernels.

pub mod optimization_guide_features;
pub mod optimization_guide_util;
pub mod tflite_op_resolver;
