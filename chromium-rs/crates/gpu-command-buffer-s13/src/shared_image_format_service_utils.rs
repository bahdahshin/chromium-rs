// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/shared_image/shared_image_format_service_utils.h`
//! and `.cc`.
//!
//! The functions map a `SharedImageFormat` to the GL, Vulkan, Dawn and Skia
//! Graphite equivalents. The Windows-only `ToDXGIFormat` is not ported. The
//! Vulkan, Dawn and Graphite branches are not switched on by a build flag here,
//! so they are always compiled.
//!
//! The missing headers are taken as traits, and the parts of the third-party
//! headers that this file uses are plain types in this module:
//!
//! - `gles2::FeatureInfo` is the trait [`FeatureInfo`].
//! - `CreateVulkanYcbcrConversionInfo` (in `skia_utils.h`) is the trait
//!   [`VulkanYcbcrConversionFactory`].
//! - `wgpu::*` is the module [`wgpu`], and the Skia Graphite texture info types
//!   are the module [`skia`].

use chromium_mojom::gpu::ipc::common::vulkan_ycbcr_info::VulkanYCbCrInfo;
use components_viz_s1::shared_image_format::{
    ChannelFormat, MultiPlaneFormat, PlaneConfig, SharedImageFormat, SinglePlaneFormat, Subsampling,
};
use components_viz_s1::shared_image_format_utils::{
    is_odd_size_multi_planar_buffers_allowed, SkColorType,
};
use gpu_command_buffer_s3::gl2_types::GLenum;
use gpu_config_s1::gpu_preferences::GrContextType;
use gpu_vulkan_s1::vk::VkFormat;
use third_party_api::skia::ColorType;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s3::color_space::ColorSpace;

/// `VK_FORMAT_UNDEFINED`.
pub const VK_FORMAT_UNDEFINED: VkFormat = 0;
/// `VkImageUsageFlags`.
pub type VkImageUsageFlags = u32;

// The GL enums. The values are those of the enum table in `ui-gl-s1`, which is
// generated from the GL headers. `GL_RGBA16F` and `GL_R16F` are the GLES 3
// names of `GL_RGBA16F_EXT` and `GL_R16F_EXT`, which have the same values.
const GL_NONE: GLenum = 0;
const GL_ZERO: GLenum = 0;
const GL_RGBA: GLenum = 0x1908;
const GL_RGB: GLenum = 0x1907;
const GL_BGRA_EXT: GLenum = 0x80E1;
const GL_RED_EXT: GLenum = 0x1903;
const GL_RG_EXT: GLenum = 0x8227;
const GL_UNSIGNED_BYTE: GLenum = 0x1401;
const GL_UNSIGNED_SHORT: GLenum = 0x1403;
const GL_UNSIGNED_SHORT_4_4_4_4: GLenum = 0x8033;
const GL_UNSIGNED_SHORT_5_6_5: GLenum = 0x8363;
const GL_UNSIGNED_INT_2_10_10_10_REV_EXT: GLenum = 0x8368;
const GL_HALF_FLOAT: GLenum = 0x140B;
const GL_HALF_FLOAT_OES: GLenum = 0x8D61;
const GL_R8_EXT: GLenum = 0x8229;
const GL_RG8_EXT: GLenum = 0x822B;
const GL_R16_EXT: GLenum = 0x822A;
const GL_RG16_EXT: GLenum = 0x822C;
const GL_R16F_EXT: GLenum = 0x822D;
const GL_RG16F_EXT: GLenum = 0x822F;
const GL_R16F: GLenum = 0x822D;
const GL_RGBA16F_EXT: GLenum = 0x881A;
const GL_RGBA16F: GLenum = 0x881A;
const GL_RGBA16_EXT: GLenum = 0x805B;
const GL_RGB10_A2_EXT: GLenum = 0x8059;
const GL_RGBA8_OES: GLenum = 0x8058;
const GL_RGB8_OES: GLenum = 0x8051;
const GL_RGBX8_ANGLE: GLenum = 0x96BA;
const GL_RGBA4: GLenum = 0x8056;
const GL_BGRA8_EXT: GLenum = 0x93A1;
const GL_RGB565: GLenum = 0x8D62;
const GL_ETC1_RGB8_OES: GLenum = 0x8D64;
const GL_TEXTURE_2D: GLenum = 0x0DE1;
const GL_TEXTURE_EXTERNAL_OES: GLenum = 0x8D65;

// The Vulkan values are typed from the Vulkan specification. The headers are not
// in the source tree, so they were not compared with them.
const VK_IMAGE_USAGE_TRANSFER_SRC_BIT: VkImageUsageFlags = 0x0000_0001;
const VK_IMAGE_USAGE_TRANSFER_DST_BIT: VkImageUsageFlags = 0x0000_0002;
const VK_IMAGE_USAGE_SAMPLED_BIT: VkImageUsageFlags = 0x0000_0004;
const VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT: VkImageUsageFlags = 0x0000_0010;
const VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT: VkImageUsageFlags = 0x0000_0080;
const VK_FORMAT_FEATURE_SAMPLED_IMAGE_YCBCR_CONVERSION_LINEAR_FILTER_BIT: u32 = 0x0000_2000;
const VK_IMAGE_TILING_OPTIMAL: u32 = 0;
const VK_SHARING_MODE_EXCLUSIVE: u32 = 0;
const VK_IMAGE_ASPECT_COLOR_BIT: u32 = 0x0000_0001;
const VK_SAMPLE_COUNT_1_BIT: u32 = 0x0000_0001;

const VK_FORMAT_R4G4B4A4_UNORM_PACK16: VkFormat = 255;
const VK_FORMAT_B8G8R8A8_UNORM: VkFormat = 44;
const VK_FORMAT_R5G6B5_UNORM_PACK16: VkFormat = 85;
const VK_FORMAT_R8_UNORM: VkFormat = 9;
const VK_FORMAT_R8G8_UNORM: VkFormat = 16;
const VK_FORMAT_R8G8B8A8_UNORM: VkFormat = 37;
const VK_FORMAT_R16_UNORM: VkFormat = 70;
const VK_FORMAT_R16G16_UNORM: VkFormat = 77;
const VK_FORMAT_R16_SFLOAT: VkFormat = 76;
const VK_FORMAT_R16G16_SFLOAT: VkFormat = 83;
const VK_FORMAT_R16G16B16A16_SFLOAT: VkFormat = 97;
const VK_FORMAT_A2R10G10B10_UNORM_PACK32: VkFormat = 58;
const VK_FORMAT_A2B10G10R10_UNORM_PACK32: VkFormat = 64;
const VK_FORMAT_ETC2_R8G8B8_UNORM_BLOCK: VkFormat = 147;
const VK_FORMAT_G8_B8_R8_3PLANE_420_UNORM: VkFormat = 1_000_156_002;
const VK_FORMAT_G8_B8R8_2PLANE_420_UNORM: VkFormat = 1_000_156_003;
const VK_FORMAT_G10X6_B10X6_R10X6_3PLANE_420_UNORM_3PACK16: VkFormat = 1_000_156_009;
const VK_FORMAT_G10X6_B10X6R10X6_2PLANE_420_UNORM_3PACK16: VkFormat = 1_000_156_011;
const VK_FORMAT_G16_B16_R16_3PLANE_420_UNORM: VkFormat = 1_000_156_025;
const VK_FORMAT_G16_B16R16_2PLANE_420_UNORM: VkFormat = 1_000_156_027;

/// `GLFormatDesc`: the GL type, format and internal formats of an image, and
/// the GL target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlFormatDesc {
    pub data_type: GLenum,
    pub data_format: GLenum,
    pub image_internal_format: GLenum,
    pub storage_internal_format: GLenum,
    pub target: GLenum,
}

/// The `gles2::FeatureInfo` values that [`GlFormatCaps`] reads. The class is
/// not ported, so the caller gives these values.
pub trait FeatureInfo {
    /// `feature_flags().angle_rgbx_internal_format`.
    fn angle_rgbx_internal_format(&self) -> bool;
    /// `oes_texture_float_available()`.
    fn oes_texture_float_available(&self) -> bool;
    /// `feature_flags().ext_texture_rg`.
    fn ext_texture_rg(&self) -> bool;
    /// `feature_flags().ext_texture_norm16`.
    fn ext_texture_norm16(&self) -> bool;
    /// `feature_flags().enable_texture_half_float_linear`.
    fn enable_texture_half_float_linear(&self) -> bool;
    /// `gl_version_info().IsAtLeastGLES(3, 0)`.
    fn is_at_least_gles3(&self) -> bool;
    /// `validators()->pixel_type.GetValues()`.
    fn valid_pixel_types(&self) -> Vec<GLenum>;
    /// `validators()->texture_internal_format.GetValues()`.
    fn valid_texture_internal_formats(&self) -> Vec<GLenum>;
    /// `validators()->texture_internal_format_storage.GetValues()`.
    fn valid_texture_internal_formats_storage(&self) -> Vec<GLenum>;
    /// `validators()->texture_format.GetValues()`.
    fn valid_texture_formats(&self) -> Vec<GLenum>;
    /// `validators()->compressed_texture_format.GetValues()`.
    fn valid_compressed_texture_formats(&self) -> Vec<GLenum>;
}

