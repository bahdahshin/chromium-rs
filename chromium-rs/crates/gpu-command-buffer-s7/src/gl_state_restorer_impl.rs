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
/// The `prev_state` argument of `RestoreState` is not used. See the
/// documentation of the crate.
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

impl<D> GlStateRestorer for GlStateRestorerImpl<D>
where
    D: GlContextVirtualDelegate<QueryManager = QueryManager>,
{
    /// `IsInitialized()`.
    fn is_initialized(&self) -> bool {
        self.delegate()
            .is_some_and(|delegate| delegate.borrow().initialized())
    }

    /// `RestoreState(prev_state)`. The C++ passes the context state of the
    /// previous restorer, when it has one. This port cannot reach that state,
    /// so the decoder restores all of its state, as it does when there is no
    /// previous state.
    fn restore_state(&self, _prev_state: Option<&dyn GlStateRestorer>) {
        if let Some(delegate) = self.delegate() {
            delegate.borrow_mut().restore_state(None);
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
