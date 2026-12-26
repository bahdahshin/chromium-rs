// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_surface.h` and `ui/gl/gl_surface.cc`: a surface that GL renders
//! to, with the default behaviour of the base class.
//!
//! C++ `GLSurface` is a base class with virtual methods, and each platform
//! subclass overrides some of them. Here it is the trait [`GlSurface`]. Its
//! default methods are the base class's own, and a subclass overrides the
//! methods it needs. Surfaces are shared, so the methods take `&self` and a
//! subclass keeps its state in cells.
//!
//! The base class's weak pointers are [`GlSurfaceBase`] and
//! [`GlSurfaceWeakPtr`]. The current surface of the thread is kept in this
//! module, which is separate from the current surface that `gl_context`
//! keeps. Its setter is private there, so the two cannot be joined from here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_gfx_s1::frame_data::FrameData;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::presentation_feedback::PresentationFeedback;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s1::vsync_provider::VSyncProvider;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s3::swap_result::{SwapCompletionResult, SwapResult};
use ui_gl_s1::egl_timestamps::EglTimestampClient;
use ui_gl_s1::gl_context::GlContext;
use ui_gl_s1::gl_display::GlDisplay;
use ui_gl_s1::gl_surface_format::GlSurfaceFormat;

/// `GLSurface::PresentationCallback`: receives the presentation feedback of a
/// swap.
pub type PresentationCallback = Box<dyn FnOnce(&PresentationFeedback)>;

/// `GLSurface::SwapCompletionCallback`: receives the result of an asynchronous
/// swap.
pub type SwapCompletionCallback = Box<dyn FnOnce(SwapCompletionResult)>;

/// The state of the weak pointers of a surface, which is the
/// `base::WeakPtrFactory<GLSurface>` of C++. The validity token is shared with
/// the weak pointers. Invalidating replaces it, so the old weak pointers see
/// the surface as gone.
#[derive(Debug)]
pub struct GlSurfaceBase {
    weak_validity: RefCell<Rc<()>>,
}

impl GlSurfaceBase {
    /// `GLSurface::GLSurface`: no weak pointers yet.
    pub fn new() -> Self {
        Self {
            weak_validity: RefCell::new(Rc::new(())),
        }
    }

    /// `GLSurface::InvalidateWeakPtrs`: every weak pointer made so far stops
    /// giving the surface.
    pub fn invalidate_weak_ptrs(&self) {
        *self.weak_validity.borrow_mut() = Rc::new(());
    }

    /// `GLSurface::HasWeakPtrs`: whether a weak pointer was made and is still alive.
    pub fn has_weak_ptrs(&self) -> bool {
        Rc::weak_count(&self.weak_validity.borrow()) > 0
    }

    fn weak_validity(&self) -> Weak<()> {
        Rc::downgrade(&self.weak_validity.borrow())
    }
}

impl Default for GlSurfaceBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `~GLSurface`: a surface must invalidate its weak pointers before it is
/// destroyed, so no weak pointer is left to see it. This is the C++ `CHECK`,
/// and it is not checked while a panic is already unwinding.
impl Drop for GlSurfaceBase {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(
                !self.has_weak_ptrs(),
                "the surface was destroyed with weak pointers that were not invalidated"
            );
        }
    }
}

/// `base::WeakPtr<GLSurface>`: gives the surface while it is alive and the
/// weak pointers of its factory are not invalidated.
#[derive(Clone)]
pub struct GlSurfaceWeakPtr {
    target: Weak<dyn GlSurface>,
    validity: Weak<()>,
}

impl GlSurfaceWeakPtr {
    /// The surface, or `None` when it was destroyed or its weak pointers were
    /// invalidated.
    pub fn get(&self) -> Option<Rc<dyn GlSurface>> {
        self.validity.upgrade()?;
        self.target.upgrade()
    }
}

/// `GLSurface::AsWeakPtr`. It takes the shared surface, since the weak pointer
/// refers to the `Rc` that owns it.
pub fn as_weak_ptr(surface: &Rc<dyn GlSurface>) -> GlSurfaceWeakPtr {
    GlSurfaceWeakPtr {
        target: Rc::downgrade(surface),
        validity: surface.surface_base().weak_validity(),
    }
}

thread_local! {
    /// `current_surface`: the surface that is current on this thread.
    static CURRENT_SURFACE: RefCell<Option<Rc<dyn GlSurface>>> = const { RefCell::new(None) };
}