/// `CreateVulkanYcbcrConversionInfo`, which the C++ calls from `skia_utils.h`.
/// The implementation is not ported.
pub trait VulkanYcbcrConversionFactory {
    /// Returns the conversion info for `ycbcr_info`. `physical_device` is the
    /// handle of the device, which is `VK_NULL_HANDLE` (0) for these calls.
    fn create_vulkan_ycbcr_conversion_info(
        &self,
        physical_device: u64,
        tiling: u32,
        vk_format: VkFormat,
        format: SharedImageFormat,
        color_space: &ColorSpace,
        ycbcr_info: &VulkanYCbCrInfo,
    ) -> skia::VulkanYcbcrConversionInfo;
}

/// `GLFormatCaps`: the capabilities that pick the GL format of a shared image.
/// The default value has no capabilities, as in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlFormatCaps {
    angle_rgbx_internal_format: bool,
    oes_texture_float_available: bool,
    ext_texture_rg: bool,
    ext_texture_norm16: bool,
    enable_texture_half_float_linear: bool,
    is_atleast_gles3: bool,
    valid_pixel_types: Vec<GLenum>,
    valid_texture_internal_formats: Vec<GLenum>,
    valid_texture_storage_internal_formats: Vec<GLenum>,
    valid_texture_formats: Vec<GLenum>,
    valid_compressed_texture_formats: Vec<GLenum>,
}

impl GlFormatCaps {
    /// `GLFormatCaps(const gles2::FeatureInfo*)`.
    pub fn from_feature_info(feature_info: &dyn FeatureInfo) -> Self {
        Self {
            angle_rgbx_internal_format: feature_info.angle_rgbx_internal_format(),
            oes_texture_float_available: feature_info.oes_texture_float_available(),
            ext_texture_rg: feature_info.ext_texture_rg(),
            ext_texture_norm16: feature_info.ext_texture_norm16(),
            enable_texture_half_float_linear: feature_info.enable_texture_half_float_linear(),
            is_atleast_gles3: feature_info.is_at_least_gles3(),
            valid_pixel_types: feature_info.valid_pixel_types(),
            valid_texture_internal_formats: feature_info.valid_texture_internal_formats(),
            valid_texture_storage_internal_formats: feature_info
                .valid_texture_internal_formats_storage(),
            valid_texture_formats: feature_info.valid_texture_formats(),
            valid_compressed_texture_formats: feature_info.valid_compressed_texture_formats(),
        }
    }

    /// `ToGLFormatDescExternalSampler`.
    ///
    /// # Panics
    ///
    /// Panics if `format` does not prefer an external sampler, as the C++ `CHECK`
    /// does.
    pub fn to_gl_format_desc_external_sampler(&self, format: SharedImageFormat) -> GlFormatDesc {
        assert!(format.prefers_external_sampler());
        let ext_format = if format.has_alpha() { GL_RGBA } else { GL_RGB };
        let storage_internal_format = match format.channel_format() {
            Some(ChannelFormat::K8) => {
                if format.has_alpha() {
                    GL_RGBA8_OES
                } else {
                    GL_RGB8_OES
                }
            }
            Some(ChannelFormat::K10) => GL_RGB10_A2_EXT,
            Some(ChannelFormat::K16) => GL_RGBA16_EXT,
            Some(ChannelFormat::K16F) => GL_RGBA16F_EXT,
            // Unreachable: a format that prefers an external sampler is multi-plane.
            None => GL_ZERO,
        };
        GlFormatDesc {
            data_type: GL_NONE,
            data_format: ext_format,
            image_internal_format: ext_format,
            storage_internal_format,
            target: GL_TEXTURE_EXTERNAL_OES,
        }
    }

    /// `ToGLFormatDesc`: the GL format of `plane_index` of `format`.
    pub fn to_gl_format_desc(&self, format: SharedImageFormat, plane_index: i32) -> GlFormatDesc {
        let mut gl_format = GlFormatDesc {
            data_type: gl_data_type(format),
            data_format: gl_data_format(format, plane_index),
            image_internal_format: gl_internal_format(format, plane_index),
            storage_internal_format: texture_storage_format(
                format,
                plane_index,
                self.angle_rgbx_internal_format,
            ),
            target: GL_TEXTURE_2D,
        };
        if format.is_multi_plane() {
            gl_format.data_format =
                self.get_fallback_format_if_not_supported(gl_format.data_format);
            gl_format.image_internal_format =
                self.get_fallback_format_if_not_supported(gl_format.image_internal_format);
            gl_format.storage_internal_format =
                self.get_fallback_format_if_not_supported(gl_format.storage_internal_format);
        }
        gl_format
    }

    /// `ToGLFormatDescOverrideHalfFloatType`: as [`GlFormatCaps::to_gl_format_desc`],
    /// but with the half float type of `GL_HALF_FLOAT` when `GL_HALF_FLOAT_OES`
    /// is not available.
    pub fn to_gl_format_desc_override_half_float_type(
        &self,
        format: SharedImageFormat,
        plane_index: i32,
    ) -> GlFormatDesc {
        let mut format_desc = self.to_gl_format_desc(format, plane_index);
        // GL_HALF_FLOAT and GL_HALF_FLOAT_OES have different values.
        if format_desc.data_type == GL_HALF_FLOAT_OES && !self.oes_texture_float_available {
            format_desc.data_type = GL_HALF_FLOAT;
        }
        // ES3 requires a sized internal format for GL_HALF_FLOAT.
        if format_desc.image_internal_format == GL_RGBA
            && format_desc.data_format == GL_RGBA
            && format_desc.data_type == GL_HALF_FLOAT
        {
            format_desc.image_internal_format = GL_RGBA16F;
        }
        if format_desc.image_internal_format == GL_RED_EXT
            && format_desc.data_format == GL_RED_EXT
            && format_desc.data_type == GL_HALF_FLOAT
        {
            format_desc.image_internal_format = GL_R16F;
        }
        format_desc
    }

    /// `GetFallbackFormatIfNotSupported`: the format if the extensions support
    /// it, and `GL_ZERO` if not.
    fn get_fallback_format_if_not_supported(&self, gl_format: GLenum) -> GLenum {
        // No fallback for sized or unsized R8 and RG8 without texture_rg.
        if (gl_format == GL_RED_EXT
            || gl_format == GL_R8_EXT
            || gl_format == GL_RG_EXT
            || gl_format == GL_RG8_EXT)
            && !self.ext_texture_rg
        {
            return GL_ZERO;
        }
        // No fallback for R16 and RG16 without texture_norm16.
        if (gl_format == GL_R16_EXT || gl_format == GL_RG16_EXT) && !self.ext_texture_norm16 {
            return GL_ZERO;
        }
        // No fallback for R16F without ES3 or the linear half float extension.
        if gl_format == GL_R16F_EXT
            && (!self.is_atleast_gles3 && !self.enable_texture_half_float_linear)
        {
            return GL_ZERO;
        }
        // No fallback for RG16F without texture_rg.
        if gl_format == GL_RG16F_EXT && !self.ext_texture_rg {
            return GL_ZERO;
        }
        gl_format
    }

    /// `valid_pixel_types()`.
    pub fn valid_pixel_types(&self) -> &[GLenum] {
        &self.valid_pixel_types
    }

    /// `valid_texture_internal_formats()`.
    pub fn valid_texture_internal_formats(&self) -> &[GLenum] {
        &self.valid_texture_internal_formats
    }

    /// `valid_texture_storage_internal_formats()`.
    pub fn valid_texture_storage_internal_formats(&self) -> &[GLenum] {
        &self.valid_texture_storage_internal_formats
    }

    /// `valid_texture_formats()`.
    pub fn valid_texture_formats(&self) -> &[GLenum] {
        &self.valid_texture_formats
    }

    /// `valid_compressed_texture_formats()`.
    pub fn valid_compressed_texture_formats(&self) -> &[GLenum] {
        &self.valid_compressed_texture_formats
    }

    /// `ext_texture_rg()`.
    pub fn ext_texture_rg(&self) -> bool {
        self.ext_texture_rg
    }

    /// `ext_texture_norm16()`.
    pub fn ext_texture_norm16(&self) -> bool {
        self.ext_texture_norm16
    }

    /// `enable_texture_half_float_linear()`.
    pub fn enable_texture_half_float_linear(&self) -> bool {
        self.enable_texture_half_float_linear
    }

    /// `is_atleast_gles3()`.
    pub fn is_atleast_gles3(&self) -> bool {
        self.is_atleast_gles3
    }
}

