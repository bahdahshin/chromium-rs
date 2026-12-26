// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `gpu/config` (slice 1).
//!
//! ## Ported
//!
//! - `gpu/config/gpu_feature_type.h`: `gpu_feature_type`.
//! - `gpu/config/gpu_switches.h` and `gpu_switches.cc`: `gpu_switches`.
//! - `gpu/config/gpu_feature_info.h` and `gpu_feature_info.cc`: `gpu_feature_info`.
//! - `gpu/config/gpu_preferences.h` and `gpu_preferences.cc`: `gpu_preferences`,
//!   except `GpuPreferences::ToSwitchValue` and `FromSwitchValue`.
//! - `gpu/config/gpu_finch_features.h` and `gpu_finch_features.cc`: `gpu_finch_features`,
//!   only the features and functions listed in its module documentation.
//!
//! ## Not ported
//!
//! - `gpu/config/gpu_driver_bug_workaround_type.h` and
//!   `gpu/config/gpu_driver_bug_workarounds.h` and `.cc`: the list of
//!   workarounds is in the generated header `gpu_driver_bug_workaround_autogen.h`,
//!   which no crate has. The enum, the struct fields and all functions depend on it.
//! - `gpu/config/gpu_finch_features.h` and `.cc`: the rest of the features and
//!   their parameters, the Dawn and Graphite parameter struct, the Android,
//!   Windows and Graphite functions, and the functions that need the
//!   `GpuFeatureInfo` checks. These are missing.
//! - `GpuPreferences::ToSwitchValue` and `FromSwitchValue`: they need the mojo
//!   serializer of `gpu.mojom.GpuPreferences`.
//! - `ui/ozone/public/*.h` and `.cc` (drm_modifiers_filter, native_pixmap_gl_binding,
//!   gl_ozone, ozone_platform, surface_factory_ozone): these need the Ozone
//!   platform classes, which no crate has.
//!
//! ## Tests not ported
//!
//! - `gpu/config/gpu_preferences_unittest.cc`, `GpuPreferencesTest.EncodeDecode`:
//!   it tests the mojo round trip through `ToSwitchValue` and
//!   `FromSwitchValue`, which are not ported.
//! - `gpu/config/gpu_preferences_unittest.cc`,
//!   `GpuPreferencesTest.DISABLED_DecodePreferences`: a disabled test that
//!   decodes the `--gpu-preferences` switch with `FromSwitchValue`, which is
//!   not ported.
//!
//! ## Differences from the C++
//!
//! - Functions that read global state take the state as an argument. This
//!   applies to `base::FeatureList` and `base::CommandLine::ForCurrentProcess()`.
//! - `GpuPreferences` has no `message_pump_type` field (the `IS_OZONE` field),
//!   because no crate has `base::MessagePumpType`.
//! - `GpuFeatureInfo` keeps the two `IS_OZONE` fields, which are plain booleans.
//! - `GetDefaultGpuDiskCacheSize` is the Linux and ChromeOS version. The Android
//!   branch is not ported.
//! - The size of a cache given in KB wraps on overflow, as the C++ `size_t`
//!   does. See the notes on `get_default_gpu_disk_cache_size`.
//! - `GpuPreferences::gpu_program_cache_size` is a `usize`, where the C++ field
//!   is a `uint32_t`. The C++ assignment of a larger size truncates; this field
//!   does not.

pub mod gpu_feature_info;
pub mod gpu_feature_type;
pub mod gpu_finch_features;
pub mod gpu_preferences;
pub mod gpu_switches;
