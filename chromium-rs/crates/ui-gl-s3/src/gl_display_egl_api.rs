// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The EGL calls that a display makes, and the extension flags of
//! `GLDisplayEGL::ext`.
//!
//! `ui/gl/gl_display_egl.h` is not in this slice. In C++ the EGL functions are
//! global, and the extension flags are fields of `GLDisplayEGL::ext`. Here both
//! are one trait, [`EglDisplayApi`], which the caller implements for each EGL
//! display. The trait extends [`GlDisplayEgl`] of `ui-gl-s1`, so a display can
//! be used as a `GLDisplay` as well.
//!
//! Handles are plain integers: `0` is `EGL_NO_CONFIG`, `EGL_NO_SURFACE` and
//! `EGL_NO_SYNC`. The enum values are the ones of `egl.h`, `eglext.h` and the
//! ANGLE and Android extension headers. Those headers are not in this checkout,
//! so the values are not checked against them here.

use ui_gl_s1::gl_bindings::EglDisplay;
use ui_gl_s1::gl_display::GlDisplayEgl;

/// `EGLint`.
pub type EglInt = i32;
/// `EGLConfig`. `0` is `EGL_NO_CONFIG`.
pub type EglConfig = usize;
/// `EGLSurface`. `0` is `EGL_NO_SURFACE`.
pub type EglSurface = usize;
/// `EGLSync`. `0` is `EGL_NO_SYNC`.
pub type EglSync = usize;
/// `EGLNativeWindowType`, the native window that a surface is bound to.
pub type EglNativeWindow = usize;

// Core EGL, from egl.h.
pub const EGL_NO_SURFACE: EglSurface = 0;
pub const EGL_NO_CONFIG: EglConfig = 0;
pub const EGL_NO_SYNC: EglSync = 0;
pub const EGL_TRUE: EglInt = 1;
pub const EGL_FALSE: EglInt = 0;
pub const EGL_NONE: EglInt = 0x3038;
pub const EGL_DONT_CARE: EglInt = -1;
pub const EGL_BUFFER_SIZE: EglInt = 0x3020;
pub const EGL_ALPHA_SIZE: EglInt = 0x3021;
pub const EGL_BLUE_SIZE: EglInt = 0x3022;
pub const EGL_GREEN_SIZE: EglInt = 0x3023;
pub const EGL_RED_SIZE: EglInt = 0x3024;
pub const EGL_NATIVE_VISUAL_ID: EglInt = 0x302E;
pub const EGL_SURFACE_TYPE: EglInt = 0x3033;
pub const EGL_RENDERABLE_TYPE: EglInt = 0x3040;
pub const EGL_WIDTH: EglInt = 0x3057;
pub const EGL_HEIGHT: EglInt = 0x3056;
pub const EGL_PBUFFER_BIT: EglInt = 0x0001;
pub const EGL_WINDOW_BIT: EglInt = 0x0004;
pub const EGL_OPENGL_ES2_BIT: EglInt = 0x0004;
pub const EGL_OPENGL_ES3_BIT: EglInt = 0x0040;
pub const EGL_SYNC_FENCE_KHR: EglInt = 0x30F9;
pub const EGL_SYNC_FLUSH_COMMANDS_BIT: EglInt = 0x0001;
/// `EGL_CONDITION_SATISFIED`, the result of `eglClientWaitSyncKHR`. From the
/// EGL headers as recalled: the headers are not in this checkout.
pub const EGL_CONDITION_SATISFIED: EglInt = 0x30F6;
/// `EGL_TIMEOUT_EXPIRED`, the result of `eglClientWaitSyncKHR` on timeout.
pub const EGL_TIMEOUT_EXPIRED: EglInt = 0x30F5;
/// `EGL_FOREVER_KHR`, the timeout that waits without a limit.
pub const EGL_FOREVER_KHR: u64 = 0xFFFF_FFFF_FFFF_FFFF;

