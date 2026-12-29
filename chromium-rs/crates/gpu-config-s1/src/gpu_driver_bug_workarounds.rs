// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/config/gpu_driver_bug_workarounds.h` and `.cc`.
//!
//! The workarounds are those of `gpu_driver_bug_workaround_autogen.h`, which
//! the build generates from `gpu/config/gpu_workaround_list.txt` and
//! `third_party/skia/src/gpu/gpu_workaround_list.txt`. The Skia list is not in
//! the source tree, so this crate uses the names of the GPU list only. Each ID
//! is the position of its name in the sorted list (the generator sorts the
//! union of the two lists). Where the Skia list adds a name, the IDs of a full
//! build differ from these. The IDs and fields here are consistent with each
//! other.
//!
//! Unknown IDs are ignored in `from_int_set`. The C++ calls `NOTIMPLEMENTED()`
//! for them, and this crate has no logging.

/// `LowerMax` of the anonymous namespace: a positive limit wins over an unset
/// one (zero or negative). When both are positive, the lower one is used.
pub fn lower_max(max0: i32, max1: i32) -> i32 {
    if max0 > 0 && max1 > 0 {
        return max0.min(max1);
    }
    if max0 > 0 {
        return max0;
    }
    max1
}

pub const NUMBER_OF_GPU_DRIVER_BUG_WORKAROUND_TYPES: i32 = 138;

pub const ADJUST_SRC_DST_REGION_FOR_BLITFRAMEBUFFER: i32 = 0;
pub const AVOID_ONE_COMPONENT_EGL_IMAGES: i32 = 1;
pub const AVOID_STENCIL_BUFFERS: i32 = 2;
pub const CHECK_EGL_FENCE_BEFORE_WAIT: i32 = 3;
pub const CHECK_GRAPHICS_RESET_STATUS_AFTER_READBACK: i32 = 4;
pub const CHECK_YCBCR_STUDIO_G22_LEFT_P709_FOR_NV12_SUPPORT: i32 = 5;
pub const D3D12_ENCODE_PACKED_FORMAT_DPB_SIZING: i32 = 6;
pub const D3D12_PERSISTENT_UPLOAD_BUFFER_MAP: i32 = 7;
pub const DISABLE_ACCELERATED_AV1_DECODE: i32 = 8;
pub const DISABLE_ACCELERATED_H264_DECODE: i32 = 9;
pub const DISABLE_ACCELERATED_H264_ENCODE: i32 = 10;
pub const DISABLE_ACCELERATED_HEVC_DECODE: i32 = 11;
pub const DISABLE_ACCELERATED_VP8_ENCODE: i32 = 12;
pub const DISABLE_ACCELERATED_VP9_DECODE: i32 = 13;
pub const DISABLE_ACCELERATED_VP9_ENCODE: i32 = 14;
pub const DISABLE_ACCELERATED_VP9_PROFILE2_DECODE: i32 = 15;
pub const DISABLE_ANDROID_ZERO_COPY_VIDEO_CAPTURE: i32 = 16;
pub const DISABLE_ASYNC_READPIXELS: i32 = 17;
pub const DISABLE_BLEND_EQUATION_ADVANCED: i32 = 18;
pub const DISABLE_D3D11: i32 = 19;
pub const DISABLE_D3D11_UPDATE_SUBRESOURCE1: i32 = 20;
pub const DISABLE_D3D11_VIDEO_DECODER: i32 = 21;
pub const DISABLE_D3D11_VIDEO_DECODER_SHARED_HANDLE: i32 = 22;
pub const DISABLE_D3D11_VP9_KSVC_DECODING: i32 = 23;
pub const DISABLE_D3D12_AV1_ENCODING: i32 = 24;
pub const DISABLE_D3D12_AV1_MULTI_REF_ENCODING: i32 = 25;
pub const DISABLE_D3D12_H264_ENCODER_NON_REFERENCE_FRAMES: i32 = 26;
pub const DISABLE_D3D12_H264_ENCODING: i32 = 27;
pub const DISABLE_D3D12_H264_L1T3_ENCODING: i32 = 28;
pub const DISABLE_D3D12_HEVC_ENCODING: i32 = 29;
pub const DISABLE_D3D12_HEVC_L1T3_ENCODING: i32 = 30;
pub const DISABLE_D3D12_VIDEO_ENCODER: i32 = 31;
pub const DISABLE_DAWN_VULKAN_ADAPTER_ENUMERATION: i32 = 32;
pub const DISABLE_DCOMP_TEXTURE: i32 = 33;
pub const DISABLE_DECODE_INTO_ARRAY_TEXTURE: i32 = 34;
pub const DISABLE_DECODE_SWAP_CHAIN: i32 = 35;
pub const DISABLE_DIRECT_COMPOSITION_LETTERBOX_VIDEO_OPTIMIZATION: i32 = 36;
pub const DISABLE_DIRECT_COMPOSITION_SW_VIDEO_OVERLAYS: i32 = 37;
pub const DISABLE_DIRECT_COMPOSITION_VIDEO_OVERLAYS: i32 = 38;
pub const DISABLE_DISCARD_FRAMEBUFFER: i32 = 39;
pub const DISABLE_DX12_INFO_COLLECTION: i32 = 40;
pub const DISABLE_DXGI_ZERO_COPY_VIDEO: i32 = 41;
pub const DISABLE_EGL_EXT_IMAGE_DMA_BUF_IMPORT_MODIFIERS: i32 = 42;
pub const DISABLE_GANESH_MSAA: i32 = 43;
pub const DISABLE_H264_ACCELERATOR_SW_BRC: i32 = 44;
pub const DISABLE_HEVC_HMFT_CBR_ENCODING: i32 = 45;
pub const DISABLE_MEDIA_FOUNDATION_CLEAR_PLAYBACK: i32 = 46;
pub const DISABLE_MEDIA_FOUNDATION_D3D_VIDEO_PROCESSING: i32 = 47;
pub const DISABLE_MEDIA_FOUNDATION_FRAME_SIZE_CHANGE: i32 = 48;
pub const DISABLE_MEDIA_FOUNDATION_HARDWARE_SECURITY: i32 = 49;
pub const DISABLE_NV12_DYNAMIC_TEXTURES: i32 = 50;
pub const DISABLE_NV12_UPLOAD: i32 = 51;
pub const DISABLE_PROGRAM_CACHE: i32 = 52;
pub const DISABLE_PROGRAM_CACHING_FOR_TRANSFORM_FEEDBACK: i32 = 53;
pub const DISABLE_PROGRAM_DISK_CACHE: i32 = 54;
pub const DISABLE_RGB_TO_YUV_CONVERSION: i32 = 55;
pub const DISABLE_SHARING_NV12_FROM_D3D11_TO_D3D12: i32 = 56;
pub const DISABLE_SOFTWARE_TO_ACCELERATED_CANVAS_UPGRADE: i32 = 57;
pub const DISABLE_SVC_ENCODING: i32 = 58;
pub const DISABLE_TIMESTAMP_QUERIES: i32 = 59;
pub const DISABLE_VAAPI: i32 = 60;
pub const DISABLE_VIDEO_OVERLAY_IF_MOVING: i32 = 61;
pub const DISABLE_VP9_HMFT_TEMPORAL_ENCODING: i32 = 62;
pub const DISABLE_VP_AUTO_HDR: i32 = 63;
pub const DISABLE_VP_SCALING: i32 = 64;
pub const DISABLE_VP_SUPER_RESOLUTION: i32 = 65;
pub const DISABLE_WEBGL_RGB_MULTISAMPLING_USAGE: i32 = 66;
pub const DISABLE_WEBGPU_SHARED_IMAGES: i32 = 67;
pub const DISABLE_WEBNN_FOR_GPU: i32 = 68;
pub const DISALLOW_LARGE_INSTANCED_DRAW: i32 = 69;
pub const DONT_CHANGE_BASE_LEVEL_FOR_NPOT_IMMUTABLE_TEXTURES: i32 = 70;
pub const DONT_DELETE_SOURCE_TEXTURE_FOR_EGL_IMAGE: i32 = 71;
pub const DONT_INVALIDATE_INCOMPLETE_FBOS: i32 = 72;
pub const DONT_USE_D3D11_INITIAL_DATA: i32 = 73;
pub const DONT_USE_LOOPS_TO_INITIALIZE_VARIABLES: i32 = 74;
pub const ENABLE_BGRA8_OVERLAYS_WITH_YUV_OVERLAY_SUPPORT: i32 = 75;
pub const ENABLE_WEBGL_TIMER_QUERY_EXTENSIONS: i32 = 76;
pub const ENSURE_PREVIOUS_FRAMEBUFFER_NOT_DELETED: i32 = 77;
pub const EXIT_ON_CONTEXT_LOST: i32 = 78;
pub const FINISH_BEFORE_BLIT_FRAMEBUFFER_MULTI_ATTACHMENT: i32 = 79;
pub const FINISH_GL_BEFORE_DAWN_VULKAN_IMAGE_ACCESS: i32 = 80;
pub const FLUSH_BEFORE_CREATE_FENCE: i32 = 81;
pub const FLUSH_QUERIES_BEFORE_DELETING_OR_UNBINDING_FBO: i32 = 82;
pub const FORCE_CUBE_COMPLETE: i32 = 83;
pub const FORCE_CUBE_MAP_POSITIVE_X_ALLOCATION: i32 = 84;
pub const FORCE_DCOMP_TRIPLE_BUFFER_VIDEO_SWAP_CHAIN: i32 = 85;
pub const FORCE_ENABLE_COLOR_BUFFER_FLOAT: i32 = 86;
pub const FORCE_ENABLE_COLOR_BUFFER_FLOAT_EXCEPT_RGB32F: i32 = 87;
pub const FORCE_HIGH_PERFORMANCE_GPU: i32 = 88;
pub const FORCE_LOW_POWER_GPU: i32 = 89;
pub const FORCE_PHYSICAL_GPU_FOR_TESTING: i32 = 90;
pub const FORCE_RGB10A2_OVERLAY_SUPPORT: i32 = 91;
pub const GL_CLEAR_BROKEN: i32 = 92;
pub const GRAPHITE_D3D11_DEPTH_CLEAR_IS_BUGGY: i32 = 93;
pub const INIT_GL_POSITION_IN_VERTEX_SHADER: i32 = 94;
pub const LIMIT_D3D12_AV1_PROFILE_TO_MAIN: i32 = 95;
pub const LIMIT_OUTPUT_VARYINGS_AT_COMPILE_TIME: i32 = 96;
pub const LOSE_GL_CONTEXT_WHEN_INCREASE_TEXTURE_3D_DEPTH: i32 = 97;
pub const MAX_MSAA_SAMPLE_COUNT_2: i32 = 98;
pub const MAX_MSAA_SAMPLE_COUNT_4: i32 = 99;
pub const MAX_NUM_HW_VIDEO_DECODERS_10: i32 = 100;
pub const MAX_NUM_HW_VIDEO_DECODERS_15: i32 = 101;
pub const MAX_TEXTURE_IMAGE_UNITS_13: i32 = 102;
pub const MSAA_IS_SLOW: i32 = 103;
pub const MSAA_IS_SLOW_2: i32 = 104;
pub const MULTISAMPLE_RENDERBUFFER_RESIZE_EMULATION: i32 = 105;
pub const NO_DOWNSCALED_OVERLAY_PROMOTION: i32 = 106;
pub const PACK_LARGE_ROW_LENGTH_SEPARATELY_PACK_BUFFER: i32 = 107;
pub const PACK_PARAMETERS_WORKAROUND_WITH_PACK_BUFFER: i32 = 108;
pub const PREFER_DRAW_TO_COPY: i32 = 109;
pub const REATTACH_FBO_DEPTH_STENCIL_ON_REALLOCATION: i32 = 110;
pub const REATTACH_TEXTURE_TO_FBO_AFTER_LAYER_INCREASE: i32 = 111;
pub const RECREATE_MIPMAP_LEVELS_BEFORE_GENERATE: i32 = 112;
pub const REMOVE_DYNAMIC_INDEXING_OF_SWIZZLED_VECTOR: i32 = 113;
pub const REQUIRE_GPU_API_PERMISSION: i32 = 114;
pub const RESET_BASE_LEVEL_FOR_ASTC_IMAGE: i32 = 115;
pub const RESET_TEX_STORAGE_BASE_LEVEL: i32 = 116;
pub const ROUND_DOWN_UNIFORM_BIND_BUFFER_RANGE_SIZE: i32 = 117;
pub const ROUND_UP_3D_TEXTURE_SIZE_TO_POT_FOR_LIMIT: i32 = 118;
pub const SPLIT_LEVEL_0_PBO_FULL_SUB_IMAGE_2D: i32 = 119;
pub const SUPPORTS_TWO_YUV_HARDWARE_OVERLAYS: i32 = 120;
pub const UNBIND_ATTACHMENTS_ON_BOUND_RENDER_FBO_DELETE: i32 = 121;
pub const UNBIND_EGL_CONTEXT_TO_FLUSH_DRIVER_CACHES: i32 = 122;
pub const UNBIND_FBO_ON_CONTEXT_SWITCH: i32 = 123;
pub const UNPACK_ALIGNMENT_WORKAROUND_WITH_UNPACK_BUFFER: i32 = 124;
pub const UNPACK_OVERLAPPING_ROWS_SEPARATELY_UNPACK_BUFFER: i32 = 125;
pub const UPLOAD_OVERSIZED_MIP_LEVELS_VIA_UNPACK_BUFFER: i32 = 126;
pub const USE_COPYTEXIMAGE2D_INSTEAD_OF_READPIXELS_ON_MULTISAMPLED_TEXTURES: i32 = 127;
pub const USE_EQAA_STORAGE_SAMPLES_2: i32 = 128;
pub const USE_FIRST_VALID_REF_FOR_AV1_INVALID_REF: i32 = 129;
pub const USE_G22_TOPLEFT_COLOR_SPACE_FOR_YUV_VP: i32 = 130;
pub const USE_GPU_DRIVER_WORKAROUND_FOR_TESTING: i32 = 131;
pub const USE_TEX_SUB_IMAGE_FOR_CLIENT_DATA_NPOT_UPLOADS: i32 = 132;
pub const USE_VIRTUALIZED_GL_CONTEXTS: i32 = 133;
pub const VALIDATE_MAX_PER_STAGE_UNIFORM_BLOCKS_AT_COMPILE_TIME: i32 = 134;
pub const WAKE_UP_GPU_BEFORE_DRAWING: i32 = 135;
pub const WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_4096: i32 = 136;
pub const WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_8192: i32 = 137;

