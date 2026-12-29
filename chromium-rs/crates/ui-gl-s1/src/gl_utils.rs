// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_utils.h` and `ui/gl/gl_utils.cc`: utilities for the `ui/gl`
//! classes.
//!
//! Some functions use the GL display manager, `GLDisplayManager`, which is in
//! `gl_display_manager.h` and not in this slice. Those take the manager as a
//! parameter, through [`GlDisplayManagerApi`]. Functions of the current GL
//! take the API from the thread's current state.
//!
//! Differences from the C++:
//! - `Crash` aborts the process. C++ writes through a null pointer.
//! - `GetGlWorkarounds` returns a copy of the workarounds, not a reference.
//! - `UsePassthroughCommandDecoder` takes the value of
//!   `features::UsePassthroughCommandDecoder()` and whether the validating
//!   decoder is built. Those are in `gl_features.h`, and build flags, which are
//!   not in this slice.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use chromium_base::command_line::CommandLine;

use crate::gl_bindings::GlApi;
use crate::gl_context::get_thread_local_current_gl;
use crate::gl_display::{GlDisplay, GlDisplayEgl};
use crate::gl_switches::{
    CMD_DECODER_PASSTHROUGH_NAME, CMD_DECODER_VALIDATING_NAME, USE_CMD_DECODER,
};
use crate::gpu_preference::{DisplayKey, GpuPreference};

// GL constants from the GL headers, which are not in this slice. The values are
// checked against the enum table in the gl_utils tests.
const GL_DEBUG_SOURCE_API: u32 = 0x8246;
const GL_DEBUG_SOURCE_WINDOW_SYSTEM: u32 = 0x8247;
const GL_DEBUG_SOURCE_SHADER_COMPILER: u32 = 0x8248;
const GL_DEBUG_SOURCE_THIRD_PARTY: u32 = 0x8249;
const GL_DEBUG_SOURCE_APPLICATION: u32 = 0x824A;
const GL_DEBUG_SOURCE_OTHER: u32 = 0x824B;
const GL_DEBUG_TYPE_ERROR: u32 = 0x824C;
const GL_DEBUG_TYPE_DEPRECATED_BEHAVIOR: u32 = 0x824D;
const GL_DEBUG_TYPE_UNDEFINED_BEHAVIOR: u32 = 0x824E;
const GL_DEBUG_TYPE_PORTABILITY: u32 = 0x824F;
const GL_DEBUG_TYPE_PERFORMANCE: u32 = 0x8250;
const GL_DEBUG_TYPE_OTHER: u32 = 0x8251;
const GL_DEBUG_TYPE_MARKER: u32 = 0x8268;
const GL_DEBUG_SEVERITY_HIGH: u32 = 0x9146;
const GL_DEBUG_SEVERITY_MEDIUM: u32 = 0x9147;
const GL_DEBUG_SEVERITY_LOW: u32 = 0x9148;
const GL_DEBUG_SEVERITY_NOTIFICATION: u32 = 0x826B;

/// Whether ANGLE's Vulkan back end is disabled for this process. It is written
/// from any thread, so it is atomic.
static ANGLE_VULKAN_DISABLED: AtomicBool = AtomicBool::new(false);

/// The global set of workarounds.
static WORKAROUNDS: Mutex<GlWorkarounds> = Mutex::new(GlWorkarounds {
    disable_d3d11: false,
    disable_direct_composition_video_overlays: false,
    disable_vp_auto_hdr: false,
});

/// Whether ANGLE may be used. Android turns it off with `DisableANGLE`, and
/// nothing else in this slice does.
static IS_ANGLE_ENABLED: AtomicBool = AtomicBool::new(true);

/// Defines a set of workarounds that can be passed with
/// [`set_gl_workarounds`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlWorkarounds {
    pub disable_d3d11: bool,
    pub disable_direct_composition_video_overlays: bool,
    pub disable_vp_auto_hdr: bool,
}

/// The display manager functions that this file uses. `GLDisplayManager`
/// implements them. The methods take `&self`, since it is shared.
pub trait GlDisplayManagerApi {
    /// `GetDisplay(gpu_preference, display_key)`.
    fn get_display(
        &self,
        gpu_preference: GpuPreference,
        display_key: DisplayKey,
    ) -> Option<Rc<dyn GlDisplay>>;

