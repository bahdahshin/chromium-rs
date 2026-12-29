// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/resources/shared_image_format_utils.h` and
//! `.cc`.
//!
//! The C++ `CHECK`s on the arguments are answered with `Option` or `bool`, and
//! say so. See the crate documentation.

use chromium_mojom::services::viz::public::mojom::compositing::internal::singleplanar_format::SingleplanarFormat;
use third_party_api::skia::ColorType;
use ui_gfx_s1::geometry::size::Size;

use crate::shared_image_format::{
    ChannelFormat, MultiPlaneFormat, PlaneConfig, SharedImageFormat, SinglePlaneFormat, Subsampling,
};

/// `SkColorType`, as the functions here return it. Skia's `kR16_float` is not in
/// `third_party_api`'s `ColorType`, so it is a separate variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkColorType {
    /// A colour type that `third_party_api` lists.
    Color(ColorType),
    /// `kR16_float_SkColorType`.
    R16Float,
}

/// The format of `UMA` values in `GPU.SharedImage.SharedImageFormat`. These
/// values are persisted to logs. Entries should not be renumbered and numeric
/// values should never be reused.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SharedImageFormatUma {
    RGBA_8888 = 0,
    RGBA_4444 = 1,
    BGRA_8888 = 2,
    ALPHA_8 = 3,
    LUMINANCE_8 = 4,
    RGB_565 = 5,
    BGR_565 = 6,
    ETC1 = 7,
    R_8 = 8,
    RG_88 = 9,
    LUMINANCE_F16 = 10,
    RGBA_F16 = 11,
    R_16 = 12,
    RG_1616 = 13,
    RGBX_8888 = 14,
    BGRX_8888 = 15,
    RGBA_1010102 = 16,
    BGRA_1010102 = 17,
    R_F16 = 18,
    YV12 = 19,
    NV12 = 20,
    NV12A = 21,
    P010 = 22,
    NV16 = 23,
    NV24 = 24,
    P210 = 25,
    P410 = 26,
    I420 = 27,
    I420A = 28,
    I422 = 29,
    I444 = 30,
    YUV420P10 = 31,
    YUV422P10 = 32,
    YUV444P10 = 33,
    YUV420P16 = 34,
    YUV422P16 = 35,
    YUV444P16 = 36,
    Other = 37,
    Y410 = 38,
    Y210 = 39,
}

impl SharedImageFormatUma {
    pub const MAX_VALUE: Self = Self::Y210;
}

/// The `SharedImageFormatUma` value for `format`.
pub fn get_shared_image_format_uma(format: SharedImageFormat) -> SharedImageFormatUma {
    if let Some(single) = format.singleplanar_format() {
        return match single {
            SingleplanarFormat::RGBA_8888 => SharedImageFormatUma::RGBA_8888,
            SingleplanarFormat::RGBA_4444 => SharedImageFormatUma::RGBA_4444,
            SingleplanarFormat::BGRA_8888 => SharedImageFormatUma::BGRA_8888,
            SingleplanarFormat::BGR_565 => SharedImageFormatUma::BGR_565,
            SingleplanarFormat::ETC1 => SharedImageFormatUma::ETC1,
            SingleplanarFormat::R_8 => SharedImageFormatUma::R_8,
            SingleplanarFormat::RG_88 => SharedImageFormatUma::RG_88,
            SingleplanarFormat::RGBA_F16 => SharedImageFormatUma::RGBA_F16,
            SingleplanarFormat::R_16 => SharedImageFormatUma::R_16,
            SingleplanarFormat::RG_1616 => SharedImageFormatUma::RG_1616,
            SingleplanarFormat::RGBX_8888 => SharedImageFormatUma::RGBX_8888,
            SingleplanarFormat::BGRX_8888 => SharedImageFormatUma::BGRX_8888,
            SingleplanarFormat::RGBA_1010102 => SharedImageFormatUma::RGBA_1010102,
            SingleplanarFormat::BGRA_1010102 => SharedImageFormatUma::BGRA_1010102,
            SingleplanarFormat::R_F16 => SharedImageFormatUma::R_F16,
            SingleplanarFormat::Y410 => SharedImageFormatUma::Y410,
            SingleplanarFormat::Y210 => SharedImageFormatUma::Y210,
        };
    }

    if format == MultiPlaneFormat::YV12 {
        SharedImageFormatUma::YV12
    } else if format == MultiPlaneFormat::NV12 {
        SharedImageFormatUma::NV12
    } else if format == MultiPlaneFormat::NV12A {
        SharedImageFormatUma::NV12A
    } else if format == MultiPlaneFormat::P010 {
        SharedImageFormatUma::P010
    } else if format == MultiPlaneFormat::NV16 {
        SharedImageFormatUma::NV16
    } else if format == MultiPlaneFormat::NV24 {
        SharedImageFormatUma::NV24
    } else if format == MultiPlaneFormat::P210 {
        SharedImageFormatUma::P210
    } else if format == MultiPlaneFormat::P410 {
        SharedImageFormatUma::P410
    } else if format == MultiPlaneFormat::I420A {
        SharedImageFormatUma::I420A
    } else if format.is_multi_plane() && format.plane_config() == Some(PlaneConfig::Y_U_V) {
        // Y_U_V planar formats are usually used by software video frames.
        let (Some(channel), Some(subsampling)) = (format.channel_format(), format.subsampling())
        else {
            return SharedImageFormatUma::Other;
        };
        match channel {
            ChannelFormat::K8 => match subsampling {
                Subsampling::K420 => SharedImageFormatUma::I420,
                Subsampling::K422 => SharedImageFormatUma::I422,
                Subsampling::K444 => SharedImageFormatUma::I444,
            },
            ChannelFormat::K10 => match subsampling {
                Subsampling::K420 => SharedImageFormatUma::YUV420P10,
                Subsampling::K422 => SharedImageFormatUma::YUV422P10,
                Subsampling::K444 => SharedImageFormatUma::YUV444P10,
            },
            ChannelFormat::K16 | ChannelFormat::K16F => match subsampling {
                Subsampling::K420 => SharedImageFormatUma::YUV420P16,
                Subsampling::K422 => SharedImageFormatUma::YUV422P16,
                Subsampling::K444 => SharedImageFormatUma::YUV444P16,
            },
        }
    } else {
        SharedImageFormatUma::Other
    }
}