/// `GpuDriverBugWorkarounds`: one `bool` for each workaround, and the limit of
/// the WebGL or caps texture size. 0 here means use the driver limit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuDriverBugWorkarounds {
    pub adjust_src_dst_region_for_blitframebuffer: bool,
    pub avoid_one_component_egl_images: bool,
    pub avoid_stencil_buffers: bool,
    pub check_egl_fence_before_wait: bool,
    pub check_graphics_reset_status_after_readback: bool,
    pub check_ycbcr_studio_g22_left_p709_for_nv12_support: bool,
    pub d3d12_encode_packed_format_dpb_sizing: bool,
    pub d3d12_persistent_upload_buffer_map: bool,
    pub disable_accelerated_av1_decode: bool,
    pub disable_accelerated_h264_decode: bool,
    pub disable_accelerated_h264_encode: bool,
    pub disable_accelerated_hevc_decode: bool,
    pub disable_accelerated_vp8_encode: bool,
    pub disable_accelerated_vp9_decode: bool,
    pub disable_accelerated_vp9_encode: bool,
    pub disable_accelerated_vp9_profile2_decode: bool,
    pub disable_android_zero_copy_video_capture: bool,
    pub disable_async_readpixels: bool,
    pub disable_blend_equation_advanced: bool,
    pub disable_d3d11: bool,
    pub disable_d3d11_update_subresource1: bool,
    pub disable_d3d11_video_decoder: bool,
    pub disable_d3d11_video_decoder_shared_handle: bool,
    pub disable_d3d11_vp9_ksvc_decoding: bool,
    pub disable_d3d12_av1_encoding: bool,
    pub disable_d3d12_av1_multi_ref_encoding: bool,
    pub disable_d3d12_h264_encoder_non_reference_frames: bool,
    pub disable_d3d12_h264_encoding: bool,
    pub disable_d3d12_h264_l1t3_encoding: bool,
    pub disable_d3d12_hevc_encoding: bool,
    pub disable_d3d12_hevc_l1t3_encoding: bool,
    pub disable_d3d12_video_encoder: bool,
    pub disable_dawn_vulkan_adapter_enumeration: bool,
    pub disable_dcomp_texture: bool,
    pub disable_decode_into_array_texture: bool,
    pub disable_decode_swap_chain: bool,
    pub disable_direct_composition_letterbox_video_optimization: bool,
    pub disable_direct_composition_sw_video_overlays: bool,
    pub disable_direct_composition_video_overlays: bool,
    pub disable_discard_framebuffer: bool,
    pub disable_dx12_info_collection: bool,
    pub disable_dxgi_zero_copy_video: bool,
    pub disable_egl_ext_image_dma_buf_import_modifiers: bool,
    pub disable_ganesh_msaa: bool,
    pub disable_h264_accelerator_sw_brc: bool,
    pub disable_hevc_hmft_cbr_encoding: bool,
    pub disable_media_foundation_clear_playback: bool,
    pub disable_media_foundation_d3d_video_processing: bool,
    pub disable_media_foundation_frame_size_change: bool,
    pub disable_media_foundation_hardware_security: bool,
    pub disable_nv12_dynamic_textures: bool,
    pub disable_nv12_upload: bool,
    pub disable_program_cache: bool,
    pub disable_program_caching_for_transform_feedback: bool,
    pub disable_program_disk_cache: bool,
    pub disable_rgb_to_yuv_conversion: bool,
    pub disable_sharing_nv12_from_d3d11_to_d3d12: bool,
    pub disable_software_to_accelerated_canvas_upgrade: bool,
    pub disable_svc_encoding: bool,
    pub disable_timestamp_queries: bool,
    pub disable_vaapi: bool,
    pub disable_video_overlay_if_moving: bool,
    pub disable_vp9_hmft_temporal_encoding: bool,
    pub disable_vp_auto_hdr: bool,
    pub disable_vp_scaling: bool,
    pub disable_vp_super_resolution: bool,
    pub disable_webgl_rgb_multisampling_usage: bool,
    pub disable_webgpu_shared_images: bool,
    pub disable_webnn_for_gpu: bool,
    pub disallow_large_instanced_draw: bool,
    pub dont_change_base_level_for_npot_immutable_textures: bool,
    pub dont_delete_source_texture_for_egl_image: bool,
    pub dont_invalidate_incomplete_fbos: bool,
    pub dont_use_d3d11_initial_data: bool,
    pub dont_use_loops_to_initialize_variables: bool,
    pub enable_bgra8_overlays_with_yuv_overlay_support: bool,
    pub enable_webgl_timer_query_extensions: bool,
    pub ensure_previous_framebuffer_not_deleted: bool,
    pub exit_on_context_lost: bool,
    pub finish_before_blit_framebuffer_multi_attachment: bool,
    pub finish_gl_before_dawn_vulkan_image_access: bool,
    pub flush_before_create_fence: bool,
    pub flush_queries_before_deleting_or_unbinding_fbo: bool,
    pub force_cube_complete: bool,
    pub force_cube_map_positive_x_allocation: bool,
    pub force_dcomp_triple_buffer_video_swap_chain: bool,
    pub force_enable_color_buffer_float: bool,
    pub force_enable_color_buffer_float_except_rgb32f: bool,
    pub force_high_performance_gpu: bool,
    pub force_low_power_gpu: bool,
    pub force_physical_gpu_for_testing: bool,
    pub force_rgb10a2_overlay_support: bool,
    pub gl_clear_broken: bool,
    pub graphite_d3d11_depth_clear_is_buggy: bool,
    pub init_gl_position_in_vertex_shader: bool,
    pub limit_d3d12_av1_profile_to_main: bool,
    pub limit_output_varyings_at_compile_time: bool,
    pub lose_gl_context_when_increase_texture_3d_depth: bool,
    pub max_msaa_sample_count_2: bool,
    pub max_msaa_sample_count_4: bool,
    pub max_num_hw_video_decoders_10: bool,
    pub max_num_hw_video_decoders_15: bool,
    pub max_texture_image_units_13: bool,
    pub msaa_is_slow: bool,
    pub msaa_is_slow_2: bool,
    pub multisample_renderbuffer_resize_emulation: bool,
    pub no_downscaled_overlay_promotion: bool,
    pub pack_large_row_length_separately_pack_buffer: bool,
    pub pack_parameters_workaround_with_pack_buffer: bool,
    pub prefer_draw_to_copy: bool,
    pub reattach_fbo_depth_stencil_on_reallocation: bool,
    pub reattach_texture_to_fbo_after_layer_increase: bool,
    pub recreate_mipmap_levels_before_generate: bool,
    pub remove_dynamic_indexing_of_swizzled_vector: bool,
    pub require_gpu_api_permission: bool,
    pub reset_base_level_for_astc_image: bool,
    pub reset_tex_storage_base_level: bool,
    pub round_down_uniform_bind_buffer_range_size: bool,
    pub round_up_3d_texture_size_to_pot_for_limit: bool,
    pub split_level_0_pbo_full_sub_image_2d: bool,
    pub supports_two_yuv_hardware_overlays: bool,
    pub unbind_attachments_on_bound_render_fbo_delete: bool,
    pub unbind_egl_context_to_flush_driver_caches: bool,
    pub unbind_fbo_on_context_switch: bool,
    pub unpack_alignment_workaround_with_unpack_buffer: bool,
    pub unpack_overlapping_rows_separately_unpack_buffer: bool,
    pub upload_oversized_mip_levels_via_unpack_buffer: bool,
    pub use_copyteximage2d_instead_of_readpixels_on_multisampled_textures: bool,
    pub use_eqaa_storage_samples_2: bool,
    pub use_first_valid_ref_for_av1_invalid_ref: bool,
    pub use_g22_topleft_color_space_for_yuv_vp: bool,
    pub use_gpu_driver_workaround_for_testing: bool,
    pub use_tex_sub_image_for_client_data_npot_uploads: bool,
    pub use_virtualized_gl_contexts: bool,
    pub validate_max_per_stage_uniform_blocks_at_compile_time: bool,
    pub wake_up_gpu_before_drawing: bool,
    pub webgl_or_caps_max_texture_size_limit_4096: bool,
    pub webgl_or_caps_max_texture_size_limit_8192: bool,
    /// Note: 0 here means use driver limit.
    pub webgl_or_caps_max_texture_size: i32,
}

