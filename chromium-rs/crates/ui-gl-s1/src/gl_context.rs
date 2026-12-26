// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_context.h` and `ui/gl/gl_context.cc`: a GL context, and its
//! platform-specific part.
//!
//! C++ has the base class `GLContext` and the subclasses that implement the
//! pure virtual methods. Here the base is [`GlContext`], which owns the state,
//! and the subclass is a `Box<dyn GlContextImpl>`. The default methods of
//! [`GlContextImpl`] are the base class's own virtual implementations.
//!
//! Everything outside this slice is supplied by the caller through
//! [`GlPlatform`] and the traits of `gl_bindings`, `gl_display` and
//! `gl_state_restorer`. Those are the GL function tables, the platform's
//! function lookup, the command line and the GL implementation in use. Surfaces
//! are [`GlSurface`]. The thread-local state of `GLSurface::GetCurrent` is kept
//! in this file, because the context needs it.
//!
//! Differences from the C++:
//! - Objects are shared through `Rc`, and the C++ raw pointers are `Weak`
//!   pointers. `GetCurrent` returns the context that is current, if it is still
//!   alive.
//! - `GetExtensions` returns an owned set of strings. The C++ set borrows
//!   strings that the context owns, which Rust cannot express.
//! - `CreateGPUTimingClient` is [`GlContext::create_gpu_timing_client`]. The
//!   GL calls of the timers are the caller's [`GpuTimingGl`], and the CPU clock
//!   is a `Clock`. The C++ override in `GLContextReal` is the only override,
//!   so the base class method is the context's own.
//! - `AsGLContextEGL` is [`GlContext::as_gl_context_egl`]. The class
//!   `GLContextEGL` is in `gl_context_egl.h`, which is not in this slice, so the
//!   trait [`GlContextEgl`] has no methods here.
//! - `MakeCurrent` records `GPU.ANGLECanEmulateGLES3` through
//!   [`GlPlatform::record_boolean_histogram`]. The C++ records it through
//!   `base::UmaHistogramBoolean`, which the platform supplies here.
//! - The `DCHECK`s are not ported.
//! - `LOG(FATAL)` of an invalid version string is an error from
//!   `GenerateGLVersionInfo`, which `GetVersionInfo` reports as `None`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

use chromium_base::command_line::CommandLine;
use chromium_base::time::Clock;

use crate::gpu_timing::{create_gpu_timing, GpuTimingClient, GpuTimingGl, GpuTimingImpl};
use chromium_base::observers::ObserverList;
use ui_gfx_s1::extension_set::ExtensionSet;

use crate::gl_bindings::{DriverGlBindings, GlApi, RealGlApi};
use crate::gl_display::GlDisplayEgl;
use crate::gl_implementation_wrapper::GlImplementationWrapper;
use crate::gl_share_group::GlShareGroup;
use crate::gl_state_restorer::GlStateRestorer;
use crate::gl_version_info::{GlVersionInfo, InvalidVersionStringError};

/// `GL_NO_ERROR`.
pub const GL_NO_ERROR: u32 = 0;
/// `GL_VERSION`.
const GL_VERSION: u32 = 0x1F02;
/// `GL_RENDERER`.
const GL_RENDERER: u32 = 0x1F01;

/// The extensions of a context, as owned strings.
pub type OwnedExtensions = BTreeSet<String>;

/// Makes an [`ExtensionSet`] that borrows the owned strings.
pub fn extension_set_of(extensions: &OwnedExtensions) -> ExtensionSet<'_> {
    extensions.iter().map(String::as_str).collect()
}

/// The GL implementation in use. C++ has `GetGLImplementation()` in
/// `gl_implementation.h`, which is not in this slice. These are the values that
/// this file uses. The others are `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlImplementation {
    EglGles2,
    EglAngle,
    MockGl,
    StubGl,
    Other,
}

/// Where available, a GL context priority, for devices that support it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContextPriority {
    Low,
    #[default]
    Medium,
    High,
}

/// The group number for ANGLE context virtualization. Contexts that do not
/// name a group use the default group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AngleContextVirtualizationGroup {
    #[default]
    Default = -1,
    DrDc = 1,
    GlImageProcessor = 2,
    WebViewRenderThread = 3,
    AndroidVideoEncoder = 4,
    GraphiteDawnSharedContext = 5,
}

impl AngleContextVirtualizationGroup {
    /// `kMax`.
    pub const MAX: AngleContextVirtualizationGroup =
        AngleContextVirtualizationGroup::GraphiteDawnSharedContext;
}

/// The attributes of a GL context. The defaults are the C++ defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlContextAttribs {
    pub gpu_preference: crate::gpu_preference::GpuPreference,
    pub webgl_compatibility_context: bool,
    pub global_texture_share_group: bool,
    pub global_semaphore_share_group: bool,
    pub robust_resource_initialization: bool,
    pub robust_buffer_access: bool,
    pub client_major_es_version: i32,
    pub client_minor_es_version: i32,
    pub allow_es_version_fallback: bool,
    pub can_skip_validation: bool,
    /// Asks ANGLE to pass shaders to the driver unaltered, if it supports that.
    pub passthrough_shaders: bool,
    /// Sets the reset strategy to lose the context on reset, when supported.
    pub lose_context_on_reset: bool,
    /// Creates the ANGLE context from the current native EGL context.
    pub angle_create_from_external_context: bool,
    pub allow_client_arrays: bool,
    /// Hardens a non-WebGL context in case the renderer is compromised.
    pub hardened_context: bool,
    /// Creates a context with all extensions enabled by default.
    pub enable_all_extensions: bool,
    pub angle_context_virtualization_group_number: AngleContextVirtualizationGroup,
    pub context_priority: ContextPriority,
}

impl Default for GlContextAttribs {
    fn default() -> Self {
        Self {
            gpu_preference: crate::gpu_preference::GpuPreference::LowPower,
            webgl_compatibility_context: false,
            global_texture_share_group: false,
            global_semaphore_share_group: false,
            robust_resource_initialization: false,
            robust_buffer_access: false,
            client_major_es_version: 3,
            client_minor_es_version: 0,
            allow_es_version_fallback: true,
            can_skip_validation: false,
            passthrough_shaders: false,
            lose_context_on_reset: true,
            angle_create_from_external_context: false,
            allow_client_arrays: true,
            hardened_context: false,
            enable_all_extensions: true,
            angle_context_virtualization_group_number: AngleContextVirtualizationGroup::Default,
            context_priority: ContextPriority::Medium,
        }
    }
}