// Extension enums, from eglext.h and the ANGLE and Android headers.
pub const EGL_RECORDABLE_ANDROID: EglInt = 0x3142;
pub const EGL_GL_COLORSPACE_KHR: EglInt = 0x309D;
pub const EGL_GL_COLORSPACE_LINEAR_KHR: EglInt = 0x308A;
pub const EGL_POST_SUB_BUFFER_SUPPORTED_NV: EglInt = 0x30D2;
pub const EGL_FIXED_SIZE_ANGLE: EglInt = 0x3201;
pub const EGL_ROBUST_RESOURCE_INITIALIZATION_ANGLE: EglInt = 0x3453;
pub const EGL_SURFACE_ORIENTATION_ANGLE: EglInt = 0x33A7;
pub const EGL_OPTIMAL_SURFACE_ORIENTATION_ANGLE: EglInt = 0x33A8;
pub const EGL_SURFACE_ORIENTATION_INVERT_Y_ANGLE: EglInt = 0x0002;
pub const EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE: EglInt = 0x3200;
pub const EGL_TIMESTAMPS_ANDROID: EglInt = 0x3430;
pub const EGL_COMPOSITE_INTERVAL_ANDROID: EglInt = 0x3432;
pub const EGL_REQUESTED_PRESENT_TIME_ANDROID: EglInt = 0x3434;
pub const EGL_RENDERING_COMPLETE_TIME_ANDROID: EglInt = 0x3435;
pub const EGL_COMPOSITION_LATCH_TIME_ANDROID: EglInt = 0x3436;
pub const EGL_FIRST_COMPOSITION_START_TIME_ANDROID: EglInt = 0x3437;
pub const EGL_LAST_COMPOSITION_START_TIME_ANDROID: EglInt = 0x3438;
pub const EGL_FIRST_COMPOSITION_GPU_FINISHED_TIME_ANDROID: EglInt = 0x3439;
pub const EGL_DISPLAY_PRESENT_TIME_ANDROID: EglInt = 0x343A;
pub const EGL_DEQUEUE_READY_TIME_ANDROID: EglInt = 0x343B;
pub const EGL_READS_DONE_TIME_ANDROID: EglInt = 0x343C;
/// `EGL_TIMESTAMP_INVALID_ANDROID`.
pub const EGL_TIMESTAMP_INVALID_ANDROID: i64 = -1;
/// `EGL_TIMESTAMP_PENDING_ANDROID`.
pub const EGL_TIMESTAMP_PENDING_ANDROID: i64 = -2;

/// An extension of a display that the surface and fence code check, the
/// `GLDisplayEGL::ext` flags of C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EglExtension {
    /// `EGL_KHR_fence_sync`.
    KhrFenceSync,
    /// `EGL_KHR_wait_sync`.
    KhrWaitSync,
    /// `EGL_KHR_gl_colorspace`.
    KhrGlColorspace,
    /// `EGL_KHR_swap_buffers_with_damage`.
    KhrSwapBuffersWithDamage,
    /// `EGL_ANGLE_global_fence_sync`.
    AngleGlobalFenceSync,
    /// `EGL_ANGLE_sync_control_rate`.
    AngleSyncControlRate,
    /// `EGL_CHROMIUM_sync_control`.
    ChromiumSyncControl,
    /// `EGL_ANDROID_get_frame_timestamps`.
    AndroidGetFrameTimestamps,
    /// `EGL_ANGLE_window_fixed_size`.
    AngleWindowFixedSize,
    /// `EGL_NV_post_sub_buffer`.
    NvPostSubBuffer,
    /// `EGL_ANGLE_surface_orientation`.
    AngleSurfaceOrientation,
    /// `EGL_ANGLE_query_surface_pointer`.
    AngleQuerySurfacePointer,
    /// `EGL_ANGLE_surface_d3d_texture_2d_share_handle`.
    AngleSurfaceD3dTexture2dShareHandle,
    /// `EGL_ANGLE_robust_resource_initialization`.
    AngleRobustResourceInitialization,
}

/// The EGL calls of one display, and the extension flags of `GLDisplayEGL`.
///
/// Each method is one EGL call. A call that returns `EGLBoolean` returns
/// `bool`. A call that returns a value and fails returns `None`, and the C++
/// output parameter keeps the value it had, which the caller sees as `None`.
pub trait EglDisplayApi: GlDisplayEgl {
    /// `GLDisplayEGL::GetDisplay()`: the EGL display handle, `EGL_NO_DISPLAY`
    /// when there is none.
    fn egl_display(&self) -> EglDisplay;

    /// `GLDisplayEGL::ext->b_EGL_*`: whether the display has the extension.
    fn supports(&self, extension: EglExtension) -> bool;

    /// `GLDisplayEGL::IsAndroidNativeFenceSyncSupported()`. It is a method
    /// with `&self` here, so the implementation keeps its own cache.
    fn native_fence_sync_supported(&self) -> bool;

    /// `GLDisplayEglUtil::ChoosePlatformCustomAlphaAndBufferSize`. The base
    /// class does not change the sizes, which is the default here.
    fn choose_platform_custom_alpha_and_buffer_size(
        &self,
        alpha_size: &mut EglInt,
        buffer_size: &mut EglInt,
    ) {
        let _ = (alpha_size, buffer_size);
    }

