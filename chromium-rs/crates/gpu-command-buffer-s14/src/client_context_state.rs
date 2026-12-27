// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/command_buffer/client/client_context_state.{h,cc}, with the
//! generated client_context_state_autogen.h and _impl_autogen.h.

use gpu_command_buffer_s3::gl2_types::{GLenum, GLint, GLsizei};

use crate::gl_enums::*;

/// Cached enable state of the capabilities that the client tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnableFlags {
    pub blend: bool,
    pub cull_face: bool,
    pub depth_test: bool,
    pub dither: bool,
    pub polygon_offset_fill: bool,
    pub sample_alpha_to_coverage: bool,
    pub sample_coverage: bool,
    pub scissor_test: bool,
    pub stencil_test: bool,
    pub rasterizer_discard: bool,
    pub primitive_restart_fixed_index: bool,
}

impl Default for EnableFlags {
    /// `EnableFlags::EnableFlags()`. Dither is on by default in GL.
    fn default() -> Self {
        EnableFlags {
            blend: false,
            cull_face: false,
            depth_test: false,
            dither: true,
            polygon_offset_fill: false,
            sample_alpha_to_coverage: false,
            sample_coverage: false,
            scissor_test: false,
            stencil_test: false,
            rasterizer_discard: false,
            primitive_restart_fixed_index: false,
        }
    }
}

impl EnableFlags {
    /// The cached flag of a capability, or `None` if the capability is not
    /// cached.
    fn flag(&self, cap: GLenum) -> Option<bool> {
        match cap {
            GL_BLEND => Some(self.blend),
            GL_CULL_FACE => Some(self.cull_face),
            GL_DEPTH_TEST => Some(self.depth_test),
            GL_DITHER => Some(self.dither),
            GL_POLYGON_OFFSET_FILL => Some(self.polygon_offset_fill),
            GL_SAMPLE_ALPHA_TO_COVERAGE => Some(self.sample_alpha_to_coverage),
            GL_SAMPLE_COVERAGE => Some(self.sample_coverage),
            GL_SCISSOR_TEST => Some(self.scissor_test),
            GL_STENCIL_TEST => Some(self.stencil_test),
            GL_RASTERIZER_DISCARD => Some(self.rasterizer_discard),
            GL_PRIMITIVE_RESTART_FIXED_INDEX => Some(self.primitive_restart_fixed_index),
            _ => None,
        }
    }

    fn flag_mut(&mut self, cap: GLenum) -> Option<&mut bool> {
        match cap {
            GL_BLEND => Some(&mut self.blend),
            GL_CULL_FACE => Some(&mut self.cull_face),
            GL_DEPTH_TEST => Some(&mut self.depth_test),
            GL_DITHER => Some(&mut self.dither),
            GL_POLYGON_OFFSET_FILL => Some(&mut self.polygon_offset_fill),
            GL_SAMPLE_ALPHA_TO_COVERAGE => Some(&mut self.sample_alpha_to_coverage),
            GL_SAMPLE_COVERAGE => Some(&mut self.sample_coverage),
            GL_SCISSOR_TEST => Some(&mut self.scissor_test),
            GL_STENCIL_TEST => Some(&mut self.stencil_test),
            GL_RASTERIZER_DISCARD => Some(&mut self.rasterizer_discard),
            GL_PRIMITIVE_RESTART_FIXED_INDEX => Some(&mut self.primitive_restart_fixed_index),
            _ => None,
        }
    }
}

/// `ClientContextState`: the GL state that the client caches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClientContextState {
    pub enable_flags: EnableFlags,
    pub viewport_x: GLint,
    pub viewport_y: GLint,
    pub viewport_width: GLsizei,
    pub viewport_height: GLsizei,
}

impl ClientContextState {
    /// `GetEnabled`. Returns `None` if the capability is not cached (C++
    /// returns false and leaves `enabled` alone). Otherwise returns the cached
    /// state.
    pub fn get_enabled(&self, cap: GLenum) -> Option<bool> {
        self.enable_flags.flag(cap)
    }

