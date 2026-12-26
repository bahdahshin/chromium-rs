// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_surface_egl.h` and `ui/gl/gl_surface_egl.cc`: the EGL surfaces.
//!
//! - [`GlSurfaceEgl`] is the state of `GLSurfaceEGL`: the display, the config
//!   and the format. The concrete surfaces each hold one.
//! - [`NativeViewGlSurfaceEgl`] is a surface bound to a native window. It
//!   swaps, resizes, reports swap timestamps and owns the vsync providers.
//! - [`PbufferGlSurfaceEgl`] is an offscreen pbuffer surface.
//! - [`SurfacelessEgl`] is an offscreen surface with no EGL surface at all.
//!
//! The EGL calls are the trait [`EglDisplayApi`]. The presentation helper, the
//! sync-control vsync base class and the time source are not in this slice, so
//! they are the traits [`PresentationHelper`] and [`NativeViewServices`], which
//! the caller supplies.
//!
//! The Linux and ChromeOS side is ported. Android code, the Windows size query
//! in the window constructor and the trace events are not ported, as the module
//! documentation of `lib.rs` says.

use std::cell::{Cell, OnceCell, Ref, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::frame_data::FrameData;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::presentation_feedback::flags::{HW_COMPLETION, VSYNC};
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s1::vsync_provider::VSyncProvider;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s3::swap_result::SwapResult;
use ui_gl_s1::egl_timestamps::EglTimestampClient;
use ui_gl_s1::gl_bindings::{EglDisplay, EGL_NO_DISPLAY};
use ui_gl_s1::gl_context::{GlContext, GlSurface as ContextGlSurface};
use ui_gl_s1::gl_display::GlDisplay;
use ui_gl_s1::gl_surface_format::GlSurfaceFormat;
use ui_gl_s1::gpu_preference::GpuPreference;
use ui_gl_s2::gl_implementation::{get_gl_implementation_parts, is_software_gl_implementation};
use ui_gl_s2::gl_surface::PresentationCallback;
use ui_gl_s2::gl_surface::{get_current as get_current_surface, GlSurface, GlSurfaceBase};

use crate::gl_display_egl_api::{
    EglConfig, EglDisplayApi, EglExtension, EglInt, EglNativeWindow, EglSurface, EGL_ALPHA_SIZE,
    EGL_BLUE_SIZE, EGL_BUFFER_SIZE, EGL_COMPOSITE_INTERVAL_ANDROID,
    EGL_COMPOSITION_LATCH_TIME_ANDROID, EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE,
    EGL_DEQUEUE_READY_TIME_ANDROID, EGL_DISPLAY_PRESENT_TIME_ANDROID, EGL_DONT_CARE,
    EGL_FIRST_COMPOSITION_GPU_FINISHED_TIME_ANDROID, EGL_FIRST_COMPOSITION_START_TIME_ANDROID,
    EGL_FIXED_SIZE_ANGLE, EGL_GL_COLORSPACE_KHR, EGL_GL_COLORSPACE_LINEAR_KHR, EGL_GREEN_SIZE,
    EGL_HEIGHT, EGL_LAST_COMPOSITION_START_TIME_ANDROID, EGL_NATIVE_VISUAL_ID, EGL_NONE,
    EGL_NO_CONFIG, EGL_NO_SURFACE, EGL_OPENGL_ES2_BIT, EGL_OPENGL_ES3_BIT,
    EGL_OPTIMAL_SURFACE_ORIENTATION_ANGLE, EGL_PBUFFER_BIT, EGL_POST_SUB_BUFFER_SUPPORTED_NV,
    EGL_READS_DONE_TIME_ANDROID, EGL_RECORDABLE_ANDROID, EGL_RED_SIZE, EGL_RENDERABLE_TYPE,
    EGL_RENDERING_COMPLETE_TIME_ANDROID, EGL_REQUESTED_PRESENT_TIME_ANDROID,
    EGL_ROBUST_RESOURCE_INITIALIZATION_ANGLE, EGL_SURFACE_ORIENTATION_ANGLE,
    EGL_SURFACE_ORIENTATION_INVERT_Y_ANGLE, EGL_SURFACE_TYPE, EGL_TIMESTAMPS_ANDROID,
    EGL_TIMESTAMP_INVALID_ANDROID, EGL_TIMESTAMP_PENDING_ANDROID, EGL_TRUE, EGL_WIDTH,
    EGL_WINDOW_BIT,
};

/// `kMaxTimestampsSupportable`: the number of timestamps that the surface can
/// report, and the length of its table.
const MAX_TIMESTAMPS_SUPPORTABLE: usize = 9;

/// The timestamps that `SetEnableSwapTimestamps` checks, in order, with the
/// names that the trace events use. The order matters: the presentation and
/// composition indices are positions in the list of supported timestamps.
const ALL_TIMESTAMPS: [(EglInt, &str); MAX_TIMESTAMPS_SUPPORTABLE] = [
    (EGL_REQUESTED_PRESENT_TIME_ANDROID, "Queue"),
    (EGL_RENDERING_COMPLETE_TIME_ANDROID, "WritesDone"),
    (EGL_COMPOSITION_LATCH_TIME_ANDROID, "LatchedForDisplay"),
    (EGL_FIRST_COMPOSITION_START_TIME_ANDROID, "1stCompositeCpu"),
    (EGL_LAST_COMPOSITION_START_TIME_ANDROID, "NthCompositeCpu"),
    (
        EGL_FIRST_COMPOSITION_GPU_FINISHED_TIME_ANDROID,
        "GpuCompositeDone",
    ),
    (EGL_DISPLAY_PRESENT_TIME_ANDROID, "ScanOutStart"),
    (EGL_DEQUEUE_READY_TIME_ANDROID, "DequeueReady"),
    (EGL_READS_DONE_TIME_ANDROID, "ReadsDone"),
];

/// `kFramesAgoToGetServerTimestamps`: a frame this old has all its timestamps.
const FRAMES_AGO_TO_GET_SERVER_TIMESTAMPS: usize = 4;

/// The `base::Nanoseconds` of an integer, which truncates to microseconds as
/// `base::TimeDelta` does.
fn nanoseconds(ns: i64) -> TimeDelta {
    TimeDelta::from_micros(ns / 1000)
}

/// `base::TimeTicks() + base::Nanoseconds(ns)`.
fn ticks_from_nanoseconds(ns: i64) -> TimeTicks {
    TimeTicks::from_origin(nanoseconds(ns))
}

/// `IsAndroidEmulator()`. On Linux it is `false`. The Android check is not
/// ported.
fn is_android_emulator() -> bool {
    false
}

/// `ValidateEglConfig`: the number of matching configurations, or `None` when
/// there are none or the query fails.
fn validate_egl_config(display: &dyn EglDisplayApi, attribs: &[EglInt]) -> Option<usize> {
    match display.choose_config_count(attribs) {
        Some(count) if count > 0 => Some(count),
        _ => None,
    }
}

/// `ChooseConfig`: the first EGL configuration that matches the format.
///
/// The `CHECK` that a RGB565 surface is not a video encoder input is an
/// `assert!`.
///
/// # Panics
///
/// Panics when `format` is RGB565 and `video_encoder_input` is set.
fn choose_config(
    display: &dyn EglDisplayApi,
    format: &GlSurfaceFormat,
    surfaceless: bool,
    offscreen: bool,
    video_encoder_input: bool,
    visual_id: EglInt,
) -> EglConfig {
    // Choose an EGL configuration. On X this is only used for PBuffer surfaces.
    let renderable_types = [EGL_OPENGL_ES3_BIT, EGL_OPENGL_ES2_BIT];

    let mut alpha_size: EglInt = 8;
    let want_rgb565 = format.is_rgb565();
    let mut buffer_size: EglInt = if want_rgb565 { 16 } else { 32 };

    // Some platforms (eg. X11) may want to set custom values for alpha and
    // buffer sizes.
    display.choose_platform_custom_alpha_and_buffer_size(&mut alpha_size, &mut buffer_size);

    let mut surface_type = EGL_DONT_CARE;
    if !surfaceless {
        if offscreen || video_encoder_input {
            surface_type = EGL_PBUFFER_BIT;
        } else {
            surface_type = EGL_WINDOW_BIT | EGL_PBUFFER_BIT;
        }
    }

    for renderable_type in renderable_types {
        let mut config_attribs_8888 = vec![
            EGL_BUFFER_SIZE,
            buffer_size,
            EGL_ALPHA_SIZE,
            alpha_size,
            EGL_BLUE_SIZE,
            8,
            EGL_GREEN_SIZE,
            8,
            EGL_RED_SIZE,
            8,
            EGL_RENDERABLE_TYPE,
            renderable_type,
            EGL_SURFACE_TYPE,
            surface_type,
        ];

        // Android emulator's swiftshader doesn't support recordable, but its
        // media codec is fine with it.
        if video_encoder_input && !is_android_emulator() {
            config_attribs_8888.push(EGL_RECORDABLE_ANDROID);
            config_attribs_8888.push(EGL_TRUE);
        }
        config_attribs_8888.push(EGL_NONE);

        let config_attribs_565 = [
            EGL_BUFFER_SIZE,
            16,
            EGL_BLUE_SIZE,
            5,
            EGL_GREEN_SIZE,
            6,
            EGL_RED_SIZE,
            5,
            EGL_RENDERABLE_TYPE,
            renderable_type,
            EGL_SURFACE_TYPE,
            surface_type,
            EGL_NONE,
        ];

        let choose_attributes: &[EglInt] = if want_rgb565 {
            assert!(!video_encoder_input, "RGB565 is not a video encoder input");
            &config_attribs_565
        } else {
            &config_attribs_8888
        };

        let mut config: EglConfig = EGL_NO_CONFIG;
        // Validate if there are any configs for given attribs.
        let Some(num_configs) = validate_egl_config(display, choose_attributes) else {
            // Try the next renderable_type.
            continue;
        };

        // The configurations are read all at once when the result is sorted
        // by the format or by the visual, and only the first one otherwise.
        let fetch_all = want_rgb565 || visual_id >= 0;
        let config_size = if fetch_all { num_configs } else { 1 };
        let Some(matching_configs) = display.choose_configs(choose_attributes, config_size) else {
            // C++ logs `eglChooseConfig failed` and returns the null config.
            return config;
        };
        if !fetch_all {
            config = matching_configs.first().copied().unwrap_or(EGL_NO_CONFIG);
        }

        if want_rgb565 {
            // Because of the EGL config sort order, we have to iterate through
            // all of them (it'll put higher sum(R,G,B) bits first with the above
            // attribs).
            let mut match_found = false;
            for &candidate in &matching_configs {
                let Some(red) = display.get_config_attrib(candidate, EGL_RED_SIZE) else {
                    continue;
                };
                let Some(blue) = display.get_config_attrib(candidate, EGL_BLUE_SIZE) else {
                    continue;
                };
                let Some(green) = display.get_config_attrib(candidate, EGL_GREEN_SIZE) else {
                    continue;
                };
                let Some(alpha) = display.get_config_attrib(candidate, EGL_ALPHA_SIZE) else {
                    continue;
                };
                if alpha == 0 && red == 5 && green == 6 && blue == 5 {
                    config = candidate;
                    match_found = true;
                    break;
                }
            }
            if !match_found {
                // To fall back to default 32 bit format, choose with the right
                // attributes again.
                if validate_egl_config(display, &config_attribs_8888).is_none() {
                    // Try the next renderable_type.
                    continue;
                }
                let Some(fallback) = display.choose_configs(&config_attribs_8888, 1) else {
                    // C++ logs `eglChooseConfig failed` and returns the config.
                    return config;
                };
                config = fallback.first().copied().unwrap_or(EGL_NO_CONFIG);
            }
        } else if visual_id >= 0 {
            for &candidate in &matching_configs {
                if display.get_config_attrib(candidate, EGL_NATIVE_VISUAL_ID) == Some(visual_id) {
                    config = candidate;
                    break;
                }
            }
        }
        return config;
    }

    // C++ logs `No suitable EGL configs found.` here.
    EGL_NO_CONFIG
}

/// `GLDisplayManager`, as the surfaces use it: the EGL display for a GPU
/// preference. The display manager is not in this slice.
pub trait GlDisplayManagerEgl {
    /// `GLDisplayManager::GetDisplay(preference)`, for an EGL display.
    fn get_display_egl(&self, gpu_preference: GpuPreference) -> Option<Rc<dyn EglDisplayApi>>;
}

/// `GLSurfaceEGL::GetGLDisplayEGL()`: the EGL display of the default GPU
/// preference.
pub fn get_gl_display_egl(manager: &dyn GlDisplayManagerEgl) -> Option<Rc<dyn EglDisplayApi>> {
    manager.get_display_egl(GpuPreference::Default)
}

/// The presentation helper of a surface, `GLSurfacePresentationHelper`. The
/// class is not in this slice. These are the calls that the surface makes on
/// it, in the order that C++ makes them.
pub trait PresentationHelper {
    /// `OnMakeCurrent(context, surface)`, called after the surface is made current.
    fn on_make_current(&self, context: &GlContext, surface: &dyn GlSurface);

    /// The start of `ScopedSwapBuffers`: the swap starts with `callback` to
    /// run when the frame is presented. `frame_id` is the C++ `int` frame id,
    /// stored as its bit pattern: `u64::MAX` is -1, which means no frame id.
    fn pre_swap_buffers(&self, callback: PresentationCallback, frame_id: u64);

    /// The end of `ScopedSwapBuffers`, with the result of the swap.
    fn post_swap_buffers(&self, result: SwapResult);
}

/// The services that a native window surface needs and that are not ported:
/// the presentation helper, the sync-control vsync base class and the clock.
pub trait NativeViewServices {
    /// `std::make_unique<GLSurfacePresentationHelper>(vsync_provider)`. The
    /// Rust trait does not keep the borrowed provider, so the implementation
    /// must not keep it either.
    fn create_presentation_helper(
        &self,
        vsync_provider: Option<&dyn VSyncProvider>,
    ) -> Box<dyn PresentationHelper>;

    /// `SyncControlVSyncProvider::IsSupported()`, the base class check.
    fn sync_control_vsync_base_is_supported(&self) -> bool;

    /// `std::make_unique<EGLSyncControlVSyncProvider>`, which wraps the
    /// `hooks` into the sync-control base class, with `interval_provider`.
    fn create_sync_control_vsync_provider(
        &self,
        hooks: EglSyncControlHooks,
        interval_provider: Option<Box<dyn VSyncProvider>>,
    ) -> Box<dyn VSyncProvider>;

    /// `base::TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;
}

/// The hooks of `SyncControlVSyncProvider` that the EGL provider overrides:
/// `GetSyncValues`, `GetMscRate` and `IsHWClock`.
pub trait SyncControlHooks {
    /// `GetSyncValues`: the system time, the media stream counter and the swap
    /// buffer counter.
    fn get_sync_values(&self) -> Option<(i64, i64, i64)>;

    /// `GetMscRate`: the numerator and denominator of the rate.
    fn get_msc_rate(&self) -> Option<(i32, i32)>;

    /// `IsHWClock`. It is always `true` for EGL.
    fn is_hw_clock(&self) -> bool;
}

/// `EGLSyncControlVSyncProvider`, the hooks for a surface's sync control. The
/// surface handle is read when a hook runs, so the provider follows the
/// surface after it is recreated.
pub struct EglSyncControlHooks {
    display: Rc<dyn EglDisplayApi>,
    surface: Rc<Cell<EglSurface>>,
}

impl EglSyncControlHooks {
    /// `EGLSyncControlVSyncProvider(surface, display, ...)`.
    pub fn new(display: Rc<dyn EglDisplayApi>, surface: Rc<Cell<EglSurface>>) -> Self {
        Self { display, surface }
    }

    /// `EGLSyncControlVSyncProvider::IsSupported(display)`: the base class
    /// check, and the display extension.
    pub fn is_supported(base_supported: bool, display: &dyn EglDisplayApi) -> bool {
        base_supported && display.supports(EglExtension::ChromiumSyncControl)
    }
}

impl SyncControlHooks for EglSyncControlHooks {
    fn get_sync_values(&self) -> Option<(i64, i64, i64)> {
        let (system_time, media_stream_counter, swap_buffer_counter) =
            self.display.get_sync_values(self.surface.get())?;
        Some((
            system_time as i64,
            media_stream_counter as i64,
            swap_buffer_counter as i64,
        ))
    }

    fn get_msc_rate(&self) -> Option<(i32, i32)> {
        if !self.display.supports(EglExtension::AngleSyncControlRate) {
            return None;
        }
        self.display.get_msc_rate(self.surface.get())
    }

    fn is_hw_clock(&self) -> bool {
        true
    }
}

/// The surface of `ui-gl-s1`'s `GLContext` for a surface of `ui-gl-s2`. The
/// context takes the smaller `GlSurface` trait, which has the methods that the
/// context calls. Its identity is the address of the surface.
struct ContextSurfaceBridge(Rc<dyn GlSurface>);

impl ContextGlSurface for ContextSurfaceBridge {
    fn is_offscreen(&self) -> bool {
        self.0.is_offscreen()
    }

    fn is_current(&self) -> bool {
        self.0.is_current()
    }

    fn on_make_current(&self, context: &GlContext) -> bool {
        self.0.on_make_current(context)
    }

    fn surface_id(&self) -> usize {
        Rc::as_ptr(&self.0) as *const () as usize
    }
}

/// The context-side handle of `surface`, which the context calls make current.
fn as_context_surface(surface: &Rc<dyn GlSurface>) -> Rc<dyn ContextGlSurface> {
    Rc::new(ContextSurfaceBridge(surface.clone()))
}

/// `ScopedSwapBuffers`: starts a swap on the presentation helper when it is
/// made, and ends it when it is dropped, with the result that was set.
struct ScopedSwapBuffers<'a> {
    helper: Option<&'a dyn PresentationHelper>,
    result: SwapResult,
}

