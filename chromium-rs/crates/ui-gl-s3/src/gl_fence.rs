// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_fence.h` and `ui/gl/gl_fence.cc`.
//!
//! [`GlFence`] is the interface of a GL fence. The static functions of C++
//! choose the kind of fence from the current GL version, the driver and the
//! display. Those choices are made here on the values of a
//! [`GlFenceEnvironment`], which the caller supplies. The fence classes
//! `GLFenceARB`, `GLFenceEGL`, `GLFenceNV` and `GLFenceAndroidNativeFenceSync`
//! are in files that are not in this slice, so the environment creates them.
//!
//! The Linux and ChromeOS side is ported: the native fence sync path is the
//! one used for GPU fences. The Windows path is not ported.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gfx_s2::gpu_fence::GpuFence;

use crate::gl_display_egl_api::{EglDisplayApi, EglExtension};

/// `GLFence`: a fence that the GPU signals when the commands before it finish.
///
/// The C++ constructor and destructor have no work to do, so they are the
/// default ones of Rust.
pub trait GlFence {
    /// `HasCompleted()`: whether the fence has been signaled.
    fn has_completed(&self) -> bool;

    /// `ClientWait()`: blocks the calling thread until the fence is signaled.
    fn client_wait(&self);

    /// `ServerWait()`: blocks the GPU, if supported, or else the client.
    fn server_wait(&self);

    /// `ResetSupported()`: whether [`GlFence::reset_state`] works. It is false
    /// by default.
    fn reset_supported(&self) -> bool {
        false
    }

    /// `ResetState()`: resets the fence to its original state. The default
    /// does nothing. The C++ `NOTIMPLEMENTED` is not logged.
    fn reset_state(&self) {}

    /// `Invalidate()`: drops the reference to the fence, for when the context
    /// is lost. The default does nothing. The C++ `NOTIMPLEMENTED` is not
    /// logged.
    fn invalidate(&self) {}

    /// `GetGpuFenceHandle()`: the handle of the fence. Only valid on a fence
    /// that was created by `CreateForGpuFence`. The default is a null handle.
    fn get_gpu_fence_handle(&self) -> GpuFenceHandle {
        GpuFenceHandle::default()
    }

    /// `GetGpuFence()`: a `GpuFence` that holds the handle, or `None` when the
    /// handle is null.
    fn get_gpu_fence(&self) -> Option<GpuFence> {
        let handle = self.get_gpu_fence_handle();
        if handle.is_null() {
            return None;
        }
        Some(GpuFence::new(handle))
    }
}

/// The current GL state and the fence classes that `GLFence` chooses between.
pub trait GlFenceEnvironment {
    /// `g_current_gl_version->is_es3`.
    fn gl_version_is_es3(&self) -> bool;

    /// `g_current_gl_driver->ext.b_GL_NV_fence`.
    fn driver_has_nv_fence(&self) -> bool;

    /// `GLDisplayEGL::GetDisplayForCurrentContext()`.
    fn display_for_current_context(&self) -> Option<Rc<dyn EglDisplayApi>>;

    /// `GLSurfaceEGL::GetGLDisplayEGL()`: the display of the default GPU
    /// preference.
    fn default_display(&self) -> Option<Rc<dyn EglDisplayApi>>;

    /// `std::make_unique<GLFenceARB>()`.
    fn new_arb_fence(&self) -> Box<dyn GlFence>;

    /// `GLFenceEGL::Create()`. Returns `None` when the EGL fence cannot be made.
    fn new_egl_fence(&self) -> Option<Box<dyn GlFence>>;

    /// `std::make_unique<GLFenceNV>()`.
    fn new_nv_fence(&self) -> Box<dyn GlFence>;

    /// `GLFenceAndroidNativeFenceSync::CreateFromGpuFenceHandle()`.
    fn new_native_fence_from_handle(&self, handle: GpuFenceHandle) -> Box<dyn GlFence>;

    /// `GLFenceAndroidNativeFenceSync::CreateForGpuFence()`.
    fn new_native_fence_for_gpu_fence(&self) -> Box<dyn GlFence>;
}

/// `GLFence::IsSupported()`: whether a fence can be made with the current
/// context.
pub fn is_supported(env: &dyn GlFenceEnvironment) -> bool {
    let display = env.display_for_current_context();
    env.gl_version_is_es3()
        || display
            .as_ref()
            .is_some_and(|display| display.supports(EglExtension::KhrFenceSync))
        || env.driver_has_nv_fence()
}

