// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/color/native_color_mixers.h` and `.cc`: the hooks that a platform adds
//! color mixers with.
//!
//! On Linux (without ChromeOS) none of the three adds a mixer, so the functions
//! do nothing. The ChromeOS, macOS and Windows versions are not in this file.

use ui_color_s1::color_provider_key::ColorProviderKey;

/// `AddNativeCoreColorMixer`: does nothing on Linux.
pub fn add_native_core_color_mixer<P: ?Sized>(_provider: &mut P, _key: &ColorProviderKey) {}

/// `AddNativeUiColorMixer`: does nothing on Linux.
pub fn add_native_ui_color_mixer<P: ?Sized>(_provider: &mut P, _key: &ColorProviderKey) {}

/// `AddNativePostprocessingMixer`: does nothing on Linux.
pub fn add_native_postprocessing_mixer<P: ?Sized>(_provider: &mut P, _key: &ColorProviderKey) {}
