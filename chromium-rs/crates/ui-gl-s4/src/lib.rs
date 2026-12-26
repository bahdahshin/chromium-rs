// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ui/gl`.
//!
//! ## Files ported
//!
//! - `ui/gl/gl_features.h` and `gl_features.cc`, in [`gl_features`].
//!
//! ## Not ported
//!
//! - `ui/gl/gl_export.h`: the `GL_EXPORT` macro only sets symbol visibility,
//!   and has no meaning in Rust.
//! - `BUILDFLAG(IS_ANDROID)`, `BUILDFLAG(IS_APPLE)` and `BUILDFLAG(IS_WIN)`
//!   branches of the functions that exist on every platform. See the
//!   differences below.
//! - The Android block lists of `UsePassthroughCommandDecoder` and the Android
//!   frame deadline check of `IsAndroidFrameDeadlineEnabled`.
//!
//! ## Tests not ported
//!
//! - None: `ui/gl` has no unit test for `gl_features`. The tests here are new,
//!   and check the names and defaults of every feature, and the switch logic.
//!
//! ## Differences from the C++
//!
//! - The feature state and the command line are passed to the functions. The
//!   C++ `base::FeatureList` is global.
//! - Features and their parameters are defined on every platform. Their platform
//!   condition is in their documentation. The functions that exist only on
//!   another platform are not ported: `UseCompositorClockVSyncInterval`
//!   (Windows), `IsWARPAllowed` for Windows, `IsDeviceBlocked` and
//!   `PreferRGB565ResourcesForDisplay` (Android).
//! - `ENABLE_VALIDATING_COMMAND_DECODER` and `ENABLE_SWIFTSHADER` are Cargo
//!   features, on by default. The build files that set them are not here.
//! - `IsANGLEValidationEnabled` depends on `DCHECK_IS_ON()`, which is taken to
//!   be `debug_assertions`.
//! - The Apple branch of `GetANGLEFeaturesFromCommandLineAndFinch`, which adds
//!   `purgeableBufferPool`, is not ported.

pub mod gl_features;
