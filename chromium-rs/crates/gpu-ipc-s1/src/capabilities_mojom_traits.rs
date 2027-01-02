// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/capabilities_mojom_traits.h` and
//! `gpu/ipc/common/capabilities_mojom_traits.cc`.
//!
//! The C++ `StructTraits` map the mojom structs to `gpu::Capabilities`,
//! `gpu::GLCapabilities` and their nested types. The mojom values that this
//! crate receives are already decoded, so each `Read` is a copy of the fields.
//! The getters of the C++ traits are the public fields of the Rust types, which
//! the serializer reads directly, so they have no function here.
//!
//! The C++ `Read` of `Capabilities` fails when it cannot read the DRM formats
//! and modifiers map. A decoded `BTreeMap` cannot fail that way, so the `Read`
//! functions return `Some` and keep the `Option` of the C++ `bool`.

use chromium_mojom::gpu::ipc::common::capabilities as mojom;
use gpu_command_buffer_s3::capabilities::{
    Capabilities, GLCapabilities, PerStagePrecisions, ShaderPrecision,
};

/// `StructTraits<gpu::mojom::CapabilitiesDataView, gpu::Capabilities>::Read`.
///
/// `egl_image_external_essl3` is not part of the mojom struct, so it keeps its
/// default value, as in the C++ `Read`.
pub fn capabilities_read(data: mojom::Capabilities) -> Option<Capabilities> {
    Some(Capabilities {
        max_texture_size: data.max_texture_size,
        egl_image_external: data.egl_image_external,
        texture_format_bgra8888: data.texture_format_bgra8888,
        texture_format_etc1_npot: data.texture_format_etc1_npot,
        disable_mac_swangle_rgbx: data.disable_mac_swangle_rgbx,
        sync_query: data.sync_query,
        texture_rg: data.texture_rg,
        texture_norm16: data.texture_norm16,
        texture_half_float_linear: data.texture_half_float_linear,
        image_ar30: data.image_ar30,
        image_ab30: data.image_ab30,
        render_buffer_format_bgra8888: data.render_buffer_format_bgra8888,
        msaa_is_slow: data.msaa_is_slow,
        avoid_stencil_buffers: data.avoid_stencil_buffers,
        supports_yuv_readback: data.supports_yuv_readback,
        mesa_framebuffer_flip_y: data.mesa_framebuffer_flip_y,
        context_supports_distance_field_text: data.context_supports_distance_field_text,
        use_deferred_graphite_submit: data.use_deferred_graphite_submit,
        drm_formats_and_modifiers: data.drm_formats_and_modifiers,
        drm_device_id: data.drm_device_id,
        ..Default::default()
    })
}

/// `StructTraits<gpu::mojom::ShaderPrecisionDataView,
/// gpu::GLCapabilities::ShaderPrecision>::Read`.
pub fn shader_precision_read(data: mojom::ShaderPrecision) -> Option<ShaderPrecision> {
    Some(ShaderPrecision {
        min_range: data.min_range,
        max_range: data.max_range,
        precision: data.precision,
    })
}

/// `StructTraits<gpu::mojom::PerStagePrecisionsDataView,
/// gpu::GLCapabilities::PerStagePrecisions>::Read`. The fields are read in the
/// order of the C++ code, and the first failure stops the read.
pub fn per_stage_precisions_read(data: mojom::PerStagePrecisions) -> Option<PerStagePrecisions> {
    Some(PerStagePrecisions {
        low_int: shader_precision_read(data.low_int)?,
        medium_int: shader_precision_read(data.medium_int)?,
        high_int: shader_precision_read(data.high_int)?,
        low_float: shader_precision_read(data.low_float)?,
        medium_float: shader_precision_read(data.medium_float)?,
        high_float: shader_precision_read(data.high_float)?,
    })
}

/// `StructTraits<gpu::mojom::GLCapabilitiesDataView, gpu::GLCapabilities>::Read`.
pub fn gl_capabilities_read(data: mojom::GLCapabilities) -> Option<GLCapabilities> {
    Some(GLCapabilities {
        vertex_shader_precisions: per_stage_precisions_read(data.vertex_shader_precisions)?,
        fragment_shader_precisions: per_stage_precisions_read(data.fragment_shader_precisions)?,
        major_version: data.major_version,
        minor_version: data.minor_version,
        max_combined_texture_image_units: data.max_combined_texture_image_units,
        max_cube_map_texture_size: data.max_cube_map_texture_size,
        max_fragment_uniform_vectors: data.max_fragment_uniform_vectors,
        max_renderbuffer_size: data.max_renderbuffer_size,
        max_texture_image_units: data.max_texture_image_units,
        max_varying_vectors: data.max_varying_vectors,
        max_vertex_attribs: data.max_vertex_attribs,
        max_vertex_texture_image_units: data.max_vertex_texture_image_units,
        max_vertex_uniform_vectors: data.max_vertex_uniform_vectors,
        max_viewport_width: data.max_viewport_width,
        max_viewport_height: data.max_viewport_height,
        num_compressed_texture_formats: data.num_compressed_texture_formats,
        num_shader_binary_formats: data.num_shader_binary_formats,
        max_3d_texture_size: data.max_3d_texture_size,
        max_array_texture_layers: data.max_array_texture_layers,
        max_color_attachments: data.max_color_attachments,
        max_combined_fragment_uniform_components: data.max_combined_fragment_uniform_components,
        max_combined_uniform_blocks: data.max_combined_uniform_blocks,
        max_combined_vertex_uniform_components: data.max_combined_vertex_uniform_components,
        max_draw_buffers: data.max_draw_buffers,
        max_element_index: data.max_element_index,
        max_elements_indices: data.max_elements_indices,
        max_elements_vertices: data.max_elements_vertices,
        max_fragment_input_components: data.max_fragment_input_components,
        max_fragment_uniform_blocks: data.max_fragment_uniform_blocks,
        max_fragment_uniform_components: data.max_fragment_uniform_components,
        max_program_texel_offset: data.max_program_texel_offset,
        max_samples: data.max_samples,
        max_server_wait_timeout: data.max_server_wait_timeout,
        max_texture_lod_bias: data.max_texture_lod_bias,
        max_transform_feedback_interleaved_components: data
            .max_transform_feedback_interleaved_components,
        max_transform_feedback_separate_attribs: data.max_transform_feedback_separate_attribs,
        max_transform_feedback_separate_components: data.max_transform_feedback_separate_components,
        max_uniform_block_size: data.max_uniform_block_size,
        max_uniform_buffer_bindings: data.max_uniform_buffer_bindings,
        max_varying_components: data.max_varying_components,
        max_vertex_output_components: data.max_vertex_output_components,
        max_vertex_uniform_blocks: data.max_vertex_uniform_blocks,
        max_vertex_uniform_components: data.max_vertex_uniform_components,
        min_program_texel_offset: data.min_program_texel_offset,
        num_program_binary_formats: data.num_program_binary_formats,
        uniform_buffer_offset_alignment: data.uniform_buffer_offset_alignment,
        occlusion_query_boolean: data.occlusion_query_boolean,
        timer_queries: data.timer_queries,
        max_texture_size: data.max_texture_size,
        sync_query: data.sync_query,
    })
}