/// A GL surface, `GLSurface`. The methods the context calls are here. The
/// surface classes are not in this slice.
pub trait GlSurface {
    /// Returns `true` for an offscreen surface.
    fn is_offscreen(&self) -> bool;

    /// Returns `true` when this surface is the current one.
    fn is_current(&self) -> bool;

    /// `OnMakeCurrent`: called after a context is made current with this
    /// surface. Returns `false` when the surface cannot be made current.
    fn on_make_current(&self, context: &GlContext) -> bool;

    /// An id that is equal for the same surface and different for others.
    fn surface_id(&self) -> usize;
}

/// The observer of a context, `GLContext::GLContextObserver`.
pub trait GlContextObserver {
    /// Called for any observer when the context is marked lost.
    fn on_gl_context_lost(&self, context: &GlContext);

    /// Called for any observer when the context is about to be destroyed.
    fn on_gl_context_will_destroy(&self, context: &GlContext);
}

/// The platform: the parts of the GL stack that are not in this slice.
pub trait GlPlatform {
    /// The command line of the process, `CommandLine::ForCurrentProcess()`.
    fn command_line(&self) -> &CommandLine;

    /// The function that looks up GL functions by name.
    fn get_gl_proc_address(&self) -> crate::gl_bindings::GlGetProcAddressProc;

    /// A new, empty set of function pointers, `std::make_unique<DriverGL>()`.
    fn create_driver(&self) -> Box<dyn DriverGlBindings>;

    /// A new real GL API, `new RealGLApi`.
    fn create_real_gl_api(&self) -> Rc<dyn RealGlApi>;

    /// Wraps `api` with the tracing API, `GLTraceImplApi`.
    fn create_trace_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi>;

    /// Wraps `api` with the logging API, `GLLogImplApi`.
    fn create_log_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi>;

    /// `GetGLImplementation()`.
    fn current_implementation(&self) -> GlImplementation;

    /// `base::UmaHistogramBoolean(name, sample)`: records a boolean sample.
    fn record_boolean_histogram(&self, name: &str, sample: bool);
}

/// `GLContextEGL`: a context that EGL makes. Its class is in `gl_context_egl.h`,
/// which is not in this slice, so the trait has no methods here.
pub trait GlContextEgl {}

/// The platform-specific part of a context. C++ subclasses implement it. The
/// methods that have a body in C++ have a default here, which does what the
/// base class does.
pub trait GlContextImpl {
    /// Releases this context and `surface` as current on the thread. A `None`
    /// surface means the current surface is not important.
    fn release_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>);

    /// Returns `true` if this context and `surface` are current. A `None`
    /// surface means the current surface is not important.
    fn is_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) -> bool;

    /// The platform handle of the context, or `None` when there is none.
    fn get_handle(&self, context: &GlContext) -> Option<usize>;

    /// The extensions of the context. The context must be current.
    fn get_extensions(&self, context: &GlContext) -> OwnedExtensions;

    /// Forgets the extensions, so that they are read again.
    fn reset_extensions(&self, context: &GlContext);

    /// Makes this context and `surface` current.
    fn make_current_impl(&self, context: &GlContext, surface: &Rc<dyn GlSurface>) -> bool;

    /// Creates the platform context, compatible with `compatible_surface`.
    fn initialize_impl(
        &self,
        context: &GlContext,
        compatible_surface: &Rc<dyn GlSurface>,
        attribs: &GlContextAttribs,
    ) -> bool;

    /// Records that the context has become visible or invisible.
    fn set_visibility(&self, _context: &GlContext, _visibility: bool) {}

    /// Sets the current context and surface. The base class does the work.
    fn set_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) {
        context.base_set_current(surface);
    }

    /// The sticky graphics reset status. The base class reports no error.
    fn check_sticky_graphics_reset_status_impl(&self, _context: &GlContext) -> u32 {
        GL_NO_ERROR
    }

    /// Forces a virtual context to be no longer virtually current. Only virtual
    /// contexts have this, so the base class does nothing.
    fn force_release_virtually_current(&self, _context: &GlContext) {}

    /// The work of the destructor of the C++ subclass, which runs before that of
    /// `GLContext`. The base class has none.
    fn on_drop(&self, _context: &GlContext) {}

    /// The display of an EGL context, or `None` for other contexts.
    fn get_gl_display_egl(&self, _context: &GlContext) -> Option<Rc<dyn GlDisplayEgl>> {
        None
    }

    /// `AsGLContextEGL`: the context as an EGL context, or `None` for other
    /// contexts. The base class returns null.
    fn as_gl_context_egl(&self, _context: &GlContext) -> Option<Rc<dyn GlContextEgl>> {
        None
    }

    /// Whether the context can switch GPUs safely. Only OS X uses it, so the
    /// base class does nothing.
    fn set_safe_to_force_gpu_switch(&self, _context: &GlContext) {}

    /// Attempts to move the context to the GPU of its share group. The base
    /// class always succeeds.
    fn force_gpu_switch_if_needed(&self, _context: &GlContext) -> bool {
        true
    }

    /// Makes the real context unbind the FBO first. The base class does
    /// nothing.
    fn set_unbind_fbo_on_make_current(&self, _context: &GlContext) {}

    /// Returns `true` if `other` can share textures with `context`: it is the
    /// same context, or both are in one share group.
    fn can_share_textures_with_context(
        &self,
        context: &GlContext,
        other: Option<&GlContext>,
    ) -> bool {
        match other {
            None => false,
            Some(other) => {
                std::ptr::eq(context, other)
                    || Rc::ptr_eq(&context.share_group(), &other.share_group())
            }
        }
    }
}

// The thread-local state. In C++ these are `thread_local` pointers.

thread_local! {
    static CURRENT_CONTEXT: RefCell<Option<Weak<GlContext>>> = const { RefCell::new(None) };
    static CURRENT_REAL_CONTEXT: RefCell<Option<Weak<GlContext>>> = const { RefCell::new(None) };
    static CURRENT_SURFACE: RefCell<Option<Rc<dyn GlSurface>>> = const { RefCell::new(None) };
    static THREAD_LOCAL_CURRENT_GL: RefCell<Option<Rc<RefCell<CurrentGlOf>>>> =
        const { RefCell::new(None) };
}