/// `GLDataFormat`: the GL data format of `plane_index` of `format`.
fn gl_data_format(format: SharedImageFormat, plane_index: i32) -> GLenum {
    debug_assert!(format.is_valid_plane_index(plane_index));
    if format.is_single_plane() {
        if format == SinglePlaneFormat::RGBA_8888
            || format == SinglePlaneFormat::RGBA_4444
            || format == SinglePlaneFormat::RGBA_F16
            || format == SinglePlaneFormat::RGBA_1010102
            || format == SinglePlaneFormat::BGRA_1010102
            // Y410 is sampled through the aliased R10G10B10A2 format.
            || format == SinglePlaneFormat::Y410
            // Y210 is sampled through the aliased R16G16B16A16 format.
            || format == SinglePlaneFormat::Y210
        {
            return GL_RGBA;
        } else if format == SinglePlaneFormat::BGRA_8888 {
            return GL_BGRA_EXT;
        } else if format == SinglePlaneFormat::BGR_565
            || format == SinglePlaneFormat::ETC1
            || format == SinglePlaneFormat::RGBX_8888
            || format == SinglePlaneFormat::BGRX_8888
        {
            return GL_RGB;
        } else if format == SinglePlaneFormat::R_8
            || format == SinglePlaneFormat::R_16
            || format == SinglePlaneFormat::R_F16
        {
            return GL_RED_EXT;
        } else if format == SinglePlaneFormat::RG_88 || format == SinglePlaneFormat::RG_1616 {
            return GL_RG_EXT;
        }
        return GL_ZERO;
    }

    // Multi-plane formats without an external sampler have a GL format per plane.
    let num_channels = format.num_channels_in_plane(plane_index).unwrap_or(0);
    debug_assert!(num_channels <= 2);
    if num_channels == 2 {
        GL_RG_EXT
    } else {
        GL_RED_EXT
    }
}

/// `GLDataType`: the GL data type of `format`.
fn gl_data_type(format: SharedImageFormat) -> GLenum {
    if format.is_single_plane() {
        if format == SinglePlaneFormat::RGBA_8888
            || format == SinglePlaneFormat::BGRA_8888
            || format == SinglePlaneFormat::ETC1
            || format == SinglePlaneFormat::R_8
            || format == SinglePlaneFormat::RG_88
            || format == SinglePlaneFormat::RGBX_8888
            || format == SinglePlaneFormat::BGRX_8888
        {
            return GL_UNSIGNED_BYTE;
        } else if format == SinglePlaneFormat::RGBA_4444 {
            return GL_UNSIGNED_SHORT_4_4_4_4;
        } else if format == SinglePlaneFormat::BGR_565 {
            return GL_UNSIGNED_SHORT_5_6_5;
        } else if format == SinglePlaneFormat::R_F16 || format == SinglePlaneFormat::RGBA_F16 {
            return GL_HALF_FLOAT_OES;
        } else if format == SinglePlaneFormat::R_16
            || format == SinglePlaneFormat::RG_1616
            || format == SinglePlaneFormat::Y210
        {
            return GL_UNSIGNED_SHORT;
        } else if format == SinglePlaneFormat::RGBA_1010102
            || format == SinglePlaneFormat::BGRA_1010102
            || format == SinglePlaneFormat::Y410
        {
            return GL_UNSIGNED_INT_2_10_10_10_REV_EXT;
        }
        return GL_ZERO;
    }

    match format.channel_format() {
        Some(ChannelFormat::K8) => GL_UNSIGNED_BYTE,
        Some(ChannelFormat::K10) | Some(ChannelFormat::K16) => GL_UNSIGNED_SHORT,
        Some(ChannelFormat::K16F) => GL_HALF_FLOAT_OES,
        None => GL_ZERO,
    }
}

/// `GLInternalFormat`: the GL internal format that matches the texture format
/// of `plane_index` of `format`.
fn gl_internal_format(format: SharedImageFormat, plane_index: i32) -> GLenum {
    debug_assert!(format.is_valid_plane_index(plane_index));
    if format.is_single_plane() {
        // GL_EXT_texture_norm16 follows GLES3 and only exposes a sized format.
        if format == SinglePlaneFormat::R_16 {
            return GL_R16_EXT;
        } else if format == SinglePlaneFormat::RG_1616 {
            return GL_RG16_EXT;
        } else if format == SinglePlaneFormat::ETC1 {
            return GL_ETC1_RGB8_OES;
        } else if format == SinglePlaneFormat::RGBA_1010102
            || format == SinglePlaneFormat::BGRA_1010102
            // Y410 is sampled through the aliased R10G10B10A2 format.
            || format == SinglePlaneFormat::Y410
        {
            return GL_RGB10_A2_EXT;
        } else if format == SinglePlaneFormat::Y210 {
            // Y210 is sampled through the aliased R16G16B16A16 format.
            return GL_RGBA16_EXT;
        }
        return gl_data_format(format, 0);
    }

    // Multi-plane formats without an external sampler have a GL format per plane.
    let num_channels = format.num_channels_in_plane(plane_index).unwrap_or(0);
    debug_assert!(num_channels <= 2);
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if num_channels == 2 {
                GL_RG_EXT
            } else {
                GL_RED_EXT
            }
        }
        Some(ChannelFormat::K10) | Some(ChannelFormat::K16) => {
            if num_channels == 2 {
                GL_RG16_EXT
            } else {
                GL_R16_EXT
            }
        }
        Some(ChannelFormat::K16F) => {
            if num_channels == 2 {
                GL_RG16F_EXT
            } else {
                GL_R16F_EXT
            }
        }
        None => GL_ZERO,
    }
}

/// `TextureStorageFormat`: the GL storage format of `plane_index` of `format`.
/// `use_angle_rgbx_format` selects `GL_RGBX8_ANGLE` for the RGBX formats.
fn texture_storage_format(
    format: SharedImageFormat,
    plane_index: i32,
    use_angle_rgbx_format: bool,
) -> GLenum {
    debug_assert!(format.is_valid_plane_index(plane_index));
    if format.is_single_plane() {
        if format == SinglePlaneFormat::RGBA_8888 {
            return GL_RGBA8_OES;
        } else if format == SinglePlaneFormat::BGRA_8888 {
            return GL_BGRA8_EXT;
        } else if format == SinglePlaneFormat::RGBA_F16 {
            return GL_RGBA16F_EXT;
        } else if format == SinglePlaneFormat::RGBA_4444 {
            return GL_RGBA4;
        } else if format == SinglePlaneFormat::BGR_565 {
            return GL_RGB565;
        } else if format == SinglePlaneFormat::R_8 {
            return GL_R8_EXT;
        } else if format == SinglePlaneFormat::RG_88 {
            return GL_RG8_EXT;
        } else if format == SinglePlaneFormat::R_F16 {
            return GL_R16F_EXT;
        } else if format == SinglePlaneFormat::R_16 {
            return GL_R16_EXT;
        } else if format == SinglePlaneFormat::RG_1616 {
            return GL_RG16_EXT;
        } else if format == SinglePlaneFormat::RGBX_8888 || format == SinglePlaneFormat::BGRX_8888 {
            return if use_angle_rgbx_format {
                GL_RGBX8_ANGLE
            } else {
                GL_RGB8_OES
            };
        } else if format == SinglePlaneFormat::ETC1 {
            return GL_ETC1_RGB8_OES;
        } else if format == SinglePlaneFormat::RGBA_1010102
            || format == SinglePlaneFormat::BGRA_1010102
            // Y410 is sampled through the aliased R10G10B10A2 format.
            || format == SinglePlaneFormat::Y410
        {
            return GL_RGB10_A2_EXT;
        } else if format == SinglePlaneFormat::Y210 {
            // Y210 is sampled through the aliased R16G16B16A16 format.
            return GL_RGBA16_EXT;
        }
        // C++ `NOTREACHED()`: no storage format. GL_ZERO is returned.
        debug_assert!(false, "no GL storage format for a single-plane format");
        return GL_ZERO;
    }

    // Multi-plane formats without an external sampler have a GL format per plane.
    let num_channels = format.num_channels_in_plane(plane_index).unwrap_or(0);
    debug_assert!(num_channels <= 2);
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if num_channels == 2 {
                GL_RG8_EXT
            } else {
                GL_R8_EXT
            }
        }
        Some(ChannelFormat::K10) | Some(ChannelFormat::K16) => {
            if num_channels == 2 {
                GL_RG16_EXT
            } else {
                GL_R16_EXT
            }
        }
        Some(ChannelFormat::K16F) => {
            if num_channels == 2 {
                GL_RG16F_EXT
            } else {
                GL_R16F_EXT
            }
        }
        None => GL_ZERO,
    }
}

/// `IsSizeForBufferHandleValid`. On Linux a multi-planar buffer needs a size
/// that is a multiple of the subsampling, unless odd sizes are allowed.
pub fn is_size_for_buffer_handle_valid(size: Size, format: SharedImageFormat) -> bool {
    is_size_for_buffer_handle_valid_for_os(size, format, false)
}

/// `IsSizeForBufferHandleValid` for the ChromeOS build (`is_chromeos`) or for the
/// other builds. ChromeOS allows any size.
fn is_size_for_buffer_handle_valid_for_os(
    size: Size,
    format: SharedImageFormat,
    is_chromeos: bool,
) -> bool {
    if format.is_single_plane() {
        return true;
    }
    if is_chromeos {
        // Odd sizes are allowed on ChromeOS.
        return true;
    }
    // A format that is not multi-plane has no subsampling to check.
    let Some((width_scale, height_scale)) = format.get_subsampling_scale() else {
        return true;
    };
    let odd_allowed = is_odd_size_multi_planar_buffers_allowed();
    if size.width() % width_scale != 0 && !odd_allowed {
        return false;
    }
    if size.height() % height_scale != 0 && !odd_allowed {
        return false;
    }
    true
}