/// `GLFence::Create()`: makes the best fence for the current context, or
/// `None` when there is none.
///
/// The C++ `DCHECK`s on the context and on the result are not ported.
pub fn create(env: &dyn GlFenceEnvironment) -> Option<Box<dyn GlFence>> {
    let display = env.display_for_current_context();

    // Prefer the EGL fence, which needs no GL context switch.
    if let Some(display) = display.as_ref() {
        if display.supports(EglExtension::KhrFenceSync)
            && display.supports(EglExtension::KhrWaitSync)
        {
            return env.new_egl_fence();
        }
    }

    if env.gl_version_is_es3() {
        // Prefer ARB_sync, which supports the server-side wait.
        Some(env.new_arb_fence())
    } else if display
        .as_ref()
        .is_some_and(|display| display.supports(EglExtension::KhrFenceSync))
    {
        // `!BUILDFLAG(IS_APPLE)`: the Linux build has this branch.
        env.new_egl_fence()
    } else if env.driver_has_nv_fence() {
        Some(env.new_nv_fence())
    } else {
        None
    }
}

/// `GLFence::IsGpuFenceSupported()`: whether GPU fences can be made. On Linux
/// this is the native fence sync of the default display.
///
/// C++ dereferences a null display here. This returns `false` instead.
pub fn is_gpu_fence_supported(env: &dyn GlFenceEnvironment) -> bool {
    env.default_display()
        .is_some_and(|display| display.native_fence_sync_supported())
}

/// `GLFence::CreateFromGpuFenceHandle()`: consumes the handle, and makes a
/// local GL fence that is paired with it.
pub fn create_from_gpu_fence_handle(
    env: &dyn GlFenceEnvironment,
    gpu_fence_handle: GpuFenceHandle,
) -> Box<dyn GlFence> {
    env.new_native_fence_from_handle(gpu_fence_handle)
}

/// `GLFence::CreateFromGpuFence()`: clones the handle of `gpu_fence`, and makes
/// a local GL fence that is paired with the clone.
pub fn create_from_gpu_fence(
    env: &dyn GlFenceEnvironment,
    gpu_fence: &GpuFence,
    features: &FeatureList,
) -> Box<dyn GlFence> {
    let handle = gpu_fence.get_gpu_fence_handle().clone_handle(features);
    create_from_gpu_fence_handle(env, handle)
}