    /// `eglGetCurrentDisplay()`.
    fn current_display(&self) -> EglDisplay;

    /// `eglChooseConfig` with a null output array. It returns the number of
    /// matching configurations, or `None` when the call fails.
    fn choose_config_count(&self, attribs: &[EglInt]) -> Option<usize>;

    /// `eglChooseConfig` with an output array of `max_configs` entries. It
    /// returns the configurations that were written, or `None` when the call
    /// fails.
    fn choose_configs(&self, attribs: &[EglInt], max_configs: usize) -> Option<Vec<EglConfig>>;

    /// `eglGetConfigAttrib`.
    fn get_config_attrib(&self, config: EglConfig, attribute: EglInt) -> Option<EglInt>;

    /// `eglCreateWindowSurface`. Returns `EGL_NO_SURFACE` when it fails.
    fn create_window_surface(
        &self,
        config: EglConfig,
        window: EglNativeWindow,
        attribs: &[EglInt],
    ) -> EglSurface;

    /// `eglCreatePbufferSurface`. Returns `EGL_NO_SURFACE` when it fails.
    fn create_pbuffer_surface(&self, config: EglConfig, attribs: &[EglInt]) -> EglSurface;

    /// `eglDestroySurface`.
    fn destroy_surface(&self, surface: EglSurface) -> bool;

    /// `eglSwapBuffers`.
    fn swap_buffers(&self, surface: EglSurface) -> bool;

    /// `eglSwapBuffersWithDamageKHR`. `num_rects` is the number of rectangles
    /// in `rects`, which holds four values per rectangle.
    fn swap_buffers_with_damage(
        &self,
        surface: EglSurface,
        rects: &[EglInt],
        num_rects: EglInt,
    ) -> bool;

    /// `eglSwapInterval`.
    fn swap_interval(&self, interval: EglInt) -> bool;

    /// `eglQuerySurface`.
    fn query_surface(&self, surface: EglSurface, attribute: EglInt) -> Option<EglInt>;

    /// `eglSurfaceAttrib`.
    fn surface_attrib(&self, surface: EglSurface, attribute: EglInt, value: EglInt) -> bool;

    /// `eglQuerySurfacePointerANGLE`.
    fn query_surface_pointer(&self, surface: EglSurface, attribute: EglInt) -> Option<usize>;

    /// `eglGetSyncValuesCHROMIUM`: the system time, the media stream counter
    /// and the swap buffer counter.
    fn get_sync_values(&self, surface: EglSurface) -> Option<(u64, u64, u64)>;

    /// `eglGetMscRateANGLE`: the numerator and denominator of the rate.
    fn get_msc_rate(&self, surface: EglSurface) -> Option<(i32, i32)>;

    /// `eglGetNextFrameIdANDROID`.
    fn get_next_frame_id(&self, surface: EglSurface) -> Option<u64>;

    /// `eglGetCompositorTimingSupportedANDROID`.
    fn get_compositor_timing_supported(&self, surface: EglSurface, name: EglInt) -> bool;

    /// `eglGetFrameTimestampSupportedANDROID`.
    fn get_frame_timestamp_supported(&self, surface: EglSurface, name: EglInt) -> bool;

    /// `eglGetCompositorTimingANDROID` for one name.
    fn get_compositor_timing(&self, surface: EglSurface, name: EglInt) -> Option<i64>;

    /// `eglGetFrameTimestampsANDROID`: one value for each name, in order.
    fn get_frame_timestamps(
        &self,
        surface: EglSurface,
        frame_id: u64,
        names: &[EglInt],
    ) -> Option<Vec<i64>>;

    /// `eglCreateSyncKHR`. `attribs` is empty for a null attribute list.
    /// Returns `EGL_NO_SYNC` when it fails.
    fn create_sync(&self, sync_type: EglInt, attribs: &[EglInt]) -> EglSync;

    /// `eglDestroySyncKHR`.
    fn destroy_sync(&self, sync: EglSync) -> bool;

    /// `eglClientWaitSyncKHR`. Returns `EGL_CONDITION_SATISFIED`,
    /// `EGL_TIMEOUT_EXPIRED` or `EGL_FALSE`.
    fn client_wait_sync(&self, sync: EglSync, flags: EglInt, timeout: u64) -> EglInt;

    /// `eglWaitSyncKHR`. Returns `EGL_TRUE` or `EGL_FALSE`.
    fn wait_sync(&self, sync: EglSync, flags: EglInt) -> EglInt;
}