/// The closest colour type for a single-plane `format`, or `None` unless the
/// format is single-plane. Y210 returns `Color(ColorType::Unknown)`: its texels
/// do not map 1:1 to pixels, so no colour type matches its size.
///
/// BGRX_8888, BGR_565 and BGRA_1010102 return a colour type with the R and G
/// channels reversed, because the GPU sees only RGBA.
pub fn to_closest_sk_color_type(format: SharedImageFormat) -> Option<SkColorType> {
    let single = format.singleplanar_format()?;
    let color = match single {
        SingleplanarFormat::RGBA_4444 => ColorType::ARGB_4444,
        SingleplanarFormat::RGBA_8888 => ColorType::RGBA_8888,
        SingleplanarFormat::BGRA_8888 => ColorType::BGRA_8888,
        SingleplanarFormat::BGR_565 => ColorType::RGB_565,
        SingleplanarFormat::RGBX_8888
        | SingleplanarFormat::BGRX_8888
        | SingleplanarFormat::ETC1 => ColorType::RGB_888x,
        // This intentionally returns RGBA_1010102 for BGRA_1010102, as in C++.
        // Y410 is sampled through the aliased R10G10B10A2 format.
        SingleplanarFormat::RGBA_1010102
        | SingleplanarFormat::BGRA_1010102
        | SingleplanarFormat::Y410 => ColorType::RGBA_1010102,
        // Each Y210 texel holds two pixels, so no colour type fits its size.
        SingleplanarFormat::Y210 => ColorType::Unknown,
        SingleplanarFormat::R_8 => ColorType::R8_unorm,
        SingleplanarFormat::R_16 => ColorType::R16_unorm,
        SingleplanarFormat::RG_1616 => ColorType::R16G16_unorm,
        SingleplanarFormat::R_F16 => return Some(SkColorType::R16Float),
        SingleplanarFormat::RG_88 => ColorType::R8G8_unorm,
        SingleplanarFormat::RGBA_F16 => ColorType::RGBA_F16,
    };
    Some(SkColorType::Color(color))
}

