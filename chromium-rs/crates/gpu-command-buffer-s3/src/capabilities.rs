// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/capabilities.h` and `capabilities.cc`.
//!
//! The C++ structs are plain data with default values, so they are plain Rust
//! structs with a manual `Default`. The `base::flat_map` of DRM formats is a
//! `BTreeMap`, which keeps the same sorted order.
//!
//! The header also defines the GL enums it needs as macros. They are constants
//! here, with the same values.

use std::collections::BTreeMap;

pub const GL_FRAGMENT_SHADER: u32 = 0x8B30;
pub const GL_VERTEX_SHADER: u32 = 0x8B31;
pub const GL_LOW_FLOAT: u32 = 0x8DF0;
pub const GL_MEDIUM_FLOAT: u32 = 0x8DF1;
pub const GL_HIGH_FLOAT: u32 = 0x8DF2;
pub const GL_LOW_INT: u32 = 0x8DF3;
pub const GL_MEDIUM_INT: u32 = 0x8DF4;
pub const GL_HIGH_INT: u32 = 0x8DF5;

/// `gpu::Capabilities`: what the GPU service supports, for every context.
#[derive(Debug, Clone, PartialEq)]
pub struct Capabilities {
    /// Note this may be smaller than GL_MAX_TEXTURE_SIZE for a GLES context.
    pub max_texture_size: i32,
    pub egl_image_external: bool,
    pub egl_image_external_essl3: bool,
    pub texture_format_bgra8888: bool,
    pub texture_format_etc1_npot: bool,
    pub disable_mac_swangle_rgbx: bool,
    pub sync_query: bool,
    pub texture_rg: bool,
    pub texture_norm16: bool,
    pub texture_half_float_linear: bool,
    pub image_ar30: bool,
    pub image_ab30: bool,
    pub render_buffer_format_bgra8888: bool,
    pub msaa_is_slow: bool,
    pub avoid_stencil_buffers: bool,
    pub supports_yuv_readback: bool,
    pub mesa_framebuffer_flip_y: bool,
    /// Used by GPU raster.
    pub context_supports_distance_field_text: bool,
    pub use_deferred_graphite_submit: bool,
    /// DRM format to the modifiers that it supports.
    pub drm_formats_and_modifiers: BTreeMap<u32, Vec<u64>>,
    pub drm_device_id: u64,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            max_texture_size: 0,
            egl_image_external: false,
            egl_image_external_essl3: false,
            texture_format_bgra8888: false,
            texture_format_etc1_npot: false,
            disable_mac_swangle_rgbx: false,
            sync_query: false,
            texture_rg: false,
            texture_norm16: false,
            texture_half_float_linear: false,
            image_ar30: false,
            image_ab30: false,
            render_buffer_format_bgra8888: false,
            msaa_is_slow: false,
            avoid_stencil_buffers: false,
            supports_yuv_readback: false,
            mesa_framebuffer_flip_y: false,
            context_supports_distance_field_text: true,
            use_deferred_graphite_submit: false,
            drm_formats_and_modifiers: BTreeMap::new(),
            drm_device_id: 0,
        }
    }
}

/// `gpu::GLCapabilities::ShaderPrecision`: the range and precision of one
/// precision format of a shader stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShaderPrecision {
    pub min_range: i32,
    pub max_range: i32,
    pub precision: i32,
}

impl ShaderPrecision {
    /// `ShaderPrecision()`: all fields are zero.
    pub fn new() -> Self {
        Self::default()
    }
}

/// `GLCapabilities::PerStagePrecisions`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PerStagePrecisions {
    pub low_int: ShaderPrecision,
    pub medium_int: ShaderPrecision,
    pub high_int: ShaderPrecision,
    pub low_float: ShaderPrecision,
    pub medium_float: ShaderPrecision,
    pub high_float: ShaderPrecision,
}