/// `GetEffectiveCopyFormat`: the single-plane RGBA format that is used for copies
/// of a format that prefers an external sampler, or `format` itself.
pub fn get_effective_copy_format(format: SharedImageFormat) -> SharedImageFormat {
    if !format.prefers_external_sampler() {
        return format;
    }
    match format.channel_format() {
        Some(ChannelFormat::K8) => SinglePlaneFormat::RGBA_8888,
        Some(ChannelFormat::K10) => SinglePlaneFormat::RGBA_1010102,
        Some(ChannelFormat::K16) | Some(ChannelFormat::K16F) => SinglePlaneFormat::RGBA_F16,
        // Unreachable: a format that prefers an external sampler is multi-plane.
        None => format,
    }
}

/// `ToSkYUVAPlaneConfig`: the Skia plane configuration of `format`.
pub fn to_sk_yuva_plane_config(format: SharedImageFormat) -> skia::PlaneConfig {
    if format.is_packed_yuv() {
        if format == SinglePlaneFormat::Y410 {
            // The 32-bit word holds U, Y, V and A in the R, G, B and A channels.
            // The 2-bit alpha is not reliably set, so it is left out.
            return skia::PlaneConfig::UYV;
        }
        assert!(format == SinglePlaneFormat::Y210);
        // Y210 packs two pixels into one RGBA16 texel as Y0-U-Y1-V.
        return skia::PlaneConfig::YUYV;
    }
    match format.plane_config() {
        Some(PlaneConfig::Y_U_V) => skia::PlaneConfig::YUV,
        Some(PlaneConfig::Y_V_U) => skia::PlaneConfig::YVU,
        Some(PlaneConfig::Y_UV) => skia::PlaneConfig::YUV_NV,
        Some(PlaneConfig::Y_UV_A) => skia::PlaneConfig::YUVA_NV,
        Some(PlaneConfig::Y_U_V_A) => skia::PlaneConfig::YUVA,
        // C++ DCHECKs that the format is multi-plane. The Y_U_V value is returned
        // for other formats, since C++ does not define a value.
        None => {
            debug_assert!(false, "ToSkYUVAPlaneConfig of a single-plane format");
            skia::PlaneConfig::YUV
        }
    }
}

/// `ToSkYUVASubsampling`: the Skia subsampling of `format`.
pub fn to_sk_yuva_subsampling(format: SharedImageFormat) -> skia::Subsampling {
    if format.is_packed_yuv() {
        if format == SinglePlaneFormat::Y410 {
            return skia::Subsampling::K444;
        }
        assert!(format == SinglePlaneFormat::Y210);
        return skia::Subsampling::K422;
    }
    match format.subsampling() {
        Some(Subsampling::K420) => skia::Subsampling::K420,
        Some(Subsampling::K422) => skia::Subsampling::K422,
        Some(Subsampling::K444) => skia::Subsampling::K444,
        None => {
            debug_assert!(false, "ToSkYUVASubsampling of a single-plane format");
            skia::Subsampling::K420
        }
    }
}

/// `ToClosestSkColorTypeExternalSampler`: the colour type that is closest to a
/// format that prefers an external sampler.
///
/// # Panics
///
/// Panics if `format` does not prefer an external sampler, as the C++ `CHECK`
/// does.
pub fn to_closest_sk_color_type_external_sampler(format: SharedImageFormat) -> SkColorType {
    assert!(format.prefers_external_sampler());
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if format.has_alpha() {
                SkColorType::Color(ColorType::RGBA_8888)
            } else {
                SkColorType::Color(ColorType::RGB_888x)
            }
        }
        Some(ChannelFormat::K10) => SkColorType::Color(ColorType::RGBA_1010102),
        Some(ChannelFormat::K16) => SkColorType::Color(ColorType::R16G16B16A16_unorm),
        Some(ChannelFormat::K16F) => SkColorType::Color(ColorType::RGBA_F16),
        // Unreachable: a format that prefers an external sampler is multi-plane.
        None => SkColorType::Color(ColorType::Unknown),
    }
}

/// `HasVkFormat`: whether `format` has a Vulkan format.
pub fn has_vk_format(format: SharedImageFormat) -> bool {
    if format.is_single_plane() {
        return to_vk_format_single_planar_internal(format) != VK_FORMAT_UNDEFINED;
    }
    if format.prefers_external_sampler() {
        return to_vk_format_external_sampler(format) != VK_FORMAT_UNDEFINED;
    }
    for plane in 0..format.number_of_planes() {
        if to_vk_format(format, plane) == VK_FORMAT_UNDEFINED {
            return false;
        }
    }
    true
}

/// `ToVkFormatExternalSampler`: the Vulkan format of a format that prefers an
/// external sampler.
///
/// # Panics
///
/// Panics if `format` does not prefer an external sampler, as the C++ `CHECK`
/// does.
pub fn to_vk_format_external_sampler(format: SharedImageFormat) -> VkFormat {
    assert!(format.prefers_external_sampler());

    // The kY_UV_A plane configs are not supported.
    if format.plane_config() == Some(PlaneConfig::Y_UV_A) {
        return VK_FORMAT_UNDEFINED;
    }
    let two_planes = format.plane_config() == Some(PlaneConfig::Y_UV);
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if two_planes {
                VK_FORMAT_G8_B8R8_2PLANE_420_UNORM
            } else {
                VK_FORMAT_G8_B8_R8_3PLANE_420_UNORM
            }
        }
        Some(ChannelFormat::K10) => {
            if two_planes {
                VK_FORMAT_G10X6_B10X6R10X6_2PLANE_420_UNORM_3PACK16
            } else {
                VK_FORMAT_G10X6_B10X6_R10X6_3PLANE_420_UNORM_3PACK16
            }
        }
        Some(ChannelFormat::K16) => {
            if two_planes {
                VK_FORMAT_G16_B16R16_2PLANE_420_UNORM
            } else {
                VK_FORMAT_G16_B16_R16_3PLANE_420_UNORM
            }
        }
        Some(ChannelFormat::K16F) | None => VK_FORMAT_UNDEFINED,
    }
}

/// `ToVkFormatSinglePlanarInternal`: the Vulkan format of a single-plane format,
/// or `VK_FORMAT_UNDEFINED`.
///
/// # Panics
///
/// Panics if `format` is not single-plane, as the C++ `CHECK` does.
fn to_vk_format_single_planar_internal(format: SharedImageFormat) -> VkFormat {
    assert!(format.is_single_plane());
    if format == SinglePlaneFormat::RGBA_8888 {
        VK_FORMAT_R8G8B8A8_UNORM
    } else if format == SinglePlaneFormat::RGBA_4444 {
        VK_FORMAT_R4G4B4A4_UNORM_PACK16
    } else if format == SinglePlaneFormat::BGRA_8888 {
        VK_FORMAT_B8G8R8A8_UNORM
    } else if format == SinglePlaneFormat::R_8 {
        VK_FORMAT_R8_UNORM
    } else if format == SinglePlaneFormat::BGR_565 {
        VK_FORMAT_R5G6B5_UNORM_PACK16
    } else if format == SinglePlaneFormat::RG_88 {
        VK_FORMAT_R8G8_UNORM
    } else if format == SinglePlaneFormat::RGBA_F16 {
        VK_FORMAT_R16G16B16A16_SFLOAT
    } else if format == SinglePlaneFormat::R_16 {
        VK_FORMAT_R16_UNORM
    } else if format == SinglePlaneFormat::RG_1616 {
        VK_FORMAT_R16G16_UNORM
    } else if format == SinglePlaneFormat::RGBX_8888 {
        VK_FORMAT_R8G8B8A8_UNORM
    } else if format == SinglePlaneFormat::BGRX_8888 {
        VK_FORMAT_B8G8R8A8_UNORM
    } else if format == SinglePlaneFormat::RGBA_1010102 {
        VK_FORMAT_A2B10G10R10_UNORM_PACK32
    } else if format == SinglePlaneFormat::BGRA_1010102 {
        VK_FORMAT_A2R10G10B10_UNORM_PACK32
    } else if format == SinglePlaneFormat::ETC1 {
        VK_FORMAT_ETC2_R8G8B8_UNORM_BLOCK
    } else if format == SinglePlaneFormat::R_F16 {
        VK_FORMAT_R16_SFLOAT
    } else {
        VK_FORMAT_UNDEFINED
    }
}

/// `ToVkFormatSinglePlanar`: the Vulkan format of a single-plane format.
///
/// # Panics
///
/// Panics if `format` is not single-plane, as the C++ `CHECK` does.
pub fn to_vk_format_single_planar(format: SharedImageFormat) -> VkFormat {
    assert!(format.is_single_plane());
    let result = to_vk_format_single_planar_internal(format);
    debug_assert_ne!(result, VK_FORMAT_UNDEFINED, "unsupported format");
    result
}