    /// `GetDisplay(gpu_preference)`, which returns the EGL display.
    fn get_display_egl(&self, gpu_preference: GpuPreference) -> Option<Rc<dyn GlDisplayEgl>>;

    /// `SetGpuPreference`: adds the entry `<preference, system_device_id>`.
    fn set_gpu_preference(&self, gpu_preference: GpuPreference, system_device_id: u64);

    /// `GetSystemDeviceId`: the entry for `gpu_preference`.
    fn get_system_device_id(&self, gpu_preference: GpuPreference) -> u64;

    /// `RemoveGpuPreference`: removes the entry for `gpu_preference`.
    fn remove_gpu_preference(&self, gpu_preference: GpuPreference);
}

/// `Crash`: simulates a GPU crash, for `chrome://gpucrash`. C++ writes through a
/// null pointer. Here the process aborts.
pub fn crash() {
    std::process::abort();
}

/// `Hang`: simulates a GPU hang, for `chrome://gpuhang`. It never returns. It
/// does not sleep, so the watchdog still counts the time as user time.
pub fn hang() -> ! {
    let mut do_not_delete_me: u64 = 0;
    loop {
        do_not_delete_me = std::hint::black_box(do_not_delete_me.wrapping_add(1));
    }
}

/// `DisableANGLEVulkan`: ANGLE's Vulkan back end is off for this process.
pub fn disable_angle_vulkan() {
    ANGLE_VULKAN_DISABLED.store(true, Ordering::Relaxed);
}

/// `IsANGLEVulkanDisabled`.
pub fn is_angle_vulkan_disabled() -> bool {
    ANGLE_VULKAN_DISABLED.load(Ordering::Relaxed)
}

/// `SetANGLEVulkanDisabledForTesting`.
pub fn set_angle_vulkan_disabled_for_testing(disabled: bool) {
    ANGLE_VULKAN_DISABLED.store(disabled, Ordering::Relaxed);
}

/// `UsePassthroughCommandDecoder`: whether the passthrough command decoder is
/// used. `passthrough_by_default` is the value of
/// `features::UsePassthroughCommandDecoder()`. `validating_decoder_built` is
/// `ENABLE_VALIDATING_COMMAND_DECODER`.
pub fn use_passthrough_command_decoder(
    command_line: &CommandLine,
    passthrough_by_default: bool,
    validating_decoder_built: bool,
) -> bool {
    if !IS_ANGLE_ENABLED.load(Ordering::Relaxed) {
        return false;
    }
    let switch_value = if command_line.has_switch(USE_CMD_DECODER) {
        command_line.switch_value(USE_CMD_DECODER)
    } else {
        ""
    };
    if !validating_decoder_built {
        // C++ logs that the validating decoder is not supported here. The
        // passthrough decoder is used either way.
        return true;
    }
    if switch_value == CMD_DECODER_PASSTHROUGH_NAME {
        true
    } else if switch_value == CMD_DECODER_VALIDATING_NAME {
        false
    } else {
        // An unrecognized or missing switch uses the default.
        passthrough_by_default
    }
}