/// `CurrentGL` of the GL API, driver and version.
pub type CurrentGlOf = crate::gl_bindings::CurrentGl<dyn GlApi, dyn DriverGlBindings>;

/// `GLSurface::GetCurrent()`: the current surface of the thread.
pub fn get_current_surface() -> Option<Rc<dyn GlSurface>> {
    CURRENT_SURFACE.with(|s| s.borrow().clone())
}

/// `GLSurface::ClearCurrent()`.
fn clear_current_surface() {
    CURRENT_SURFACE.with(|s| *s.borrow_mut() = None);
}

/// Makes `surface` the current surface of the thread.
fn set_current_surface(surface: &Rc<dyn GlSurface>) {
    CURRENT_SURFACE.with(|s| *s.borrow_mut() = Some(Rc::clone(surface)));
}

/// `SetThreadLocalCurrentGL`.
pub fn set_thread_local_current_gl(current: Option<Rc<RefCell<CurrentGlOf>>>) {
    THREAD_LOCAL_CURRENT_GL.with(|c| *c.borrow_mut() = current);
}

/// `GetThreadLocalCurrentGL`.
pub fn get_thread_local_current_gl() -> Option<Rc<RefCell<CurrentGlOf>>> {
    THREAD_LOCAL_CURRENT_GL.with(|c| c.borrow().clone())
}

/// Contexts that are alive. `GLContext::total_gl_contexts_`.
static TOTAL_GL_CONTEXTS: AtomicI32 = AtomicI32::new(0);

/// The numbers of contexts. Each context gets the next number.
static NEXT_CONTEXT_ID: AtomicUsize = AtomicUsize::new(1);

/// `GLContext`: the state of a GL context, with its platform part in `imp`.
pub struct GlContext {
    self_weak: Weak<GlContext>,
    context_id: usize,
    platform: Rc<dyn GlPlatform>,
    imp: Box<dyn GlContextImpl>,
    share_group: Rc<RefCell<GlShareGroup>>,
    disabled_gl_extensions: RefCell<String>,
    dynamic_bindings_initialized: Cell<bool>,
    driver_gl: RefCell<Option<Rc<dyn DriverGlBindings>>>,
    gl_api_wrapper: RefCell<Option<GlImplementationWrapper<dyn GlApi>>>,
    current_gl: RefCell<Option<Rc<RefCell<CurrentGlOf>>>>,
    real_gl_api: RefCell<Option<Rc<dyn RealGlApi>>>,
    current_virtual_context: RefCell<Option<Weak<GlContext>>>,
    state_dirtied_externally: Cell<bool>,
    state_restorer: RefCell<Option<Rc<dyn GlStateRestorer>>>,
    version_info: RefCell<Option<Rc<GlVersionInfo>>>,
    gpu_timing: RefCell<Option<Rc<GpuTimingImpl>>>,
    context_lost: Cell<bool>,
    default_surface: RefCell<Option<Rc<dyn GlSurface>>>,
    has_called_on_destroy: Cell<bool>,
    observer_list: ObserverList<dyn GlContextObserver>,
}

impl GlContext {
    /// `GLContext(GLShareGroup*)`. A `None` share group makes a new one. The
    /// platform part is `imp`.
    pub fn new(
        share_group: Option<Rc<RefCell<GlShareGroup>>>,
        platform: Rc<dyn GlPlatform>,
        imp: Box<dyn GlContextImpl>,
    ) -> Rc<GlContext> {
        let share_group = share_group.unwrap_or_default();
        let context_id = NEXT_CONTEXT_ID.fetch_add(1, Ordering::Relaxed);
        let context = Rc::new_cyclic(|weak| GlContext {
            self_weak: weak.clone(),
            context_id,
            platform,
            imp,
            share_group: Rc::clone(&share_group),
            disabled_gl_extensions: RefCell::new(String::new()),
            dynamic_bindings_initialized: Cell::new(false),
            driver_gl: RefCell::new(None),
            gl_api_wrapper: RefCell::new(None),
            current_gl: RefCell::new(None),
            real_gl_api: RefCell::new(None),
            current_virtual_context: RefCell::new(None),
            state_dirtied_externally: Cell::new(false),
            state_restorer: RefCell::new(None),
            version_info: RefCell::new(None),
            gpu_timing: RefCell::new(None),
            context_lost: Cell::new(false),
            default_surface: RefCell::new(None),
            has_called_on_destroy: Cell::new(false),
            observer_list: ObserverList::default(),
        });
        share_group
            .borrow_mut()
            .add_context(context_id, Rc::downgrade(&context));
        TOTAL_GL_CONTEXTS.fetch_add(1, Ordering::Relaxed);
        context
    }

    /// `TotalGLContexts()`: the number of contexts that are alive.
    pub fn total_gl_contexts() -> i32 {
        TOTAL_GL_CONTEXTS.load(Ordering::Relaxed)
    }

    /// The number that identifies this context in its share group.
    pub fn context_id(&self) -> usize {
        self.context_id
    }

    /// Initializes the context to be compatible with `compatible_surface`. An
    /// offscreen surface is kept as the default surface.
    pub fn initialize(
        &self,
        compatible_surface: &Rc<dyn GlSurface>,
        attribs: &GlContextAttribs,
    ) -> bool {
        if compatible_surface.is_offscreen() {
            *self.default_surface.borrow_mut() = Some(Rc::clone(compatible_surface));
        }
        self.imp.initialize_impl(self, compatible_surface, attribs)
    }

    /// Makes this context and `surface` current on this thread.
    pub fn make_current(&self, surface: &Rc<dyn GlSurface>) -> bool {
        if self.context_lost.get() {
            // C++ logs that the context is lost.
            return false;
        }
        if !self.imp.make_current_impl(self, surface) {
            return false;
        }
        self.record_angle_can_emulate_gles3_once();
        true
    }