/// The closest colour type for plane `plane_index` of `format`, which must not
/// prefer an external sampler. `None` if the plane index is not valid, or if
/// the format prefers an external sampler. For single-plane formats the plane
/// index must be 0, and this is the same as `to_closest_sk_color_type`.
pub fn to_closest_sk_color_type_for_plane(
    format: SharedImageFormat,
    plane_index: i32,
) -> Option<SkColorType> {
    if !format.is_valid_plane_index(plane_index) {
        return None;
    }
    if format.is_single_plane() {
        return to_closest_sk_color_type(format);
    }

    // No external sampling, the format is per plane.
    if format.prefers_external_sampler() {
        return None;
    }
    let num_channels = format.num_channels_in_plane(plane_index)?;
    debug_assert!(num_channels > 0);
    debug_assert!(num_channels <= 2);
    let one_channel = num_channels == 1;
    Some(match format.channel_format()? {
        ChannelFormat::K8 => SkColorType::Color(if one_channel {
            ColorType::R8_unorm
        } else {
            ColorType::R8G8_unorm
        }),
        ChannelFormat::K10 | ChannelFormat::K16 => SkColorType::Color(if one_channel {
            ColorType::R16_unorm
        } else {
            ColorType::R16G16_unorm
        }),
        ChannelFormat::K16F => {
            if one_channel {
                SkColorType::R16Float
            } else {
                SkColorType::Color(ColorType::R16G16_float)
            }
        }
    })
}

/// The single-plane format for `color_type`, or `None` if no single-plane
/// format has that colour type.
pub fn sk_color_type_to_single_plane_shared_image_format(
    color_type: SkColorType,
) -> Option<SharedImageFormat> {
    let format = match color_type {
        SkColorType::Color(ColorType::ARGB_4444) => SinglePlaneFormat::RGBA_4444,
        SkColorType::Color(ColorType::BGRA_8888) => SinglePlaneFormat::BGRA_8888,
        SkColorType::Color(ColorType::RGBA_8888) => SinglePlaneFormat::RGBA_8888,
        SkColorType::Color(ColorType::RGBA_F16) => SinglePlaneFormat::RGBA_F16,
        SkColorType::Color(ColorType::RGB_565) => SinglePlaneFormat::BGR_565,
        SkColorType::Color(ColorType::RGB_888x) => SinglePlaneFormat::RGBX_8888,
        SkColorType::Color(ColorType::RGBA_1010102) => SinglePlaneFormat::RGBA_1010102,
        SkColorType::Color(ColorType::BGRA_1010102) => SinglePlaneFormat::BGRA_1010102,
        SkColorType::Color(ColorType::R8_unorm) => SinglePlaneFormat::R_8,
        SkColorType::Color(ColorType::R8G8_unorm) => SinglePlaneFormat::RG_88,
        SkColorType::Color(ColorType::A16_float) | SkColorType::R16Float => {
            SinglePlaneFormat::R_F16
        }
        SkColorType::Color(ColorType::A16_unorm) | SkColorType::Color(ColorType::R16_unorm) => {
            SinglePlaneFormat::R_16
        }
        SkColorType::Color(ColorType::R16G16_unorm) => SinglePlaneFormat::RG_1616,
        // These colour types are only for reading, or have no equivalent.
        _ => return None,
    };
    Some(format)
}

/// Whether a native buffer-backed SharedImage can be created for `format`.
pub fn can_create_native_buffer_for_format(format: SharedImageFormat) -> bool {
    // Linux does not use the Apple-only formats BGRX_8888 and RGBX_8888.
    format == SinglePlaneFormat::BGRA_8888
        || format == SinglePlaneFormat::RGBA_4444
        || format == SinglePlaneFormat::RGBA_8888
        || format == SinglePlaneFormat::RGBA_1010102
        || format == SinglePlaneFormat::BGRA_1010102
        || format == SinglePlaneFormat::RGBA_F16
}

/// The shared memory offset of plane `plane_index` of an image of `size`. 0 for
/// single-plane formats, and if a plane size overflows.
pub fn shared_memory_offset_for_shared_image_format(
    format: SharedImageFormat,
    plane_index: i32,
    size: Size,
) -> usize {
    if format.is_single_plane() {
        return 0;
    }

    let mut offset: usize = 0;
    for plane in 0..plane_index {
        // C++ logs an error here. Logging is left out.
        let Some(plane_size) = format.maybe_estimated_plane_size_in_bytes(plane, size) else {
            return 0;
        };
        // C++ adds without checking, which wraps.
        offset = offset.wrapping_add(plane_size);
    }
    offset
}