/// `GLSurface::GetCurrent`: the current surface of this thread.
pub fn get_current() -> Option<Rc<dyn GlSurface>> {
    CURRENT_SURFACE.with(|current| current.borrow().clone())
}

/// `GLSurface::SetCurrent`: makes `surface` the current surface of this thread.
pub fn set_current(surface: &Rc<dyn GlSurface>) {
    CURRENT_SURFACE.with(|current| *current.borrow_mut() = Some(Rc::clone(surface)));
}

/// `GLSurface::ClearCurrent`. It is private in C++, and public here so that the
/// owner of a surface can clear it.
pub fn clear_current() {
    CURRENT_SURFACE.with(|current| *current.borrow_mut() = None);
}

/// `GLSurface`: a surface that GL renders to, with the default behaviour of
/// the base class.
pub trait GlSurface {
    /// The weak pointer state of this surface. Every surface keeps one, as the
    /// base class does.
    fn surface_base(&self) -> &GlSurfaceBase;

    /// `GLSurface::Initialize()`: initializes with the default format.
    fn initialize(&self) -> bool {
        self.initialize_with_format(GlSurfaceFormat::new())
    }

    /// `GLSurface::Initialize(GLSurfaceFormat)`. Returns true.
    fn initialize_with_format(&self, format: GlSurfaceFormat) -> bool {
        let _ = format;
        true
    }

    /// `GLSurface::Destroy`.
    fn destroy(&self);

    /// `GLSurface::Resize`. Returns false. The C++ `NOTIMPLEMENTED` is not logged.
    fn resize(
        &self,
        size: Size,
        scale_factor: f32,
        color_space: &ColorSpace,
        has_alpha: bool,
    ) -> bool {
        let _ = (size, scale_factor, color_space, has_alpha);
        false
    }

    /// `GLSurface::Recreate`. Returns false. The C++ `NOTIMPLEMENTED` is not logged.
    fn recreate(&self) -> bool {
        false
    }

    /// `GLSurface::IsOffscreen`.
    fn is_offscreen(&self) -> bool;

    /// `GLSurface::SwapBuffers`.
    fn swap_buffers(&self, callback: PresentationCallback, data: FrameData) -> SwapResult;

    /// `GLSurface::GetSize`.
    fn get_size(&self) -> Size;

    /// `GLSurface::GetHandle`: the platform surface, or `None` for a null pointer.
    fn get_handle(&self) -> Option<usize>;

    /// `GLSurface::SupportsAsyncSwap`. Returns false.
    fn supports_async_swap(&self) -> bool {
        false
    }

    /// `GLSurface::GetBackingFramebufferObject`. Returns 0.
    fn get_backing_framebuffer_object(&self) -> u32 {
        0
    }

    /// `GLSurface::SwapBuffersAsync`. The C++ default is `NOTREACHED`, and here
    /// it does nothing. The callbacks are dropped without being run.
    fn swap_buffers_async(
        &self,
        completion_callback: SwapCompletionCallback,
        presentation_callback: PresentationCallback,
        data: FrameData,
    ) {
        let _ = (completion_callback, presentation_callback, data);
    }

    /// `GLSurface::PostSubBuffer`. Returns `SwapResult::SwapFailed`.
    fn post_sub_buffer(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        callback: PresentationCallback,
        data: FrameData,
    ) -> SwapResult {
        let _ = (x, y, width, height, callback, data);
        SwapResult::SwapFailed
    }

    /// `GLSurface::PostSubBufferAsync`. The C++ default is `NOTREACHED`, and here
    /// it does nothing. The callbacks are dropped without being run.
    #[allow(clippy::too_many_arguments)]
    fn post_sub_buffer_async(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        completion_callback: SwapCompletionCallback,
        presentation_callback: PresentationCallback,
        data: FrameData,
    ) {
        let _ = (
            x,
            y,
            width,
            height,
            completion_callback,
            presentation_callback,
            data,
        );
    }

    /// `GLSurface::OnMakeCurrent`. Returns true.
    fn on_make_current(&self, context: &GlContext) -> bool {
        let _ = context;
        true
    }

    /// `GLSurface::GetShareHandle`: `None` for a null pointer.
    fn get_share_handle(&self) -> Option<usize> {
        None
    }