    /// Records `GPU.ANGLECanEmulateGLES3` once per process, after the first
    /// successful `MakeCurrent`. It says whether the GL in use is at least
    /// GLES 3.0.
    fn record_angle_can_emulate_gles3_once(&self) {
        static RECORDED: AtomicBool = AtomicBool::new(false);
        if RECORDED.swap(true, Ordering::Relaxed) {
            return;
        }
        // The version is known once the context is current. An invalid version
        // string gives false here, where C++ would have ended the process.
        let can_emulate = self
            .get_version_info()
            .is_some_and(|info| info.is_at_least_gles(3, 0));
        self.platform
            .record_boolean_histogram("GPU.ANGLECanEmulateGLES3", can_emulate);
    }

    /// Makes this context current with its default surface.
    pub fn make_current_default(&self) -> bool {
        let surface = self.default_surface();
        match surface {
            Some(surface) => self.make_current(&surface),
            None => false,
        }
    }

    /// Returns a weak pointer to this context. It is invalid once the context
    /// is destroyed.
    pub fn as_weak_ptr(&self) -> Weak<GlContext> {
        self.self_weak.clone()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn GlContextObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn GlContextObserver>) {
        self.observer_list.remove(observer);
    }

    /// Returns `true` if `other` can share textures with this context.
    pub fn can_share_textures_with_context(&self, other: Option<&GlContext>) -> bool {
        self.imp.can_share_textures_with_context(self, other)
    }

    /// Creates the real API for this context, `CreateGLApi`. The API is kept as
    /// the real GL API, and is also returned.
    pub fn create_gl_api(&self, driver: &Rc<dyn DriverGlBindings>) -> Rc<dyn GlApi> {
        let real = self.platform.create_real_gl_api();
        real.set_disabled_extensions(&self.disabled_gl_extensions.borrow());
        real.initialize(driver.as_ref());
        *self.real_gl_api.borrow_mut() = Some(Rc::clone(&real));
        real
    }

    pub fn set_safe_to_force_gpu_switch(&self) {
        self.imp.set_safe_to_force_gpu_switch(self);
    }

    pub fn force_gpu_switch_if_needed(&self) -> bool {
        self.imp.force_gpu_switch_if_needed(self)
    }

    /// `SetUnbindFboOnMakeCurrent`. C++ logs that it is not implemented, so
    /// nothing is done here either.
    pub fn set_unbind_fbo_on_make_current(&self) {
        self.imp.set_unbind_fbo_on_make_current(self);
    }

    /// The GL version string. The context must be current.
    pub fn get_gl_version(&self) -> String {
        self.gl_api_string(GL_VERSION)
    }

    /// The GL renderer string. The context must be current.
    pub fn get_gl_renderer(&self) -> String {
        self.gl_api_string(GL_RENDERER)
    }

    fn gl_api_string(&self, name: u32) -> String {
        let api = self.gl_api();
        api.and_then(|api| api.get_string(name)).unwrap_or_default()
    }

    /// Returns the CurrentGL of this context, creating the bindings the first
    /// time.
    pub fn get_current_gl(&self) -> Rc<RefCell<CurrentGlOf>> {
        if let Some(current) = self.current_gl.borrow().clone() {
            return current;
        }
        let driver: Rc<dyn DriverGlBindings> = Rc::from(self.platform.create_driver());
        driver.initialize_static_bindings(self.platform.get_gl_proc_address());
        *self.driver_gl.borrow_mut() = Some(Rc::clone(&driver));
        let real_api = self.create_gl_api(&driver);
        let real_box: Box<dyn GlApi> = Box::new(Rc::clone(&real_api));
        let wrapper = GlImplementationWrapper::new(
            real_box,
            self.platform.command_line(),
            |api| self.platform.create_trace_api(api),
            |api| self.platform.create_log_api(api),
        );
        let api = wrapper.api_rc();
        *self.gl_api_wrapper.borrow_mut() = Some(wrapper);
        let current = Rc::new(RefCell::new(CurrentGlOf {
            api: Some(api),
            driver: Some(driver),
            version: self.version_info.borrow().clone(),
        }));
        *self.current_gl.borrow_mut() = Some(Rc::clone(&current));
        current
    }

    /// Reinitializes the dynamic bindings. Needed when the driver may expose
    /// other extensions than when it was initialized.
    pub fn reinitialize_dynamic_bindings(&self) {
        self.dynamic_bindings_initialized.set(false);
        self.imp.reset_extensions(self);
        self.initialize_dynamic_bindings();
    }

    /// Forces a virtual context to be no longer virtually current.
    pub fn force_release_virtually_current(&self) {
        self.imp.force_release_virtually_current(self);
    }

    /// Notes that some GL state changed that virtual contexts do not track.
    pub fn dirty_virtual_context_state(&self) {
        *self.current_virtual_context.borrow_mut() = None;
    }

    /// The EGL display of this context, or `None` when it is not an EGL context.
    pub fn get_gl_display_egl(&self) -> Option<Rc<dyn GlDisplayEgl>> {
        self.imp.get_gl_display_egl(self)
    }

    /// `AsGLContextEGL`: the context as an EGL context, or `None` when it is not one.
    pub fn as_gl_context_egl(&self) -> Option<Rc<dyn GlContextEgl>> {
        self.imp.as_gl_context_egl(self)
    }

    /// `CreateGPUTimingClient`: a client of the GPU timers of this context. The
    /// timing state is made on the first call, with the GL calls `gl` and the
    /// CPU clock `clock`. `None` when the version of the context is unknown.
    /// The context must be current, since it reads the extensions.
    pub fn create_gpu_timing_client(
        &self,
        gl: Rc<dyn GpuTimingGl>,
        clock: Rc<dyn Clock>,
    ) -> Option<Rc<GpuTimingClient>> {
        if self.gpu_timing.borrow().is_none() {
            let version = self.get_version_info()?;
            let has_disjoint = self.has_extension("GL_EXT_disjoint_timer_query");
            let timing = create_gpu_timing(gl, clock, has_disjoint, version.is_at_least_gles(3, 0));
            *self.gpu_timing.borrow_mut() = Some(timing);
        }
        let timing = self.gpu_timing.borrow().clone()?;
        Some(timing.create_gpu_timing_client())
    }

    /// Records whether the state was changed outside of the context. Used by
    /// the platform code.
    pub fn set_state_dirtied_externally(&self, dirtied: bool) {
        self.state_dirtied_externally.set(dirtied);
    }

    /// The extensions of this context. The context must be current.
    pub fn get_extensions(&self) -> OwnedExtensions {
        self.imp.get_extensions(self)
    }