impl GpuDriverBugWorkarounds {
    /// `GpuDriverBugWorkarounds(const std::vector<int32_t>&)`: enables the
    /// workarounds of the given IDs. An unknown ID is ignored. The texture size
    /// limit is set from the two limit workarounds, after all IDs are read.
    pub fn from_int_set(enabled_workarounds: &[i32]) -> Self {
        let mut workarounds = Self::default();
        for &id in enabled_workarounds {
            match id {
                ADJUST_SRC_DST_REGION_FOR_BLITFRAMEBUFFER => {
                    workarounds.adjust_src_dst_region_for_blitframebuffer = true
                }
                AVOID_ONE_COMPONENT_EGL_IMAGES => workarounds.avoid_one_component_egl_images = true,
                AVOID_STENCIL_BUFFERS => workarounds.avoid_stencil_buffers = true,
                CHECK_EGL_FENCE_BEFORE_WAIT => workarounds.check_egl_fence_before_wait = true,
                CHECK_GRAPHICS_RESET_STATUS_AFTER_READBACK => {
                    workarounds.check_graphics_reset_status_after_readback = true
                }
                CHECK_YCBCR_STUDIO_G22_LEFT_P709_FOR_NV12_SUPPORT => {
                    workarounds.check_ycbcr_studio_g22_left_p709_for_nv12_support = true
                }
                D3D12_ENCODE_PACKED_FORMAT_DPB_SIZING => {
                    workarounds.d3d12_encode_packed_format_dpb_sizing = true
                }
                D3D12_PERSISTENT_UPLOAD_BUFFER_MAP => {
                    workarounds.d3d12_persistent_upload_buffer_map = true
                }
                DISABLE_ACCELERATED_AV1_DECODE => workarounds.disable_accelerated_av1_decode = true,
                DISABLE_ACCELERATED_H264_DECODE => {
                    workarounds.disable_accelerated_h264_decode = true
                }
                DISABLE_ACCELERATED_H264_ENCODE => {
                    workarounds.disable_accelerated_h264_encode = true
                }
                DISABLE_ACCELERATED_HEVC_DECODE => {
                    workarounds.disable_accelerated_hevc_decode = true
                }
                DISABLE_ACCELERATED_VP8_ENCODE => workarounds.disable_accelerated_vp8_encode = true,
                DISABLE_ACCELERATED_VP9_DECODE => workarounds.disable_accelerated_vp9_decode = true,
                DISABLE_ACCELERATED_VP9_ENCODE => workarounds.disable_accelerated_vp9_encode = true,
                DISABLE_ACCELERATED_VP9_PROFILE2_DECODE => {
                    workarounds.disable_accelerated_vp9_profile2_decode = true
                }
                DISABLE_ANDROID_ZERO_COPY_VIDEO_CAPTURE => {
                    workarounds.disable_android_zero_copy_video_capture = true
                }
                DISABLE_ASYNC_READPIXELS => workarounds.disable_async_readpixels = true,
                DISABLE_BLEND_EQUATION_ADVANCED => {
                    workarounds.disable_blend_equation_advanced = true
                }
                DISABLE_D3D11 => workarounds.disable_d3d11 = true,
                DISABLE_D3D11_UPDATE_SUBRESOURCE1 => {
                    workarounds.disable_d3d11_update_subresource1 = true
                }
                DISABLE_D3D11_VIDEO_DECODER => workarounds.disable_d3d11_video_decoder = true,
                DISABLE_D3D11_VIDEO_DECODER_SHARED_HANDLE => {
                    workarounds.disable_d3d11_video_decoder_shared_handle = true
                }
                DISABLE_D3D11_VP9_KSVC_DECODING => {
                    workarounds.disable_d3d11_vp9_ksvc_decoding = true
                }
                DISABLE_D3D12_AV1_ENCODING => workarounds.disable_d3d12_av1_encoding = true,
                DISABLE_D3D12_AV1_MULTI_REF_ENCODING => {
                    workarounds.disable_d3d12_av1_multi_ref_encoding = true
                }
                DISABLE_D3D12_H264_ENCODER_NON_REFERENCE_FRAMES => {
                    workarounds.disable_d3d12_h264_encoder_non_reference_frames = true
                }
                DISABLE_D3D12_H264_ENCODING => workarounds.disable_d3d12_h264_encoding = true,
                DISABLE_D3D12_H264_L1T3_ENCODING => {
                    workarounds.disable_d3d12_h264_l1t3_encoding = true
                }
                DISABLE_D3D12_HEVC_ENCODING => workarounds.disable_d3d12_hevc_encoding = true,
                DISABLE_D3D12_HEVC_L1T3_ENCODING => {
                    workarounds.disable_d3d12_hevc_l1t3_encoding = true
                }
                DISABLE_D3D12_VIDEO_ENCODER => workarounds.disable_d3d12_video_encoder = true,
                DISABLE_DAWN_VULKAN_ADAPTER_ENUMERATION => {
                    workarounds.disable_dawn_vulkan_adapter_enumeration = true
                }
                DISABLE_DCOMP_TEXTURE => workarounds.disable_dcomp_texture = true,
                DISABLE_DECODE_INTO_ARRAY_TEXTURE => {
                    workarounds.disable_decode_into_array_texture = true
                }
                DISABLE_DECODE_SWAP_CHAIN => workarounds.disable_decode_swap_chain = true,
                DISABLE_DIRECT_COMPOSITION_LETTERBOX_VIDEO_OPTIMIZATION => {
                    workarounds.disable_direct_composition_letterbox_video_optimization = true
                }
                DISABLE_DIRECT_COMPOSITION_SW_VIDEO_OVERLAYS => {
                    workarounds.disable_direct_composition_sw_video_overlays = true
                }
                DISABLE_DIRECT_COMPOSITION_VIDEO_OVERLAYS => {
                    workarounds.disable_direct_composition_video_overlays = true
                }
                DISABLE_DISCARD_FRAMEBUFFER => workarounds.disable_discard_framebuffer = true,
                DISABLE_DX12_INFO_COLLECTION => workarounds.disable_dx12_info_collection = true,
                DISABLE_DXGI_ZERO_COPY_VIDEO => workarounds.disable_dxgi_zero_copy_video = true,
                DISABLE_EGL_EXT_IMAGE_DMA_BUF_IMPORT_MODIFIERS => {
                    workarounds.disable_egl_ext_image_dma_buf_import_modifiers = true
                }
                DISABLE_GANESH_MSAA => workarounds.disable_ganesh_msaa = true,
                DISABLE_H264_ACCELERATOR_SW_BRC => {
                    workarounds.disable_h264_accelerator_sw_brc = true
                }
                DISABLE_HEVC_HMFT_CBR_ENCODING => workarounds.disable_hevc_hmft_cbr_encoding = true,
                DISABLE_MEDIA_FOUNDATION_CLEAR_PLAYBACK => {
                    workarounds.disable_media_foundation_clear_playback = true
                }
                DISABLE_MEDIA_FOUNDATION_D3D_VIDEO_PROCESSING => {
                    workarounds.disable_media_foundation_d3d_video_processing = true
                }
                DISABLE_MEDIA_FOUNDATION_FRAME_SIZE_CHANGE => {
                    workarounds.disable_media_foundation_frame_size_change = true
                }
                DISABLE_MEDIA_FOUNDATION_HARDWARE_SECURITY => {
                    workarounds.disable_media_foundation_hardware_security = true
                }
                DISABLE_NV12_DYNAMIC_TEXTURES => workarounds.disable_nv12_dynamic_textures = true,
                DISABLE_NV12_UPLOAD => workarounds.disable_nv12_upload = true,
                DISABLE_PROGRAM_CACHE => workarounds.disable_program_cache = true,
                DISABLE_PROGRAM_CACHING_FOR_TRANSFORM_FEEDBACK => {
                    workarounds.disable_program_caching_for_transform_feedback = true
                }
                DISABLE_PROGRAM_DISK_CACHE => workarounds.disable_program_disk_cache = true,
                DISABLE_RGB_TO_YUV_CONVERSION => workarounds.disable_rgb_to_yuv_conversion = true,
                DISABLE_SHARING_NV12_FROM_D3D11_TO_D3D12 => {
                    workarounds.disable_sharing_nv12_from_d3d11_to_d3d12 = true
                }
                DISABLE_SOFTWARE_TO_ACCELERATED_CANVAS_UPGRADE => {
                    workarounds.disable_software_to_accelerated_canvas_upgrade = true
                }
                DISABLE_SVC_ENCODING => workarounds.disable_svc_encoding = true,
                DISABLE_TIMESTAMP_QUERIES => workarounds.disable_timestamp_queries = true,
                DISABLE_VAAPI => workarounds.disable_vaapi = true,
                DISABLE_VIDEO_OVERLAY_IF_MOVING => {
                    workarounds.disable_video_overlay_if_moving = true
                }
                DISABLE_VP9_HMFT_TEMPORAL_ENCODING => {
                    workarounds.disable_vp9_hmft_temporal_encoding = true
                }
                DISABLE_VP_AUTO_HDR => workarounds.disable_vp_auto_hdr = true,
                DISABLE_VP_SCALING => workarounds.disable_vp_scaling = true,
                DISABLE_VP_SUPER_RESOLUTION => workarounds.disable_vp_super_resolution = true,
                DISABLE_WEBGL_RGB_MULTISAMPLING_USAGE => {
                    workarounds.disable_webgl_rgb_multisampling_usage = true
                }
                DISABLE_WEBGPU_SHARED_IMAGES => workarounds.disable_webgpu_shared_images = true,
                DISABLE_WEBNN_FOR_GPU => workarounds.disable_webnn_for_gpu = true,
                DISALLOW_LARGE_INSTANCED_DRAW => workarounds.disallow_large_instanced_draw = true,
                DONT_CHANGE_BASE_LEVEL_FOR_NPOT_IMMUTABLE_TEXTURES => {
                    workarounds.dont_change_base_level_for_npot_immutable_textures = true
                }
                DONT_DELETE_SOURCE_TEXTURE_FOR_EGL_IMAGE => {
                    workarounds.dont_delete_source_texture_for_egl_image = true
                }
                DONT_INVALIDATE_INCOMPLETE_FBOS => {
                    workarounds.dont_invalidate_incomplete_fbos = true
                }
                DONT_USE_D3D11_INITIAL_DATA => workarounds.dont_use_d3d11_initial_data = true,
                DONT_USE_LOOPS_TO_INITIALIZE_VARIABLES => {
                    workarounds.dont_use_loops_to_initialize_variables = true
                }
                ENABLE_BGRA8_OVERLAYS_WITH_YUV_OVERLAY_SUPPORT => {
                    workarounds.enable_bgra8_overlays_with_yuv_overlay_support = true
                }
                ENABLE_WEBGL_TIMER_QUERY_EXTENSIONS => {
                    workarounds.enable_webgl_timer_query_extensions = true
                }
                ENSURE_PREVIOUS_FRAMEBUFFER_NOT_DELETED => {
                    workarounds.ensure_previous_framebuffer_not_deleted = true
                }
                EXIT_ON_CONTEXT_LOST => workarounds.exit_on_context_lost = true,
                FINISH_BEFORE_BLIT_FRAMEBUFFER_MULTI_ATTACHMENT => {
                    workarounds.finish_before_blit_framebuffer_multi_attachment = true
                }
                FINISH_GL_BEFORE_DAWN_VULKAN_IMAGE_ACCESS => {
                    workarounds.finish_gl_before_dawn_vulkan_image_access = true
                }
                FLUSH_BEFORE_CREATE_FENCE => workarounds.flush_before_create_fence = true,
                FLUSH_QUERIES_BEFORE_DELETING_OR_UNBINDING_FBO => {
                    workarounds.flush_queries_before_deleting_or_unbinding_fbo = true
                }
                FORCE_CUBE_COMPLETE => workarounds.force_cube_complete = true,
                FORCE_CUBE_MAP_POSITIVE_X_ALLOCATION => {
                    workarounds.force_cube_map_positive_x_allocation = true
                }
                FORCE_DCOMP_TRIPLE_BUFFER_VIDEO_SWAP_CHAIN => {
                    workarounds.force_dcomp_triple_buffer_video_swap_chain = true
                }
                FORCE_ENABLE_COLOR_BUFFER_FLOAT => {
                    workarounds.force_enable_color_buffer_float = true
                }
                FORCE_ENABLE_COLOR_BUFFER_FLOAT_EXCEPT_RGB32F => {
                    workarounds.force_enable_color_buffer_float_except_rgb32f = true
                }
                FORCE_HIGH_PERFORMANCE_GPU => workarounds.force_high_performance_gpu = true,
                FORCE_LOW_POWER_GPU => workarounds.force_low_power_gpu = true,
                FORCE_PHYSICAL_GPU_FOR_TESTING => workarounds.force_physical_gpu_for_testing = true,
                FORCE_RGB10A2_OVERLAY_SUPPORT => workarounds.force_rgb10a2_overlay_support = true,
                GL_CLEAR_BROKEN => workarounds.gl_clear_broken = true,
                GRAPHITE_D3D11_DEPTH_CLEAR_IS_BUGGY => {
                    workarounds.graphite_d3d11_depth_clear_is_buggy = true
                }
                INIT_GL_POSITION_IN_VERTEX_SHADER => {
                    workarounds.init_gl_position_in_vertex_shader = true
                }
                LIMIT_D3D12_AV1_PROFILE_TO_MAIN => {
                    workarounds.limit_d3d12_av1_profile_to_main = true
                }
                LIMIT_OUTPUT_VARYINGS_AT_COMPILE_TIME => {
                    workarounds.limit_output_varyings_at_compile_time = true
                }
                LOSE_GL_CONTEXT_WHEN_INCREASE_TEXTURE_3D_DEPTH => {
                    workarounds.lose_gl_context_when_increase_texture_3d_depth = true
                }
                MAX_MSAA_SAMPLE_COUNT_2 => workarounds.max_msaa_sample_count_2 = true,
                MAX_MSAA_SAMPLE_COUNT_4 => workarounds.max_msaa_sample_count_4 = true,
                MAX_NUM_HW_VIDEO_DECODERS_10 => workarounds.max_num_hw_video_decoders_10 = true,
                MAX_NUM_HW_VIDEO_DECODERS_15 => workarounds.max_num_hw_video_decoders_15 = true,
                MAX_TEXTURE_IMAGE_UNITS_13 => workarounds.max_texture_image_units_13 = true,
                MSAA_IS_SLOW => workarounds.msaa_is_slow = true,
                MSAA_IS_SLOW_2 => workarounds.msaa_is_slow_2 = true,
                MULTISAMPLE_RENDERBUFFER_RESIZE_EMULATION => {
                    workarounds.multisample_renderbuffer_resize_emulation = true
                }
                NO_DOWNSCALED_OVERLAY_PROMOTION => {
                    workarounds.no_downscaled_overlay_promotion = true
                }
                PACK_LARGE_ROW_LENGTH_SEPARATELY_PACK_BUFFER => {
                    workarounds.pack_large_row_length_separately_pack_buffer = true
                }
                PACK_PARAMETERS_WORKAROUND_WITH_PACK_BUFFER => {
                    workarounds.pack_parameters_workaround_with_pack_buffer = true
                }
                PREFER_DRAW_TO_COPY => workarounds.prefer_draw_to_copy = true,
                REATTACH_FBO_DEPTH_STENCIL_ON_REALLOCATION => {
                    workarounds.reattach_fbo_depth_stencil_on_reallocation = true
                }
                REATTACH_TEXTURE_TO_FBO_AFTER_LAYER_INCREASE => {
                    workarounds.reattach_texture_to_fbo_after_layer_increase = true
                }
                RECREATE_MIPMAP_LEVELS_BEFORE_GENERATE => {
                    workarounds.recreate_mipmap_levels_before_generate = true
                }
                REMOVE_DYNAMIC_INDEXING_OF_SWIZZLED_VECTOR => {
                    workarounds.remove_dynamic_indexing_of_swizzled_vector = true
                }
                REQUIRE_GPU_API_PERMISSION => workarounds.require_gpu_api_permission = true,
                RESET_BASE_LEVEL_FOR_ASTC_IMAGE => {
                    workarounds.reset_base_level_for_astc_image = true
                }
                RESET_TEX_STORAGE_BASE_LEVEL => workarounds.reset_tex_storage_base_level = true,
                ROUND_DOWN_UNIFORM_BIND_BUFFER_RANGE_SIZE => {
                    workarounds.round_down_uniform_bind_buffer_range_size = true
                }
                ROUND_UP_3D_TEXTURE_SIZE_TO_POT_FOR_LIMIT => {
                    workarounds.round_up_3d_texture_size_to_pot_for_limit = true
                }
                SPLIT_LEVEL_0_PBO_FULL_SUB_IMAGE_2D => {
                    workarounds.split_level_0_pbo_full_sub_image_2d = true
                }
                SUPPORTS_TWO_YUV_HARDWARE_OVERLAYS => {
                    workarounds.supports_two_yuv_hardware_overlays = true
                }
                UNBIND_ATTACHMENTS_ON_BOUND_RENDER_FBO_DELETE => {
                    workarounds.unbind_attachments_on_bound_render_fbo_delete = true
                }
                UNBIND_EGL_CONTEXT_TO_FLUSH_DRIVER_CACHES => {
                    workarounds.unbind_egl_context_to_flush_driver_caches = true
                }
                UNBIND_FBO_ON_CONTEXT_SWITCH => workarounds.unbind_fbo_on_context_switch = true,
                UNPACK_ALIGNMENT_WORKAROUND_WITH_UNPACK_BUFFER => {
                    workarounds.unpack_alignment_workaround_with_unpack_buffer = true
                }
                UNPACK_OVERLAPPING_ROWS_SEPARATELY_UNPACK_BUFFER => {
                    workarounds.unpack_overlapping_rows_separately_unpack_buffer = true
                }
                UPLOAD_OVERSIZED_MIP_LEVELS_VIA_UNPACK_BUFFER => {
                    workarounds.upload_oversized_mip_levels_via_unpack_buffer = true
                }
                USE_COPYTEXIMAGE2D_INSTEAD_OF_READPIXELS_ON_MULTISAMPLED_TEXTURES => {
                    workarounds.use_copyteximage2d_instead_of_readpixels_on_multisampled_textures =
                        true
                }
                USE_EQAA_STORAGE_SAMPLES_2 => workarounds.use_eqaa_storage_samples_2 = true,
                USE_FIRST_VALID_REF_FOR_AV1_INVALID_REF => {
                    workarounds.use_first_valid_ref_for_av1_invalid_ref = true
                }
                USE_G22_TOPLEFT_COLOR_SPACE_FOR_YUV_VP => {
                    workarounds.use_g22_topleft_color_space_for_yuv_vp = true
                }
                USE_GPU_DRIVER_WORKAROUND_FOR_TESTING => {
                    workarounds.use_gpu_driver_workaround_for_testing = true
                }
                USE_TEX_SUB_IMAGE_FOR_CLIENT_DATA_NPOT_UPLOADS => {
                    workarounds.use_tex_sub_image_for_client_data_npot_uploads = true
                }
                USE_VIRTUALIZED_GL_CONTEXTS => workarounds.use_virtualized_gl_contexts = true,
                VALIDATE_MAX_PER_STAGE_UNIFORM_BLOCKS_AT_COMPILE_TIME => {
                    workarounds.validate_max_per_stage_uniform_blocks_at_compile_time = true
                }
                WAKE_UP_GPU_BEFORE_DRAWING => workarounds.wake_up_gpu_before_drawing = true,
                WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_4096 => {
                    workarounds.webgl_or_caps_max_texture_size_limit_4096 = true
                }
                WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_8192 => {
                    workarounds.webgl_or_caps_max_texture_size_limit_8192 = true
                }
                _ => {}
            }
        }
        if workarounds.webgl_or_caps_max_texture_size_limit_4096 {
            workarounds.webgl_or_caps_max_texture_size = 4096;
        } else if workarounds.webgl_or_caps_max_texture_size_limit_8192 {
            workarounds.webgl_or_caps_max_texture_size = 8192;
        }
        workarounds
    }

