// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_state_restorer.h` and `.cc`: the interface for restoring GL state.

/// An interface for restoring GL state. It has only pure virtual methods, so it
/// is a trait. The constructor and destructor of the C++ class do nothing.
///
/// The methods take `&self`, because contexts share one restorer through `Rc`.
/// Implementations that change state use interior mutability.
pub trait GlStateRestorer {
    /// The restorer as its own type, for a downcast. An implementation whose
    /// `restore_state` casts the previous restorer, as the C++ does, returns
    /// itself. The default is `None`.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }

    fn is_initialized(&self) -> bool;
    fn restore_state(&self, prev_state: Option<&dyn GlStateRestorer>);
    fn restore_all_texture_unit_and_sampler_bindings(&self);
    fn restore_active_texture(&self);
    fn restore_active_texture_unit_binding(&self, target: u32);
    fn restore_all_external_texture_bindings_if_needed(&self);
    fn restore_framebuffer_bindings(&self);
    fn restore_program_bindings(&self);
    fn restore_buffer_binding(&self, target: u32);
    fn restore_vertex_attrib_array(&self, index: u32);
    fn pause_transform_feedback(&self);
    fn pause_queries(&self);
    fn resume_queries(&self);
}
