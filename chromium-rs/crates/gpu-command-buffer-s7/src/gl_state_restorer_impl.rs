// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gl_state_restorer_impl.h` and `.cc`.
//!
//! [`GlStateRestorerImpl`] implements the GL state restorer of a virtual
//! context by forwarding to its decoder, which is a [`GlContextVirtualDelegate`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gpu_command_buffer_s3::gl_context_virtual_delegate::GlContextVirtualDelegate;
use ui_gl_s1::gl_state_restorer::GlStateRestorer;

use crate::query_manager::QueryManager;

/// `gpu::GLStateRestorerImpl`: forwards the state restoring calls to a decoder.
///
/// The decoder is held weakly, as the C++ `WeakPtr` is. A decoder that is gone
/// makes every call do nothing, where the C++ dereferences a null pointer.
///
/// `RestoreState(prev_state)` gives the previous restorer's context state when
/// that restorer has another decoder. See its method.
pub struct GlStateRestorerImpl<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager>,
{
    delegate: Weak<RefCell<D>>,
}

impl<D> GlStateRestorerImpl<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager>,
{
    /// `GLStateRestorerImpl(delegate)`.
    pub fn new(delegate: Weak<RefCell<D>>) -> Self {
        Self { delegate }
    }

    /// The decoder, if it still exists.
    fn delegate(&self) -> Option<Rc<RefCell<D>>> {
        self.delegate.upgrade()
    }
}

/// `GLStateRestorerImpl::GetContextState()`: the context state of the decoder.
/// The C++ returns a pointer into the decoder. Here the decoder is borrowed
/// while the caller uses the state.
fn context_state<D>(delegate: &mut D) -> Option<&<D as GlContextVirtualDelegate>::ContextState>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager>,
{
    delegate.get_context_state()
}

impl<D> GlStateRestorer for GlStateRestorerImpl<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager> + 'static,
{
    /// The restorer itself, so that [`GlStateRestorer::restore_state`] of the
    /// next restorer can downcast it, as the C++ `static_cast` does.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    /// `IsInitialized()`.
    fn is_initialized(&self) -> bool {
        self.delegate()
            .is_some_and(|delegate| delegate.borrow().initialized())
    }

    /// `RestoreState(prev_state)`. The previous restorer's delegate gives its
    /// context state to the delegate, as the C++ does. A previous restorer that
    /// is not a `GlStateRestorerImpl` counts as no previous state; the C++ casts
    /// it, which is not defined. When the previous restorer has this same
    /// delegate, the state cannot be borrowed twice, so no previous state is
    /// given, and the decoder restores all of its state.
    fn restore_state(&self, prev_state: Option<&dyn GlStateRestorer>) {
        let Some(delegate) = self.delegate() else {
            return;
        };
        let prev_delegate = prev_state
            .and_then(GlStateRestorer::as_any)
            .and_then(|prev| prev.downcast_ref::<GlStateRestorerImpl<D>>())
            .and_then(GlStateRestorerImpl::delegate);
        match prev_delegate {
            Some(prev) if !Rc::ptr_eq(&prev, &delegate) => {
                let mut prev = prev.borrow_mut();
                let state = context_state(&mut *prev);
                delegate.borrow_mut().restore_state(state);
            }
            _ => delegate.borrow_mut().restore_state(None),
        }
    }

    /// `RestoreAllTextureUnitAndSamplerBindings()`.
    fn restore_all_texture_unit_and_sampler_bindings(&self) {
        if let Some(delegate) = self.delegate() {
            delegate
                .borrow()
                .restore_all_texture_unit_and_sampler_bindings(None);
        }
    }

    /// `RestoreActiveTexture()`.
    fn restore_active_texture(&self) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow().restore_active_texture();
        }
    }

    /// `RestoreActiveTextureUnitBinding(target)`.
    fn restore_active_texture_unit_binding(&self, target: u32) {
        if let Some(delegate) = self.delegate() {
            delegate
                .borrow()
                .restore_active_texture_unit_binding(target);
        }
    }

    /// `RestoreAllExternalTextureBindingsIfNeeded()`.
    fn restore_all_external_texture_bindings_if_needed(&self) {
        if let Some(delegate) = self.delegate() {
            delegate
                .borrow_mut()
                .restore_all_external_texture_bindings_if_needed();
        }
    }

    /// `RestoreFramebufferBindings()`.
    fn restore_framebuffer_bindings(&self) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow().restore_framebuffer_bindings();
        }
    }

    /// `RestoreProgramBindings()`.
    fn restore_program_bindings(&self) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow().restore_program_bindings();
        }
    }

    /// `RestoreBufferBinding(target)`.
    fn restore_buffer_binding(&self, target: u32) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow_mut().restore_buffer_binding(target);
        }
    }

    /// `RestoreVertexAttribArray(index)`.
    fn restore_vertex_attrib_array(&self, index: u32) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow_mut().restore_vertex_attrib_array(index);
        }
    }

    /// `PauseTransformFeedback()`.
    fn pause_transform_feedback(&self) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow_mut().pause_transform_feedback();
        }
    }

    /// `PauseQueries()`: pauses the queries of the decoder's query manager.
    fn pause_queries(&self) {
        if let Some(delegate) = self.delegate() {
            if let Some(query_manager) = delegate.borrow_mut().get_query_manager() {
                query_manager.pause_queries();
            }
        }
    }

    /// `ResumeQueries()`: resumes the queries of the decoder's query manager.
    fn resume_queries(&self) {
        if let Some(delegate) = self.delegate() {
            if let Some(query_manager) = delegate.borrow_mut().get_query_manager() {
                query_manager.resume_queries();
            }
        }
    }
}
