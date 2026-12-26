// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gl_context_virtual_delegate.h`, in `gpu`.
//!
//! The C++ class has pure virtual methods, so it is a trait. The GLES2 decoder
//! state (`gles2::ContextState`) and the query manager (`gpu::QueryManager`)
//! are not ported yet, so they are associated types that the implementer
//! gives. A null pointer in C++ is `None` here.

/// `gpu::GLContextVirtualDelegate`: the decoder state that a virtual GL
/// context needs to restore.
pub trait GlContextVirtualDelegate {
    /// `gpu::gles2::ContextState`.
    type ContextState;
    /// `gpu::QueryManager`.
    type QueryManager;

    /// `initialized()`.
    fn initialized(&self) -> bool;

    /// `GetContextState()`.
    fn get_context_state(&mut self) -> Option<&Self::ContextState>;

    /// `RestoreState(prev_state)`: restores all of the decoder GL state.
    fn restore_state(&mut self, prev_state: Option<&Self::ContextState>);

    /// `RestoreGlobalState()`.
    fn restore_global_state(&self);

    /// `ClearAllAttributes()`.
    fn clear_all_attributes(&self);

    /// `RestoreActiveTexture()`.
    fn restore_active_texture(&self);

    /// `RestoreAllTextureUnitAndSamplerBindings(prev_state)`.
    fn restore_all_texture_unit_and_sampler_bindings(
        &self,
        prev_state: Option<&Self::ContextState>,
    );

    /// `RestoreActiveTextureUnitBinding(target)`.
    fn restore_active_texture_unit_binding(&self, target: u32);

    /// `RestoreBufferBinding(target)`.
    fn restore_buffer_binding(&mut self, target: u32);

    /// `RestoreBufferBindings()`.
    fn restore_buffer_bindings(&self);

    /// `RestoreFramebufferBindings()`.
    fn restore_framebuffer_bindings(&self);

    /// `RestoreRenderbufferBindings()`.
    fn restore_renderbuffer_bindings(&mut self);

    /// `RestoreProgramBindings()`.
    fn restore_program_bindings(&self);

    /// `RestoreTextureUnitBindings(unit)`.
    fn restore_texture_unit_bindings(&self, unit: u32);

    /// `RestoreVertexAttribArray(index)`.
    fn restore_vertex_attrib_array(&mut self, index: u32);

    /// `RestoreAllExternalTextureBindingsIfNeeded()`.
    fn restore_all_external_texture_bindings_if_needed(&mut self);

    /// `PauseTransformFeedback()`. Does nothing by default, as in C++.
    fn pause_transform_feedback(&mut self) {}

    /// `GetQueryManager()`.
    fn get_query_manager(&mut self) -> Option<&mut Self::QueryManager>;
}