    /// Returns `true` when the context has the named extension. The context must
    /// be current.
    pub fn has_extension(&self, name: &str) -> bool {
        let extensions = self.get_extensions();
        ui_gfx_s2::extension_set::has_extension(&extension_set_of(&extensions), name)
    }

    /// `SetDisabledGLExtensions`: the extensions that the context does not
    /// report. The real API must not exist yet.
    pub fn set_disabled_gl_extensions(&self, disabled_extensions: &str) {
        *self.disabled_gl_extensions.borrow_mut() = disabled_extensions.to_owned();
    }

    /// `GetGLStateRestorer`.
    pub fn get_gl_state_restorer(&self) -> Option<Rc<dyn GlStateRestorer>> {
        self.state_restorer.borrow().clone()
    }

    /// `SetGLStateRestorer`: the context takes ownership of `state_restorer`.
    pub fn set_gl_state_restorer(&self, state_restorer: Box<dyn GlStateRestorer>) {
        *self.state_restorer.borrow_mut() = Some(Rc::from(state_restorer));
    }

    /// `CheckStickyGraphicsResetStatus`. An error marks the context as lost.
    pub fn check_sticky_graphics_reset_status(&self) -> u32 {
        let status = self.imp.check_sticky_graphics_reset_status_impl(self);
        if status != GL_NO_ERROR {
            self.mark_context_lost();
        }
        status
    }

    /// `MakeVirtuallyCurrent`: makes this real context current for
    /// `virtual_context`, which uses `surface`. Returns `false` on failure.
    pub fn make_virtually_current(
        &self,
        virtual_context: &GlContext,
        surface: &Rc<dyn GlSurface>,
    ) -> bool {
        if !self.force_gpu_switch_if_needed() {
            return false;
        }
        if self.context_lost.get() {
            return false;
        }
        let switched_real_contexts = !self.is_real_current();
        if switched_real_contexts || !surface.is_current() {
            // A MakeCurrent "lite" path that avoids expensive MakeCurrent() calls
            // when the surface uses the same underlying surface or an FBO.
            let current_surface = get_current_surface();
            let needs_make_current = switched_real_contexts
                || current_surface.is_none()
                || !virtual_context.is_current(Some(surface));
            if needs_make_current && !self.make_current(surface) {
                self.mark_context_lost();
                return false;
            }
        }

        if switched_real_contexts || !self.is_current_virtual_context(virtual_context) {
            // Set all state that differs from the real state.
            let previous = self
                .current_virtual_context
                .borrow()
                .as_ref()
                .and_then(Weak::upgrade);
            let current_state = match previous {
                Some(previous) if !previous.context_lost.get() => previous.get_gl_state_restorer(),
                _ => None,
            };

            // A newly created virtual context calls MakeVirtuallyCurrent before its
            // state restorer is initialized. Transform feedback and queries of the
            // current context are paused before switching to the new one.
            let virtual_state = virtual_context.get_gl_state_restorer();
            let virtual_initialized = virtual_state.as_ref().is_some_and(|s| s.is_initialized());
            if let Some(current_state) = current_state.as_ref() {
                if !virtual_initialized {
                    current_state.pause_transform_feedback();
                    current_state.pause_queries();
                }
            }
            if virtual_initialized {
                if let Some(virtual_state) = virtual_state.as_ref() {
                    if let Some(current_state) = current_state.as_ref() {
                        current_state.pause_queries();
                    }
                    virtual_state.resume_queries();
                    let previous_state = if switched_real_contexts {
                        None
                    } else {
                        current_state.clone()
                    };
                    virtual_state.restore_state(previous_state.as_deref());
                }
            }
            *self.current_virtual_context.borrow_mut() = Some(virtual_context.as_weak_ptr());
        }

        virtual_context.set_current(Some(surface));
        if !surface.on_make_current(virtual_context) {
            self.mark_context_lost();
            return false;
        }
        true
    }

    /// `OnReleaseVirtuallyCurrent`: `virtual_context` is being released or
    /// destroyed.
    pub fn on_release_virtually_current(&self, virtual_context: &GlContext) {
        if self.is_current_virtual_context(virtual_context) {
            *self.current_virtual_context.borrow_mut() = None;
        }
    }

    /// `BindGLApi`: sets the real hardware API as the thread's current GL.
    fn bind_gl_api(&self) {
        set_thread_local_current_gl(Some(self.get_current_gl()));
    }

    /// `InitializeDynamicBindings`. The context must be current.
    fn initialize_dynamic_bindings(&self) {
        self.bind_gl_api();
        if self.dynamic_bindings_initialized.get() {
            return;
        }
        if let Some(real) = self.real_gl_api.borrow().clone() {
            // The driver may expose other extensions now, so the cache is cleared
            // and the version is computed again.
            real.clear_cached_gl_extensions();
            if let Ok(version) = self.generate_gl_version_info() {
                real.set_version(version);
            }
        }
        let driver = self.get_current_gl().borrow().driver.clone();
        let version = self.get_version_info();
        let extensions = self.get_extensions();
        if let (Some(driver), Some(version)) = (driver, version) {
            driver.initialize_dynamic_bindings(
                self.platform.get_gl_proc_address(),
                &version,
                &extension_set_of(&extensions),
            );
        }
        self.dynamic_bindings_initialized.set(true);
    }

    /// `GetVersionInfo`: the version of the GL in use. The context must be
    /// current. `None` when the version string is not an OpenGL ES string, which
    /// C++ would report by ending the process.
    pub fn get_version_info(&self) -> Option<Rc<GlVersionInfo>> {
        if self.version_info.borrow().is_none() {
            let info = Rc::new(self.generate_gl_version_info().ok()?);
            *self.version_info.borrow_mut() = Some(Rc::clone(&info));
            // The current GL may not exist for virtual contexts.
            if let Some(current) = self.current_gl.borrow().clone() {
                current.borrow_mut().version = Some(info);
            }
        }
        self.version_info.borrow().clone()
    }

    /// `GenerateGLVersionInfo`.
    fn generate_gl_version_info(&self) -> Result<GlVersionInfo, InvalidVersionStringError> {
        let version = self.get_gl_version();
        let renderer = self.get_gl_renderer();
        let extensions = self.get_extensions();
        GlVersionInfo::new(
            Some(&version),
            Some(&renderer),
            &extension_set_of(&extensions),
        )
    }