/// `ToVkFormat`: the Vulkan format of `plane_index` of `format`. A multi-plane
/// format without an external sampler has one image per plane.
///
/// # Panics
///
/// Panics if `format` prefers an external sampler, as the C++ `CHECK` does.
pub fn to_vk_format(format: SharedImageFormat, plane_index: i32) -> VkFormat {
    debug_assert!(format.is_valid_plane_index(plane_index));
    if format.is_single_plane() {
        return to_vk_format_single_planar(format);
    }
    assert!(!format.prefers_external_sampler());
    let num_channels = format.num_channels_in_plane(plane_index).unwrap_or(0);
    assert!(num_channels <= 2);
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if num_channels == 2 {
                VK_FORMAT_R8G8_UNORM
            } else {
                VK_FORMAT_R8_UNORM
            }
        }
        Some(ChannelFormat::K10) | Some(ChannelFormat::K16) => {
            if num_channels == 2 {
                VK_FORMAT_R16G16_UNORM
            } else {
                VK_FORMAT_R16_UNORM
            }
        }
        Some(ChannelFormat::K16F) => {
            if num_channels == 2 {
                VK_FORMAT_R16G16_SFLOAT
            } else {
                VK_FORMAT_R16_SFLOAT
            }
        }
        None => VK_FORMAT_UNDEFINED,
    }
}

/// `SupportedVkImageUsage`: the Vulkan usage flags that `format` supports.
/// `is_yuv_plane` says whether the image is a plane of a multi-planar image.
pub fn supported_vk_image_usage(
    format: SharedImageFormat,
    is_yuv_plane: bool,
) -> VkImageUsageFlags {
    // Sampling is always supported.
    let usage = VK_IMAGE_USAGE_SAMPLED_BIT;
    if format.prefers_external_sampler() {
        return usage;
    }
    if format == SinglePlaneFormat::ETC1 {
        return usage | VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
    }
    if !is_yuv_plane {
        return usage
            | VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT
            | VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT
            | VK_IMAGE_USAGE_TRANSFER_SRC_BIT
            | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
    }
    usage
}

/// `IsFormatSupportedForDawnGL`: whether the GL texture storage of `format` is
/// the one that Dawn expects. Multi-planar formats are not supported.
pub fn is_format_supported_for_dawn_gl(format: SharedImageFormat) -> bool {
    // kRGBX_8888 and kBGRX_8888 are stored as 3 channels, where Dawn has 4.
    // kETC1 does not match Dawn's ETC2. The other formats have no Dawn format.
    format == SinglePlaneFormat::RGBA_8888
        || format == SinglePlaneFormat::BGRA_8888
        || format == SinglePlaneFormat::RGBA_F16
        || format == SinglePlaneFormat::R_8
        || format == SinglePlaneFormat::RG_88
        || format == SinglePlaneFormat::R_16
        || format == SinglePlaneFormat::RG_1616
        || format == SinglePlaneFormat::R_F16
        || format == SinglePlaneFormat::RGBA_1010102
}

/// `ToDawnFormat`: the Dawn format of `format`, for a multi-planar format the
/// format of all the planes. `Undefined` for a format without one.
pub fn to_dawn_format(format: SharedImageFormat) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as F;
    if format == SinglePlaneFormat::RGBA_8888 || format == SinglePlaneFormat::RGBX_8888 {
        F::RGBA8Unorm
    } else if format == SinglePlaneFormat::BGRA_8888 || format == SinglePlaneFormat::BGRX_8888 {
        F::BGRA8Unorm
    } else if format == SinglePlaneFormat::R_8 {
        F::R8Unorm
    } else if format == SinglePlaneFormat::RG_88 {
        F::RG8Unorm
    } else if format == SinglePlaneFormat::R_16 {
        F::R16Unorm
    } else if format == SinglePlaneFormat::R_F16 {
        F::R16Float
    } else if format == SinglePlaneFormat::RG_1616 {
        F::RG16Unorm
    } else if format == SinglePlaneFormat::RGBA_F16 {
        F::RGBA16Float
    } else if format == SinglePlaneFormat::RGBA_1010102 {
        F::RGB10A2Unorm
    } else if format == SinglePlaneFormat::ETC1 {
        F::ETC2RGB8Unorm
    } else if format == MultiPlaneFormat::NV12 {
        F::R8BG8Biplanar420Unorm
    } else if format == MultiPlaneFormat::NV16 {
        F::R8BG8Biplanar422Unorm
    } else if format == MultiPlaneFormat::NV24 {
        F::R8BG8Biplanar444Unorm
    } else if format == MultiPlaneFormat::NV12A {
        F::R8BG8A8Triplanar420Unorm
    } else if format == MultiPlaneFormat::P010 {
        F::R10X6BG10X6Biplanar420Unorm
    } else if format == MultiPlaneFormat::P210 {
        F::R10X6BG10X6Biplanar422Unorm
    } else if format == MultiPlaneFormat::P410 {
        F::R10X6BG10X6Biplanar444Unorm
    } else {
        // C++ `NOTREACHED()`: no format. Undefined is returned.
        debug_assert!(false, "unsupported format for Dawn");
        F::Undefined
    }
}

/// `ToDawnTextureViewFormat`: the Dawn format of the view of `plane_index`. A
/// single-plane format is its Dawn format.
pub fn to_dawn_texture_view_format(
    format: SharedImageFormat,
    plane_index: i32,
) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as F;
    // The multi-planar formats have one image per plane.
    if !format.is_multi_plane() {
        return to_dawn_format(format);
    }
    let num_channels = format.num_channels_in_plane(plane_index).unwrap_or(0);
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if num_channels == 1 {
                F::R8Unorm
            } else {
                F::RG8Unorm
            }
        }
        Some(ChannelFormat::K10) | Some(ChannelFormat::K16) => {
            if num_channels == 1 {
                F::R16Unorm
            } else {
                F::RG16Unorm
            }
        }
        Some(ChannelFormat::K16F) => {
            // k16F channel formats do not support UV planes.
            assert_eq!(num_channels, 1);
            F::R16Float
        }
        None => F::Undefined,
    }
}

/// `SupportedDawnTextureUsage`: the Dawn texture usage that `format` supports.
pub fn supported_dawn_texture_usage(
    format: SharedImageFormat,
    is_yuv_plane: bool,
    is_dcomp_surface: bool,
    supports_multiplanar_rendering: bool,
    supports_multiplanar_copy: bool,
) -> wgpu::TextureUsage {
    use wgpu::TextureUsage as U;
    // Texture binding is always supported.
    let mut usage = U::TEXTURE_BINDING;
    if format.prefers_external_sampler() {
        return usage;
    }
    if format == SinglePlaneFormat::ETC1 {
        return usage | U::COPY_SRC | U::COPY_DST;
    }
    if is_dcomp_surface {
        // Textures from DComp surfaces cannot be texture bindings. The backing
        // makes a textureable intermediate texture instead.
        return usage | U::RENDER_ATTACHMENT | U::COPY_SRC | U::COPY_DST;
    }
    if !is_yuv_plane {
        return usage | U::RENDER_ATTACHMENT | U::COPY_SRC | U::COPY_DST;
    }
    // These check the MultiPlanarRenderTargets and MultiPlanarFormatExtendedUsages
    // features of the Dawn device.
    if supports_multiplanar_rendering {
        usage |= U::RENDER_ATTACHMENT;
    }
    if supports_multiplanar_copy {
        usage |= U::COPY_SRC | U::COPY_DST;
    }
    usage
}

/// `ToDawnTextureAspect(bool, int)`: the aspect of `plane_index`.
pub fn to_dawn_texture_aspect(is_yuv_plane: bool, plane_index: i32) -> wgpu::TextureAspect {
    if !is_yuv_plane {
        return wgpu::TextureAspect::All;
    }
    match plane_index {
        0 => wgpu::TextureAspect::Plane0Only,
        1 => wgpu::TextureAspect::Plane1Only,
        _ => {
            debug_assert_eq!(plane_index, 2);
            wgpu::TextureAspect::Plane2Only
        }
    }
}

/// `ToDawnTextureAspect(wgpu::TextureFormat, int)`: the aspect of `plane_index`
/// of a texture with the Dawn format `wgpu_format`.
pub fn to_dawn_texture_aspect_for_format(
    wgpu_format: wgpu::TextureFormat,
    plane_index: i32,
) -> wgpu::TextureAspect {
    use wgpu::TextureFormat as F;
    let is_yuv_plane = matches!(
        wgpu_format,
        F::R8BG8Biplanar420Unorm
            | F::R8BG8Biplanar422Unorm
            | F::R8BG8Biplanar444Unorm
            | F::R10X6BG10X6Biplanar420Unorm
            | F::R10X6BG10X6Biplanar422Unorm
            | F::R10X6BG10X6Biplanar444Unorm
            | F::R8BG8A8Triplanar420Unorm
    );
    to_dawn_texture_aspect(is_yuv_plane, plane_index)
}

/// `GraphiteVulkanTextureInfo`: the Vulkan texture info of a Graphite texture
/// for `format` and `plane_index`.
fn graphite_vulkan_texture_info(
    format: SharedImageFormat,
    plane_index: i32,
) -> skia::VulkanTextureInfo {
    let usage_flags = supported_vk_image_usage(format, false);
    let vk_format = if format.prefers_external_sampler() {
        to_vk_format_external_sampler(format)
    } else {
        to_vk_format(format, plane_index)
    };
    skia::VulkanTextureInfo {
        sample_count: VK_SAMPLE_COUNT_1_BIT,
        mipmapped: skia::Mipmapped::No,
        flags: 0,
        format: vk_format,
        image_tiling: VK_IMAGE_TILING_OPTIMAL,
        image_usage_flags: usage_flags,
        sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
        aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
        ycbcr_conversion_info: skia::VulkanYcbcrConversionInfo::default(),
    }
}

