// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gl_context_virtual.h` and `.cc`.
//!
//! A virtual GL context shares one real context, and makes it current for the
//! decoder that owns the virtual context. The C++ class is a `gl::GLContext`
//! subclass. Here it is the platform part of a [`GlContext`], which implements
//! [`GlContextImpl`] and forwards to the real context.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::Clock;
use gpu_command_buffer_s3::gl_context_virtual_delegate::GlContextVirtualDelegate;
use ui_gl_s1::gl_context::GlSurface;
use ui_gl_s1::gl_context::{
    GlContext, GlContextAttribs, GlContextImpl, GlPlatform, OwnedExtensions, GL_NO_ERROR,
};
use ui_gl_s1::gl_display::GlDisplayEgl;
use ui_gl_s1::gl_share_group::GlShareGroup;
use ui_gl_s1::gpu_timing::{GpuTimingClient, GpuTimingGl};

use crate::gl_state_restorer_impl::GlStateRestorerImpl;
use crate::query_manager::QueryManager;

/// `GL_UNKNOWN_CONTEXT_RESET_EXT`. The value 0x8255 was compared with
/// `GL_UNKNOWN_CONTEXT_RESET_ARB` in `gpu/GLES2/gl2extchromium.h` of the source
/// tree. The `_EXT` name itself is not defined in the source tree.
pub const GL_UNKNOWN_CONTEXT_RESET_EXT: u32 = 0x8255;

/// `gpu::GLContextVirtual`: the platform part of a virtual context. It holds the
/// real context that it shares, and the decoder that owns the virtual context.
///
/// The decoder is held weakly, as the C++ `WeakPtr` is.
pub struct GlContextVirtual<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager> + 'static,
{
    /// `shared_context_`: the real context. `None` after the virtual context
    /// has been destroyed.
    shared_context: RefCell<Option<Rc<GlContext>>>,
    /// `delegate_`.
    delegate: Weak<RefCell<D>>,
}

impl<D> GlContextVirtual<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager> + 'static,
{
    /// Makes a virtual context: `GLContextVirtual(share_group, shared_context,
    /// delegate)`. The `platform` supplies what the GL context of this crate
    /// needs.
    pub fn create(
        platform: Rc<dyn GlPlatform>,
        share_group: Rc<RefCell<GlShareGroup>>,
        shared_context: Rc<GlContext>,
        delegate: Weak<RefCell<D>>,
    ) -> Rc<GlContext> {
        GlContext::new(
            Some(share_group),
            platform,
            Box::new(Self {
                shared_context: RefCell::new(Some(shared_context)),
                delegate,
            }),
        )
    }

    /// The real context, if the virtual context has not been destroyed.
    fn shared(&self) -> Option<Rc<GlContext>> {
        self.shared_context.borrow().clone()
    }

    /// `GetGLVersion()`: the version of the real context. The `GlContext` of
    /// this crate does not call it; see the crate documentation.
    pub fn get_gl_version(&self) -> String {
        self.shared()
            .map(|shared| shared.get_gl_version())
            .unwrap_or_default()
    }

    /// `GetGLRenderer()`: the renderer of the real context. See
    /// [`GlContextVirtual::get_gl_version`].
    pub fn get_gl_renderer(&self) -> String {
        self.shared()
            .map(|shared| shared.get_gl_renderer())
            .unwrap_or_default()
    }

    /// `CreateGPUTimingClient()`: a timing client of the real context. See
    /// [`GlContextVirtual::get_gl_version`].
    pub fn create_gpu_timing_client(
        &self,
        gl: Rc<dyn GpuTimingGl>,
        clock: Rc<dyn Clock>,
    ) -> Option<Rc<GpuTimingClient>> {
        self.shared()?.create_gpu_timing_client(gl, clock)
    }
}

impl<D> Drop for GlContextVirtual<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager> + 'static,
{
    /// `~GLContextVirtual()`, which runs `Destroy()`. The release of the
    /// virtual context is in [`GlContextImpl::on_drop`], which `GlContext` calls
    /// before it drops this platform part. Here only the shared real context is
    /// dropped, if `on_drop` has not already done so. The `OnContextWillDestroy()`
    /// observer notification is made by [`GlContext::notify_will_destroy`], which
    /// the owner calls before the context is dropped.
    fn drop(&mut self) {
        let shared = self.shared_context.get_mut().take();
        drop(shared);
    }
}