    /// `ToIntSet`: the IDs of the enabled workarounds, in ascending order.
    pub fn to_int_set(&self) -> Vec<i32> {
        let mut result = Vec::new();
        if self.adjust_src_dst_region_for_blitframebuffer {
            result.push(ADJUST_SRC_DST_REGION_FOR_BLITFRAMEBUFFER);
        }
        if self.avoid_one_component_egl_images {
            result.push(AVOID_ONE_COMPONENT_EGL_IMAGES);
        }
        if self.avoid_stencil_buffers {
            result.push(AVOID_STENCIL_BUFFERS);
        }
        if self.check_egl_fence_before_wait {
            result.push(CHECK_EGL_FENCE_BEFORE_WAIT);
        }
        if self.check_graphics_reset_status_after_readback {
            result.push(CHECK_GRAPHICS_RESET_STATUS_AFTER_READBACK);
        }
        if self.check_ycbcr_studio_g22_left_p709_for_nv12_support {
            result.push(CHECK_YCBCR_STUDIO_G22_LEFT_P709_FOR_NV12_SUPPORT);
        }
        if self.d3d12_encode_packed_format_dpb_sizing {
            result.push(D3D12_ENCODE_PACKED_FORMAT_DPB_SIZING);
        }
        if self.d3d12_persistent_upload_buffer_map {
            result.push(D3D12_PERSISTENT_UPLOAD_BUFFER_MAP);
        }
        if self.disable_accelerated_av1_decode {
            result.push(DISABLE_ACCELERATED_AV1_DECODE);
        }
        if self.disable_accelerated_h264_decode {
            result.push(DISABLE_ACCELERATED_H264_DECODE);
        }
        if self.disable_accelerated_h264_encode {
            result.push(DISABLE_ACCELERATED_H264_ENCODE);
        }
        if self.disable_accelerated_hevc_decode {
            result.push(DISABLE_ACCELERATED_HEVC_DECODE);
        }
        if self.disable_accelerated_vp8_encode {
            result.push(DISABLE_ACCELERATED_VP8_ENCODE);
        }
        if self.disable_accelerated_vp9_decode {
            result.push(DISABLE_ACCELERATED_VP9_DECODE);
        }
        if self.disable_accelerated_vp9_encode {
            result.push(DISABLE_ACCELERATED_VP9_ENCODE);
        }
        if self.disable_accelerated_vp9_profile2_decode {
            result.push(DISABLE_ACCELERATED_VP9_PROFILE2_DECODE);
        }
        if self.disable_android_zero_copy_video_capture {
            result.push(DISABLE_ANDROID_ZERO_COPY_VIDEO_CAPTURE);
        }
        if self.disable_async_readpixels {
            result.push(DISABLE_ASYNC_READPIXELS);
        }
        if self.disable_blend_equation_advanced {
            result.push(DISABLE_BLEND_EQUATION_ADVANCED);
        }
        if self.disable_d3d11 {
            result.push(DISABLE_D3D11);
        }
        if self.disable_d3d11_update_subresource1 {
            result.push(DISABLE_D3D11_UPDATE_SUBRESOURCE1);
        }
        if self.disable_d3d11_video_decoder {
            result.push(DISABLE_D3D11_VIDEO_DECODER);
        }
        if self.disable_d3d11_video_decoder_shared_handle {
            result.push(DISABLE_D3D11_VIDEO_DECODER_SHARED_HANDLE);
        }
        if self.disable_d3d11_vp9_ksvc_decoding {
            result.push(DISABLE_D3D11_VP9_KSVC_DECODING);
        }
        if self.disable_d3d12_av1_encoding {
            result.push(DISABLE_D3D12_AV1_ENCODING);
        }
        if self.disable_d3d12_av1_multi_ref_encoding {
            result.push(DISABLE_D3D12_AV1_MULTI_REF_ENCODING);
        }
        if self.disable_d3d12_h264_encoder_non_reference_frames {
            result.push(DISABLE_D3D12_H264_ENCODER_NON_REFERENCE_FRAMES);
        }
        if self.disable_d3d12_h264_encoding {
            result.push(DISABLE_D3D12_H264_ENCODING);
        }
        if self.disable_d3d12_h264_l1t3_encoding {
            result.push(DISABLE_D3D12_H264_L1T3_ENCODING);
        }
        if self.disable_d3d12_hevc_encoding {
            result.push(DISABLE_D3D12_HEVC_ENCODING);
        }
        if self.disable_d3d12_hevc_l1t3_encoding {
            result.push(DISABLE_D3D12_HEVC_L1T3_ENCODING);
        }
        if self.disable_d3d12_video_encoder {
            result.push(DISABLE_D3D12_VIDEO_ENCODER);
        }
        if self.disable_dawn_vulkan_adapter_enumeration {
            result.push(DISABLE_DAWN_VULKAN_ADAPTER_ENUMERATION);
        }
        if self.disable_dcomp_texture {
            result.push(DISABLE_DCOMP_TEXTURE);
        }
        if self.disable_decode_into_array_texture {
            result.push(DISABLE_DECODE_INTO_ARRAY_TEXTURE);
        }
        if self.disable_decode_swap_chain {
            result.push(DISABLE_DECODE_SWAP_CHAIN);
        }
        if self.disable_direct_composition_letterbox_video_optimization {
            result.push(DISABLE_DIRECT_COMPOSITION_LETTERBOX_VIDEO_OPTIMIZATION);
        }
        if self.disable_direct_composition_sw_video_overlays {
            result.push(DISABLE_DIRECT_COMPOSITION_SW_VIDEO_OVERLAYS);
        }
        if self.disable_direct_composition_video_overlays {
            result.push(DISABLE_DIRECT_COMPOSITION_VIDEO_OVERLAYS);
        }
        if self.disable_discard_framebuffer {
            result.push(DISABLE_DISCARD_FRAMEBUFFER);
        }
        if self.disable_dx12_info_collection {
            result.push(DISABLE_DX12_INFO_COLLECTION);
        }
        if self.disable_dxgi_zero_copy_video {
            result.push(DISABLE_DXGI_ZERO_COPY_VIDEO);
        }
        if self.disable_egl_ext_image_dma_buf_import_modifiers {
            result.push(DISABLE_EGL_EXT_IMAGE_DMA_BUF_IMPORT_MODIFIERS);
        }
        if self.disable_ganesh_msaa {
            result.push(DISABLE_GANESH_MSAA);
        }
        if self.disable_h264_accelerator_sw_brc {
            result.push(DISABLE_H264_ACCELERATOR_SW_BRC);
        }
        if self.disable_hevc_hmft_cbr_encoding {
            result.push(DISABLE_HEVC_HMFT_CBR_ENCODING);
        }
        if self.disable_media_foundation_clear_playback {
            result.push(DISABLE_MEDIA_FOUNDATION_CLEAR_PLAYBACK);
        }
        if self.disable_media_foundation_d3d_video_processing {
            result.push(DISABLE_MEDIA_FOUNDATION_D3D_VIDEO_PROCESSING);
        }
        if self.disable_media_foundation_frame_size_change {
            result.push(DISABLE_MEDIA_FOUNDATION_FRAME_SIZE_CHANGE);
        }
        if self.disable_media_foundation_hardware_security {
            result.push(DISABLE_MEDIA_FOUNDATION_HARDWARE_SECURITY);
        }
        if self.disable_nv12_dynamic_textures {
            result.push(DISABLE_NV12_DYNAMIC_TEXTURES);
        }
        if self.disable_nv12_upload {
            result.push(DISABLE_NV12_UPLOAD);
        }
        if self.disable_program_cache {
            result.push(DISABLE_PROGRAM_CACHE);
        }
        if self.disable_program_caching_for_transform_feedback {
            result.push(DISABLE_PROGRAM_CACHING_FOR_TRANSFORM_FEEDBACK);
        }
        if self.disable_program_disk_cache {
            result.push(DISABLE_PROGRAM_DISK_CACHE);
        }
        if self.disable_rgb_to_yuv_conversion {
            result.push(DISABLE_RGB_TO_YUV_CONVERSION);
        }
        if self.disable_sharing_nv12_from_d3d11_to_d3d12 {
            result.push(DISABLE_SHARING_NV12_FROM_D3D11_TO_D3D12);
        }
        if self.disable_software_to_accelerated_canvas_upgrade {
            result.push(DISABLE_SOFTWARE_TO_ACCELERATED_CANVAS_UPGRADE);
        }
        if self.disable_svc_encoding {
            result.push(DISABLE_SVC_ENCODING);
        }
        if self.disable_timestamp_queries {
            result.push(DISABLE_TIMESTAMP_QUERIES);
        }
        if self.disable_vaapi {
            result.push(DISABLE_VAAPI);
        }
        if self.disable_video_overlay_if_moving {
            result.push(DISABLE_VIDEO_OVERLAY_IF_MOVING);
        }
        if self.disable_vp9_hmft_temporal_encoding {
            result.push(DISABLE_VP9_HMFT_TEMPORAL_ENCODING);
        }
        if self.disable_vp_auto_hdr {
            result.push(DISABLE_VP_AUTO_HDR);
        }
        if self.disable_vp_scaling {
            result.push(DISABLE_VP_SCALING);
        }
        if self.disable_vp_super_resolution {
            result.push(DISABLE_VP_SUPER_RESOLUTION);
        }
        if self.disable_webgl_rgb_multisampling_usage {
            result.push(DISABLE_WEBGL_RGB_MULTISAMPLING_USAGE);
        }
        if self.disable_webgpu_shared_images {
            result.push(DISABLE_WEBGPU_SHARED_IMAGES);
        }
        if self.disable_webnn_for_gpu {
            result.push(DISABLE_WEBNN_FOR_GPU);
        }
        if self.disallow_large_instanced_draw {
            result.push(DISALLOW_LARGE_INSTANCED_DRAW);
        }
        if self.dont_change_base_level_for_npot_immutable_textures {
            result.push(DONT_CHANGE_BASE_LEVEL_FOR_NPOT_IMMUTABLE_TEXTURES);
        }
        if self.dont_delete_source_texture_for_egl_image {
            result.push(DONT_DELETE_SOURCE_TEXTURE_FOR_EGL_IMAGE);
        }
        if self.dont_invalidate_incomplete_fbos {
            result.push(DONT_INVALIDATE_INCOMPLETE_FBOS);
        }
        if self.dont_use_d3d11_initial_data {
            result.push(DONT_USE_D3D11_INITIAL_DATA);
        }
        if self.dont_use_loops_to_initialize_variables {
            result.push(DONT_USE_LOOPS_TO_INITIALIZE_VARIABLES);
        }
        if self.enable_bgra8_overlays_with_yuv_overlay_support {
            result.push(ENABLE_BGRA8_OVERLAYS_WITH_YUV_OVERLAY_SUPPORT);
        }
        if self.enable_webgl_timer_query_extensions {
            result.push(ENABLE_WEBGL_TIMER_QUERY_EXTENSIONS);
        }
        if self.ensure_previous_framebuffer_not_deleted {
            result.push(ENSURE_PREVIOUS_FRAMEBUFFER_NOT_DELETED);
        }
        if self.exit_on_context_lost {
            result.push(EXIT_ON_CONTEXT_LOST);
        }
        if self.finish_before_blit_framebuffer_multi_attachment {
            result.push(FINISH_BEFORE_BLIT_FRAMEBUFFER_MULTI_ATTACHMENT);
        }
        if self.finish_gl_before_dawn_vulkan_image_access {
            result.push(FINISH_GL_BEFORE_DAWN_VULKAN_IMAGE_ACCESS);
        }
        if self.flush_before_create_fence {
            result.push(FLUSH_BEFORE_CREATE_FENCE);
        }
        if self.flush_queries_before_deleting_or_unbinding_fbo {
            result.push(FLUSH_QUERIES_BEFORE_DELETING_OR_UNBINDING_FBO);
        }
        if self.force_cube_complete {
            result.push(FORCE_CUBE_COMPLETE);
        }
        if self.force_cube_map_positive_x_allocation {
            result.push(FORCE_CUBE_MAP_POSITIVE_X_ALLOCATION);
        }
        if self.force_dcomp_triple_buffer_video_swap_chain {
            result.push(FORCE_DCOMP_TRIPLE_BUFFER_VIDEO_SWAP_CHAIN);
        }
        if self.force_enable_color_buffer_float {
            result.push(FORCE_ENABLE_COLOR_BUFFER_FLOAT);
        }
        if self.force_enable_color_buffer_float_except_rgb32f {
            result.push(FORCE_ENABLE_COLOR_BUFFER_FLOAT_EXCEPT_RGB32F);
        }
        if self.force_high_performance_gpu {
            result.push(FORCE_HIGH_PERFORMANCE_GPU);
        }
        if self.force_low_power_gpu {
            result.push(FORCE_LOW_POWER_GPU);
        }
        if self.force_physical_gpu_for_testing {
            result.push(FORCE_PHYSICAL_GPU_FOR_TESTING);
        }
        if self.force_rgb10a2_overlay_support {
            result.push(FORCE_RGB10A2_OVERLAY_SUPPORT);
        }
        if self.gl_clear_broken {
            result.push(GL_CLEAR_BROKEN);
        }
        if self.graphite_d3d11_depth_clear_is_buggy {
            result.push(GRAPHITE_D3D11_DEPTH_CLEAR_IS_BUGGY);
        }
        if self.init_gl_position_in_vertex_shader {
            result.push(INIT_GL_POSITION_IN_VERTEX_SHADER);
        }
        if self.limit_d3d12_av1_profile_to_main {
            result.push(LIMIT_D3D12_AV1_PROFILE_TO_MAIN);
        }
        if self.limit_output_varyings_at_compile_time {
            result.push(LIMIT_OUTPUT_VARYINGS_AT_COMPILE_TIME);
        }
        if self.lose_gl_context_when_increase_texture_3d_depth {
            result.push(LOSE_GL_CONTEXT_WHEN_INCREASE_TEXTURE_3D_DEPTH);
        }
        if self.max_msaa_sample_count_2 {
            result.push(MAX_MSAA_SAMPLE_COUNT_2);
        }
        if self.max_msaa_sample_count_4 {
            result.push(MAX_MSAA_SAMPLE_COUNT_4);
        }
        if self.max_num_hw_video_decoders_10 {
            result.push(MAX_NUM_HW_VIDEO_DECODERS_10);
        }
        if self.max_num_hw_video_decoders_15 {
            result.push(MAX_NUM_HW_VIDEO_DECODERS_15);
        }
        if self.max_texture_image_units_13 {
            result.push(MAX_TEXTURE_IMAGE_UNITS_13);
        }
        if self.msaa_is_slow {
            result.push(MSAA_IS_SLOW);
        }
        if self.msaa_is_slow_2 {
            result.push(MSAA_IS_SLOW_2);
        }
        if self.multisample_renderbuffer_resize_emulation {
            result.push(MULTISAMPLE_RENDERBUFFER_RESIZE_EMULATION);
        }
        if self.no_downscaled_overlay_promotion {
            result.push(NO_DOWNSCALED_OVERLAY_PROMOTION);
        }
        if self.pack_large_row_length_separately_pack_buffer {
            result.push(PACK_LARGE_ROW_LENGTH_SEPARATELY_PACK_BUFFER);
        }
        if self.pack_parameters_workaround_with_pack_buffer {
            result.push(PACK_PARAMETERS_WORKAROUND_WITH_PACK_BUFFER);
        }
        if self.prefer_draw_to_copy {
            result.push(PREFER_DRAW_TO_COPY);
        }
        if self.reattach_fbo_depth_stencil_on_reallocation {
            result.push(REATTACH_FBO_DEPTH_STENCIL_ON_REALLOCATION);
        }
        if self.reattach_texture_to_fbo_after_layer_increase {
            result.push(REATTACH_TEXTURE_TO_FBO_AFTER_LAYER_INCREASE);
        }
        if self.recreate_mipmap_levels_before_generate {
            result.push(RECREATE_MIPMAP_LEVELS_BEFORE_GENERATE);
        }
        if self.remove_dynamic_indexing_of_swizzled_vector {
            result.push(REMOVE_DYNAMIC_INDEXING_OF_SWIZZLED_VECTOR);
        }
        if self.require_gpu_api_permission {
            result.push(REQUIRE_GPU_API_PERMISSION);
        }
        if self.reset_base_level_for_astc_image {
            result.push(RESET_BASE_LEVEL_FOR_ASTC_IMAGE);
        }
        if self.reset_tex_storage_base_level {
            result.push(RESET_TEX_STORAGE_BASE_LEVEL);
        }
        if self.round_down_uniform_bind_buffer_range_size {
            result.push(ROUND_DOWN_UNIFORM_BIND_BUFFER_RANGE_SIZE);
        }
        if self.round_up_3d_texture_size_to_pot_for_limit {
            result.push(ROUND_UP_3D_TEXTURE_SIZE_TO_POT_FOR_LIMIT);
        }
        if self.split_level_0_pbo_full_sub_image_2d {
            result.push(SPLIT_LEVEL_0_PBO_FULL_SUB_IMAGE_2D);
        }
        if self.supports_two_yuv_hardware_overlays {
            result.push(SUPPORTS_TWO_YUV_HARDWARE_OVERLAYS);
        }
        if self.unbind_attachments_on_bound_render_fbo_delete {
            result.push(UNBIND_ATTACHMENTS_ON_BOUND_RENDER_FBO_DELETE);
        }
        if self.unbind_egl_context_to_flush_driver_caches {
            result.push(UNBIND_EGL_CONTEXT_TO_FLUSH_DRIVER_CACHES);
        }
        if self.unbind_fbo_on_context_switch {
            result.push(UNBIND_FBO_ON_CONTEXT_SWITCH);
        }
        if self.unpack_alignment_workaround_with_unpack_buffer {
            result.push(UNPACK_ALIGNMENT_WORKAROUND_WITH_UNPACK_BUFFER);
        }
        if self.unpack_overlapping_rows_separately_unpack_buffer {
            result.push(UNPACK_OVERLAPPING_ROWS_SEPARATELY_UNPACK_BUFFER);
        }
        if self.upload_oversized_mip_levels_via_unpack_buffer {
            result.push(UPLOAD_OVERSIZED_MIP_LEVELS_VIA_UNPACK_BUFFER);
        }
        if self.use_copyteximage2d_instead_of_readpixels_on_multisampled_textures {
            result.push(USE_COPYTEXIMAGE2D_INSTEAD_OF_READPIXELS_ON_MULTISAMPLED_TEXTURES);
        }
        if self.use_eqaa_storage_samples_2 {
            result.push(USE_EQAA_STORAGE_SAMPLES_2);
        }
        if self.use_first_valid_ref_for_av1_invalid_ref {
            result.push(USE_FIRST_VALID_REF_FOR_AV1_INVALID_REF);
        }
        if self.use_g22_topleft_color_space_for_yuv_vp {
            result.push(USE_G22_TOPLEFT_COLOR_SPACE_FOR_YUV_VP);
        }
        if self.use_gpu_driver_workaround_for_testing {
            result.push(USE_GPU_DRIVER_WORKAROUND_FOR_TESTING);
        }
        if self.use_tex_sub_image_for_client_data_npot_uploads {
            result.push(USE_TEX_SUB_IMAGE_FOR_CLIENT_DATA_NPOT_UPLOADS);
        }
        if self.use_virtualized_gl_contexts {
            result.push(USE_VIRTUALIZED_GL_CONTEXTS);
        }
        if self.validate_max_per_stage_uniform_blocks_at_compile_time {
            result.push(VALIDATE_MAX_PER_STAGE_UNIFORM_BLOCKS_AT_COMPILE_TIME);
        }
        if self.wake_up_gpu_before_drawing {
            result.push(WAKE_UP_GPU_BEFORE_DRAWING);
        }
        if self.webgl_or_caps_max_texture_size_limit_4096 {
            result.push(WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_4096);
        }
        if self.webgl_or_caps_max_texture_size_limit_8192 {
            result.push(WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_8192);
        }
        result
    }

