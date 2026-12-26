// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium:
//!
//! - `components/signin/public/base/signin_switches.h` and `.cc`, in
//!   [`signin_switches`]: the switch names, the feature flags and their
//!   parameters, and the functions that read them.
//! - `components/feed/core/v2/enums.h` and `.cc`, in [`enums`].
//! - `components/feed/core/v2/public/refresh_task_scheduler.h`, in
//!   [`refresh_task_scheduler`]. It is a trait.
//! - `components/feed/feed_feature_list.h` and `.cc`, in [`feed_feature_list`].
//!
//! ## Build flags
//!
//! The C++ reads `BUILDFLAG` values at build time. This port fixes them to a
//! Linux or ChromeOS desktop build: `IS_LINUX` and `IS_CHROMEOS` are on,
//! `IS_WIN`, `IS_MAC`, `IS_ANDROID`, `IS_IOS` and `IS_FUCHSIA` are off,
//! `ENABLE_DICE_SUPPORT`, `ENABLE_BOUND_SESSION_CREDENTIALS` and
//! `ENABLE_EXTENSIONS_CORE` are on. The build flag files are not in the source
//! tree, so these values are an assumption about the desktop build.
//!
//! ## Not ported
//!
//! - The features, parameters and switch constants that are compiled only for
//!   Android or iOS, such as the `kChromeAndroidIdentitySurvey*` features, the
//!   `kCrossDeviceSignin` feature for Android and iOS, the
//!   `kEnableAccountPreviewPreferredAccountFRE` feature, and the
//!   `kHatsSurveyProbabilityName` string. They are not in this crate.
//! - The Windows version check in `IsSigninWindows10DepreciationState`, which is
//!   `base::win::GetVersion()`. It is compiled only for Windows. The Linux branch
//!   returns false, and that is what is ported.
//! - The default states of the features that differ on Windows or macOS. The
//!   Linux and ChromeOS defaults are used. For example,
//!   `kFirstRunDesktopChoiceScreenRefresh` and `kFirstRunDesktopRefresh` are off
//!   here, but on by default on Windows.
//! - The `#if` branches for Windows, macOS, Android, iOS and Fuchsia code in
//!   `feed_feature_list.cc`. That file has no such branches.
//!
//! ## Tests not ported
//!
//! The manifest lists no C++ unit tests for these files. The tests in this crate
//! were written from the C++ code and are not ported tests. The functions that
//! take a `PrefService` (`is_bound_session_credentials_enabled` and
//! `is_chrome_refresh_token_binding_enabled`) have no test here, since they need
//! a pref store.
//!
//! ## Differences from the C++
//!
//! - Feature state and feature parameters are read from a
//!   [`chromium_base::feature::FeatureList`] that the caller passes in, instead of
//!   the global `base::FeatureList`. Each function that reads a feature takes the
//!   list as its last argument.
//! - A feature is named by its C++ identifier without the leading `k`, as in
//!   `base::Feature`. A parameter given without a name is named the same way.
//!   Constants are in SCREAMING_SNAKE_CASE, without the `k`.
//! - `kMaxValue` is the associated constant `MAX_VALUE`.
//! - `operator<<` is `Display`. It prints the enumerator name, as a debug build
//!   does. A release build prints the number instead, and this port does not.
//! - `ToString(UserSettingsOnStart)` is `user_settings_on_start_to_string`. It
//!   has no "Unknown" result, since a Rust enum cannot hold another value.
//! - `RefreshTaskScheduler` methods take `&mut self`.
//! - The default constructors and destructors of the C++ classes are the Rust
//!   defaults.

pub mod enums;
pub mod feed_feature_list;
pub mod refresh_task_scheduler;
pub mod signin_switches;