impl<'a> ScopedSwapBuffers<'a> {
    /// Starts the swap. With no helper, the callback is dropped and not run.
    fn new(
        helper: Option<&'a dyn PresentationHelper>,
        callback: PresentationCallback,
        frame_id: u64,
    ) -> Self {
        if let Some(helper) = helper {
            helper.pre_swap_buffers(callback, frame_id);
        }
        // The start value of the result is taken to be `SwapAck`. The
        // `ScopedSwapBuffers` class is not in this slice.
        Self {
            helper,
            result: SwapResult::SwapAck,
        }
    }

    fn set_result(&mut self, result: SwapResult) {
        self.result = result;
    }

    fn result(&self) -> SwapResult {
        self.result
    }
}

impl Drop for ScopedSwapBuffers<'_> {
    fn drop(&mut self) {
        if let Some(helper) = self.helper {
            helper.post_swap_buffers(self.result);
        }
    }
}

/// `GLSurfaceEGL`: the state that every EGL surface has. The display, the
/// config that is chosen for it and the format.
pub struct GlSurfaceEgl {
    surface_base: GlSurfaceBase,
    display: Rc<dyn EglDisplayApi>,
    config: Cell<EglConfig>,
    format: RefCell<GlSurfaceFormat>,
}

impl GlSurfaceEgl {
    /// `GLSurfaceEGL::GLSurfaceEGL(display)`. The `DCHECK` on the display is
    /// not ported, since the display is an `Rc` and always set.
    pub fn new(display: Rc<dyn EglDisplayApi>) -> Self {
        Self {
            surface_base: GlSurfaceBase::new(),
            display,
            config: Cell::new(EGL_NO_CONFIG),
            format: RefCell::new(GlSurfaceFormat::new()),
        }
    }

