// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's `services/webnn`, and of the shared files
//! that it uses from `services/on_device_model`, `services/device`,
//! `services/audio` and `chrome/installer`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/webnn/error.h`: [`error`]
//! - `services/webnn/public/cpp/webnn_device_util.{h,cc}`:
//!   [`webnn_device_util`]
//! - `services/webnn/public/cpp/ep_device_info.{h,cc}`: [`ep_device_info`]
//! - `services/webnn/public/cpp/package_version.h`: [`package_version`]
//! - `services/webnn/public/cpp/execution_providers_info.h`:
//!   [`execution_providers_info`]
//! - `services/webnn/public/cpp/webnn_trace.{h,cc}`: [`webnn_trace`]
//! - `services/webnn/public/cpp/webnn_types.h`: [`webnn_types`]
//! - `services/webnn/webnn_switches.{h,cc}`: [`webnn_switches`]
//! - `services/audio/reference_output.h` and
//!   `services/audio/reference_signal_provider.h`: [`audio_reference`]
//! - `services/on_device_model/public/cpp/capabilities.h`:
//!   [`on_device_model_capabilities`]
//! - `services/on_device_model/public/cpp/features.{h,cc}`:
//!   [`on_device_model_features`]
//! - `services/device/public/cpp/device_features.{h,cc}`: [`device_features`]
//! - `services/device/public/cpp/usb/usb_utils.{h,cc}`: [`usb_utils`]
//! - `chrome/installer/util/util_constants.h`: [`util_constants`]
//! - `chrome/installer/setup/brand_behaviors.h`: [`brand_behaviors`], as a
//!   trait
//! - `chrome/installer/setup/setup_constants.{h,cc}`: [`setup_constants`]
//! - `chrome/installer/util/google_update_constants.{h,cc}`:
//!   [`google_update_constants`]
//! - `chrome/installer/util/google_update_settings.h` and
//!   `google_update_settings_posix.cc`: [`google_update_settings`] (the Linux
//!   functions only)
//! - `chrome/installer/util/initial_preferences_constants.h`:
//!   [`initial_preferences_constants`]
//!
//! ## Not ported
//!
//! - `services/webnn/public/cpp/webnn_trace.{h,cc}`: the trace events. The
//!   state of `ScopedTrace` is ported, but its begin and end events are not
//!   emitted, and `track()` does not return a `perfetto::Track`.
//! - `services/webnn/webnn_switches.cc`: the Windows, macOS and TFLite/LiteRT
//!   switch lists. The TFLite flag is assumed off, see below.
//! - `services/device/public/cpp/device_features.cc`: the Windows check, and
//!   `ShouldPreferLocationPortal`, which queries the Linux app sandbox. The
//!   caller passes its result to [`device_features::get_location_provider_manager_mode`].
//! - `chrome/installer/util/google_update_settings.h`: the functions defined in
//!   `google_update_settings_win.cc` (the Windows registry) are not ported,
//!   because that file is compiled only for Windows. Of the functions in
//!   `google_update_settings_posix.cc`, all but `CollectStatsConsentTaskRunner`
//!   are ported in [`google_update_settings`]; the others take the
//!   `ClientIdBackupFileManager` methods they call as a trait. The
//!   `CollectStatsConsentTaskRunner` returns a lazy thread-pool sequenced task
//!   runner, which chromium-base does not have. The other declarations of the
//!   header (`IsSystemInstall`, `GetHashedCohortId`, `SetEulaConsent`,
//!   `RemoveLastRunTime`, the browser, language, brand and referral getters,
//!   `UpdateInstallStatus`, `SetProgress`, the update-policy functions,
//!   `GetUninstallCommandLine`, `GetGoogleUpdateVersion`, the update details)
//!   are defined in the Windows file only and are not ported.
//! - `chrome/installer/util/google_update_settings.h`: the static members of
//!   `GoogleUpdateSettings` (`kPoliciesKey` and the other `k...` values). Their
//!   definitions are in `google_update_settings_win.cc`, which is compiled only
//!   for Windows, so they are not ported. The types `UpdatePolicy` and
//!   `ProductData` are ported in [`google_update_settings`].
//! - `chrome/installer/util/google_update_constants.h`: `kRegProfilesActive` and
//!   `kRegProfilesSignedIn` are declared, but no definition is in the source
//!   tree. The other constants are ported.
//!
//! ## Tests not ported
//!
//! - `services/webnn/public/cpp/webnn_trace_unittest.cc`, 6 tests:
//!   `SingleScopeWithoutStep`, `SingleScopeWithStep`, `MultipleAddSteps`,
//!   `MultipleNestedTraces`, `PassScopedTraceToFunc` and `WorksWithBindOnce`.
//!   Each one starts the trace log, runs the scopes and counts the begin and
//!   end events that `TraceLog` records. This port emits no trace events, and
//!   chromium-base has no trace-event machinery to record them, so the tests
//!   have nothing to compare. The move rules of `ScopedTrace` are tested in
//!   `webnn_trace`, without the event counts.
//! - `chrome/installer/util/google_update_settings_unittest.cc`, 26 tests: the
//!   file includes `<windows.h>` and tests the Windows registry through
//!   `GoogleUpdateSettings` (`google_update_settings_win.cc`). It is compiled
//!   only for Windows, so none of its tests runs on Linux. The posix functions
//!   have no C++ tests.
//!
//! ## Differences from the C++
//!
//! - Feature state is passed in as a `chromium_base::feature::FeatureList`.
//!   There is no global feature list.
//! - `execution_providers_info`: the `base::MakeFixedFlatMap` is a slice that is
//!   searched linearly.
//! - `webnn_switches`: the platform choices assume a Linux build in which
//!   `WEBNN_USE_TFLITE` and `WEBNN_USE_LITERT` are off. The build flags are not
//!   checked, because `services/webnn/buildflags.h` is not in the tree.
//! - `device_features`: `IsOsLevelGeolocationPermissionSupportEnabled` assumes
//!   that `OS_LEVEL_GEOLOCATION_PERMISSION_SUPPORTED` is off on Linux. That is
//!   not checked against the build.
//! - `audio_reference` contains interfaces only, as traits.
//! - `on_device_model_capabilities`: `base::EnumSet` is a `BTreeSet`.
//! - `setup_constants` and `util_constants`: the branding-only constants
//!   (`GOOGLE_CHROME_BRANDING`) are included in every build. The C++ constant
//!   names are kept in SCREAMING_SNAKE_CASE, without the `k` prefix.
//! - `webnn_switches`: the Windows and macOS switch names are declared on every
//!   platform, although the C++ header declares them only on those systems.
//! - `brand_behaviors`: the three functions are a trait, and `std::wstring` is
//!   a `String`.
//! - `usb_utils`: the two `ConvertEndpointNumberToAddress` overloads are
//!   [`usb_utils::convert_endpoint_number_to_address`] and
//!   [`usb_utils::convert_endpoint_info_to_address`].

pub mod audio_reference;
pub mod brand_behaviors;
pub mod device_features;
pub mod ep_device_info;
pub mod error;
pub mod execution_providers_info;
pub mod google_update_constants;
pub mod google_update_settings;
pub mod initial_preferences_constants;
pub mod on_device_model_capabilities;
pub mod on_device_model_features;
pub mod package_version;
pub mod setup_constants;
pub mod usb_utils;
pub mod util_constants;
pub mod webnn_device_util;
pub mod webnn_switches;
pub mod webnn_trace;
pub mod webnn_types;