/// `GraphiteBackendTextureInfo`: the texture info of a Graphite texture for
/// `format` and `plane_index`, for the backend `gr_context_type`.
pub fn graphite_backend_texture_info(
    gr_context_type: GrContextType,
    format: SharedImageFormat,
    plane_index: i32,
    scanout_dcomp_surface: bool,
) -> skia::TextureInfo {
    match gr_context_type {
        GrContextType::GraphiteDawn => skia::TextureInfo::Dawn(dawn_backend_texture_info(
            format,
            /*readonly=*/ false,
            /*is_yuv_plane=*/ false,
            plane_index,
            /*array_slice=*/ 0,
            scanout_dcomp_surface,
            /*supports_multiplanar_rendering=*/ false,
            /*support_multiplanar_copy=*/ false,
        )),
        GrContextType::GraphiteVulkan => {
            skia::TextureInfo::Vulkan(graphite_vulkan_texture_info(format, plane_index))
        }
        // C++ `NOTREACHED()`: no texture info, which is the default of Skia's type.
        _ => {
            debug_assert!(false, "no Graphite texture info for this context type");
            skia::TextureInfo::Invalid
        }
    }
}

/// `GraphiteDawnPromiseTextureInfo`: the Dawn texture info of a promise image.
fn graphite_dawn_promise_texture_info(
    format: SharedImageFormat,
    ycbcr_info: Option<VulkanYCbCrInfo>,
    plane_index: i32,
) -> skia::DawnTextureInfo {
    use wgpu::TextureFormat as F;
    let mut dawn_texture_info = skia::DawnTextureInfo {
        sample_count: VK_SAMPLE_COUNT_1_BIT,
        ..Default::default()
    };
    if ycbcr_info.is_some() || format.prefers_external_sampler() {
        dawn_texture_info.format = F::OpaqueYCbCrAndroid;
        dawn_texture_info.view_format = F::OpaqueYCbCrAndroid;
    } else {
        let wgpu_view_format = to_dawn_texture_view_format(format, plane_index);
        if wgpu_view_format == F::Undefined {
            return dawn_texture_info;
        }
        // The real format of a multi-planar image is known only when the promise
        // image is fulfilled, so it is Undefined for now.
        dawn_texture_info.format = if format.is_multi_plane() {
            F::Undefined
        } else {
            wgpu_view_format
        };
        dawn_texture_info.view_format = wgpu_view_format;
    }
    // The aspect is always All, as multi-planar copies are not needed by the
    // display compositor.
    dawn_texture_info.aspect = wgpu::TextureAspect::All;
    // A promise texture needs only texture binding, for sampling.
    dawn_texture_info.usage = wgpu::TextureUsage::TEXTURE_BINDING;
    dawn_texture_info.mipmapped = skia::Mipmapped::No;
    if let Some(ycbcr_info) = ycbcr_info {
        dawn_texture_info.ycbcr_vk_descriptor = Some(to_dawn_ycbcr_vk_descriptor(&ycbcr_info));
    }
    dawn_texture_info
}

/// `GraphiteVulkanPromiseTextureInfo`: the Vulkan texture info of a promise image.
fn graphite_vulkan_promise_texture_info(
    format: SharedImageFormat,
    color_space: &ColorSpace,
    ycbcr_info: Option<VulkanYCbCrInfo>,
    plane_index: i32,
    ycbcr_factory: &dyn VulkanYcbcrConversionFactory,
) -> skia::VulkanTextureInfo {
    let vk_format = match &ycbcr_info {
        Some(info) if info.external_format != 0 => VK_FORMAT_UNDEFINED,
        _ if format.prefers_external_sampler() => to_vk_format_external_sampler(format),
        _ => to_vk_format(format, plane_index),
    };

    let mut ycbcr = skia::VulkanYcbcrConversionInfo::default();
    if let Some(info) = &ycbcr_info {
        // The format features must be set, since there is no physical device to
        // look them up with.
        assert_ne!(info.format_features, 0);
        ycbcr = ycbcr_factory.create_vulkan_ycbcr_conversion_info(
            /*physical_device=*/ 0,
            VK_IMAGE_TILING_OPTIMAL,
            vk_format,
            format,
            color_space,
            info,
        );
    }

    // A promise texture needs only sampling.
    skia::VulkanTextureInfo {
        sample_count: VK_SAMPLE_COUNT_1_BIT,
        mipmapped: skia::Mipmapped::No,
        flags: 0,
        format: vk_format,
        image_tiling: VK_IMAGE_TILING_OPTIMAL,
        image_usage_flags: VK_IMAGE_USAGE_SAMPLED_BIT,
        sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
        aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
        ycbcr_conversion_info: ycbcr,
    }
}

/// `GraphitePromiseTextureInfo`: the texture info of a promise image, for the
/// backend `gr_context_type`.
pub fn graphite_promise_texture_info(
    gr_context_type: GrContextType,
    format: SharedImageFormat,
    color_space: &ColorSpace,
    ycbcr_info: Option<VulkanYCbCrInfo>,
    plane_index: i32,
    ycbcr_factory: &dyn VulkanYcbcrConversionFactory,
) -> skia::TextureInfo {
    match gr_context_type {
        GrContextType::GraphiteDawn => skia::TextureInfo::Dawn(graphite_dawn_promise_texture_info(
            format,
            ycbcr_info,
            plane_index,
        )),
        GrContextType::GraphiteVulkan => {
            skia::TextureInfo::Vulkan(graphite_vulkan_promise_texture_info(
                format,
                color_space,
                ycbcr_info,
                plane_index,
                ycbcr_factory,
            ))
        }
        // C++ `NOTREACHED()`.
        _ => {
            debug_assert!(
                false,
                "no Graphite promise texture info for this context type"
            );
            skia::TextureInfo::Invalid
        }
    }
}

/// `ToDawnYCbCrVkDescriptor`: the Dawn YCbCr descriptor of `ycbcr_info`.
pub fn to_dawn_ycbcr_vk_descriptor(ycbcr_info: &VulkanYCbCrInfo) -> wgpu::YCbCrVkDescriptor {
    wgpu::YCbCrVkDescriptor {
        vk_format: ycbcr_info.image_format,
        vk_ycbcr_model: ycbcr_info.suggested_ycbcr_model,
        vk_ycbcr_range: ycbcr_info.suggested_ycbcr_range,
        vk_x_chroma_offset: ycbcr_info.suggested_xchroma_offset,
        vk_y_chroma_offset: ycbcr_info.suggested_ychroma_offset,
        vk_chroma_filter: if ycbcr_info.format_features
            & VK_FORMAT_FEATURE_SAMPLED_IMAGE_YCBCR_CONVERSION_LINEAR_FILTER_BIT
            != 0
        {
            wgpu::FilterMode::Linear
        } else {
            wgpu::FilterMode::Nearest
        },
        external_format: ycbcr_info.external_format,
        // Chromium does not use this feature.
        force_explicit_reconstruction: false,
    }
}

/// `DawnBackendTextureInfo`: the Dawn texture info of a Graphite texture.
#[allow(clippy::too_many_arguments)]
pub fn dawn_backend_texture_info(
    format: SharedImageFormat,
    readonly: bool,
    is_yuv_plane: bool,
    plane_index: i32,
    array_slice: i32,
    scanout_dcomp_surface: bool,
    supports_multiplanar_rendering: bool,
    support_multiplanar_copy: bool,
) -> skia::DawnTextureInfo {
    use wgpu::TextureFormat as F;
    let mut dawn_texture_info = skia::DawnTextureInfo {
        sample_count: VK_SAMPLE_COUNT_1_BIT,
        ..Default::default()
    };
    if format.prefers_external_sampler() {
        dawn_texture_info.format = F::OpaqueYCbCrAndroid;
        dawn_texture_info.view_format = F::OpaqueYCbCrAndroid;
        dawn_texture_info.aspect = wgpu::TextureAspect::All;
    } else {
        let wgpu_view_format = to_dawn_texture_view_format(format, plane_index);
        if wgpu_view_format == F::Undefined {
            return dawn_texture_info;
        }
        dawn_texture_info.format = if is_yuv_plane {
            to_dawn_format(format)
        } else {
            wgpu_view_format
        };
        dawn_texture_info.view_format = wgpu_view_format;
        dawn_texture_info.aspect = to_dawn_texture_aspect(is_yuv_plane, plane_index);
    }
    dawn_texture_info.usage = supported_dawn_texture_usage(
        format,
        is_yuv_plane,
        scanout_dcomp_surface,
        supports_multiplanar_rendering,
        support_multiplanar_copy,
    );
    if readonly {
        let read_only_texture_usage =
            wgpu::TextureUsage::COPY_SRC | wgpu::TextureUsage::TEXTURE_BINDING;
        dawn_texture_info.usage &= read_only_texture_usage;
    }
    dawn_texture_info.mipmapped = skia::Mipmapped::No;
    dawn_texture_info.slice = array_slice;
    dawn_texture_info
}