    /// The weak pointer state of the surface.
    pub fn surface_base(&self) -> &GlSurfaceBase {
        &self.surface_base
    }

    /// `GLSurfaceEGL::GetFormat()`.
    pub fn get_format(&self) -> GlSurfaceFormat {
        self.format.borrow().clone()
    }

    /// Sets the format, as `format_ = format` does.
    pub fn set_format(&self, format: GlSurfaceFormat) {
        *self.format.borrow_mut() = format;
    }

    /// `GLSurfaceEGL::GetGLDisplay()`.
    pub fn get_gl_display(&self) -> Rc<dyn GlDisplay> {
        self.display.clone()
    }

    /// The display, which `GLSurfaceEGL::GetGLDisplay()` returns as `GLDisplayEGL`.
    pub fn display(&self) -> &Rc<dyn EglDisplayApi> {
        &self.display
    }

    /// `GLSurfaceEGL::GetEGLDisplay()`.
    pub fn get_egl_display(&self) -> EglDisplay {
        self.display.egl_display()
    }

    /// `GLSurfaceEGL::GetNativeVisualID()`: `-1`, which is the base class value.
    pub fn get_native_visual_id(&self) -> EglInt {
        -1
    }

    /// `GLSurfaceEGL::GetConfig()` with the flags of the subclass. The config
    /// is chosen the first time, and kept once it is not null.
    pub fn get_config(
        &self,
        surfaceless: bool,
        offscreen: bool,
        video_encoder_input: bool,
    ) -> EglConfig {
        let current = self.config.get();
        if current != EGL_NO_CONFIG {
            return current;
        }
        let chosen = choose_config(
            self.display.as_ref(),
            &self.format.borrow(),
            surfaceless,
            offscreen,
            video_encoder_input,
            self.get_native_visual_id(),
        );
        self.config.set(chosen);
        chosen
    }
}