    /// `GLSurface::GetGLDisplay`: `None` for a null pointer.
    fn get_gl_display(&self) -> Option<Rc<dyn GlDisplay>> {
        None
    }

    /// `GLSurface::GetConfig`: `None` for a null pointer.
    fn get_config(&self) -> Option<usize> {
        None
    }

    /// `GLSurface::GetFormat`.
    fn get_format(&self) -> GlSurfaceFormat;

    /// `GLSurface::GetVSyncProvider`: `None` for a null pointer.
    fn get_vsync_provider(&self) -> Option<&dyn VSyncProvider> {
        None
    }

    /// `GLSurface::SetVSyncEnabled`. Does nothing.
    fn set_vsync_enabled(&self, enabled: bool) {
        let _ = enabled;
    }

    /// `GLSurface::IsSurfaceless`. Returns false.
    fn is_surfaceless(&self) -> bool {
        false
    }

    /// `GLSurface::GetOrigin`. Returns `SurfaceOrigin::BottomLeft`.
    fn get_origin(&self) -> SurfaceOrigin {
        SurfaceOrigin::BottomLeft
    }

    /// `GLSurface::BuffersFlipped`. Returns false.
    fn buffers_flipped(&self) -> bool {
        false
    }

    /// `GLSurface::SupportsOverridePlatformSize`. Returns false.
    fn supports_override_platform_size(&self) -> bool {
        false
    }

    /// `GLSurface::SupportsSwapTimestamps`. Returns false.
    fn supports_swap_timestamps(&self) -> bool {
        false
    }

    /// `GLSurface::SetEnableSwapTimestamps`. The C++ default is `NOTREACHED`,
    /// and here it does nothing.
    fn set_enable_swap_timestamps(&self) {}

    /// `GLSurface::SupportsPlaneGpuFences`. Returns false.
    fn supports_plane_gpu_fences(&self) -> bool {
        false
    }

    /// `GLSurface::GetBufferCount`. Returns 2, for a double-buffered surface.
    fn get_buffer_count(&self) -> i32 {
        2
    }

    /// `GLSurface::GetEGLTimestampClient`: `None` for a null pointer.
    fn get_egl_timestamp_client(&self) -> Option<&dyn EglTimestampClient> {
        None
    }

    /// `GLSurface::IsCurrent`: whether this surface is the current surface of
    /// this thread.
    fn is_current(&self) -> bool {
        get_current().is_some_and(|current| {
            std::ptr::addr_eq(Rc::as_ptr(&current), std::ptr::from_ref(self))
        })
    }
}

/// `GLSurface::ExtensionsContain`: whether `name` followed by a space is a
/// substring of `c_extensions` followed by a space. This is the C++ test as
/// written, so a name that is the end of another extension also matches.
pub fn extensions_contain(c_extensions: Option<&str>, name: &str) -> bool {
    let Some(c_extensions) = c_extensions else {
        return false;
    };
    let extensions = format!("{c_extensions} ");
    let delimited_name = format!("{name} ");
    extensions.contains(&delimited_name)
}