    /// `share_group()`: the share group of this context.
    pub fn share_group(&self) -> Rc<RefCell<GlShareGroup>> {
        Rc::clone(&self.share_group)
    }

    /// `LosesAllContextsOnContextLost`. Whether a lost context loses all the
    /// contexts of the implementation. Mock and stub GL do not.
    pub fn loses_all_contexts_on_context_lost(implementation: GlImplementation) -> bool {
        match implementation {
            GlImplementation::EglGles2 | GlImplementation::EglAngle => true,
            GlImplementation::MockGl | GlImplementation::StubGl => false,
            GlImplementation::Other => false,
        }
    }

    /// `GetCurrent()`: the last context made current on this thread, real or
    /// virtual.
    pub fn get_current() -> Option<Rc<GlContext>> {
        CURRENT_CONTEXT.with(|c| c.borrow().as_ref().and_then(Weak::upgrade))
    }

    /// `GetRealCurrent()`: the last real (non-virtual) context made current.
    pub fn get_real_current() -> Option<Rc<GlContext>> {
        CURRENT_REAL_CONTEXT.with(|c| c.borrow().as_ref().and_then(Weak::upgrade))
    }

    /// Returns `true` when `self` is the last real context made current.
    fn is_real_current(&self) -> bool {
        CURRENT_REAL_CONTEXT.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|w| std::ptr::eq(w.as_ptr(), self as *const GlContext))
        })
    }

    /// Returns `true` when `context` is the current virtual context.
    fn is_current_virtual_context(&self, context: &GlContext) -> bool {
        self.current_virtual_context
            .borrow()
            .as_ref()
            .is_some_and(|w| std::ptr::eq(w.as_ptr(), context as *const GlContext))
    }

    /// `OnContextWillDestroy`: notifies the observers once.
    fn on_context_will_destroy(&self) {
        self.has_called_on_destroy.set(true);
        self.observer_list
            .notify(|observer| observer.on_gl_context_will_destroy(self));
    }

    /// `MarkContextLost`: the context is lost, and the observers are told.
    fn mark_context_lost(&self) {
        self.context_lost.set(true);
        self.observer_list
            .notify(|observer| observer.on_gl_context_lost(self));
    }

    /// `GetRealCurrent` and `GetCurrent` are used by subclasses too.
    pub fn is_current(&self, surface: Option<&Rc<dyn GlSurface>>) -> bool {
        self.imp.is_current(self, surface)
    }

    /// `GetHandle()`: the platform handle of the context.
    pub fn get_handle(&self) -> Option<usize> {
        self.imp.get_handle(self)
    }

    /// `ReleaseCurrent`: releases this context and `surface` on this thread.
    pub fn release_current(&self, surface: Option<&Rc<dyn GlSurface>>) {
        self.imp.release_current(self, surface);
    }

    /// `ResetExtensions`: forgets the extensions so that they are read again.
    pub fn reset_extensions(&self) {
        self.imp.reset_extensions(self);
    }

    /// `SetCurrent` of the base class: the thread-local state of the current
    /// context and surface. Subclasses call it through
    /// [`GlContextImpl::set_current`].
    pub fn base_set_current(&self, surface: Option<&Rc<dyn GlSurface>>) {
        let current = surface.map(|_| self.self_weak.clone());
        CURRENT_CONTEXT.with(|c| *c.borrow_mut() = current);
        match surface {
            Some(surface) => set_current_surface(surface),
            None => clear_current_surface(),
        }
        // Leave the real GL API current, so that unit tests work correctly.
        if surface.is_none()
            && !matches!(
                self.platform.current_implementation(),
                GlImplementation::MockGl | GlImplementation::StubGl
            )
        {
            set_thread_local_current_gl(None);
        }
    }

    /// `SetCurrent`: sets the current context and surface, through the
    /// platform part.
    pub fn set_current(&self, surface: Option<&Rc<dyn GlSurface>>) {
        self.imp.set_current(self, surface);
    }

    /// `set_visibility`: notes that the context became visible or invisible.
    pub fn set_visibility(&self, visibility: bool) {
        self.imp.set_visibility(self, visibility);
    }

    /// `default_surface()`: the offscreen surface that the context was created
    /// with, if any.
    pub fn default_surface(&self) -> Option<Rc<dyn GlSurface>> {
        self.default_surface.borrow().clone()
    }

    /// `gl_api()`: the GL API of the context, once it exists.
    pub fn gl_api(&self) -> Option<Rc<dyn GlApi>> {
        self.gl_api_wrapper
            .borrow()
            .as_ref()
            .map(GlImplementationWrapper::api_rc)
    }

    /// `ReinitializeDynamicBindings` and the other callers of
    /// `InitializeDynamicBindings`. The context must be current.
    pub fn bind_and_initialize_dynamic_bindings(&self) {
        self.initialize_dynamic_bindings();
    }

    /// `MarkContextLost`, for the platform code: the context has been lost.
    pub fn mark_lost(&self) {
        self.mark_context_lost();
    }

    /// `OnContextWillDestroy`, for the platform code: the observers are told
    /// that the context is about to be destroyed.
    pub fn notify_will_destroy(&self) {
        self.on_context_will_destroy();
    }

    /// `context_lost_`: whether the context has been marked lost.
    pub fn is_lost(&self) -> bool {
        self.context_lost.get()
    }
}

impl Drop for GlContext {
    fn drop(&mut self) {
        self.imp.on_drop(self);
        self.share_group
            .borrow_mut()
            .remove_context(self.context_id);
        // A context that is current is no longer current once it is destroyed.
        let is_current = CURRENT_CONTEXT.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|w| std::ptr::eq(w.as_ptr(), self as *const GlContext))
        });
        if is_current {
            self.base_set_current(None);
            set_thread_local_current_gl(None);
        }
        if self.is_real_current() {
            CURRENT_REAL_CONTEXT.with(|c| *c.borrow_mut() = None);
        }
        TOTAL_GL_CONTEXTS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// `GLContext::ScopedReleaseCurrent`: releases the current context when it goes
/// out of scope, unless cancelled.
pub struct ScopedReleaseCurrent {
    canceled: bool,
}

impl ScopedReleaseCurrent {
    pub fn new() -> Self {
        Self { canceled: false }
    }

