// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_display.h`: the GL display, and the EGL display platform.
//!
//! The methods of [`GlDisplayEgl`] are declared in the header and defined in
//! `gl_display.cc`, which is not in this slice. They are declared as trait
//! methods here, with no bodies. Apple-only members are not ported.

use crate::gpu_preference::DisplayKey;

/// `EGLNativeDisplayType`: the native display handle.
pub type EglNativeDisplayType = usize;

/// `EGL_DEFAULT_DISPLAY`.
pub const EGL_DEFAULT_DISPLAY: EglNativeDisplayType = 0;

/// The native display and platform that EGL uses to open a display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EglDisplayPlatform {
    display: EglNativeDisplayType,
    /// 0 for default, or an `EGL_PLATFORM_*` enum.
    platform: i32,
    valid: bool,
}

impl Default for EglDisplayPlatform {
    /// The default constructor: the default display, no platform, not valid.
    fn default() -> Self {
        Self {
            display: EGL_DEFAULT_DISPLAY,
            platform: 0,
            valid: false,
        }
    }
}

impl EglDisplayPlatform {
    /// A valid display on `platform`, which is 0 for the default platform.
    pub const fn new(display: EglNativeDisplayType, platform: i32) -> Self {
        Self {
            display,
            platform,
            valid: true,
        }
    }

    pub fn valid(&self) -> bool {
        self.valid
    }

    pub fn get_platform(&self) -> i32 {
        self.platform
    }

    pub fn get_display(&self) -> EglNativeDisplayType {
        self.display
    }
}

/// The type of an EGL display. If a new type is added, it must also be added to
/// `EGLDisplayType` in `tools/metrics/histograms/metadata/gpu/enums.xml`. Do not
/// remove or reorder entries, since the values are in histograms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum DisplayType {
    #[default]
    Default = 0,
    SwiftShader = 1,
    AngleWarp = 2,
    /// Deprecated in C++: `ANGLE_D3D9`. Kept so the values do not move.
    AngleD3d9 = 3,
    AngleD3d11 = 4,
    AngleOpenGl = 5,
    AngleOpenGles = 6,
    AngleNull = 7,
    AngleD3d11Null = 8,
    AngleOpenGlNull = 9,
    AngleOpenGlesNull = 10,
    AngleVulkan = 11,
    AngleVulkanNull = 12,
    AngleD3d11on12 = 13,
    AngleSwiftShader = 14,
    AngleOpenGlEgl = 15,
    AngleOpenGlesEgl = 16,
    AngleMetal = 17,
    AngleMetalNull = 18,
    AngleD3d11Warp = 19,
}

impl DisplayType {
    /// `DISPLAY_TYPE_MAX`, one more than the last value.
    pub const DISPLAY_TYPE_MAX: u32 = 20;
}

/// The platform that a display uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DisplayPlatform {
    #[default]
    None = 0,
    Egl = 1,
}

/// The data that every GL display has. It is the base class of `GLDisplay` in
/// C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlDisplayBase {
    pub system_device_id: u64,
    pub display_key: DisplayKey,
    pub display_type: DisplayPlatform,
}

impl GlDisplayBase {
    /// The C++ protected constructor.
    pub const fn new(
        system_device_id: u64,
        display_key: DisplayKey,
        display_type: DisplayPlatform,
    ) -> Self {
        Self {
            system_device_id,
            display_key,
            display_type,
        }
    }
}

/// A GL display. The C++ base class has pure virtual methods, so it is a trait.
/// The data is in [`GlDisplayBase`], which the implementation returns.
pub trait GlDisplay {
    /// The data of the display.
    fn base(&self) -> &GlDisplayBase;

    /// The platform handle of the display, `void*` in C++.
    fn get_display(&self) -> Option<usize>;

    fn shutdown(&mut self);

    fn is_initialized(&self) -> bool;

    /// Initializes this display from `other_display`.
    fn initialize(&mut self, other_display: &dyn GlDisplay) -> bool;

    /// The device that this display uses.
    fn system_device_id(&self) -> u64 {
        self.base().system_device_id
    }

    /// The key of this display.
    fn display_key(&self) -> DisplayKey {
        self.base().display_key
    }

    /// The platform of this display. `type` in C++.
    fn display_type(&self) -> DisplayPlatform {
        self.base().display_type
    }
}

/// `GLDisplayEGL`: a display that EGL opens. Its methods are declared in the
/// header and defined in `gl_display.cc`, which is not in this slice.
pub trait GlDisplayEgl: GlDisplay {
    /// Returns the display of the current context, or `None`.
    fn get_display_for_current_context() -> Option<Box<dyn GlDisplayEgl>>
    where
        Self: Sized;

    /// Turns on the ANGLE debug layer.
    fn enable_angle_debug_layer()
    where
        Self: Sized;

    fn set_display(&mut self, display: usize);

    fn get_native_display(&self) -> EglDisplayPlatform;

    fn get_display_type(&self) -> DisplayType;

    fn is_egl_surfaceless_context_supported(&mut self) -> bool;

    fn is_egl_context_priority_supported(&mut self) -> bool;

    fn is_android_native_fence_sync_supported(&mut self) -> bool;

    fn is_angle_external_context_and_surface_supported(&mut self) -> bool;

    fn initialize_with_displays(
        &mut self,
        supports_angle: bool,
        init_displays: &[DisplayType],
        native_display: EglDisplayPlatform,
    ) -> bool;

    fn initialize_for_testing(&mut self);

    fn initialize_extension_settings(&mut self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_platform_is_not_valid() {
        let platform = EglDisplayPlatform::default();
        assert!(!platform.valid());
        assert_eq!(platform.get_display(), EGL_DEFAULT_DISPLAY);
        assert_eq!(platform.get_platform(), 0);
    }

    #[test]
    fn explicit_platform_is_valid() {
        let platform = EglDisplayPlatform::new(5, 0x3200);
        assert!(platform.valid());
        assert_eq!(platform.get_display(), 5);
        assert_eq!(platform.get_platform(), 0x3200);
    }

    #[test]
    fn display_type_values_are_fixed() {
        assert_eq!(DisplayType::Default as u32, 0);
        assert_eq!(DisplayType::AngleD3d11Warp as u32, 19);
        assert_eq!(DisplayType::DISPLAY_TYPE_MAX, 20);
    }
}