/// One swap whose timestamps are still wanted, `SwapInfo`. The fields are read
/// by the trace of the timestamps, `TraceSwapEvents`, which is not ported.
#[derive(Clone, Copy)]
pub struct SwapInfo {
    pub frame_id_is_valid: bool,
    pub frame_id: u64,
}

/// `GLSurfaceEGL` on a native window, `NativeViewGLSurfaceEGL`.
pub struct NativeViewGlSurfaceEgl {
    base: GlSurfaceEgl,
    services: Rc<dyn NativeViewServices>,
    window: EglNativeWindow,
    size: Cell<Size>,
    enable_fixed_size_angle: bool,
    // Shared with the sync-control hooks, which read the current surface.
    surface: Rc<Cell<EglSurface>>,
    supports_swap_buffer_with_damage: Cell<bool>,
    surface_origin: Cell<SurfaceOrigin>,
    vsync_provider_external: Option<Box<dyn VSyncProvider>>,
    // Set once, the first time the surface is initialized. See lib.rs.
    vsync_provider_internal: OnceCell<Option<Box<dyn VSyncProvider>>>,
    // Stored in separate vectors so we can pass the egl timestamps directly to
    // the EGL functions.
    use_egl_timestamps: Cell<bool>,
    supported_egl_timestamps: RefCell<Vec<EglInt>>,
    supported_event_names: RefCell<Vec<&'static str>>,
    // PresentationFeedback support.
    presentation_feedback_index: Cell<i32>,
    composition_start_index: Cell<i32>,
    writes_done_index: Cell<i32>,
    presentation_flags: Cell<u32>,
    swap_info_queue: RefCell<VecDeque<SwapInfo>>,
    vsync_enabled: Cell<bool>,
    presentation_helper: RefCell<Option<Box<dyn PresentationHelper>>>,
}

impl NativeViewGlSurfaceEgl {
    /// `NativeViewGLSurfaceEGL(display, window, vsync_provider)`, the Linux
    /// constructor. The Windows branch, which reads the window's client
    /// rectangle, is not ported.
    pub fn new(
        display: Rc<dyn EglDisplayApi>,
        window: EglNativeWindow,
        vsync_provider: Option<Box<dyn VSyncProvider>>,
        services: Rc<dyn NativeViewServices>,
    ) -> Self {
        Self {
            base: GlSurfaceEgl::new(display),
            services,
            window,
            size: Cell::new(Size::new(1, 1)),
            enable_fixed_size_angle: true,
            surface: Rc::new(Cell::new(EGL_NO_SURFACE)),
            supports_swap_buffer_with_damage: Cell::new(false),
            surface_origin: Cell::new(SurfaceOrigin::BottomLeft),
            vsync_provider_external: vsync_provider,
            vsync_provider_internal: OnceCell::new(),
            use_egl_timestamps: Cell::new(false),
            supported_egl_timestamps: RefCell::new(Vec::new()),
            supported_event_names: RefCell::new(Vec::new()),
            presentation_feedback_index: Cell::new(-1),
            composition_start_index: Cell::new(-1),
            writes_done_index: Cell::new(-1),
            presentation_flags: Cell::new(0),
            swap_info_queue: RefCell::new(VecDeque::new()),
            vsync_enabled: Cell::new(true),
            presentation_helper: RefCell::new(None),
        }
    }