    /// `SetCapabilityState`. Returns `None` if the capability is not cached (C++
    /// returns false). Otherwise returns `Some(changed)`: whether the cached
    /// state was different from `enabled`.
    pub fn set_capability_state(&mut self, cap: GLenum, enabled: bool) -> Option<bool> {
        let flag = self.enable_flags.flag_mut(cap)?;
        let changed = *flag != enabled;
        *flag = enabled;
        Some(changed)
    }

    /// `SetViewport`: caches the user's valid viewport. The width and height
    /// must not be negative (a DCHECK in C++).
    pub fn set_viewport(&mut self, x: GLint, y: GLint, width: GLsizei, height: GLsizei) {
        debug_assert!(0 <= width);
        debug_assert!(0 <= height);
        self.viewport_x = x;
        self.viewport_y = y;
        self.viewport_width = width;
        self.viewport_height = height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp_constructor() {
        let state = ClientContextState::default();
        assert!(state.enable_flags.dither);
        assert!(!state.enable_flags.blend);
        assert_eq!(state.viewport_x, 0);
        assert_eq!(state.viewport_y, 0);
        assert_eq!(state.viewport_width, 0);
        assert_eq!(state.viewport_height, 0);
    }

    #[test]
    fn get_enabled_reads_cached_flag() {
        let mut state = ClientContextState::default();
        assert_eq!(state.get_enabled(GL_DITHER), Some(true));
        assert_eq!(state.get_enabled(GL_BLEND), Some(false));
        assert_eq!(state.get_enabled(GL_SCISSOR_TEST), Some(false));
        assert_eq!(
            state.set_capability_state(GL_SCISSOR_TEST, true),
            Some(true)
        );
        assert_eq!(state.get_enabled(GL_SCISSOR_TEST), Some(true));
    }

    #[test]
    fn get_enabled_unknown_cap_is_not_cached() {
        let state = ClientContextState::default();
        assert_eq!(state.get_enabled(0x1234), None);
    }

    #[test]
    fn set_capability_state_reports_changes() {
        let mut state = ClientContextState::default();
        // Dither starts on, so turning it on again changes nothing.
        assert_eq!(state.set_capability_state(GL_DITHER, true), Some(false));
        assert_eq!(state.set_capability_state(GL_DITHER, false), Some(true));
        assert!(!state.enable_flags.dither);
        assert_eq!(state.set_capability_state(GL_DITHER, false), Some(false));
    }

    #[test]
    fn set_capability_state_unknown_cap_changes_nothing() {
        let mut state = ClientContextState::default();
        let before = state;
        assert_eq!(state.set_capability_state(0x1234, true), None);
        assert_eq!(state, before);
    }

    #[test]
    fn every_cached_cap_round_trips() {
        let caps = [
            GL_BLEND,
            GL_CULL_FACE,
            GL_DEPTH_TEST,
            GL_DITHER,
            GL_POLYGON_OFFSET_FILL,
            GL_SAMPLE_ALPHA_TO_COVERAGE,
            GL_SAMPLE_COVERAGE,
            GL_SCISSOR_TEST,
            GL_STENCIL_TEST,
            GL_RASTERIZER_DISCARD,
            GL_PRIMITIVE_RESTART_FIXED_INDEX,
        ];
        let mut state = ClientContextState::default();
        for cap in caps {
            let initial = state.get_enabled(cap);
            assert!(initial.is_some());
            state.set_capability_state(cap, true);
            assert_eq!(state.get_enabled(cap), Some(true));
            state.set_capability_state(cap, false);
            assert_eq!(state.get_enabled(cap), Some(false));
        }
    }

    #[test]
    fn set_viewport_stores_all_four_values() {
        let mut state = ClientContextState::default();
        state.set_viewport(-3, 5, 640, 480);
        assert_eq!(state.viewport_x, -3);
        assert_eq!(state.viewport_y, 5);
        assert_eq!(state.viewport_width, 640);
        assert_eq!(state.viewport_height, 480);
    }
}