/// The row size in bytes of plane `plane_index` of a shared memory image of
/// `format` with `width`. Single-plane rows are aligned to 4 bytes. `None` if
/// the index is not valid, the width is negative, the format is ETC1, or the
/// row size overflows.
pub fn shared_memory_row_size_for_shared_image_format(
    format: SharedImageFormat,
    plane_index: i32,
    width: i32,
) -> Option<usize> {
    if !format.is_valid_plane_index(plane_index) {
        return None;
    }

    if format.is_single_plane() {
        // ETC1 is block based. C++ crashes with CHECK here.
        if format == SinglePlaneFormat::ETC1 {
            return None;
        }
        debug_assert_eq!(plane_index, 0);

        let width = usize::try_from(width).ok()?;
        let bytes_per_pixel = usize::try_from(format.bytes_per_pixel()?).ok()?;
        let mut bytes_per_row = bytes_per_pixel.checked_mul(width)?;

        // Row size must be aligned to 4 bytes.
        bytes_per_row = bytes_per_row.checked_add(3)?;
        bytes_per_row -= bytes_per_row % 4;
        return Some(bytes_per_row);
    }

    let plane_width = format
        .get_plane_size(plane_index, Size::new(width, 0))
        .width();
    let num_channels = usize::try_from(format.num_channels_in_plane(plane_index)?).ok()?;
    let bytes_per_element =
        usize::try_from(format.multiplanar_storage_bytes_per_channel()?).ok()?;

    bytes_per_element
        .checked_mul(num_channels)?
        .checked_mul(usize::try_from(plane_width).ok()?)
}

/// The size in bytes of plane `plane_index` of a shared memory image of `size`.
/// `None` if the row size or the plane size overflows.
pub fn shared_memory_plane_size_for_shared_image_format(
    format: SharedImageFormat,
    plane_index: i32,
    size: Size,
) -> Option<usize> {
    let row_size =
        shared_memory_row_size_for_shared_image_format(format, plane_index, size.width())?;
    let plane_height = usize::try_from(format.get_plane_size(plane_index, size).height()).ok()?;
    row_size.checked_mul(plane_height)
}

/// The size in bytes of a shared memory image of `format` and `size`, all planes
/// included. `None` if it overflows.
pub fn shared_memory_size_for_shared_image_format(
    format: SharedImageFormat,
    size: Size,
) -> Option<usize> {
    let mut buffer_size: usize = 0;
    for plane in 0..format.number_of_planes() {
        let plane_size = shared_memory_plane_size_for_shared_image_format(format, plane, size)?;
        buffer_size = buffer_size.checked_add(plane_size)?;
    }
    Some(buffer_size)
}

/// Whether odd-size multi-planar buffers are supported. They are on Apple only,
/// so this is false on Linux.
pub fn is_odd_size_multi_planar_buffers_allowed() -> bool {
    false
}

static MAPPABLE_SHARED_IMAGE_FORMATS: [SharedImageFormat; 17] = [
    SinglePlaneFormat::R_8,
    SinglePlaneFormat::R_16,
    SinglePlaneFormat::RG_88,
    SinglePlaneFormat::RG_1616,
    SinglePlaneFormat::BGR_565,
    SinglePlaneFormat::RGBA_4444,
    SinglePlaneFormat::RGBX_8888,
    SinglePlaneFormat::RGBA_8888,
    SinglePlaneFormat::BGRX_8888,
    SinglePlaneFormat::BGRA_1010102,
    SinglePlaneFormat::RGBA_1010102,
    SinglePlaneFormat::BGRA_8888,
    SinglePlaneFormat::RGBA_F16,
    MultiPlaneFormat::NV12,
    MultiPlaneFormat::YV12,
    MultiPlaneFormat::NV12A,
    MultiPlaneFormat::P010,
];