impl<D> GlContextImpl for GlContextVirtual<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager> + 'static,
{
    /// `Destroy()` of the C++ destructor: `OnReleaseVirtuallyCurrent(this)` on
    /// the shared context, then `shared_context_ = nullptr`. `GlContext` calls
    /// this before it drops its platform part, so the shared context does not
    /// keep this context as its current virtual context.
    fn on_drop(&self, context: &GlContext) {
        if let Some(shared) = self.shared() {
            shared.on_release_virtually_current(context);
        }
        let released = self.shared_context.borrow_mut().take();
        drop(released);
    }

    /// `ReleaseCurrent(surface)`.
    fn release_current(&self, context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) {
        if context.is_current(surface) {
            if let Some(shared) = self.shared() {
                shared.on_release_virtually_current(context);
                shared.release_current(surface);
            }
        }
    }

    /// `IsCurrent(surface)`: a real surface needs to be current. Otherwise only
    /// the context itself is checked.
    fn is_current(&self, _context: &GlContext, surface: Option<&Rc<dyn GlSurface>>) -> bool {
        let Some(shared) = self.shared() else {
            return false;
        };
        match surface {
            Some(surface) if !surface.is_offscreen() => shared.is_current(Some(surface)),
            _ => shared.is_current(None),
        }
    }

    /// `GetHandle()`.
    fn get_handle(&self, _context: &GlContext) -> Option<usize> {
        self.shared()?.get_handle()
    }

    /// `GetExtensions()`.
    fn get_extensions(&self, _context: &GlContext) -> OwnedExtensions {
        self.shared()
            .map(|shared| shared.get_extensions())
            .unwrap_or_default()
    }

    /// `ResetExtensions()`.
    fn reset_extensions(&self, _context: &GlContext) {
        if let Some(shared) = self.shared() {
            shared.reset_extensions();
        }
    }

    /// `MakeCurrentImpl(surface)`. A virtual context needs its decoder to make
    /// it current. Without one it fails. The C++ `LOG(ERROR)` is left out.
    fn make_current_impl(&self, context: &GlContext, surface: &Rc<dyn GlSurface>) -> bool {
        if self.delegate.upgrade().is_none() {
            return false;
        }
        match self.shared() {
            Some(shared) => shared.make_virtually_current(context, surface),
            None => false,
        }
    }

    /// `InitializeImpl(compatible_surface, attribs)`: sets the state restorer
    /// of the decoder, and makes the context virtually current. The attributes
    /// are not used, as in C++.
    fn initialize_impl(
        &self,
        context: &GlContext,
        compatible_surface: &Rc<dyn GlSurface>,
        _attribs: &GlContextAttribs,
    ) -> bool {
        context.set_gl_state_restorer(Box::new(GlStateRestorerImpl::new(self.delegate.clone())));
        match self.shared() {
            Some(shared) => shared.make_virtually_current(context, compatible_surface),
            None => false,
        }
    }

    /// `CheckStickyGraphicsResetStatusImpl()`. A reset is reported with the
    /// unknown context, since the virtual context does not know which of the
    /// virtual contexts was responsible.
    fn check_sticky_graphics_reset_status_impl(&self, _context: &GlContext) -> u32 {
        let Some(shared) = self.shared() else {
            return GL_NO_ERROR;
        };
        let reset_status = shared.check_sticky_graphics_reset_status();
        if reset_status == GL_NO_ERROR {
            return GL_NO_ERROR;
        }
        // Do not pretend to know which of the virtual contexts was responsible.
        GL_UNKNOWN_CONTEXT_RESET_EXT
    }

    /// `SetUnbindFboOnMakeCurrent()`.
    fn set_unbind_fbo_on_make_current(&self, _context: &GlContext) {
        if let Some(shared) = self.shared() {
            shared.set_unbind_fbo_on_make_current();
        }
    }

    /// `ForceReleaseVirtuallyCurrent()`.
    fn force_release_virtually_current(&self, context: &GlContext) {
        if let Some(shared) = self.shared() {
            shared.on_release_virtually_current(context);
        }
    }

    /// `GetGLDisplayEGL()`.
    fn get_gl_display_egl(&self, _context: &GlContext) -> Option<Rc<dyn GlDisplayEgl>> {
        self.shared()?.get_gl_display_egl()
    }

    /// `SetSafeToForceGpuSwitch()`.
    fn set_safe_to_force_gpu_switch(&self, _context: &GlContext) {
        if let Some(shared) = self.shared() {
            shared.set_safe_to_force_gpu_switch();
        }
    }
}

#[cfg(test)]
mod tests;
