// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/gpu/wayland_gl_egl_utility.h` and `.cc`: the
//! Wayland GL and EGL hooks.
//!
//! The ANGLE enum values are in `third_party/angle`, which is not in the source
//! tree. The caller gives them in [`AngleEglValues`], so no value is typed in
//! here. `WAYLAND_GBM` is a build flag, so it is a constructor argument.

use crate::platform_gl_egl_utility::{EGLAttrib, EGLenum, EGLint, PlatformGLEGLUtility};

/// The ANGLE and EGL values that this utility puts in the display attributes.
/// The caller takes them from the ANGLE headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngleEglValues {
    /// `EGL_PLATFORM_ANGLE_DEVICE_TYPE_SWIFTSHADER_ANGLE`.
    pub platform_angle_device_type_swiftshader: EGLAttrib,
    /// `EGL_PLATFORM_ANGLE_NATIVE_PLATFORM_TYPE_ANGLE`.
    pub platform_angle_native_platform_type: EGLAttrib,
    /// `EGL_PLATFORM_VULKAN_DISPLAY_MODE_HEADLESS_ANGLE`.
    pub platform_vulkan_display_mode_headless: EGLAttrib,
    /// `EGL_PLATFORM_GBM_KHR`.
    pub platform_gbm_khr: EGLAttrib,
    /// `EGL_PLATFORM_ANGLE_TYPE_OPENGL_ANGLE`.
    pub platform_angle_type_opengl: EGLAttrib,
    /// `EGL_PLATFORM_ANGLE_TYPE_OPENGLES_ANGLE`.
    pub platform_angle_type_opengles: EGLAttrib,
    /// `EGL_PLATFORM_ANGLE_DEVICE_TYPE_ANGLE`.
    pub platform_angle_device_type: EGLAttrib,
    /// `EGL_PLATFORM_ANGLE_DEVICE_TYPE_EGL_ANGLE`.
    pub platform_angle_device_type_egl: EGLAttrib,
}

/// `WaylandGLEGLUtility`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaylandGLEGLUtility {
    values: AngleEglValues,
    wayland_gbm: bool,
}

impl WaylandGLEGLUtility {
    /// `WaylandGLEGLUtility()`. `wayland_gbm` is true where the C++ is built
    /// with `WAYLAND_GBM` defined.
    pub fn new(values: AngleEglValues, wayland_gbm: bool) -> Self {
        WaylandGLEGLUtility {
            values,
            wayland_gbm,
        }
    }
}

impl PlatformGLEGLUtility for WaylandGLEGLUtility {
    type EnvOverride = std::convert::Infallible;

    fn get_additional_egl_attributes(
        &mut self,
        _platform_type: EGLenum,
        display_attributes: &mut Vec<EGLAttrib>,
    ) {
        let v = self.values;
        if display_attributes.contains(&v.platform_angle_device_type_swiftshader) {
            display_attributes.push(v.platform_angle_native_platform_type);
            display_attributes.push(v.platform_vulkan_display_mode_headless);
            return;
        }
        if self.wayland_gbm {
            display_attributes.push(v.platform_angle_native_platform_type);
            display_attributes.push(v.platform_gbm_khr);
        }
        // The C++ checks the OpenGL types whether or not WAYLAND_GBM is defined.
        if display_attributes.contains(&v.platform_angle_type_opengl)
            || display_attributes.contains(&v.platform_angle_type_opengles)
        {
            display_attributes.push(v.platform_angle_device_type);
            display_attributes.push(v.platform_angle_device_type_egl);
        }
    }

    fn choose_egl_alpha_and_buffer_size(
        &mut self,
        _alpha_size: &mut EGLint,
        _buffer_size: &mut EGLint,
    ) {
    }

    fn has_visual_manager(&mut self) -> bool {
        false
    }

    fn maybe_get_scoped_display_unset_for_vulkan(&mut self) -> Option<Self::EnvOverride> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test values only. They are not the ANGLE values.
    const VALUES: AngleEglValues = AngleEglValues {
        platform_angle_device_type_swiftshader: 9001,
        platform_angle_native_platform_type: 9002,
        platform_vulkan_display_mode_headless: 9003,
        platform_gbm_khr: 9004,
        platform_angle_type_opengl: 9005,
        platform_angle_type_opengles: 9006,
        platform_angle_device_type: 9007,
        platform_angle_device_type_egl: 9008,
    };

    #[test]
    fn swiftshader_adds_headless_attributes_and_stops() {
        let mut util = WaylandGLEGLUtility::new(VALUES, true);
        let mut attrs = vec![VALUES.platform_angle_device_type_swiftshader];
        util.get_additional_egl_attributes(0, &mut attrs);
        assert_eq!(
            attrs,
            vec![
                9001,
                VALUES.platform_angle_native_platform_type,
                VALUES.platform_vulkan_display_mode_headless
            ]
        );
    }

    #[test]
    fn gbm_with_opengl_adds_device_type() {
        let mut util = WaylandGLEGLUtility::new(VALUES, true);
        let mut attrs = vec![VALUES.platform_angle_type_opengl];
        util.get_additional_egl_attributes(0, &mut attrs);
        assert_eq!(
            attrs,
            vec![
                9005,
                VALUES.platform_angle_native_platform_type,
                VALUES.platform_gbm_khr,
                VALUES.platform_angle_device_type,
                VALUES.platform_angle_device_type_egl
            ]
        );
    }

    #[test]
    fn gbm_without_opengl_adds_only_the_platform() {
        let mut util = WaylandGLEGLUtility::new(VALUES, true);
        let mut attrs = Vec::new();
        util.get_additional_egl_attributes(0, &mut attrs);
        assert_eq!(attrs, vec![9002, 9004]);
    }

    #[test]
    fn without_gbm_only_the_opengl_device_type_is_added() {
        let mut util = WaylandGLEGLUtility::new(VALUES, false);
        let mut attrs = vec![VALUES.platform_angle_type_opengles];
        util.get_additional_egl_attributes(0, &mut attrs);
        assert_eq!(
            attrs,
            vec![
                9006,
                VALUES.platform_angle_device_type,
                VALUES.platform_angle_device_type_egl
            ]
        );
    }

    #[test]
    fn without_gbm_and_without_opengl_nothing_is_added() {
        let mut util = WaylandGLEGLUtility::new(VALUES, false);
        let mut attrs = Vec::new();
        util.get_additional_egl_attributes(0, &mut attrs);
        assert!(attrs.is_empty());
        assert!(!util.has_visual_manager());
        assert!(util.maybe_get_scoped_display_unset_for_vulkan().is_none());
    }
}