    /// The presentation helper, `presentation_helper()` in C++. It is `None`
    /// before the surface is initialized and after it is destroyed.
    pub fn presentation_helper(&self) -> Ref<'_, Option<Box<dyn PresentationHelper>>> {
        self.presentation_helper.borrow()
    }

    /// The EGL surface handle, `EGL_NO_SURFACE` when there is none.
    fn surface_handle(&self) -> EglSurface {
        self.surface.get()
    }

    fn egl(&self) -> &dyn EglDisplayApi {
        self.base.display().as_ref()
    }

    /// `NativeViewGLSurfaceEGL::InitializeNativeWindow()`. Nothing is needed
    /// on Linux.
    pub fn initialize_native_window(&self) -> bool {
        true
    }

    /// `CreateVsyncProviderInternal()`, which returns null in the base class.
    /// The platform subclasses are not in this slice.
    fn create_vsync_provider_internal(&self) -> Option<Box<dyn VSyncProvider>> {
        None
    }

    /// `NativeViewGLSurfaceEGL::Initialize(format)`.
    fn initialize_impl(&self, format: GlSurfaceFormat) -> bool {
        // DCHECK(!surface_)
        self.base.set_format(format);

        if self.egl().egl_display() == EGL_NO_DISPLAY {
            return false;
        }

        // We need to make sure that window_ is correctly initialized with all
        // the platform-dependant quirks, if any, before creating the surface.
        if !self.initialize_native_window() {
            return false;
        }

        let config = self.get_config_value();
        if config == EGL_NO_CONFIG {
            return false;
        }

        let display = self.egl();
        let mut egl_window_attributes: Vec<EglInt> = Vec::new();

        if display.supports(EglExtension::AngleWindowFixedSize) && self.enable_fixed_size_angle {
            let size = self.size.get();
            egl_window_attributes.extend([
                EGL_FIXED_SIZE_ANGLE,
                EGL_TRUE,
                EGL_WIDTH,
                size.width(),
                EGL_HEIGHT,
                size.height(),
            ]);
        }

        if display.supports(EglExtension::NvPostSubBuffer) {
            egl_window_attributes.push(EGL_POST_SUB_BUFFER_SUPPORTED_NV);
            egl_window_attributes.push(EGL_TRUE);
        }

        if display.supports(EglExtension::AngleSurfaceOrientation) {
            // C++ reads the attribute into an uninitialized value when the query
            // fails. Here the value is 0, which is not the inverted orientation.
            let attrib = display
                .get_config_attrib(config, EGL_OPTIMAL_SURFACE_ORIENTATION_ANGLE)
                .unwrap_or(0);
            self.surface_origin
                .set(if attrib == EGL_SURFACE_ORIENTATION_INVERT_Y_ANGLE {
                    SurfaceOrigin::TopLeft
                } else {
                    SurfaceOrigin::BottomLeft
                });
        }

        if self.surface_origin.get() == SurfaceOrigin::TopLeft {
            egl_window_attributes.push(EGL_SURFACE_ORIENTATION_ANGLE);
            egl_window_attributes.push(EGL_SURFACE_ORIENTATION_INVERT_Y_ANGLE);
        }

        // Note that COLORSPACE_LINEAR refers to the sRGB color space, but
        // without opting into sRGB blending. It is equivalent to
        // COLORSPACE_SRGB with Disable(FRAMEBUFFER_SRGB).
        if display.supports(EglExtension::KhrGlColorspace) {
            egl_window_attributes.push(EGL_GL_COLORSPACE_KHR);
            egl_window_attributes.push(EGL_GL_COLORSPACE_LINEAR_KHR);
        }

        egl_window_attributes.push(EGL_NONE);
        // Create a surface for the native window.
        let surface = display.create_window_surface(config, self.window, &egl_window_attributes);
        self.surface.set(surface);

        if surface == EGL_NO_SURFACE {
            // C++ logs `eglCreateWindowSurface failed`.
            GlSurface::destroy(self);
            return false;
        }

        self.supports_swap_buffer_with_damage
            .set(display.supports(EglExtension::KhrSwapBuffersWithDamage));

        // The internal provider is decided the first time. See lib.rs.
        if self.vsync_provider_internal.get().is_none() {
            let internal = if self.vsync_provider_external.is_some() {
                None
            } else if EglSyncControlHooks::is_supported(
                self.services.sync_control_vsync_base_is_supported(),
                display,
            ) {
                let hooks =
                    EglSyncControlHooks::new(self.base.display().clone(), self.surface.clone());
                Some(self.services.create_sync_control_vsync_provider(
                    hooks,
                    self.create_vsync_provider_internal(),
                ))
            } else {
                self.create_vsync_provider_internal()
            };
            let _ = self.vsync_provider_internal.set(internal);
        }

        let helper = self
            .services
            .create_presentation_helper(self.get_vsync_provider());
        let old_helper = self.presentation_helper.replace(Some(helper));
        drop(old_helper);
        true
    }

    /// `GLSurfaceEGL::GetConfig()` for this surface: not offscreen, not
    /// surfaceless, and no video encoder input.
    fn get_config_value(&self) -> EglConfig {
        self.base.get_config(false, false, false)
    }

    /// `NativeViewGLSurfaceEGL::SetEnableSwapTimestamps()`.
    fn set_enable_swap_timestamps_impl(&self) {
        let display = self.egl();
        let surface = self.surface_handle();

        // If frame timestamps are supported, set the proper attribute to enable
        // the feature and then cache the timestamps supported by the underlying
        // implementation. EGL_DISPLAY_PRESENT_TIME_ANDROID support, in particular,
        // is spotty. Clear the supported timestamps here to protect against
        // Initialize() being called twice.
        self.supported_egl_timestamps.borrow_mut().clear();
        self.supported_event_names.borrow_mut().clear();
        self.presentation_feedback_index.set(-1);
        self.composition_start_index.set(-1);

        display.surface_attrib(surface, EGL_TIMESTAMPS_ANDROID, EGL_TRUE);

        // Check if egl composite interval is supported or not. If not then
        // return. Else check which other timestamps are supported.
        if !display.get_compositor_timing_supported(surface, EGL_COMPOSITE_INTERVAL_ANDROID) {
            return;
        }

        for (egl_name, name) in ALL_TIMESTAMPS {
            if !display.get_frame_timestamp_supported(surface, egl_name) {
                continue;
            }

            // For presentation feedback, prefer the actual scan out time, but
            // fallback to SurfaceFlinger's composite time since some devices
            // don't support the former.
            let index = self.supported_egl_timestamps.borrow().len() as i32;
            match egl_name {
                EGL_FIRST_COMPOSITION_START_TIME_ANDROID => {
                    // Value of presentation_feedback_index_ relies on the order
                    // of all_timestamps.
                    self.presentation_feedback_index.set(index);
                    self.composition_start_index.set(index);
                    self.presentation_flags.set(0);
                }
                EGL_DISPLAY_PRESENT_TIME_ANDROID => {
                    self.presentation_feedback_index.set(index);
                    self.presentation_flags.set(VSYNC | HW_COMPLETION);
                }
                EGL_RENDERING_COMPLETE_TIME_ANDROID => {
                    self.writes_done_index.set(index);
                }
                _ => {}
            }

            // Stored in separate vectors so we can pass the egl timestamps
            // directly to the EGL functions.
            self.supported_egl_timestamps.borrow_mut().push(egl_name);
            self.supported_event_names.borrow_mut().push(name);
        }

        self.use_egl_timestamps
            .set(!self.supported_egl_timestamps.borrow().is_empty());

        // Recreate the presentation helper here to make sure egl_timestamp_client_
        // in |presentation_helper_| is initialized after |use_egl_timestamp_| is
        // initialized.
        let helper = self
            .services
            .create_presentation_helper(self.get_vsync_provider());
        // The old helper is dropped after the cell is no longer borrowed.
        let old_helper = self.presentation_helper.replace(Some(helper));
        drop(old_helper);
    }

    /// `NativeViewGLSurfaceEGL::UpdateSwapEvents`. The trace events of
    /// `TraceSwapEvents` are not ported.
    fn update_swap_events(&self, new_frame_id: u64, new_frame_id_is_valid: bool) {
        // Queue info for the frame just swapped.
        self.swap_info_queue.borrow_mut().push_back(SwapInfo {
            frame_id_is_valid: new_frame_id_is_valid,
            frame_id: new_frame_id,
        });

        // Make sure we have a frame old enough that all it's timstamps should be
        // available by now.
        if self.swap_info_queue.borrow().len() <= FRAMES_AGO_TO_GET_SERVER_TIMESTAMPS {
            return;
        }

        // Pop the oldest frame. Its timestamps are traced by the C++
        // `TraceSwapEvents` when the trace category is enabled, and that is not
        // ported.
        let _ = self.swap_info_queue.borrow_mut().pop_front();
    }

    /// `NativeViewGLSurfaceEGL::SwapBuffers`.
    fn swap_buffers_impl(&self, callback: PresentationCallback) -> SwapResult {
        let display = self.egl();
        let surface = self.surface_handle();

        let mut new_frame_id: u64 = 0;
        let mut new_frame_id_is_valid = true;
        if self.use_egl_timestamps.get() {
            match display.get_next_frame_id(surface) {
                Some(frame_id) => new_frame_id = frame_id,
                None => new_frame_id_is_valid = false,
            }
        }
        if !new_frame_id_is_valid {
            // C++ stores -1 in the unsigned frame id.
            new_frame_id = u64::MAX;
        }

        let helper_guard = self.presentation_helper.borrow();
        let mut scoped_swap_buffers =
            ScopedSwapBuffers::new(helper_guard.as_deref(), callback, new_frame_id);

        if !display.swap_buffers(surface) {
            // C++ logs `eglSwapBuffers failed`.
            scoped_swap_buffers.set_result(SwapResult::SwapFailed);
        } else if self.use_egl_timestamps.get() {
            self.update_swap_events(new_frame_id, new_frame_id_is_valid);
        }

        scoped_swap_buffers.result()
    }

    /// `NativeViewGLSurfaceEGL::SwapBuffersWithDamage`, which is protected in
    /// C++ for the platform subclasses. `rects` holds four values per rectangle.
    pub fn swap_buffers_with_damage(
        &self,
        rects: &[EglInt],
        callback: PresentationCallback,
    ) -> SwapResult {
        // DCHECK(supports_swap_buffer_with_damage_)
        let helper_guard = self.presentation_helper.borrow();
        // The two-argument C++ `ScopedSwapBuffers` passes frame id -1, so the
        // frame has no id, as the swap without damage does when it is invalid.
        let mut scoped_swap_buffers =
            ScopedSwapBuffers::new(helper_guard.as_deref(), callback, u64::MAX);

        let num_rects = (rects.len() / 4) as EglInt;
        if !self
            .egl()
            .swap_buffers_with_damage(self.surface_handle(), rects, num_rects)
        {
            // C++ logs `eglSwapBuffersWithDamageKHR failed`.
            scoped_swap_buffers.set_result(SwapResult::SwapFailed);
        }
        scoped_swap_buffers.result()
    }

    /// `NativeViewGLSurfaceEGL::GetFrameTimestampInfoIfAvailable`.
    fn get_frame_timestamp_info_impl(
        &self,
        presentation_time: &mut TimeTicks,
        composite_interval: &mut TimeDelta,
        writes_done_time: &mut TimeTicks,
        presentation_flags: &mut u32,
        frame_id: i32,
    ) -> bool {
        let display = self.egl();
        let surface = self.surface_handle();

        // Get the composite interval. If an error is generated, we will treat it
        // as a frame done for timestamp reporting purpose.
        *presentation_flags = 0;
        let Some(composite_interval_ns) =
            display.get_compositor_timing(surface, EGL_COMPOSITE_INTERVAL_ANDROID)
        else {
            *composite_interval = nanoseconds(1_000_000_000 / 60);
            // If we couldn't get the correct presentation time due to some
            // errors, return the current time.
            *presentation_time = self.services.now_ticks();
            return true;
        };

        // If the composite interval is pending, the frame is not yet done.
        if composite_interval_ns == EGL_TIMESTAMP_PENDING_ANDROID {
            return false;
        }
        // DCHECK_GT(composite_interval_ns, 0)
        *composite_interval = nanoseconds(composite_interval_ns);

        // Get the all available timestamps for the frame. If a frame is invalid
        // or an error is generated, we will treat it as a frame done for timestamp
        // reporting purpose.
        //
        // Some buggy drivers return the invalid timestamp 0 from
        // eglGetFrameTimestampsANDROID, even though the spec says they must not.
        // That is handled by setting the presentation time to TimeTicks::Now()
        // (snapped to the next vsync) instead of 0.
        let names: Vec<EglInt> = self.supported_egl_timestamps.borrow().clone();
        let mut egl_timestamps = vec![EGL_TIMESTAMP_INVALID_ANDROID; names.len()];
        if frame_id < 0 {
            *presentation_time = self.services.now_ticks();
            return true;
        }
        match display.get_frame_timestamps(surface, frame_id as u64, &names) {
            Some(values) => egl_timestamps = values,
            None => {
                // If we couldn't get the correct presentation time due to some
                // errors, return the current time.
                *presentation_time = self.services.now_ticks();
                return true;
            }
        }

        // The indices are positions in the list. C++ reads them without a check,
        // and their DCHECKs say they are not negative. A missing position is
        // read as invalid here.
        let timestamp_at = |index: i32| -> i64 {
            usize::try_from(index)
                .ok()
                .and_then(|index| egl_timestamps.get(index).copied())
                .unwrap_or(EGL_TIMESTAMP_INVALID_ANDROID)
        };

        // Get the presentation time.
        let mut presentation_time_ns = timestamp_at(self.presentation_feedback_index.get());

        // If the presentation time is pending, the frame is not yet done.
        if presentation_time_ns == EGL_TIMESTAMP_PENDING_ANDROID {
            return false;
        }
        if presentation_time_ns == EGL_TIMESTAMP_INVALID_ANDROID {
            presentation_time_ns = timestamp_at(self.composition_start_index.get());
            if presentation_time_ns == EGL_TIMESTAMP_INVALID_ANDROID
                || presentation_time_ns == EGL_TIMESTAMP_PENDING_ANDROID
            {
                *presentation_time = self.services.now_ticks();
            } else {
                *presentation_time = ticks_from_nanoseconds(presentation_time_ns);
            }
        } else {
            *presentation_time = ticks_from_nanoseconds(presentation_time_ns);
            *presentation_flags = self.presentation_flags.get();
        }

        // Get the WritesDone time if available, otherwise set to a null
        // TimeTicks.
        let writes_done_time_ns = timestamp_at(self.writes_done_index.get());
        if writes_done_time_ns == EGL_TIMESTAMP_INVALID_ANDROID
            || writes_done_time_ns == EGL_TIMESTAMP_PENDING_ANDROID
        {
            *writes_done_time = TimeTicks::default();
        } else {
            *writes_done_time = ticks_from_nanoseconds(writes_done_time_ns);
        }

        true
    }

    /// `NativeViewGLSurfaceEGL::GetSize()`. A failed query gives an empty size.
    fn query_size(&self) -> Size {
        let display = self.egl();
        let surface = self.surface_handle();
        let Some(width) = display.query_surface(surface, EGL_WIDTH) else {
            // C++ logs `eglQuerySurface failed`.
            return Size::default();
        };
        let Some(height) = display.query_surface(surface, EGL_HEIGHT) else {
            return Size::default();
        };
        Size::new(width, height)
    }

    /// `NativeViewGLSurfaceEGL::SetVSyncEnabled(enabled)`.
    fn set_vsync_enabled_impl(&self, enabled: bool) {
        self.vsync_enabled.set(enabled);
        if !self.egl().swap_interval(if enabled { 1 } else { 0 }) {
            // C++ logs `eglSwapInterval failed`.
        }
    }

    /// The `Resize` and `Recreate` of C++ share this: release the context from
    /// the surface, destroy and initialize the surface again, and make the
    /// context current again. Then the vsync and the timestamps are set.
    fn reinitialize_current(&self) -> bool {
        let Some(context) = GlContext::get_current() else {
            return false;
        };
        let Some(surface) = get_current_surface() else {
            return false;
        };
        let bridge = as_context_surface(&surface);
        context.release_current(Some(&bridge));
        GlSurface::destroy(self);
        if !self.initialize_impl(self.base.get_format()) {
            return false;
        }
        if !context.make_current(&bridge) {
            return false;
        }
        self.set_vsync_enabled_impl(self.vsync_enabled.get());
        if self.use_egl_timestamps.get() {
            self.egl()
                .surface_attrib(self.surface_handle(), EGL_TIMESTAMPS_ANDROID, EGL_TRUE);
        }
        true
    }
}