    /// Keeps the context current when this goes out of scope.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }
}

impl Default for ScopedReleaseCurrent {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedReleaseCurrent {
    fn drop(&mut self) {
        if self.canceled {
            return;
        }
        if let Some(current) = GlContext::get_current() {
            current.release_current(None);
        }
    }
}

/// The state of `GLContextReal`: a real context, which owns its extension
/// string. C++ leaves its pure virtual methods to the platform subclass. A
/// platform implementation of [`GlContextImpl`] embeds this and delegates the
/// extension and current-context methods to it.
#[derive(Default)]
pub struct GlContextRealState {
    extensions_string: RefCell<String>,
    extensions: RefCell<OwnedExtensions>,
    extensions_initialized: Cell<bool>,
}

impl GlContextRealState {
    /// `GLContextReal(GLShareGroup*)`. The share group is given to
    /// [`GlContext::new`].
    pub fn new() -> Self {
        Self::default()
    }

    /// The extension string, as the driver gave it.
    pub fn extension_string(&self) -> String {
        self.extensions_string.borrow().clone()
    }

    /// `SetExtensionsFromString`: keeps the string and the set of its names.
    pub fn set_extensions_from_string(&self, extensions: String) {
        let set: OwnedExtensions = extensions
            .split(' ')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        *self.extensions.borrow_mut() = set;
        *self.extensions_string.borrow_mut() = extensions;
        self.extensions_initialized.set(true);
    }

    /// `GetExtensions`. The first call reads the extensions of the current
    /// context's GL API.
    pub fn get_extensions(&self, context: &GlContext) -> OwnedExtensions {
        if !self.extensions_initialized.get() {
            let driver_extensions = context
                .gl_api()
                .map(|api| api.current_extensions_string())
                .unwrap_or_default();
            self.set_extensions_from_string(driver_extensions);
        }
        self.extensions.borrow().clone()
    }

    /// `ResetExtensions`: forgets the extensions so that they are read again.
    pub fn reset_extensions(&self) {
        self.extensions.borrow_mut().clear();
        self.extensions_string.borrow_mut().clear();
        self.extensions_initialized.set(false);
    }

    /// `SetCurrent`: the base class's work, and the real context becomes the
    /// current real context when a surface is given.
    pub fn set_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) {
        context.base_set_current(surface);
        let real = surface.map(|_| context.as_weak_ptr());
        CURRENT_REAL_CONTEXT.with(|c| *c.borrow_mut() = real);
    }
}