/// `gpu::GLCapabilities`: the GL limits and features of a context.
#[derive(Debug, Clone, PartialEq)]
pub struct GLCapabilities {
    pub vertex_shader_precisions: PerStagePrecisions,
    pub fragment_shader_precisions: PerStagePrecisions,
    pub major_version: i32,
    pub minor_version: i32,
    pub max_combined_texture_image_units: i32,
    pub max_cube_map_texture_size: i32,
    pub max_fragment_uniform_vectors: i32,
    pub max_renderbuffer_size: i32,
    pub max_texture_image_units: i32,
    pub max_varying_vectors: i32,
    pub max_vertex_attribs: i32,
    pub max_vertex_texture_image_units: i32,
    pub max_vertex_uniform_vectors: i32,
    /// MAX_VIEWPORT_DIMS[0]
    pub max_viewport_width: i32,
    /// MAX_VIEWPORT_DIMS[1]
    pub max_viewport_height: i32,
    pub num_compressed_texture_formats: i32,
    pub num_shader_binary_formats: i32,
    pub max_3d_texture_size: i32,
    pub max_array_texture_layers: i32,
    pub max_color_attachments: i32,
    pub max_combined_fragment_uniform_components: i64,
    pub max_combined_uniform_blocks: i32,
    pub max_combined_vertex_uniform_components: i64,
    pub max_draw_buffers: i32,
    pub max_element_index: i64,
    pub max_elements_indices: i32,
    pub max_elements_vertices: i32,
    pub max_fragment_input_components: i32,
    pub max_fragment_uniform_blocks: i32,
    pub max_fragment_uniform_components: i32,
    pub max_program_texel_offset: i32,
    pub max_samples: i32,
    pub max_server_wait_timeout: i64,
    pub max_texture_lod_bias: f32,
    pub max_transform_feedback_interleaved_components: i32,
    pub max_transform_feedback_separate_attribs: i32,
    pub max_transform_feedback_separate_components: i32,
    pub max_uniform_block_size: i64,
    pub max_uniform_buffer_bindings: i32,
    pub max_varying_components: i32,
    pub max_vertex_output_components: i32,
    pub max_vertex_uniform_blocks: i32,
    pub max_vertex_uniform_components: i32,
    pub min_program_texel_offset: i32,
    pub num_program_binary_formats: i32,
    pub uniform_buffer_offset_alignment: i32,
    pub occlusion_query_boolean: bool,
    pub timer_queries: bool,
    /// Note this may be smaller than GL_MAX_TEXTURE_SIZE for a GLES context.
    pub max_texture_size: i32,
    pub sync_query: bool,
}

impl Default for GLCapabilities {
    fn default() -> Self {
        Self {
            vertex_shader_precisions: PerStagePrecisions::default(),
            fragment_shader_precisions: PerStagePrecisions::default(),
            major_version: 2,
            minor_version: 0,
            max_combined_texture_image_units: 0,
            max_cube_map_texture_size: 0,
            max_fragment_uniform_vectors: 0,
            max_renderbuffer_size: 0,
            max_texture_image_units: 0,
            max_varying_vectors: 0,
            max_vertex_attribs: 0,
            max_vertex_texture_image_units: 0,
            max_vertex_uniform_vectors: 0,
            max_viewport_width: 0,
            max_viewport_height: 0,
            num_compressed_texture_formats: 0,
            num_shader_binary_formats: 0,
            max_3d_texture_size: 0,
            max_array_texture_layers: 0,
            max_color_attachments: 0,
            max_combined_fragment_uniform_components: 0,
            max_combined_uniform_blocks: 0,
            max_combined_vertex_uniform_components: 0,
            max_draw_buffers: 0,
            max_element_index: 0,
            max_elements_indices: 0,
            max_elements_vertices: 0,
            max_fragment_input_components: 0,
            max_fragment_uniform_blocks: 0,
            max_fragment_uniform_components: 0,
            max_program_texel_offset: 0,
            max_samples: 0,
            max_server_wait_timeout: 0,
            max_texture_lod_bias: 0.0,
            max_transform_feedback_interleaved_components: 0,
            max_transform_feedback_separate_attribs: 0,
            max_transform_feedback_separate_components: 0,
            max_uniform_block_size: 0,
            max_uniform_buffer_bindings: 0,
            max_varying_components: 0,
            max_vertex_output_components: 0,
            max_vertex_uniform_blocks: 0,
            max_vertex_uniform_components: 0,
            min_program_texel_offset: 0,
            num_program_binary_formats: 0,
            uniform_buffer_offset_alignment: 1,
            occlusion_query_boolean: false,
            timer_queries: false,
            max_texture_size: 0,
            sync_query: false,
        }
    }
}