impl Drop for NativeViewGlSurfaceEgl {
    fn drop(&mut self) {
        // InvalidateWeakPtrs should be called from the concrete dtors.
        self.base.surface_base().invalidate_weak_ptrs();
        GlSurface::destroy(self);
    }
}

impl GlSurface for NativeViewGlSurfaceEgl {
    fn surface_base(&self) -> &GlSurfaceBase {
        self.base.surface_base()
    }

    fn initialize_with_format(&self, format: GlSurfaceFormat) -> bool {
        self.initialize_impl(format)
    }

    fn destroy(&self) {
        // The helper is taken out before it is dropped, so that the code that
        // runs in its drop does not run while the cell is borrowed.
        let helper = self.presentation_helper.take();
        drop(helper);
        // C++ also sets vsync_provider_internal_ to null here. See lib.rs.

        let surface = self.surface_handle();
        if surface != EGL_NO_SURFACE {
            if !self.egl().destroy_surface(surface) {
                // C++ logs `eglDestroySurface failed`.
            }
            self.surface.set(EGL_NO_SURFACE);
        }
    }

    fn resize(
        &self,
        size: Size,
        _scale_factor: f32,
        _color_space: &ColorSpace,
        _has_alpha: bool,
    ) -> bool {
        if size == self.query_size() {
            return true;
        }
        self.size.set(size);
        let Some(context) = GlContext::get_current() else {
            return false;
        };
        let Some(surface) = get_current_surface() else {
            return false;
        };
        let bridge = as_context_surface(&surface);
        context.release_current(Some(&bridge));
        GlSurface::destroy(self);
        if !self.initialize_impl(self.base.get_format()) {
            // C++ logs `Failed to resize window.`
            return false;
        }
        if !context.make_current(&bridge) {
            return false;
        }
        self.set_vsync_enabled_impl(self.vsync_enabled.get());
        if self.use_egl_timestamps.get() {
            self.egl()
                .surface_attrib(self.surface_handle(), EGL_TIMESTAMPS_ANDROID, EGL_TRUE);
        }
        true
    }