/// `InitializeGLSurface`: initializes `surface` with the default format. It
/// returns the surface, or `None` when the initialization fails.
pub fn initialize_gl_surface(surface: Rc<dyn GlSurface>) -> Option<Rc<dyn GlSurface>> {
    if !surface.initialize_with_format(GlSurfaceFormat::new()) {
        return None;
    }
    Some(surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A surface that counts the calls to `destroy` and fails to initialize
    /// when `fail_init` is set.
    struct TestSurface {
        base: GlSurfaceBase,
        fail_init: bool,
        destroyed: Cell<u32>,
    }

    impl TestSurface {
        fn new(fail_init: bool) -> Rc<Self> {
            Rc::new(Self {
                base: GlSurfaceBase::new(),
                fail_init,
                destroyed: Cell::new(0),
            })
        }
    }

    impl Drop for TestSurface {
        fn drop(&mut self) {
            // A surface invalidates its weak pointers in its own destructor.
            self.base.invalidate_weak_ptrs();
        }
    }

    impl GlSurface for TestSurface {
        fn surface_base(&self) -> &GlSurfaceBase {
            &self.base
        }

        fn initialize_with_format(&self, _format: GlSurfaceFormat) -> bool {
            !self.fail_init
        }

        fn destroy(&self) {
            self.destroyed.set(self.destroyed.get() + 1);
        }

        fn is_offscreen(&self) -> bool {
            true
        }

        fn swap_buffers(&self, _callback: PresentationCallback, _data: FrameData) -> SwapResult {
            SwapResult::SwapAck
        }

        fn get_size(&self) -> Size {
            Size::new(2, 3)
        }

        fn get_handle(&self) -> Option<usize> {
            None
        }

        fn get_format(&self) -> GlSurfaceFormat {
            GlSurfaceFormat::new()
        }
    }

    #[test]
    fn defaults_of_the_base_class() {
        let surface = TestSurface::new(false);
        assert!(!surface.supports_async_swap());
        assert_eq!(surface.get_backing_framebuffer_object(), 0);
        assert!(!surface.recreate());
        assert_eq!(surface.get_share_handle(), None);
        assert!(surface.get_gl_display().is_none());
        assert_eq!(surface.get_config(), None);
        assert!(surface.get_vsync_provider().is_none());
        assert!(!surface.is_surfaceless());
        assert_eq!(surface.get_origin(), SurfaceOrigin::BottomLeft);
        assert!(!surface.buffers_flipped());
        assert!(!surface.supports_override_platform_size());
        assert!(!surface.supports_swap_timestamps());
        assert!(!surface.supports_plane_gpu_fences());
        assert_eq!(surface.get_buffer_count(), 2);
        assert!(surface.get_egl_timestamp_client().is_none());
    }

    #[test]
    fn resize_and_post_sub_buffer_defaults() {
        let surface = TestSurface::new(false);
        let color_space = ColorSpace::default();
        assert!(!surface.resize(Size::new(1, 1), 1.0, &color_space, true));
        let result = surface.post_sub_buffer(0, 0, 1, 1, Box::new(|_| {}), FrameData::new(1));
        assert_eq!(result, SwapResult::SwapFailed);
    }

    #[test]
    fn initialize_uses_the_default_format() {
        let ok: Rc<dyn GlSurface> = TestSurface::new(false);
        assert!(ok.initialize());
        assert!(initialize_gl_surface(Rc::clone(&ok)).is_some());
        let failing: Rc<dyn GlSurface> = TestSurface::new(true);
        assert!(!failing.initialize());
        assert!(initialize_gl_surface(failing).is_none());
    }

    #[test]
    fn extensions_contain_checks_delimited_names() {
        assert!(extensions_contain(Some("GL_A GL_B"), "GL_A"));
        assert!(extensions_contain(Some("GL_A GL_B"), "GL_B"));
        assert!(!extensions_contain(Some("GL_A GL_B"), "GL_"));
        assert!(!extensions_contain(None, "GL_A"));
        // The C++ test is a substring test with a trailing space.
        assert!(extensions_contain(Some("xGL_B"), "GL_B"));
        assert!(!extensions_contain(Some(""), "GL_A"));
    }

    #[test]
    fn current_surface_is_per_thread_state() {
        let first = TestSurface::new(false);
        let first_dyn: Rc<dyn GlSurface> = first.clone();
        assert!(get_current().is_none());
        set_current(&first_dyn);
        assert!(first.is_current());
        let other = TestSurface::new(false);
        assert!(!other.is_current());
        clear_current();
        assert!(get_current().is_none());
        assert!(!first.is_current());
    }

    #[test]
    fn weak_pointers_see_the_surface_until_invalidated() {
        let surface = TestSurface::new(false);
        let shared: Rc<dyn GlSurface> = surface.clone();
        assert!(!surface.base.has_weak_ptrs());
        let weak = as_weak_ptr(&shared);
        assert!(surface.base.has_weak_ptrs());
        assert!(weak.get().is_some());
        surface.base.invalidate_weak_ptrs();
        assert!(weak.get().is_none());
        assert!(!surface.base.has_weak_ptrs());
        let weak_after = as_weak_ptr(&shared);
        assert!(weak_after.get().is_some());
    }

    #[test]
    fn weak_pointer_is_gone_when_the_surface_is_dropped() {
        let weak = {
            let surface: Rc<dyn GlSurface> = TestSurface::new(false);
            as_weak_ptr(&surface)
        };
        assert!(weak.get().is_none());
    }

    #[test]
    fn destroy_is_called_by_the_owner() {
        let surface = TestSurface::new(false);
        surface.destroy();
        assert_eq!(surface.destroyed.get(), 1);
    }
}