/// `GetGlWorkarounds`: a copy of the workarounds that were set.
pub fn get_gl_workarounds() -> GlWorkarounds {
    *WORKAROUNDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `SetGlWorkarounds`: called by the code that hosts `ui/gl`.
pub fn set_gl_workarounds(workarounds: &GlWorkarounds) {
    *WORKAROUNDS.lock().unwrap_or_else(PoisonError::into_inner) = *workarounds;
}

/// `GetDisplay(gpu_preference)`: the display for the preference, with the
/// default key.
pub fn get_display(
    manager: &dyn GlDisplayManagerApi,
    gpu_preference: GpuPreference,
) -> Option<Rc<dyn GlDisplay>> {
    get_display_with_key(manager, gpu_preference, DisplayKey::Default)
}

/// `GetDisplay(gpu_preference, display_key)`.
pub fn get_display_with_key(
    manager: &dyn GlDisplayManagerApi,
    gpu_preference: GpuPreference,
    display_key: DisplayKey,
) -> Option<Rc<dyn GlDisplay>> {
    manager.get_display(gpu_preference, display_key)
}

/// `GetDefaultDisplay`: the display for the default preference.
pub fn get_default_display(manager: &dyn GlDisplayManagerApi) -> Option<Rc<dyn GlDisplay>> {
    get_display(manager, GpuPreference::Default)
}

/// `SetGpuPreferenceEGL`.
pub fn set_gpu_preference_egl(
    manager: &dyn GlDisplayManagerApi,
    preference: GpuPreference,
    system_device_id: u64,
) {
    manager.set_gpu_preference(preference, system_device_id);
}

/// `GetSystemDeviceIdEGLForTesting`.
pub fn get_system_device_id_egl_for_testing(
    manager: &dyn GlDisplayManagerApi,
    preference: GpuPreference,
) -> u64 {
    manager.get_system_device_id(preference)
}

/// `RemoveGpuPreferenceEGL`.
pub fn remove_gpu_preference_egl(manager: &dyn GlDisplayManagerApi, preference: GpuPreference) {
    manager.remove_gpu_preference(preference);
}

/// `GetDefaultDisplayEGL`.
pub fn get_default_display_egl(manager: &dyn GlDisplayManagerApi) -> Option<Rc<dyn GlDisplayEgl>> {
    manager.get_display_egl(GpuPreference::Default)
}

/// `GetDisplayEGL`.
pub fn get_display_egl(
    manager: &dyn GlDisplayManagerApi,
    gpu_preference: GpuPreference,
) -> Option<Rc<dyn GlDisplayEgl>> {
    manager.get_display_egl(gpu_preference)
}

/// The GL API that is current on this thread, if any.
fn current_api() -> Option<Rc<dyn GlApi>> {
    get_thread_local_current_gl().and_then(|current| current.borrow().api.clone())
}

/// `GetIntegerv`: the value of `name` in the current GL, or 0 when there is no
/// current GL.
fn get_integerv(name: u32) -> i32 {
    current_api().map_or(0, |api| api.get_integerv(name))
}

/// `ScopedEnableTextureRectangleInShaderCompiler`. On Linux the class does
/// nothing. Its macOS code is not ported.
pub struct ScopedEnableTextureRectangleInShaderCompiler;

impl ScopedEnableTextureRectangleInShaderCompiler {
    /// On systems other than macOS the GL API is not used.
    pub fn new(_gl_api: Option<&dyn GlApi>) -> Self {
        Self
    }
}

/// `ScopedPixelStore`: sets a pixel store parameter, and restores the old value
/// when it goes out of scope.
pub struct ScopedPixelStore {
    name: u32,
    old_value: i32,
    value: i32,
}

impl ScopedPixelStore {
    /// Sets `name` to `value` in the current GL, when it differs from the
    /// current value.
    pub fn new(name: u32, value: i32) -> Self {
        let old_value = get_integerv(name);
        if value != old_value {
            if let Some(api) = current_api() {
                api.pixel_storei(name, value);
            }
        }
        Self {
            name,
            old_value,
            value,
        }
    }
}

impl Drop for ScopedPixelStore {
    fn drop(&mut self) {
        if self.value != self.old_value {
            if let Some(api) = current_api() {
                api.pixel_storei(self.name, self.old_value);
            }
        }
    }
}

/// `GetDebugSourceString`: the name of a debug message source.
pub fn get_debug_source_string(source: u32) -> &'static str {
    match source {
        GL_DEBUG_SOURCE_API => "OpenGL",
        GL_DEBUG_SOURCE_WINDOW_SYSTEM => "Window System",
        GL_DEBUG_SOURCE_SHADER_COMPILER => "Shader Compiler",
        GL_DEBUG_SOURCE_THIRD_PARTY => "Third Party",
        GL_DEBUG_SOURCE_APPLICATION => "Application",
        GL_DEBUG_SOURCE_OTHER => "Other",
        _ => "UNKNOWN",
    }
}

/// `GetDebugTypeString`: the name of a debug message type.
pub fn get_debug_type_string(r#type: u32) -> &'static str {
    match r#type {
        GL_DEBUG_TYPE_ERROR => "Error",
        GL_DEBUG_TYPE_DEPRECATED_BEHAVIOR => "Deprecated behavior",
        GL_DEBUG_TYPE_UNDEFINED_BEHAVIOR => "Undefined behavior",
        GL_DEBUG_TYPE_PORTABILITY => "Portability",
        GL_DEBUG_TYPE_PERFORMANCE => "Performance",
        GL_DEBUG_TYPE_OTHER => "Other",
        GL_DEBUG_TYPE_MARKER => "Marker",
        _ => "UNKNOWN",
    }
}