/// All mappable SharedImageFormats.
pub fn get_mappable_shared_image_format_for_testing() -> &'static [SharedImageFormat] {
    &MAPPABLE_SHARED_IMAGE_FORMATS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_to_closest_sk_color_type(expected_types: &[SkColorType], format: SharedImageFormat) {
        assert_eq!(format.number_of_planes(), expected_types.len() as i32);
        for plane_index in 0..format.number_of_planes() {
            assert_eq!(
                Some(expected_types[plane_index as usize]),
                to_closest_sk_color_type_for_plane(format, plane_index)
            );
        }
    }

    fn color(color_type: ColorType) -> SkColorType {
        SkColorType::Color(color_type)
    }

    #[test]
    fn to_closest_sk_color_type_single_plane_y410() {
        let format = SinglePlaneFormat::Y410;
        test_to_closest_sk_color_type(&[color(ColorType::RGBA_1010102)], format);
    }

    #[test]
    fn to_closest_sk_color_type_single_plane_y210() {
        // Each texel holds two pixels, so no colour type fits the image size.
        let format = SinglePlaneFormat::Y210;
        test_to_closest_sk_color_type(&[color(ColorType::Unknown)], format);
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_nv12() {
        // 8-bit 4:2:0 Y_UV biplanar format (YUV_420_BIPLANAR).
        test_to_closest_sk_color_type(
            &[color(ColorType::R8_unorm), color(ColorType::R8G8_unorm)],
            MultiPlaneFormat::NV12,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_nv16() {
        // 8-bit 4:2:2 Y_UV biplanar format (YUV_422_BIPLANAR).
        test_to_closest_sk_color_type(
            &[color(ColorType::R8_unorm), color(ColorType::R8G8_unorm)],
            MultiPlaneFormat::NV16,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_nv24() {
        // 8-bit 4:4:4 Y_UV biplanar format (YUV_444_BIPLANAR).
        test_to_closest_sk_color_type(
            &[color(ColorType::R8_unorm), color(ColorType::R8G8_unorm)],
            MultiPlaneFormat::NV24,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_yvu() {
        // 8-bit 4:2:0 Y_V_U format (YVU_420).
        test_to_closest_sk_color_type(
            &[
                color(ColorType::R8_unorm),
                color(ColorType::R8_unorm),
                color(ColorType::R8_unorm),
            ],
            MultiPlaneFormat::YV12,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_i420() {
        // 8-bit 4:2:0 Y_U_V format (I420).
        test_to_closest_sk_color_type(
            &[
                color(ColorType::R8_unorm),
                color(ColorType::R8_unorm),
                color(ColorType::R8_unorm),
            ],
            MultiPlaneFormat::I420,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_p010() {
        // 10-bit 4:2:0 Y_UV biplanar format (P010).
        test_to_closest_sk_color_type(
            &[color(ColorType::R16_unorm), color(ColorType::R16G16_unorm)],
            MultiPlaneFormat::P010,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_p210() {
        // 10-bit 4:2:2 Y_UV biplanar format (P210).
        test_to_closest_sk_color_type(
            &[color(ColorType::R16_unorm), color(ColorType::R16G16_unorm)],
            MultiPlaneFormat::P210,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_p410() {
        // 10-bit 4:4:4 Y_UV biplanar format (P410).
        test_to_closest_sk_color_type(
            &[color(ColorType::R16_unorm), color(ColorType::R16G16_unorm)],
            MultiPlaneFormat::P410,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_yuv_biplanar_16bit() {
        // 16-bit 4:2:0 Y_UV biplanar format.
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_UV,
            Subsampling::K420,
            ChannelFormat::K16,
        );
        test_to_closest_sk_color_type(
            &[color(ColorType::R16_unorm), color(ColorType::R16G16_unorm)],
            format,
        );
    }

    #[test]
    fn to_closest_sk_color_type_multi_plane_yuva_triplanar() {
        // 16-bit float 4:2:0 Y_UV_A triplanar format.
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_UV_A,
            Subsampling::K420,
            ChannelFormat::K16F,
        );
        test_to_closest_sk_color_type(
            &[
                SkColorType::R16Float,
                color(ColorType::R16G16_float),
                SkColorType::R16Float,
            ],
            format,
        );
    }

    #[test]
    fn to_closest_sk_color_type_single_plane_rgbx() {
        // Single-plane RGBX_8888.
        let format = SinglePlaneFormat::RGBX_8888;
        test_to_closest_sk_color_type(&[color(ColorType::RGB_888x)], format);
    }

    #[test]
    fn to_closest_sk_color_type_software_bgra() {
        // Software compositing usually uses single-plane BGRA_8888.
        let format = SinglePlaneFormat::BGRA_8888;
        assert_eq!(format.number_of_planes(), 1);
        assert_eq!(
            to_closest_sk_color_type(format),
            Some(color(ColorType::BGRA_8888))
        );
    }

    #[test]
    fn to_closest_sk_color_type_needs_single_plane() {
        assert_eq!(to_closest_sk_color_type(MultiPlaneFormat::NV12), None);
    }

    #[test]
    fn sk_color_type_round_trip() {
        assert_eq!(
            sk_color_type_to_single_plane_shared_image_format(color(ColorType::RGB_565)),
            Some(SinglePlaneFormat::BGR_565)
        );
        assert_eq!(
            sk_color_type_to_single_plane_shared_image_format(SkColorType::R16Float),
            Some(SinglePlaneFormat::R_F16)
        );
        assert_eq!(
            sk_color_type_to_single_plane_shared_image_format(color(ColorType::Unknown)),
            None
        );
    }

    #[test]
    fn umas_are_stable() {
        assert_eq!(
            get_shared_image_format_uma(SinglePlaneFormat::RGBA_8888),
            SharedImageFormatUma::RGBA_8888
        );
        assert_eq!(
            get_shared_image_format_uma(MultiPlaneFormat::I420),
            SharedImageFormatUma::I420
        );
        assert_eq!(
            get_shared_image_format_uma(MultiPlaneFormat::NV12A),
            SharedImageFormatUma::NV12A
        );
        assert_eq!(
            get_shared_image_format_uma(SharedImageFormat::multi_plane(
                PlaneConfig::Y_U_V,
                Subsampling::K444,
                ChannelFormat::K16,
            )),
            SharedImageFormatUma::YUV444P16
        );
        assert_eq!(
            get_shared_image_format_uma(SharedImageFormat::multi_plane(
                PlaneConfig::Y_V_U,
                Subsampling::K420,
                ChannelFormat::K10,
            )),
            SharedImageFormatUma::Other
        );
        assert_eq!(SharedImageFormatUma::MAX_VALUE, SharedImageFormatUma::Y210);
    }

    #[test]
    fn can_create_native_buffer() {
        assert!(can_create_native_buffer_for_format(
            SinglePlaneFormat::RGBA_8888
        ));
        assert!(!can_create_native_buffer_for_format(
            SinglePlaneFormat::RGBX_8888
        ));
        assert!(!can_create_native_buffer_for_format(MultiPlaneFormat::NV12));
    }

    #[test]
    fn shared_memory_sizes_single_plane() {
        // RGBA_8888 rows are 4 bytes per pixel, already aligned to 4.
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(SinglePlaneFormat::RGBA_8888, 0, 9),
            Some(36)
        );
        // R_8 rows of 9 bytes are padded to 12.
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(SinglePlaneFormat::R_8, 0, 9),
            Some(12)
        );
        assert_eq!(
            shared_memory_size_for_shared_image_format(SinglePlaneFormat::R_8, Size::new(9, 9)),
            Some(108)
        );
        // ETC1 is block based, so rows are not defined.
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(SinglePlaneFormat::ETC1, 0, 9),
            None
        );
        // Negative widths are not valid.
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(SinglePlaneFormat::R_8, 0, -1),
            None
        );
        // The plane index must be valid.
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(SinglePlaneFormat::R_8, 1, 9),
            None
        );
    }

    #[test]
    fn shared_memory_sizes_multi_plane() {
        let size = Size::new(9, 9);
        // NV12 plane 0 has 9 bytes per row, plane 1 has 5 pairs of 2 bytes.
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(MultiPlaneFormat::NV12, 0, 9),
            Some(9)
        );
        assert_eq!(
            shared_memory_row_size_for_shared_image_format(MultiPlaneFormat::NV12, 1, 9),
            Some(10)
        );
        assert_eq!(
            shared_memory_offset_for_shared_image_format(MultiPlaneFormat::NV12, 1, size),
            81
        );
        assert_eq!(
            shared_memory_plane_size_for_shared_image_format(MultiPlaneFormat::NV12, 1, size),
            Some(50)
        );
        assert_eq!(
            shared_memory_size_for_shared_image_format(MultiPlaneFormat::NV12, size),
            Some(131)
        );
        assert_eq!(
            shared_memory_offset_for_shared_image_format(SinglePlaneFormat::RGBA_8888, 0, size),
            0
        );
    }

    #[test]
    fn shared_memory_size_overflows() {
        let max = Size::new(i32::MAX, i32::MAX);
        assert_eq!(
            shared_memory_size_for_shared_image_format(SinglePlaneFormat::RGBA_F16, max),
            None
        );
    }

    #[test]
    fn odd_size_and_mappable_formats() {
        assert!(!is_odd_size_multi_planar_buffers_allowed());
        let formats = get_mappable_shared_image_format_for_testing();
        assert_eq!(formats.len(), 17);
        assert_eq!(formats[13], MultiPlaneFormat::NV12);
        assert_eq!(formats[16], MultiPlaneFormat::P010);
    }
}