    fn recreate(&self) -> bool {
        self.reinitialize_current()
    }

    fn is_offscreen(&self) -> bool {
        false
    }

    fn swap_buffers(&self, callback: PresentationCallback, _data: FrameData) -> SwapResult {
        self.swap_buffers_impl(callback)
    }

    fn get_size(&self) -> Size {
        self.query_size()
    }

    fn get_handle(&self) -> Option<usize> {
        match self.surface_handle() {
            EGL_NO_SURFACE => None,
            surface => Some(surface),
        }
    }

    fn on_make_current(&self, context: &GlContext) -> bool {
        if let Some(helper) = self.presentation_helper.borrow().as_deref() {
            helper.on_make_current(context, self);
        }
        // GLSurfaceEGL::OnMakeCurrent is the base class's, which returns true.
        true
    }

    fn get_gl_display(&self) -> Option<Rc<dyn GlDisplay>> {
        Some(self.base.get_gl_display())
    }

    fn get_config(&self) -> Option<usize> {
        match self.get_config_value() {
            EGL_NO_CONFIG => None,
            config => Some(config),
        }
    }

    fn get_format(&self) -> GlSurfaceFormat {
        self.base.get_format()
    }

    fn get_vsync_provider(&self) -> Option<&dyn VSyncProvider> {
        match &self.vsync_provider_external {
            Some(provider) => Some(provider.as_ref()),
            None => self
                .vsync_provider_internal
                .get()
                .and_then(|provider| provider.as_deref()),
        }
    }

    fn set_vsync_enabled(&self, enabled: bool) {
        self.set_vsync_enabled_impl(enabled);
    }

    fn get_origin(&self) -> SurfaceOrigin {
        self.surface_origin.get()
    }

    fn supports_swap_timestamps(&self) -> bool {
        self.egl().supports(EglExtension::AndroidGetFrameTimestamps)
    }

    fn set_enable_swap_timestamps(&self) {
        self.set_enable_swap_timestamps_impl();
    }

    fn get_egl_timestamp_client(&self) -> Option<&dyn EglTimestampClient> {
        // This is used by GLSurfacePresentationHelper, which is a member of this
        // surface. Its `this` lives longer than the helper.
        Some(self)
    }
}

impl EglTimestampClient for NativeViewGlSurfaceEgl {
    fn is_egl_timestamp_supported(&self) -> bool {
        self.use_egl_timestamps.get()
    }

    fn get_frame_timestamp_info_if_available(
        &self,
        presentation_time: &mut TimeTicks,
        composite_interval: &mut TimeDelta,
        writes_done_time: &mut TimeTicks,
        presentation_flags: &mut u32,
        frame_id: i32,
    ) -> bool {
        self.get_frame_timestamp_info_impl(
            presentation_time,
            composite_interval,
            writes_done_time,
            presentation_flags,
            frame_id,
        )
    }
}

/// `PbufferGLSurfaceEGL`: an offscreen EGL pbuffer surface of a given size.
pub struct PbufferGlSurfaceEgl {
    base: GlSurfaceEgl,
    size: Cell<Size>,
    surface: Cell<EglSurface>,
}

impl PbufferGlSurfaceEgl {
    /// `PbufferGLSurfaceEGL(display, size)`. A size with no area becomes 1x1,
    /// because some implementations do not allow an empty pbuffer.
    ///
    /// # Panics
    ///
    /// Panics when the area overflows `int`. C++ `GetArea()` is a `CHECK`.
    pub fn new(display: Rc<dyn EglDisplayApi>, size: Size) -> Self {
        let mut size = size;
        let area = size.get_checked_area();
        assert!(area.is_some(), "the area of the pbuffer size overflows int");
        if area == Some(0) {
            size.set_size(1, 1);
        }
        Self {
            base: GlSurfaceEgl::new(display),
            size: Cell::new(size),
            surface: Cell::new(EGL_NO_SURFACE),
        }
    }

    fn egl(&self) -> &dyn EglDisplayApi {
        self.base.display().as_ref()
    }
}

impl Drop for PbufferGlSurfaceEgl {
    fn drop(&mut self) {
        self.base.surface_base().invalidate_weak_ptrs();
        GlSurface::destroy(self);
    }
}

impl GlSurface for PbufferGlSurfaceEgl {
    fn surface_base(&self) -> &GlSurfaceBase {
        self.base.surface_base()
    }