    /// `Append`: each flag is ORed with the flag of `extra`, and the texture
    /// size limit is the lower of the two (see `lower_max`).
    pub fn append(&mut self, extra: &Self) {
        self.adjust_src_dst_region_for_blitframebuffer |=
            extra.adjust_src_dst_region_for_blitframebuffer;
        self.avoid_one_component_egl_images |= extra.avoid_one_component_egl_images;
        self.avoid_stencil_buffers |= extra.avoid_stencil_buffers;
        self.check_egl_fence_before_wait |= extra.check_egl_fence_before_wait;
        self.check_graphics_reset_status_after_readback |=
            extra.check_graphics_reset_status_after_readback;
        self.check_ycbcr_studio_g22_left_p709_for_nv12_support |=
            extra.check_ycbcr_studio_g22_left_p709_for_nv12_support;
        self.d3d12_encode_packed_format_dpb_sizing |= extra.d3d12_encode_packed_format_dpb_sizing;
        self.d3d12_persistent_upload_buffer_map |= extra.d3d12_persistent_upload_buffer_map;
        self.disable_accelerated_av1_decode |= extra.disable_accelerated_av1_decode;
        self.disable_accelerated_h264_decode |= extra.disable_accelerated_h264_decode;
        self.disable_accelerated_h264_encode |= extra.disable_accelerated_h264_encode;
        self.disable_accelerated_hevc_decode |= extra.disable_accelerated_hevc_decode;
        self.disable_accelerated_vp8_encode |= extra.disable_accelerated_vp8_encode;
        self.disable_accelerated_vp9_decode |= extra.disable_accelerated_vp9_decode;
        self.disable_accelerated_vp9_encode |= extra.disable_accelerated_vp9_encode;
        self.disable_accelerated_vp9_profile2_decode |=
            extra.disable_accelerated_vp9_profile2_decode;
        self.disable_android_zero_copy_video_capture |=
            extra.disable_android_zero_copy_video_capture;
        self.disable_async_readpixels |= extra.disable_async_readpixels;
        self.disable_blend_equation_advanced |= extra.disable_blend_equation_advanced;
        self.disable_d3d11 |= extra.disable_d3d11;
        self.disable_d3d11_update_subresource1 |= extra.disable_d3d11_update_subresource1;
        self.disable_d3d11_video_decoder |= extra.disable_d3d11_video_decoder;
        self.disable_d3d11_video_decoder_shared_handle |=
            extra.disable_d3d11_video_decoder_shared_handle;
        self.disable_d3d11_vp9_ksvc_decoding |= extra.disable_d3d11_vp9_ksvc_decoding;
        self.disable_d3d12_av1_encoding |= extra.disable_d3d12_av1_encoding;
        self.disable_d3d12_av1_multi_ref_encoding |= extra.disable_d3d12_av1_multi_ref_encoding;
        self.disable_d3d12_h264_encoder_non_reference_frames |=
            extra.disable_d3d12_h264_encoder_non_reference_frames;
        self.disable_d3d12_h264_encoding |= extra.disable_d3d12_h264_encoding;
        self.disable_d3d12_h264_l1t3_encoding |= extra.disable_d3d12_h264_l1t3_encoding;
        self.disable_d3d12_hevc_encoding |= extra.disable_d3d12_hevc_encoding;
        self.disable_d3d12_hevc_l1t3_encoding |= extra.disable_d3d12_hevc_l1t3_encoding;
        self.disable_d3d12_video_encoder |= extra.disable_d3d12_video_encoder;
        self.disable_dawn_vulkan_adapter_enumeration |=
            extra.disable_dawn_vulkan_adapter_enumeration;
        self.disable_dcomp_texture |= extra.disable_dcomp_texture;
        self.disable_decode_into_array_texture |= extra.disable_decode_into_array_texture;
        self.disable_decode_swap_chain |= extra.disable_decode_swap_chain;
        self.disable_direct_composition_letterbox_video_optimization |=
            extra.disable_direct_composition_letterbox_video_optimization;
        self.disable_direct_composition_sw_video_overlays |=
            extra.disable_direct_composition_sw_video_overlays;
        self.disable_direct_composition_video_overlays |=
            extra.disable_direct_composition_video_overlays;
        self.disable_discard_framebuffer |= extra.disable_discard_framebuffer;
        self.disable_dx12_info_collection |= extra.disable_dx12_info_collection;
        self.disable_dxgi_zero_copy_video |= extra.disable_dxgi_zero_copy_video;
        self.disable_egl_ext_image_dma_buf_import_modifiers |=
            extra.disable_egl_ext_image_dma_buf_import_modifiers;
        self.disable_ganesh_msaa |= extra.disable_ganesh_msaa;
        self.disable_h264_accelerator_sw_brc |= extra.disable_h264_accelerator_sw_brc;
        self.disable_hevc_hmft_cbr_encoding |= extra.disable_hevc_hmft_cbr_encoding;
        self.disable_media_foundation_clear_playback |=
            extra.disable_media_foundation_clear_playback;
        self.disable_media_foundation_d3d_video_processing |=
            extra.disable_media_foundation_d3d_video_processing;
        self.disable_media_foundation_frame_size_change |=
            extra.disable_media_foundation_frame_size_change;
        self.disable_media_foundation_hardware_security |=
            extra.disable_media_foundation_hardware_security;
        self.disable_nv12_dynamic_textures |= extra.disable_nv12_dynamic_textures;
        self.disable_nv12_upload |= extra.disable_nv12_upload;
        self.disable_program_cache |= extra.disable_program_cache;
        self.disable_program_caching_for_transform_feedback |=
            extra.disable_program_caching_for_transform_feedback;
        self.disable_program_disk_cache |= extra.disable_program_disk_cache;
        self.disable_rgb_to_yuv_conversion |= extra.disable_rgb_to_yuv_conversion;
        self.disable_sharing_nv12_from_d3d11_to_d3d12 |=
            extra.disable_sharing_nv12_from_d3d11_to_d3d12;
        self.disable_software_to_accelerated_canvas_upgrade |=
            extra.disable_software_to_accelerated_canvas_upgrade;
        self.disable_svc_encoding |= extra.disable_svc_encoding;
        self.disable_timestamp_queries |= extra.disable_timestamp_queries;
        self.disable_vaapi |= extra.disable_vaapi;
        self.disable_video_overlay_if_moving |= extra.disable_video_overlay_if_moving;
        self.disable_vp9_hmft_temporal_encoding |= extra.disable_vp9_hmft_temporal_encoding;
        self.disable_vp_auto_hdr |= extra.disable_vp_auto_hdr;
        self.disable_vp_scaling |= extra.disable_vp_scaling;
        self.disable_vp_super_resolution |= extra.disable_vp_super_resolution;
        self.disable_webgl_rgb_multisampling_usage |= extra.disable_webgl_rgb_multisampling_usage;
        self.disable_webgpu_shared_images |= extra.disable_webgpu_shared_images;
        self.disable_webnn_for_gpu |= extra.disable_webnn_for_gpu;
        self.disallow_large_instanced_draw |= extra.disallow_large_instanced_draw;
        self.dont_change_base_level_for_npot_immutable_textures |=
            extra.dont_change_base_level_for_npot_immutable_textures;
        self.dont_delete_source_texture_for_egl_image |=
            extra.dont_delete_source_texture_for_egl_image;
        self.dont_invalidate_incomplete_fbos |= extra.dont_invalidate_incomplete_fbos;
        self.dont_use_d3d11_initial_data |= extra.dont_use_d3d11_initial_data;
        self.dont_use_loops_to_initialize_variables |= extra.dont_use_loops_to_initialize_variables;
        self.enable_bgra8_overlays_with_yuv_overlay_support |=
            extra.enable_bgra8_overlays_with_yuv_overlay_support;
        self.enable_webgl_timer_query_extensions |= extra.enable_webgl_timer_query_extensions;
        self.ensure_previous_framebuffer_not_deleted |=
            extra.ensure_previous_framebuffer_not_deleted;
        self.exit_on_context_lost |= extra.exit_on_context_lost;
        self.finish_before_blit_framebuffer_multi_attachment |=
            extra.finish_before_blit_framebuffer_multi_attachment;
        self.finish_gl_before_dawn_vulkan_image_access |=
            extra.finish_gl_before_dawn_vulkan_image_access;
        self.flush_before_create_fence |= extra.flush_before_create_fence;
        self.flush_queries_before_deleting_or_unbinding_fbo |=
            extra.flush_queries_before_deleting_or_unbinding_fbo;
        self.force_cube_complete |= extra.force_cube_complete;
        self.force_cube_map_positive_x_allocation |= extra.force_cube_map_positive_x_allocation;
        self.force_dcomp_triple_buffer_video_swap_chain |=
            extra.force_dcomp_triple_buffer_video_swap_chain;
        self.force_enable_color_buffer_float |= extra.force_enable_color_buffer_float;
        self.force_enable_color_buffer_float_except_rgb32f |=
            extra.force_enable_color_buffer_float_except_rgb32f;
        self.force_high_performance_gpu |= extra.force_high_performance_gpu;
        self.force_low_power_gpu |= extra.force_low_power_gpu;
        self.force_physical_gpu_for_testing |= extra.force_physical_gpu_for_testing;
        self.force_rgb10a2_overlay_support |= extra.force_rgb10a2_overlay_support;
        self.gl_clear_broken |= extra.gl_clear_broken;
        self.graphite_d3d11_depth_clear_is_buggy |= extra.graphite_d3d11_depth_clear_is_buggy;
        self.init_gl_position_in_vertex_shader |= extra.init_gl_position_in_vertex_shader;
        self.limit_d3d12_av1_profile_to_main |= extra.limit_d3d12_av1_profile_to_main;
        self.limit_output_varyings_at_compile_time |= extra.limit_output_varyings_at_compile_time;
        self.lose_gl_context_when_increase_texture_3d_depth |=
            extra.lose_gl_context_when_increase_texture_3d_depth;
        self.max_msaa_sample_count_2 |= extra.max_msaa_sample_count_2;
        self.max_msaa_sample_count_4 |= extra.max_msaa_sample_count_4;
        self.max_num_hw_video_decoders_10 |= extra.max_num_hw_video_decoders_10;
        self.max_num_hw_video_decoders_15 |= extra.max_num_hw_video_decoders_15;
        self.max_texture_image_units_13 |= extra.max_texture_image_units_13;
        self.msaa_is_slow |= extra.msaa_is_slow;
        self.msaa_is_slow_2 |= extra.msaa_is_slow_2;
        self.multisample_renderbuffer_resize_emulation |=
            extra.multisample_renderbuffer_resize_emulation;
        self.no_downscaled_overlay_promotion |= extra.no_downscaled_overlay_promotion;
        self.pack_large_row_length_separately_pack_buffer |=
            extra.pack_large_row_length_separately_pack_buffer;
        self.pack_parameters_workaround_with_pack_buffer |=
            extra.pack_parameters_workaround_with_pack_buffer;
        self.prefer_draw_to_copy |= extra.prefer_draw_to_copy;
        self.reattach_fbo_depth_stencil_on_reallocation |=
            extra.reattach_fbo_depth_stencil_on_reallocation;
        self.reattach_texture_to_fbo_after_layer_increase |=
            extra.reattach_texture_to_fbo_after_layer_increase;
        self.recreate_mipmap_levels_before_generate |= extra.recreate_mipmap_levels_before_generate;
        self.remove_dynamic_indexing_of_swizzled_vector |=
            extra.remove_dynamic_indexing_of_swizzled_vector;
        self.require_gpu_api_permission |= extra.require_gpu_api_permission;
        self.reset_base_level_for_astc_image |= extra.reset_base_level_for_astc_image;
        self.reset_tex_storage_base_level |= extra.reset_tex_storage_base_level;
        self.round_down_uniform_bind_buffer_range_size |=
            extra.round_down_uniform_bind_buffer_range_size;
        self.round_up_3d_texture_size_to_pot_for_limit |=
            extra.round_up_3d_texture_size_to_pot_for_limit;
        self.split_level_0_pbo_full_sub_image_2d |= extra.split_level_0_pbo_full_sub_image_2d;
        self.supports_two_yuv_hardware_overlays |= extra.supports_two_yuv_hardware_overlays;
        self.unbind_attachments_on_bound_render_fbo_delete |=
            extra.unbind_attachments_on_bound_render_fbo_delete;
        self.unbind_egl_context_to_flush_driver_caches |=
            extra.unbind_egl_context_to_flush_driver_caches;
        self.unbind_fbo_on_context_switch |= extra.unbind_fbo_on_context_switch;
        self.unpack_alignment_workaround_with_unpack_buffer |=
            extra.unpack_alignment_workaround_with_unpack_buffer;
        self.unpack_overlapping_rows_separately_unpack_buffer |=
            extra.unpack_overlapping_rows_separately_unpack_buffer;
        self.upload_oversized_mip_levels_via_unpack_buffer |=
            extra.upload_oversized_mip_levels_via_unpack_buffer;
        self.use_copyteximage2d_instead_of_readpixels_on_multisampled_textures |=
            extra.use_copyteximage2d_instead_of_readpixels_on_multisampled_textures;
        self.use_eqaa_storage_samples_2 |= extra.use_eqaa_storage_samples_2;
        self.use_first_valid_ref_for_av1_invalid_ref |=
            extra.use_first_valid_ref_for_av1_invalid_ref;
        self.use_g22_topleft_color_space_for_yuv_vp |= extra.use_g22_topleft_color_space_for_yuv_vp;
        self.use_gpu_driver_workaround_for_testing |= extra.use_gpu_driver_workaround_for_testing;
        self.use_tex_sub_image_for_client_data_npot_uploads |=
            extra.use_tex_sub_image_for_client_data_npot_uploads;
        self.use_virtualized_gl_contexts |= extra.use_virtualized_gl_contexts;
        self.validate_max_per_stage_uniform_blocks_at_compile_time |=
            extra.validate_max_per_stage_uniform_blocks_at_compile_time;
        self.wake_up_gpu_before_drawing |= extra.wake_up_gpu_before_drawing;
        self.webgl_or_caps_max_texture_size_limit_4096 |=
            extra.webgl_or_caps_max_texture_size_limit_4096;
        self.webgl_or_caps_max_texture_size_limit_8192 |=
            extra.webgl_or_caps_max_texture_size_limit_8192;
        self.webgl_or_caps_max_texture_size = lower_max(
            self.webgl_or_caps_max_texture_size,
            extra.webgl_or_caps_max_texture_size,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_max_prefers_the_smaller_positive_limit() {
        assert_eq!(lower_max(0, 0), 0);
        assert_eq!(lower_max(3, 0), 3);
        assert_eq!(lower_max(0, 5), 5);
        assert_eq!(lower_max(3, 5), 3);
        assert_eq!(lower_max(5, 3), 3);
        assert_eq!(lower_max(-1, 4), 4);
        assert_eq!(lower_max(4, -1), 4);
        assert_eq!(lower_max(-1, -1), -1);
    }

    #[test]
    fn ids_are_positions_in_the_sorted_list() {
        assert_eq!(NUMBER_OF_GPU_DRIVER_BUG_WORKAROUND_TYPES, 138);
        assert_eq!(ADJUST_SRC_DST_REGION_FOR_BLITFRAMEBUFFER, 0);
        assert_eq!(DISABLE_VAAPI, 60);
        assert_eq!(EXIT_ON_CONTEXT_LOST, 78);
        assert_eq!(MSAA_IS_SLOW, 103);
        assert_eq!(WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_4096, 136);
        assert_eq!(WEBGL_OR_CAPS_MAX_TEXTURE_SIZE_LIMIT_8192, 137);
    }

    #[test]
    fn default_has_no_workarounds_and_no_limit() {
        let workarounds = GpuDriverBugWorkarounds::default();
        assert!(workarounds.to_int_set().is_empty());
        assert_eq!(workarounds.webgl_or_caps_max_texture_size, 0);
        assert_eq!(GpuDriverBugWorkarounds::from_int_set(&[]), workarounds);
    }

    #[test]
    fn unknown_ids_are_ignored() {
        let workarounds = GpuDriverBugWorkarounds::from_int_set(&[-1, 138, 1000]);
        assert_eq!(workarounds, GpuDriverBugWorkarounds::default());
    }

    #[test]
    fn to_int_set_lists_the_enabled_ids_in_ascending_order() {
        let workarounds = GpuDriverBugWorkarounds::from_int_set(&[103, 0, 60]);
        assert!(workarounds.msaa_is_slow);
        assert!(workarounds.disable_vaapi);
        assert_eq!(workarounds.to_int_set(), vec![0, 60, 103]);
    }

    #[test]
    fn from_int_set_then_to_int_set_keeps_the_ids() {
        let ids = vec![0, 1, 60, 78, 103];
        let workarounds = GpuDriverBugWorkarounds::from_int_set(&ids);
        assert_eq!(workarounds.to_int_set(), ids);
        assert_eq!(workarounds.webgl_or_caps_max_texture_size, 0);
    }

    #[test]
    fn limit_4096_sets_the_texture_size() {
        let workarounds = GpuDriverBugWorkarounds::from_int_set(&[136]);
        assert!(workarounds.webgl_or_caps_max_texture_size_limit_4096);
        assert_eq!(workarounds.webgl_or_caps_max_texture_size, 4096);
    }

    #[test]
    fn limit_8192_sets_the_texture_size() {
        let workarounds = GpuDriverBugWorkarounds::from_int_set(&[137]);
        assert!(workarounds.webgl_or_caps_max_texture_size_limit_8192);
        assert_eq!(workarounds.webgl_or_caps_max_texture_size, 8192);
    }

    #[test]
    fn limit_4096_wins_when_both_limits_are_set() {
        let workarounds = GpuDriverBugWorkarounds::from_int_set(&[137, 136]);
        assert_eq!(workarounds.webgl_or_caps_max_texture_size, 4096);
        assert_eq!(workarounds.to_int_set(), vec![136, 137]);
    }

    #[test]
    fn append_ors_the_flags_and_lowers_the_limit() {
        let mut a = GpuDriverBugWorkarounds::from_int_set(&[0, 137]);
        let b = GpuDriverBugWorkarounds::from_int_set(&[60, 136]);
        a.append(&b);
        assert_eq!(a.to_int_set(), vec![0, 60, 136, 137]);
        assert_eq!(a.webgl_or_caps_max_texture_size, 4096);
    }

    #[test]
    fn append_takes_the_positive_limit_of_an_empty_side() {
        let mut a = GpuDriverBugWorkarounds::default();
        let b = GpuDriverBugWorkarounds::from_int_set(&[137]);
        a.append(&b);
        assert_eq!(a.webgl_or_caps_max_texture_size, 8192);
        assert_eq!(a, b);
    }

    #[test]
    fn append_of_default_keeps_the_limit() {
        let mut a = GpuDriverBugWorkarounds::from_int_set(&[137]);
        a.append(&GpuDriverBugWorkarounds::default());
        assert_eq!(a.webgl_or_caps_max_texture_size, 8192);
    }
}
