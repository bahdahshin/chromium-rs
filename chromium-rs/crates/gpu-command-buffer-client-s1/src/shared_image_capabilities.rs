// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::SharedImageCapabilities`: what the GPU service can do with SharedImages.
//! From `gpu/command_buffer/common/shared_image_capabilities.h` and `.cc`.
//!
//! The Windows-only fields `supports_scanout_shared_images_for_software_video_frames`
//! and `shared_image_swap_chain` are not ported.

use components_viz_s1::shared_image_format::SharedImageFormat;

/// The capabilities. The C++ copy constructor, the default constructor and the
/// destructor are the defaults.
#[derive(Clone, Debug, Default)]
pub struct SharedImageCapabilities {
    pub supports_scanout_shared_images: bool,
    pub supports_r16_shared_images: bool,
    pub supports_ycbcr_nv12_sampling: bool,
    pub supports_ycbcr_p010_sampling: bool,
    /// Biplanar YUV formats whose planes the active Skia backend can wrap as an
    /// SkSurface, i.e. that RASTER_WRITE can render into. Being listed here says
    /// nothing about whether a backing can be allocated.
    pub skia_writable_yuv_formats: Vec<SharedImageFormat>,
    pub is_r16f_supported: bool,
    pub disable_webgpu_shared_images: bool,
    pub disable_one_component_textures: bool,
    pub shared_image_d3d: bool,
}