/// `FallbackGraphiteBackendTextureInfo`: the texture info of a fallback image,
/// which must be renderable to be drawn to.
pub fn fallback_graphite_backend_texture_info(
    texture_info: &skia::TextureInfo,
) -> skia::TextureInfo {
    match texture_info {
        skia::TextureInfo::Dawn(dawn_info) => {
            let mut dawn_info = dawn_info.clone();
            // The fallback image is renderable.
            dawn_info.usage |= wgpu::TextureUsage::RENDER_ATTACHMENT;
            if dawn_info.format == wgpu::TextureFormat::Undefined {
                // For multi-planar promise images the view format is used.
                dawn_info.format = dawn_info.view_format;
                dawn_info.aspect = wgpu::TextureAspect::All;
            }
            skia::TextureInfo::Dawn(dawn_info)
        }
        skia::TextureInfo::Vulkan(vk_info) => {
            let mut vk_info = *vk_info;
            // The fallback image is renderable.
            vk_info.image_usage_flags |=
                VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_INPUT_ATTACHMENT_BIT;
            vk_info.aspect_mask = VK_IMAGE_ASPECT_COLOR_BIT;
            skia::TextureInfo::Vulkan(vk_info)
        }
        skia::TextureInfo::Invalid => texture_info.clone(),
    }
}

/// The types of the `skgpu::graphite` and `skia` headers that this file uses.
/// Their fields are the ones that the file sets or reads. The default values are
/// those of the C++ structs (typed from the Skia source, which is not in the
/// source tree).
pub mod skia {
    use super::{wgpu, VkFormat, VkImageUsageFlags};

    /// `SkYUVAInfo::PlaneConfig`, for the configurations that this file uses.
    #[allow(non_camel_case_types)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum PlaneConfig {
        UYV,
        YUYV,
        YUV,
        YVU,
        YUV_NV,
        YUVA_NV,
        YUVA,
    }

    /// `SkYUVAInfo::Subsampling`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Subsampling {
        K420,
        K422,
        K444,
    }

    /// `skgpu::Mipmapped`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Mipmapped {
        #[default]
        No,
    }

    /// `skgpu::VulkanYcbcrConversionInfo`, the fields that the file creates.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct VulkanYcbcrConversionInfo {
        pub format: VkFormat,
        pub external_format: u64,
        pub ycbcr_model: u32,
        pub ycbcr_range: u32,
        pub x_chroma_offset: u32,
        pub y_chroma_offset: u32,
        pub chroma_filter: u32,
        pub force_explicit_reconstruction: bool,
        pub format_features: u32,
    }

    /// `skgpu::graphite::VulkanTextureInfo`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct VulkanTextureInfo {
        pub sample_count: u32,
        pub mipmapped: Mipmapped,
        pub flags: u32,
        pub format: VkFormat,
        pub image_tiling: u32,
        pub image_usage_flags: VkImageUsageFlags,
        pub sharing_mode: u32,
        pub aspect_mask: u32,
        pub ycbcr_conversion_info: VulkanYcbcrConversionInfo,
    }

    /// `skgpu::graphite::DawnTextureInfo`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct DawnTextureInfo {
        pub sample_count: u32,
        pub mipmapped: Mipmapped,
        pub format: wgpu::TextureFormat,
        pub view_format: wgpu::TextureFormat,
        pub usage: wgpu::TextureUsage,
        pub aspect: wgpu::TextureAspect,
        pub slice: i32,
        pub ycbcr_vk_descriptor: Option<wgpu::YCbCrVkDescriptor>,
    }

    impl Default for DawnTextureInfo {
        fn default() -> Self {
            Self {
                sample_count: 1,
                mipmapped: Mipmapped::No,
                format: wgpu::TextureFormat::Undefined,
                view_format: wgpu::TextureFormat::Undefined,
                usage: wgpu::TextureUsage::NONE,
                aspect: wgpu::TextureAspect::All,
                slice: 0,
                ycbcr_vk_descriptor: None,
            }
        }
    }

    /// `skgpu::graphite::TextureInfo`: the backend texture info, or the default
    /// (`Invalid`) value.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum TextureInfo {
        Invalid,
        Dawn(DawnTextureInfo),
        Vulkan(VulkanTextureInfo),
    }
}

/// The Dawn (`wgpu`) types that this file uses. The values of the enums are not
/// in this crate; only the names are. The bits of [`TextureUsage`] are typed
/// from the WebGPU specification and were not compared with the Dawn headers,
/// which are not in the source tree.
pub mod wgpu {
    use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