impl GLCapabilities {
    /// `VisitStagePrecisions`: calls `visitor` with the stage, the GL enum of
    /// each precision format, and the entry, in the same order as C++.
    pub fn visit_stage_precisions<F>(
        stage: u32,
        precisions: &mut PerStagePrecisions,
        visitor: &mut F,
    ) where
        F: FnMut(u32, u32, &mut ShaderPrecision),
    {
        visitor(stage, GL_LOW_INT, &mut precisions.low_int);
        visitor(stage, GL_MEDIUM_INT, &mut precisions.medium_int);
        visitor(stage, GL_HIGH_INT, &mut precisions.high_int);
        visitor(stage, GL_LOW_FLOAT, &mut precisions.low_float);
        visitor(stage, GL_MEDIUM_FLOAT, &mut precisions.medium_float);
        visitor(stage, GL_HIGH_FLOAT, &mut precisions.high_float);
    }

    /// `VisitPrecisions`: visits the vertex stage, then the fragment stage.
    pub fn visit_precisions<F>(&mut self, visitor: &mut F)
    where
        F: FnMut(u32, u32, &mut ShaderPrecision),
    {
        Self::visit_stage_precisions(
            GL_VERTEX_SHADER,
            &mut self.vertex_shader_precisions,
            visitor,
        );
        Self::visit_stage_precisions(
            GL_FRAGMENT_SHADER,
            &mut self.fragment_shader_precisions,
            visitor,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let caps = Capabilities::default();
        assert!(caps.context_supports_distance_field_text);
        assert_eq!(caps.max_texture_size, 0);
        assert!(caps.drm_formats_and_modifiers.is_empty());

        let gl = GLCapabilities::default();
        assert_eq!(gl.major_version, 2);
        assert_eq!(gl.minor_version, 0);
        assert_eq!(gl.uniform_buffer_offset_alignment, 1);
        assert_eq!(gl.max_texture_lod_bias, 0.0);
    }

    #[test]
    fn visit_precisions_visits_vertex_then_fragment() {
        let mut gl = GLCapabilities::default();
        let mut seen = Vec::new();
        gl.visit_precisions(&mut |stage, precision, _entry: &mut ShaderPrecision| {
            seen.push((stage, precision));
        });
        assert_eq!(
            seen,
            vec![
                (GL_VERTEX_SHADER, GL_LOW_INT),
                (GL_VERTEX_SHADER, GL_MEDIUM_INT),
                (GL_VERTEX_SHADER, GL_HIGH_INT),
                (GL_VERTEX_SHADER, GL_LOW_FLOAT),
                (GL_VERTEX_SHADER, GL_MEDIUM_FLOAT),
                (GL_VERTEX_SHADER, GL_HIGH_FLOAT),
                (GL_FRAGMENT_SHADER, GL_LOW_INT),
                (GL_FRAGMENT_SHADER, GL_MEDIUM_INT),
                (GL_FRAGMENT_SHADER, GL_HIGH_INT),
                (GL_FRAGMENT_SHADER, GL_LOW_FLOAT),
                (GL_FRAGMENT_SHADER, GL_MEDIUM_FLOAT),
                (GL_FRAGMENT_SHADER, GL_HIGH_FLOAT),
            ]
        );
    }
}