/// `GLFence::CreateForGpuFence()`: makes a fence that `GetGpuFence` can use.
pub fn create_for_gpu_fence(env: &dyn GlFenceEnvironment) -> Box<dyn GlFence> {
    env.new_native_fence_for_gpu_fence()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use ui_gl_s1::gl_bindings::EglDisplay;
    use ui_gl_s1::gl_display::{
        DisplayPlatform, DisplayType, GlDisplay, GlDisplayBase, GlDisplayEgl,
    };

    use ui_gl_s1::gpu_preference::DisplayKey;

    use super::*;
    use crate::gl_display_egl_api::{EglConfig, EglInt, EglNativeWindow, EglSurface, EglSync};

    /// A display with the given extensions. Only the extension answers are
    /// used. The EGL calls are not needed by the fence code, so they are
    /// unreachable here.
    struct FakeDisplay {
        extensions: Vec<EglExtension>,
        native_fence_sync: bool,
        base: GlDisplayBase,
    }

    impl FakeDisplay {
        fn with(extensions: &[EglExtension]) -> Rc<dyn EglDisplayApi> {
            Rc::new(FakeDisplay {
                extensions: extensions.to_vec(),
                native_fence_sync: false,
                base: GlDisplayBase::new(0, DisplayKey::Default, DisplayPlatform::Egl),
            })
        }
    }

    impl GlDisplay for FakeDisplay {
        fn base(&self) -> &GlDisplayBase {
            &self.base
        }
        fn get_display(&self) -> Option<usize> {
            None
        }
        fn shutdown(&mut self) {}
        fn is_initialized(&self) -> bool {
            true
        }
        fn initialize(&mut self, _other_display: &dyn GlDisplay) -> bool {
            true
        }
    }

    impl GlDisplayEgl for FakeDisplay {
        fn get_display_for_current_context() -> Option<Box<dyn GlDisplayEgl>>
        where
            Self: Sized,
        {
            None
        }
        fn set_display(&mut self, _display: usize) {}
        fn get_native_display(&self) -> ui_gl_s1::gl_display::EglDisplayPlatform {
            ui_gl_s1::gl_display::EglDisplayPlatform::default()
        }
        fn enable_angle_debug_layer() {}
        fn get_display_type(&self) -> DisplayType {
            DisplayType::default()
        }
        fn is_egl_surfaceless_context_supported(&mut self) -> bool {
            false
        }
        fn is_egl_context_priority_supported(&mut self) -> bool {
            false
        }
        fn is_android_native_fence_sync_supported(&mut self) -> bool {
            self.native_fence_sync
        }
        fn is_angle_external_context_and_surface_supported(&mut self) -> bool {
            false
        }
        fn initialize_with_displays(
            &mut self,
            _supports_angle: bool,
            _init_displays: &[DisplayType],
            _native_display: ui_gl_s1::gl_display::EglDisplayPlatform,
        ) -> bool {
            true
        }
        fn initialize_for_testing(&mut self) {}
        fn initialize_extension_settings(&mut self) -> bool {
            true
        }
    }

    impl EglDisplayApi for FakeDisplay {
        fn egl_display(&self) -> EglDisplay {
            0
        }
        fn supports(&self, extension: EglExtension) -> bool {
            self.extensions.contains(&extension)
        }
        fn native_fence_sync_supported(&self) -> bool {
            self.native_fence_sync
        }
        fn current_display(&self) -> EglDisplay {
            0
        }
        fn choose_config_count(&self, _attribs: &[EglInt]) -> Option<usize> {
            None
        }
        fn choose_configs(&self, _attribs: &[EglInt], _max: usize) -> Option<Vec<EglConfig>> {
            None
        }
        fn get_config_attrib(&self, _config: EglConfig, _attribute: EglInt) -> Option<EglInt> {
            None
        }
        fn create_window_surface(
            &self,
            _config: EglConfig,
            _window: EglNativeWindow,
            _attribs: &[EglInt],
        ) -> EglSurface {
            0
        }
        fn create_pbuffer_surface(&self, _config: EglConfig, _attribs: &[EglInt]) -> EglSurface {
            0
        }
        fn destroy_surface(&self, _surface: EglSurface) -> bool {
            false
        }
        fn swap_buffers(&self, _surface: EglSurface) -> bool {
            false
        }
        fn swap_buffers_with_damage(
            &self,
            _surface: EglSurface,
            _rects: &[EglInt],
            _num_rects: EglInt,
        ) -> bool {
            false
        }
        fn swap_interval(&self, _interval: EglInt) -> bool {
            false
        }
        fn query_surface(&self, _surface: EglSurface, _attribute: EglInt) -> Option<EglInt> {
            None
        }
        fn surface_attrib(&self, _surface: EglSurface, _attribute: EglInt, _value: EglInt) -> bool {
            false
        }
        fn query_surface_pointer(&self, _surface: EglSurface, _attribute: EglInt) -> Option<usize> {
            None
        }
        fn get_sync_values(&self, _surface: EglSurface) -> Option<(u64, u64, u64)> {
            None
        }
        fn get_msc_rate(&self, _surface: EglSurface) -> Option<(i32, i32)> {
            None
        }
        fn get_next_frame_id(&self, _surface: EglSurface) -> Option<u64> {
            None
        }
        fn get_compositor_timing_supported(&self, _surface: EglSurface, _name: EglInt) -> bool {
            false
        }
        fn get_frame_timestamp_supported(&self, _surface: EglSurface, _name: EglInt) -> bool {
            false
        }
        fn get_compositor_timing(&self, _surface: EglSurface, _name: EglInt) -> Option<i64> {
            None
        }
        fn get_frame_timestamps(
            &self,
            _surface: EglSurface,
            _frame_id: u64,
            _names: &[EglInt],
        ) -> Option<Vec<i64>> {
            None
        }
        fn create_sync(&self, _sync_type: EglInt, _attribs: &[EglInt]) -> EglSync {
            0
        }
        fn destroy_sync(&self, _sync: EglSync) -> bool {
            false
        }
        fn client_wait_sync(&self, _sync: EglSync, _flags: EglInt, _timeout: u64) -> EglInt {
            0
        }
        fn wait_sync(&self, _sync: EglSync, _flags: EglInt) -> EglInt {
            0
        }
    }

    /// A fence that records which kind it is.
    struct KindFence(&'static str);

    impl KindFence {
        fn kind(&self) -> &'static str {
            self.0
        }
    }

    impl GlFence for KindFence {
        fn has_completed(&self) -> bool {
            false
        }
        fn client_wait(&self) {}
        fn server_wait(&self) {}
    }

    /// An environment with a settable GL version, driver and display, which
    /// records the fences that are made.
    struct FakeEnv {
        es3: bool,
        nv: bool,
        display: Option<Rc<dyn EglDisplayApi>>,
        made: RefCell<Vec<&'static str>>,
        egl_fence_available: bool,
    }

    impl FakeEnv {
        fn new(es3: bool, nv: bool, display: Option<Rc<dyn EglDisplayApi>>) -> Self {
            Self {
                es3,
                nv,
                display,
                made: RefCell::new(Vec::new()),
                egl_fence_available: true,
            }
        }
    }

    impl GlFenceEnvironment for FakeEnv {
        fn gl_version_is_es3(&self) -> bool {
            self.es3
        }
        fn driver_has_nv_fence(&self) -> bool {
            self.nv
        }
        fn display_for_current_context(&self) -> Option<Rc<dyn EglDisplayApi>> {
            self.display.clone()
        }
        fn default_display(&self) -> Option<Rc<dyn EglDisplayApi>> {
            self.display.clone()
        }
        fn new_arb_fence(&self) -> Box<dyn GlFence> {
            self.made.borrow_mut().push("arb");
            Box::new(KindFence("arb"))
        }
        fn new_egl_fence(&self) -> Option<Box<dyn GlFence>> {
            if !self.egl_fence_available {
                return None;
            }
            self.made.borrow_mut().push("egl");
            Some(Box::new(KindFence("egl")))
        }
        fn new_nv_fence(&self) -> Box<dyn GlFence> {
            self.made.borrow_mut().push("nv");
            Box::new(KindFence("nv"))
        }
        fn new_native_fence_from_handle(&self, _handle: GpuFenceHandle) -> Box<dyn GlFence> {
            self.made.borrow_mut().push("native");
            Box::new(KindFence("native"))
        }
        fn new_native_fence_for_gpu_fence(&self) -> Box<dyn GlFence> {
            self.made.borrow_mut().push("native_for_gpu_fence");
            Box::new(KindFence("native_for_gpu_fence"))
        }
    }

    #[test]
    fn default_fence_has_no_handle_and_no_gpu_fence() {
        let fence = KindFence("arb");
        assert_eq!(fence.kind(), "arb");
        assert!(!fence.reset_supported());
        assert!(fence.get_gpu_fence_handle().is_null());
        assert!(fence.get_gpu_fence().is_none());
    }

    #[test]
    fn is_supported_with_es3_needs_no_extension() {
        let env = FakeEnv::new(true, false, None);
        assert!(is_supported(&env));
    }

    #[test]
    fn is_supported_with_egl_fence_sync_on_es2() {
        let env = FakeEnv::new(
            false,
            false,
            Some(FakeDisplay::with(&[EglExtension::KhrFenceSync])),
        );
        assert!(is_supported(&env));
    }

    #[test]
    fn is_supported_with_nv_fence_on_desktop() {
        let env = FakeEnv::new(false, true, None);
        assert!(is_supported(&env));
    }

    #[test]
    fn is_not_supported_without_any_of_them() {
        let env = FakeEnv::new(false, false, None);
        assert!(!is_supported(&env));
    }

    #[test]
    fn create_prefers_egl_when_wait_sync_is_also_there() {
        let env = FakeEnv::new(
            true,
            true,
            Some(FakeDisplay::with(&[
                EglExtension::KhrFenceSync,
                EglExtension::KhrWaitSync,
            ])),
        );
        assert!(create(&env).is_some());
        assert_eq!(env.made.borrow().as_slice(), ["egl"]);
    }

    #[test]
    fn create_uses_arb_on_es3_without_egl_wait_sync() {
        let env = FakeEnv::new(true, true, Some(FakeDisplay::with(&[])));
        assert!(create(&env).is_some());
        assert_eq!(env.made.borrow().as_slice(), ["arb"]);
    }

    #[test]
    fn create_uses_egl_on_es2_with_fence_sync() {
        let env = FakeEnv::new(
            false,
            true,
            Some(FakeDisplay::with(&[EglExtension::KhrFenceSync])),
        );
        assert!(create(&env).is_some());
        assert_eq!(env.made.borrow().as_slice(), ["egl"]);
    }

    #[test]
    fn create_uses_nv_fence_when_the_driver_has_it() {
        let env = FakeEnv::new(false, true, None);
        assert!(create(&env).is_some());
        assert_eq!(env.made.borrow().as_slice(), ["nv"]);
    }

    #[test]
    fn create_returns_none_without_a_fence_kind() {
        let env = FakeEnv::new(false, false, None);
        assert!(create(&env).is_none());
        assert!(env.made.borrow().is_empty());
    }

    #[test]
    fn create_returns_none_when_the_egl_fence_fails_on_the_wait_sync_path() {
        let mut env = FakeEnv::new(
            true,
            false,
            Some(FakeDisplay::with(&[
                EglExtension::KhrFenceSync,
                EglExtension::KhrWaitSync,
            ])),
        );
        env.egl_fence_available = false;
        // The EGL fence is preferred, and when it cannot be made the result is
        // `None`, as in C++, which does not try the other kinds.
        assert!(create(&env).is_none());
        assert!(env.made.borrow().is_empty());
    }

    #[test]
    fn gpu_fence_support_follows_the_default_display() {
        let env = FakeEnv::new(false, false, None);
        assert!(!is_gpu_fence_supported(&env));
    }

    #[test]
    fn create_for_gpu_fence_makes_the_native_fence() {
        let env = FakeEnv::new(false, false, None);
        let _fence = create_for_gpu_fence(&env);
        assert_eq!(env.made.borrow().as_slice(), ["native_for_gpu_fence"]);
    }
}