/// Wraps `context` and initializes it. Returns the context, or `None` when the
/// initialization fails.
pub fn initialize_gl_context(
    context: Rc<GlContext>,
    compatible_surface: &Rc<dyn GlSurface>,
    attribs: &GlContextAttribs,
) -> Option<Rc<GlContext>> {
    if !context.initialize(compatible_surface, attribs) {
        return None;
    }
    Some(context)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A surface with a fixed id.
    struct FakeSurface {
        id: usize,
        current: Cell<bool>,
    }

    impl GlSurface for FakeSurface {
        fn is_offscreen(&self) -> bool {
            true
        }

        fn is_current(&self) -> bool {
            self.current.get()
        }

        fn on_make_current(&self, _context: &GlContext) -> bool {
            self.current.set(true);
            true
        }

        fn surface_id(&self) -> usize {
            self.id
        }
    }

    /// The driver bindings do nothing.
    struct FakeDriver;

    impl DriverGlBindings for FakeDriver {
        fn initialize_static_bindings(
            &self,
            _get_proc_address: crate::gl_bindings::GlGetProcAddressProc,
        ) {
        }

        fn initialize_dynamic_bindings(
            &self,
            _get_proc_address: crate::gl_bindings::GlGetProcAddressProc,
            _version: &GlVersionInfo,
            _extensions: &ExtensionSet<'_>,
        ) {
        }

        fn clear_bindings(&self) {}
    }

    /// A real API that reports OpenGL ES 3.0 and two extensions.
    struct FakeRealApi;

    impl GlApi for FakeRealApi {
        fn get_string(&self, name: u32) -> Option<String> {
            match name {
                GL_VERSION => Some("OpenGL ES 3.0 Fake 1.0".to_owned()),
                GL_RENDERER => Some("Fake renderer".to_owned()),
                _ => None,
            }
        }

        fn current_extensions_string(&self) -> String {
            "GL_EXT_a GL_EXT_b".to_owned()
        }

        fn get_integerv(&self, _name: u32) -> i32 {
            0
        }

        fn pixel_storei(&self, _name: u32, _value: i32) {}
    }

    impl RealGlApi for FakeRealApi {
        fn set_disabled_extensions(&self, _disabled: &str) {}

        fn initialize(&self, _driver: &dyn DriverGlBindings) {}

        fn clear_cached_gl_extensions(&self) {}

        fn set_version(&self, _version: GlVersionInfo) {}
    }

    struct FakePlatform {
        command_line: CommandLine,
        histograms: chromium_base::metrics::Histograms,
    }

    impl GlPlatform for FakePlatform {
        fn command_line(&self) -> &CommandLine {
            &self.command_line
        }

        fn get_gl_proc_address(&self) -> crate::gl_bindings::GlGetProcAddressProc {
            |_name| None
        }

        fn create_driver(&self) -> Box<dyn DriverGlBindings> {
            Box::new(FakeDriver)
        }

        fn create_real_gl_api(&self) -> Rc<dyn RealGlApi> {
            Rc::new(FakeRealApi)
        }

        fn create_trace_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi> {
            api
        }

        fn create_log_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi> {
            api
        }

        fn current_implementation(&self) -> GlImplementation {
            GlImplementation::MockGl
        }

        fn record_boolean_histogram(&self, name: &str, sample: bool) {
            self.histograms.record(name, i64::from(sample));
        }
    }

    /// The platform part: it makes the context current by the base class's own
    /// work, and reports a handle.
    struct FakeImpl;

    impl GlContextImpl for FakeImpl {
        fn release_current(&self, _context: &GlContext, _surface: Option<&Rc<dyn GlSurface>>) {}

        fn is_current(&self, context: &GlContext, _surface: Option<&Rc<dyn GlSurface>>) -> bool {
            GlContext::get_current()
                .is_some_and(|current| std::ptr::eq(Rc::as_ptr(&current), context))
        }

        fn get_handle(&self, _context: &GlContext) -> Option<usize> {
            Some(1)
        }

        fn get_extensions(&self, _context: &GlContext) -> OwnedExtensions {
            ["GL_EXT_a".to_owned()].into_iter().collect()
        }

        fn reset_extensions(&self, _context: &GlContext) {}

        fn make_current_impl(&self, context: &GlContext, surface: &Rc<dyn GlSurface>) -> bool {
            context.set_current(Some(surface));
            true
        }

        fn initialize_impl(
            &self,
            _context: &GlContext,
            _compatible_surface: &Rc<dyn GlSurface>,
            _attribs: &GlContextAttribs,
        ) -> bool {
            true
        }
    }

    /// Counts the lost notifications it receives.
    #[derive(Default)]
    struct CountingObserver {
        lost: Cell<u32>,
    }

    impl GlContextObserver for CountingObserver {
        fn on_gl_context_lost(&self, _context: &GlContext) {
            self.lost.set(self.lost.get() + 1);
        }

        fn on_gl_context_will_destroy(&self, _context: &GlContext) {}
    }

    fn new_platform() -> Rc<dyn GlPlatform> {
        Rc::new(FakePlatform {
            command_line: CommandLine::from_argv(["test"]),
            histograms: chromium_base::metrics::Histograms::default(),
        })
    }

    fn new_surface(id: usize) -> Rc<dyn GlSurface> {
        Rc::new(FakeSurface {
            id,
            current: Cell::new(false),
        })
    }

    #[test]
    fn make_current_sets_the_current_context_and_surface() {
        let context = GlContext::new(None, new_platform(), Box::new(FakeImpl));
        let surface = new_surface(7);
        assert!(context.make_current(&surface));
        let current = GlContext::get_current().expect("a context is current");
        assert!(std::ptr::eq(Rc::as_ptr(&current), Rc::as_ptr(&context)));
        assert_eq!(get_current_surface().map(|s| s.surface_id()), Some(7));
        assert_eq!(context.get_handle(), Some(1));
    }

    #[test]
    fn make_current_records_gles3_emulation_at_most_once() {
        // The C++ flag is static, so the sample is recorded once per process.
        // Another test may have recorded it already, so only the count is
        // checked: the second call records nothing.
        let histograms = chromium_base::metrics::Histograms::default();
        let platform: Rc<dyn GlPlatform> = Rc::new(FakePlatform {
            command_line: CommandLine::from_argv(["test"]),
            histograms: histograms.clone(),
        });
        let context = GlContext::new(None, platform, Box::new(FakeImpl));
        let surface = new_surface(3);
        assert!(context.make_current(&surface));
        let after_first = histograms.total("GPU.ANGLECanEmulateGLES3");
        assert!(after_first <= 1);
        assert!(context.make_current(&surface));
        assert_eq!(
            after_first,
            histograms.total("GPU.ANGLECanEmulateGLES3"),
            "the sample is recorded once"
        );
    }

    #[test]
    fn contexts_of_one_share_group_can_share_textures() {
        let platform = new_platform();
        let first = GlContext::new(None, Rc::clone(&platform), Box::new(FakeImpl));
        let second = GlContext::new(
            Some(first.share_group()),
            Rc::clone(&platform),
            Box::new(FakeImpl),
        );
        assert!(Rc::ptr_eq(&first.share_group(), &second.share_group()));
        assert!(second.can_share_textures_with_context(Some(&first)));
        assert!(!second.can_share_textures_with_context(None));
        assert_eq!(first.share_group().borrow().len(), 2);

        // A context that is dropped leaves its share group.
        drop(second);
        assert_eq!(first.share_group().borrow().len(), 1);
    }

    #[test]
    fn a_context_is_its_own_share_partner() {
        let context = GlContext::new(None, new_platform(), Box::new(FakeImpl));
        assert!(context.can_share_textures_with_context(Some(&context)));
    }

    #[test]
    fn lost_context_notifies_observers_and_cannot_be_made_current() {
        let context = GlContext::new(None, new_platform(), Box::new(FakeImpl));
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn GlContextObserver> = observer.clone();
        context.add_observer(&observer_dyn);
        context.mark_lost();
        assert_eq!(observer.lost.get(), 1);
        assert!(context.is_lost());
        assert!(!context.make_current(&new_surface(1)));
        context.remove_observer(&observer_dyn);
    }

    #[test]
    fn version_comes_from_the_current_gl_api() {
        let context = GlContext::new(None, new_platform(), Box::new(FakeImpl));
        assert_eq!(context.get_gl_version(), "");
        let _current = context.get_current_gl();
        assert_eq!(context.get_gl_version(), "OpenGL ES 3.0 Fake 1.0");
        assert_eq!(context.get_gl_renderer(), "Fake renderer");
        let version = context.get_version_info().expect("an OpenGL ES version");
        assert_eq!((version.major_version, version.minor_version), (3, 0));
        assert!(version.is_es3);
        assert!(context.has_extension("GL_EXT_a"));
        assert!(!context.has_extension("GL_EXT_b"));
    }

    #[test]
    fn loses_all_contexts_only_for_egl_implementations() {
        assert!(GlContext::loses_all_contexts_on_context_lost(
            GlImplementation::EglGles2
        ));
        assert!(GlContext::loses_all_contexts_on_context_lost(
            GlImplementation::EglAngle
        ));
        assert!(!GlContext::loses_all_contexts_on_context_lost(
            GlImplementation::MockGl
        ));
        assert!(!GlContext::loses_all_contexts_on_context_lost(
            GlImplementation::StubGl
        ));
    }

    #[test]
    fn default_attribs_match_the_cc_defaults() {
        let attribs = GlContextAttribs::default();
        assert_eq!(
            attribs.gpu_preference,
            crate::gpu_preference::GpuPreference::LowPower
        );
        assert_eq!(attribs.client_major_es_version, 3);
        assert!(attribs.allow_es_version_fallback);
        assert!(attribs.lose_context_on_reset);
        assert!(attribs.enable_all_extensions);
        assert_eq!(attribs.context_priority, ContextPriority::Medium);
        assert_eq!(
            attribs.angle_context_virtualization_group_number,
            AngleContextVirtualizationGroup::Default
        );
    }
}
