// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/public/platform_gl_egl_utility.h` and `.cc`: the platform hooks
//! for creating an EGL display and its configs.
//!
//! The EGL types are the C types of `third_party/angle/include/EGL/egl.h`,
//! which is not in the source tree: `EGLenum` is `unsigned int`, `EGLint` is
//! `int32_t` and `EGLAttrib` is `intptr_t`. The C++ `base::
//! ScopedEnvironmentVariableOverride` is an associated type, because no crate
//! has it.

/// `EGLenum` (C `unsigned int`).
pub type EGLenum = u32;

/// `EGLint` (C `int32_t`).
pub type EGLint = i32;

/// `EGLAttrib` (C `intptr_t`).
pub type EGLAttrib = isize;

/// `PlatformGLEGLUtility`. The methods without a body are pure virtual in C++.
pub trait PlatformGLEGLUtility {
    /// `base::ScopedEnvironmentVariableOverride`: the override, which is
    /// undone when it is dropped.
    type EnvOverride;

    /// Adds the display attributes that `platform_type` needs.
    fn get_additional_egl_attributes(
        &mut self,
        platform_type: EGLenum,
        display_attributes: &mut Vec<EGLAttrib>,
    );

    /// Chooses the alpha and buffer sizes.
    fn choose_egl_alpha_and_buffer_size(
        &mut self,
        alpha_size: &mut EGLint,
        buffer_size: &mut EGLint,
    );

    /// X11 specific: whether the platform supports visuals. The default is
    /// false.
    fn has_visual_manager(&mut self) -> bool {
        false
    }

    /// X11 specific: the display variable unset for a Vulkan surface. The
    /// default has none.
    fn maybe_get_scoped_display_unset_for_vulkan(&mut self) -> Option<Self::EnvOverride> {
        None
    }
}