    fn initialize_with_format(&self, format: GlSurfaceFormat) -> bool {
        let display = self.egl();
        if display.egl_display() == EGL_NO_DISPLAY {
            return false;
        }

        if self.base.get_config(false, true, false) == EGL_NO_CONFIG {
            return false;
        }

        let old_surface = self.surface.get();

        // The format is set after the config is chosen, as in C++, so the
        // config comes from the old format.
        self.base.set_format(format);

        // Allocate the new pbuffer surface before freeing the old one to ensure
        // they have different addresses. If they have the same address then a
        // future call to MakeCurrent might early out because it appears the
        // current context and surface have not changed.
        let size = self.size.get();
        let mut pbuffer_attribs: Vec<EglInt> =
            vec![EGL_WIDTH, size.width(), EGL_HEIGHT, size.height()];

        // Enable robust resource init when using SwANGLE.
        if is_software_gl_implementation(get_gl_implementation_parts())
            && display.supports(EglExtension::AngleRobustResourceInitialization)
        {
            pbuffer_attribs.push(EGL_ROBUST_RESOURCE_INITIALIZATION_ANGLE);
            pbuffer_attribs.push(EGL_TRUE);
        }

        // Append final EGL_NONE to signal the pbuffer attributes are finished.
        pbuffer_attribs.push(EGL_NONE);
        pbuffer_attribs.push(EGL_NONE);

        let config = self.base.get_config(false, true, false);
        let new_surface = display.create_pbuffer_surface(config, &pbuffer_attribs);
        if new_surface == EGL_NO_SURFACE {
            // C++ logs `eglCreatePbufferSurface failed`.
            return false;
        }

        if old_surface != EGL_NO_SURFACE {
            let _ = display.destroy_surface(old_surface);
        }

        self.surface.set(new_surface);
        true
    }

    fn destroy(&self) {
        let surface = self.surface.get();
        if surface != EGL_NO_SURFACE {
            if !self.egl().destroy_surface(surface) {
                // C++ logs `eglDestroySurface failed`.
            }
            self.surface.set(EGL_NO_SURFACE);
        }
    }

    fn is_offscreen(&self) -> bool {
        true
    }

    fn swap_buffers(&self, callback: PresentationCallback, _data: FrameData) -> SwapResult {
        // C++ is `NOTREACHED()` here: a pbuffer has no swap. It is not run, and
        // the swap fails.
        drop(callback);
        SwapResult::SwapFailed
    }

    fn get_size(&self) -> Size {
        self.size.get()
    }

    fn resize(
        &self,
        size: Size,
        _scale_factor: f32,
        _color_space: &ColorSpace,
        _has_alpha: bool,
    ) -> bool {
        if size == self.size.get() {
            return true;
        }

        self.size.set(size);

        let Some(context) = GlContext::get_current() else {
            return false;
        };
        let Some(surface) = get_current_surface() else {
            return false;
        };
        let bridge = as_context_surface(&surface);
        context.release_current(Some(&bridge));

        if !self.initialize_with_format(self.base.get_format()) {
            // C++ logs `Failed to resize pbuffer.`
            return false;
        }

        if !context.make_current(&bridge) {
            return false;
        }

        true
    }

    fn get_handle(&self) -> Option<usize> {
        match self.surface.get() {
            EGL_NO_SURFACE => None,
            surface => Some(surface),
        }
    }

    fn get_share_handle(&self) -> Option<usize> {
        let display = self.egl();
        if !display.supports(EglExtension::AngleQuerySurfacePointer) {
            return None;
        }
        if !display.supports(EglExtension::AngleSurfaceD3dTexture2dShareHandle) {
            return None;
        }
        display.query_surface_pointer(self.surface.get(), EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE)
    }

    fn get_format(&self) -> GlSurfaceFormat {
        self.base.get_format()
    }

    fn get_gl_display(&self) -> Option<Rc<dyn GlDisplay>> {
        Some(self.base.get_gl_display())
    }

    fn get_config(&self) -> Option<usize> {
        match self.base.get_config(false, true, false) {
            EGL_NO_CONFIG => None,
            config => Some(config),
        }
    }
}

/// `SurfacelessEGL`: an offscreen surface with no EGL surface, used when the
/// platform has `EGL_KHR_surfaceless_context`.
pub struct SurfacelessEgl {
    base: GlSurfaceEgl,
    size: Cell<Size>,
}

impl SurfacelessEgl {
    /// `SurfacelessEGL(display, size)`.
    pub fn new(display: Rc<dyn EglDisplayApi>, size: Size) -> Self {
        Self {
            base: GlSurfaceEgl::new(display),
            size: Cell::new(size),
        }
    }
}

impl Drop for SurfacelessEgl {
    fn drop(&mut self) {
        self.base.surface_base().invalidate_weak_ptrs();
    }
}

impl GlSurface for SurfacelessEgl {
    fn surface_base(&self) -> &GlSurfaceBase {
        self.base.surface_base()
    }

    fn initialize_with_format(&self, format: GlSurfaceFormat) -> bool {
        self.base.set_format(format);
        true
    }

    fn destroy(&self) {}

    fn is_offscreen(&self) -> bool {
        true
    }

    fn is_surfaceless(&self) -> bool {
        true
    }

    fn swap_buffers(&self, callback: PresentationCallback, _data: FrameData) -> SwapResult {
        // C++ logs `Attempted to call SwapBuffers with SurfacelessEGL.`
        drop(callback);
        SwapResult::SwapFailed
    }

    fn get_size(&self) -> Size {
        self.size.get()
    }

    fn resize(
        &self,
        size: Size,
        _scale_factor: f32,
        _color_space: &ColorSpace,
        _has_alpha: bool,
    ) -> bool {
        self.size.set(size);
        true
    }

    fn get_handle(&self) -> Option<usize> {
        // EGL_NO_SURFACE.
        None
    }

    fn get_share_handle(&self) -> Option<usize> {
        None
    }

    fn get_format(&self) -> GlSurfaceFormat {
        self.base.get_format()
    }

    fn get_gl_display(&self) -> Option<Rc<dyn GlDisplay>> {
        Some(self.base.get_gl_display())
    }

    fn get_config(&self) -> Option<usize> {
        match self.base.get_config(true, true, false) {
            EGL_NO_CONFIG => None,
            config => Some(config),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A presentation helper that records the swaps that start and end.
    #[derive(Default)]
    struct RecordingHelper {
        started: RefCell<Vec<u64>>,
        ended: RefCell<Vec<SwapResult>>,
    }

    impl PresentationHelper for RecordingHelper {
        fn on_make_current(&self, _context: &GlContext, _surface: &dyn GlSurface) {}

        fn pre_swap_buffers(&self, _callback: PresentationCallback, frame_id: u64) {
            self.started.borrow_mut().push(frame_id);
        }

        fn post_swap_buffers(&self, result: SwapResult) {
            self.ended.borrow_mut().push(result);
        }
    }

    #[test]
    fn damage_swap_starts_with_the_frame_id_minus_one() {
        // The C++ two-argument constructor passes frame id -1, which is
        // `u64::MAX` here. A frame id of 0 would be a real frame.
        let helper = RecordingHelper::default();
        let callback: PresentationCallback = Box::new(|_| {});
        let mut swap = ScopedSwapBuffers::new(Some(&helper), callback, u64::MAX);
        swap.set_result(SwapResult::SwapFailed);
        assert_eq!(swap.result(), SwapResult::SwapFailed);
        drop(swap);
        assert_eq!(helper.started.borrow().as_slice(), [u64::MAX]);
        assert_eq!(helper.ended.borrow().as_slice(), [SwapResult::SwapFailed]);
    }

    #[test]
    fn swap_starts_with_swap_ack_and_no_helper_runs_nothing() {
        let swap = ScopedSwapBuffers::new(None, Box::new(|_| {}), 0);
        assert_eq!(swap.result(), SwapResult::SwapAck);
    }
}