/// `GetDebugSeverityString`: the name of a debug message severity.
pub fn get_debug_severity_string(severity: u32) -> &'static str {
    match severity {
        GL_DEBUG_SEVERITY_HIGH => "High",
        GL_DEBUG_SEVERITY_MEDIUM => "Medium",
        GL_DEBUG_SEVERITY_LOW => "Low",
        GL_DEBUG_SEVERITY_NOTIFICATION => "Notification",
        _ => "UNKNOWN",
    }
}

/// `IsSwiftShaderDevice`: whether the IDs identify Google's SwiftShader software
/// Vulkan implementation.
pub const fn is_swift_shader_device(vendor_id: u32, device_id: u32) -> bool {
    const GOOGLE_VENDOR_ID: u32 = 0x1AE0;
    const SWIFT_SHADER_DEVICE_ID: u32 = 0xC0DE;
    vendor_id == GOOGLE_VENDOR_ID && device_id == SWIFT_SHADER_DEVICE_ID
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gl_enums::GlEnums;

    #[test]
    fn debug_constants_are_the_gl_enums_of_their_names() {
        // The table lists the KHR alias first for some values, so check the prefix.
        assert!(GlEnums::get_string_enum(GL_DEBUG_SOURCE_API).starts_with("GL_DEBUG_SOURCE_API"));
        assert!(GlEnums::get_string_enum(GL_DEBUG_TYPE_MARKER).starts_with("GL_DEBUG_TYPE_MARKER"));
        assert!(GlEnums::get_string_enum(GL_DEBUG_SEVERITY_NOTIFICATION)
            .starts_with("GL_DEBUG_SEVERITY_NOTIFICATION"));
        assert_eq!(get_debug_source_string(GL_DEBUG_SOURCE_API), "OpenGL");
        assert_eq!(get_debug_source_string(0), "UNKNOWN");
        assert_eq!(
            get_debug_type_string(GL_DEBUG_TYPE_PERFORMANCE),
            "Performance"
        );
        assert_eq!(get_debug_severity_string(GL_DEBUG_SEVERITY_LOW), "Low");
        assert_eq!(get_debug_severity_string(0), "UNKNOWN");
    }

    #[test]
    fn swiftshader_is_recognized_by_vendor_and_device() {
        assert!(is_swift_shader_device(0x1AE0, 0xC0DE));
        assert!(!is_swift_shader_device(0x1AE0, 0x1234));
        assert!(!is_swift_shader_device(0x10DE, 0xC0DE));
    }

    #[test]
    fn workarounds_round_trip() {
        let set = GlWorkarounds {
            disable_d3d11: true,
            ..GlWorkarounds::default()
        };
        set_gl_workarounds(&set);
        assert_eq!(get_gl_workarounds(), set);
        set_gl_workarounds(&GlWorkarounds::default());
    }

    #[test]
    fn angle_vulkan_disable_flag_round_trips() {
        set_angle_vulkan_disabled_for_testing(true);
        assert!(is_angle_vulkan_disabled());
        set_angle_vulkan_disabled_for_testing(false);
        assert!(!is_angle_vulkan_disabled());
    }

    #[test]
    fn passthrough_decoder_follows_the_switch_then_the_feature() {
        let none = CommandLine::from_argv(["test"]);
        assert!(use_passthrough_command_decoder(&none, true, true));
        assert!(!use_passthrough_command_decoder(&none, false, true));
        // Without the validating decoder, passthrough is always used.
        assert!(use_passthrough_command_decoder(&none, false, false));

        let mut validating = CommandLine::from_argv(["test"]);
        validating.append_switch(USE_CMD_DECODER, CMD_DECODER_VALIDATING_NAME);
        assert!(!use_passthrough_command_decoder(&validating, true, true));

        let mut passthrough = CommandLine::from_argv(["test"]);
        passthrough.append_switch(USE_CMD_DECODER, CMD_DECODER_PASSTHROUGH_NAME);
        assert!(use_passthrough_command_decoder(&passthrough, false, true));
    }
}