    /// `wgpu::TextureFormat`, for the formats that this file uses.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum TextureFormat {
        #[default]
        Undefined,
        RGBA8Unorm,
        BGRA8Unorm,
        R8Unorm,
        RG8Unorm,
        R16Unorm,
        R16Float,
        RG16Unorm,
        RGBA16Float,
        RGB10A2Unorm,
        ETC2RGB8Unorm,
        R8BG8Biplanar420Unorm,
        R8BG8Biplanar422Unorm,
        R8BG8Biplanar444Unorm,
        R8BG8A8Triplanar420Unorm,
        R10X6BG10X6Biplanar420Unorm,
        R10X6BG10X6Biplanar422Unorm,
        R10X6BG10X6Biplanar444Unorm,
        OpaqueYCbCrAndroid,
    }

    /// `wgpu::TextureUsage`: a set of flags.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TextureUsage(u32);

    impl TextureUsage {
        pub const NONE: Self = Self(0);
        pub const COPY_SRC: Self = Self(0x1);
        pub const COPY_DST: Self = Self(0x2);
        pub const TEXTURE_BINDING: Self = Self(0x4);
        pub const RENDER_ATTACHMENT: Self = Self(0x10);

        /// The bits of the set.
        pub const fn bits(self) -> u32 {
            self.0
        }
    }

    impl BitOr for TextureUsage {
        type Output = Self;
        fn bitor(self, other: Self) -> Self {
            Self(self.0 | other.0)
        }
    }

    impl BitOrAssign for TextureUsage {
        fn bitor_assign(&mut self, other: Self) {
            self.0 |= other.0;
        }
    }

    impl BitAnd for TextureUsage {
        type Output = Self;
        fn bitand(self, other: Self) -> Self {
            Self(self.0 & other.0)
        }
    }

    impl BitAndAssign for TextureUsage {
        fn bitand_assign(&mut self, other: Self) {
            self.0 &= other.0;
        }
    }

    /// `wgpu::TextureAspect`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum TextureAspect {
        #[default]
        All,
        Plane0Only,
        Plane1Only,
        Plane2Only,
    }

    /// `wgpu::FilterMode`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum FilterMode {
        #[default]
        Nearest,
        Linear,
    }

    /// `wgpu::YCbCrVkDescriptor`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct YCbCrVkDescriptor {
        pub vk_format: u32,
        pub vk_ycbcr_model: u32,
        pub vk_ycbcr_range: u32,
        pub vk_x_chroma_offset: u32,
        pub vk_y_chroma_offset: u32,
        pub vk_chroma_filter: FilterMode,
        pub external_format: u64,
        pub force_explicit_reconstruction: bool,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `FeatureInfo` with every flag set to the given value.
    struct TestFeatures {
        ext_texture_rg: bool,
        ext_texture_norm16: bool,
        gles3: bool,
        half_float_linear: bool,
        oes_float: bool,
    }

    impl FeatureInfo for TestFeatures {
        fn angle_rgbx_internal_format(&self) -> bool {
            false
        }
        fn oes_texture_float_available(&self) -> bool {
            self.oes_float
        }
        fn ext_texture_rg(&self) -> bool {
            self.ext_texture_rg
        }
        fn ext_texture_norm16(&self) -> bool {
            self.ext_texture_norm16
        }
        fn enable_texture_half_float_linear(&self) -> bool {
            self.half_float_linear
        }
        fn is_at_least_gles3(&self) -> bool {
            self.gles3
        }
        fn valid_pixel_types(&self) -> Vec<GLenum> {
            vec![GL_UNSIGNED_BYTE]
        }
        fn valid_texture_internal_formats(&self) -> Vec<GLenum> {
            vec![GL_RGBA]
        }
        fn valid_texture_internal_formats_storage(&self) -> Vec<GLenum> {
            vec![GL_RGBA8_OES]
        }
        fn valid_texture_formats(&self) -> Vec<GLenum> {
            vec![GL_RGBA]
        }
        fn valid_compressed_texture_formats(&self) -> Vec<GLenum> {
            vec![GL_ETC1_RGB8_OES]
        }
    }

    struct TestYcbcrFactory;

    impl VulkanYcbcrConversionFactory for TestYcbcrFactory {
        fn create_vulkan_ycbcr_conversion_info(
            &self,
            _physical_device: u64,
            _tiling: u32,
            vk_format: VkFormat,
            _format: SharedImageFormat,
            _color_space: &ColorSpace,
            ycbcr_info: &VulkanYCbCrInfo,
        ) -> skia::VulkanYcbcrConversionInfo {
            skia::VulkanYcbcrConversionInfo {
                format: vk_format,
                external_format: ycbcr_info.external_format,
                ..Default::default()
            }
        }
    }

    fn all_features() -> TestFeatures {
        TestFeatures {
            ext_texture_rg: true,
            ext_texture_norm16: true,
            gles3: true,
            half_float_linear: true,
            oes_float: true,
        }
    }

    fn caps(features: TestFeatures) -> GlFormatCaps {
        GlFormatCaps::from_feature_info(&features)
    }

    #[test]
    fn default_caps_have_no_extensions() {
        let caps = GlFormatCaps::default();
        assert!(!caps.ext_texture_rg());
        assert!(!caps.is_atleast_gles3());
        assert!(caps.valid_pixel_types().is_empty());
    }

    #[test]
    fn rgba8_single_plane_desc() {
        let desc = caps(all_features()).to_gl_format_desc(SinglePlaneFormat::RGBA_8888, 0);
        assert_eq!(
            desc,
            GlFormatDesc {
                data_type: GL_UNSIGNED_BYTE,
                data_format: GL_RGBA,
                image_internal_format: GL_RGBA,
                storage_internal_format: GL_RGBA8_OES,
                target: GL_TEXTURE_2D,
            }
        );
    }

    #[test]
    fn nv12_planes_use_red_and_rg() {
        let c = caps(all_features());
        let y = c.to_gl_format_desc(MultiPlaneFormat::NV12, 0);
        assert_eq!(y.data_format, GL_RED_EXT);
        assert_eq!(y.storage_internal_format, GL_R8_EXT);
        let uv = c.to_gl_format_desc(MultiPlaneFormat::NV12, 1);
        assert_eq!(uv.data_format, GL_RG_EXT);
        assert_eq!(uv.storage_internal_format, GL_RG8_EXT);
    }

    #[test]
    fn multi_plane_falls_back_to_zero_without_texture_rg() {
        let c = caps(TestFeatures {
            ext_texture_rg: false,
            ..all_features()
        });
        let uv = c.to_gl_format_desc(MultiPlaneFormat::NV12, 1);
        assert_eq!(uv.data_format, GL_ZERO);
        assert_eq!(uv.storage_internal_format, GL_ZERO);
        // The single-plane formats do not fall back.
        let rgba = c.to_gl_format_desc(SinglePlaneFormat::RGBA_8888, 0);
        assert_eq!(rgba.data_format, GL_RGBA);
    }

    #[test]
    fn half_float_override_uses_sized_internal_format() {
        let c = caps(TestFeatures {
            oes_float: false,
            ..all_features()
        });
        let desc = c.to_gl_format_desc_override_half_float_type(SinglePlaneFormat::RGBA_F16, 0);
        assert_eq!(desc.data_type, GL_HALF_FLOAT);
        assert_eq!(desc.image_internal_format, GL_RGBA16F);
        let red = c.to_gl_format_desc_override_half_float_type(SinglePlaneFormat::R_F16, 0);
        assert_eq!(red.data_type, GL_HALF_FLOAT);
        assert_eq!(red.image_internal_format, GL_R16F);
    }

    #[test]
    fn external_sampler_desc_for_nv12() {
        let mut format = MultiPlaneFormat::NV12;
        assert!(format.set_prefers_external_sampler());
        let desc = caps(all_features()).to_gl_format_desc_external_sampler(format);
        assert_eq!(desc.data_type, GL_NONE);
        assert_eq!(desc.data_format, GL_RGB);
        assert_eq!(desc.storage_internal_format, GL_RGB8_OES);
        assert_eq!(desc.target, GL_TEXTURE_EXTERNAL_OES);
    }

    #[test]
    #[should_panic]
    fn external_sampler_desc_rejects_plain_format() {
        let _ = caps(all_features()).to_gl_format_desc_external_sampler(MultiPlaneFormat::NV12);
    }

    #[test]
    fn effective_copy_format_of_external_sampler() {
        let mut format = MultiPlaneFormat::NV12;
        assert!(format.set_prefers_external_sampler());
        assert_eq!(
            get_effective_copy_format(format),
            SinglePlaneFormat::RGBA_8888
        );
        assert_eq!(
            get_effective_copy_format(SinglePlaneFormat::R_8),
            SinglePlaneFormat::R_8
        );
    }

    #[test]
    fn vulkan_formats_of_planes() {
        assert_eq!(to_vk_format(MultiPlaneFormat::NV12, 0), VK_FORMAT_R8_UNORM);
        assert_eq!(
            to_vk_format(MultiPlaneFormat::NV12, 1),
            VK_FORMAT_R8G8_UNORM
        );
        assert!(has_vk_format(MultiPlaneFormat::NV12));
        assert!(has_vk_format(SinglePlaneFormat::RGBA_F16));
        assert!(!has_vk_format(SinglePlaneFormat::Y410));
    }

    #[test]
    fn vulkan_usage_of_etc1_and_rgba() {
        let etc1 = supported_vk_image_usage(SinglePlaneFormat::ETC1, false);
        assert_eq!(
            etc1,
            VK_IMAGE_USAGE_SAMPLED_BIT
                | VK_IMAGE_USAGE_TRANSFER_SRC_BIT
                | VK_IMAGE_USAGE_TRANSFER_DST_BIT
        );
        let rgba = supported_vk_image_usage(SinglePlaneFormat::RGBA_8888, false);
        assert_ne!(rgba & VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, 0);
        let yuv = supported_vk_image_usage(MultiPlaneFormat::NV12, true);
        assert_eq!(yuv, VK_IMAGE_USAGE_SAMPLED_BIT);
    }

    #[test]
    fn buffer_size_must_match_subsampling_on_linux() {
        // NV12 is 4:2:0, so the width and height must be even.
        assert!(is_size_for_buffer_handle_valid(
            Size::new(4, 4),
            MultiPlaneFormat::NV12
        ));
        assert!(!is_size_for_buffer_handle_valid(
            Size::new(3, 4),
            MultiPlaneFormat::NV12
        ));
        assert!(is_size_for_buffer_handle_valid_for_os(
            Size::new(3, 4),
            MultiPlaneFormat::NV12,
            true
        ));
        assert!(is_size_for_buffer_handle_valid(
            Size::new(3, 3),
            SinglePlaneFormat::RGBA_8888
        ));
    }

    #[test]
    fn dawn_texture_aspects() {
        assert_eq!(to_dawn_texture_aspect(false, 0), wgpu::TextureAspect::All);
        assert_eq!(
            to_dawn_texture_aspect(true, 1),
            wgpu::TextureAspect::Plane1Only
        );
        assert_eq!(
            to_dawn_texture_aspect_for_format(wgpu::TextureFormat::R8BG8Biplanar420Unorm, 2),
            wgpu::TextureAspect::Plane2Only
        );
        assert_eq!(
            to_dawn_texture_aspect_for_format(wgpu::TextureFormat::RGBA8Unorm, 0),
            wgpu::TextureAspect::All
        );
    }

    #[test]
    fn dawn_format_of_nv12_and_rgba() {
        assert_eq!(
            to_dawn_format(MultiPlaneFormat::NV12),
            wgpu::TextureFormat::R8BG8Biplanar420Unorm
        );
        assert_eq!(
            to_dawn_format(SinglePlaneFormat::RGBX_8888),
            wgpu::TextureFormat::RGBA8Unorm
        );
        assert_eq!(
            to_dawn_texture_view_format(MultiPlaneFormat::NV12, 1),
            wgpu::TextureFormat::RG8Unorm
        );
    }

    #[test]
    fn readonly_dawn_usage_keeps_only_copy_src_and_binding() {
        let info = dawn_backend_texture_info(
            SinglePlaneFormat::RGBA_8888,
            true,
            false,
            0,
            3,
            false,
            false,
            false,
        );
        assert_eq!(
            info.usage,
            wgpu::TextureUsage::COPY_SRC | wgpu::TextureUsage::TEXTURE_BINDING
        );
        assert_eq!(info.slice, 3);
    }

    #[test]
    fn fallback_renders_vulkan_info() {
        let info = skia::TextureInfo::Vulkan(graphite_vulkan_texture_info(
            SinglePlaneFormat::RGBA_8888,
            0,
        ));
        let fallback = fallback_graphite_backend_texture_info(&info);
        match fallback {
            skia::TextureInfo::Vulkan(vk) => {
                assert_ne!(
                    vk.image_usage_flags & VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
                    0
                );
                assert_eq!(vk.aspect_mask, VK_IMAGE_ASPECT_COLOR_BIT);
            }
            _ => panic!("expected a Vulkan texture info"),
        }
    }

    #[test]
    fn promise_texture_with_ycbcr_sets_conversion() {
        let info = VulkanYCbCrInfo {
            image_format: 0,
            external_format: 0x1234,
            suggested_ycbcr_model: 0,
            suggested_ycbcr_range: 0,
            suggested_xchroma_offset: 0,
            suggested_ychroma_offset: 0,
            format_features: 1,
        };
        let mut format = MultiPlaneFormat::NV12;
        assert!(format.set_prefers_external_sampler());
        let texture = graphite_promise_texture_info(
            GrContextType::GraphiteVulkan,
            format,
            &ColorSpace::default(),
            Some(info),
            0,
            &TestYcbcrFactory,
        );
        match texture {
            skia::TextureInfo::Vulkan(vk) => {
                assert_eq!(vk.format, VK_FORMAT_UNDEFINED);
                assert_eq!(vk.ycbcr_conversion_info.external_format, 0x1234);
                assert_eq!(vk.image_usage_flags, VK_IMAGE_USAGE_SAMPLED_BIT);
            }
            _ => panic!("expected a Vulkan texture info"),
        }
    }
}
