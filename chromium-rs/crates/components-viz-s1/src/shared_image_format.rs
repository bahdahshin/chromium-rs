// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/resources/shared_image_format.h` and `.cc`.
//!
//! `SharedImageFormat` is a single-plane format (such as RGBA) or a multi-plane
//! format (such as NV12), given by a `PlaneConfig`, a `Subsampling` and a
//! `ChannelFormat`. `SinglePlaneFormat` and `MultiPlaneFormat` hold the common
//! formats as constants.
//!
//! The C++ `CHECK`s on the format are answered by `Option`, `bool` or a
//! `false` return value. See the crate documentation.

use std::cmp::Ordering;
use std::fmt;

use chromium_mojom::services::viz::public::mojom::compositing::internal::singleplanar_format::SingleplanarFormat;
use ui_gfx_s1::geometry::size::{scale_to_ceiled_size, Size};

/// `SharedImageFormat::PlaneConfig`. Planes are separated by underscores in the
/// names. Within each plane the channels are mapped to the YUVA channels in the
/// order given, e.g. for `Y_UV`, U is in channel 0 of plane 1 and V is in
/// channel 1 of plane 1.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlaneConfig {
    /// Plane 0: Y, plane 1: U, plane 2: V.
    Y_U_V,
    /// Plane 0: Y, plane 1: V, plane 2: U.
    Y_V_U,
    /// Plane 0: Y, plane 1: UV.
    Y_UV,
    /// Plane 0: Y, plane 1: UV, plane 2: A.
    Y_UV_A,
    /// Plane 0: Y, plane 1: U, plane 2: V, plane 3: A.
    Y_U_V_A,
}

/// `SharedImageFormat::Subsampling`. UV subsampling, as in J:a:b notation. If
/// alpha is present it is not subsampled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Subsampling {
    /// One set of UV values for each 2x2 block of Y values.
    K420,
    /// One set of UV values for each 2x1 block of Y values.
    K422,
    /// No subsampling.
    K444,
}

/// `SharedImageFormat::ChannelFormat`: the format of the Y channel. The other
/// planes follow from the `PlaneConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChannelFormat {
    /// 8 bit unorm.
    K8,
    /// 10 bit unorm.
    K10,
    /// 16 bit unorm.
    K16,
    /// 16 bit float.
    K16F,
}

/// `SharedImageFormat::SharedImageFormatUnion::MultiplanarFormat`. The
/// `prefers_external_sampler` flag is not part of equality or ordering, as in
/// C++.
#[derive(Clone, Copy, Debug)]
struct MultiplanarFormat {
    plane_config: PlaneConfig,
    subsampling: Subsampling,
    channel_format: ChannelFormat,
    prefers_external_sampler: bool,
}

impl MultiplanarFormat {
    fn key(&self) -> (PlaneConfig, Subsampling, ChannelFormat) {
        (self.plane_config, self.subsampling, self.channel_format)
    }
}

impl PartialEq for MultiplanarFormat {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for MultiplanarFormat {}

impl PartialOrd for MultiplanarFormat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MultiplanarFormat {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

/// What a `SharedImageFormat` holds. The C++ union is one of these.
#[derive(Clone, Copy, Debug, Default)]
enum Repr {
    /// The default format. It has no planes.
    #[default]
    Unknown,
    Single(SingleplanarFormat),
    Multi(MultiplanarFormat),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PlaneType {
    Unknown,
    SinglePlane,
    MultiPlane,
}

/// The image format used by SharedImages, for single-plane images (such as
/// RGBA) or multi-plane images (such as NV12).
///
/// Equality and ordering ignore `prefers_external_sampler` for multi-plane
/// formats.
#[derive(Clone, Copy, Debug, Default)]
pub struct SharedImageFormat {
    repr: Repr,
}

impl SharedImageFormat {
    /// `SharedImageFormat::MultiPlane()`.
    pub const fn multi_plane(
        plane_config: PlaneConfig,
        subsampling: Subsampling,
        channel_format: ChannelFormat,
    ) -> Self {
        Self {
            repr: Repr::Multi(MultiplanarFormat {
                plane_config,
                subsampling,
                channel_format,
                prefers_external_sampler: false,
            }),
        }
    }

    /// The private constructor for a single-plane format.
    const fn single_plane(format: SingleplanarFormat) -> Self {
        Self {
            repr: Repr::Single(format),
        }
    }

    fn plane_type(&self) -> PlaneType {
        match self.repr {
            Repr::Unknown => PlaneType::Unknown,
            Repr::Single(_) => PlaneType::SinglePlane,
            Repr::Multi(_) => PlaneType::MultiPlane,
        }
    }

    /// The multi-plane fields, or `None` for a single-plane or unknown format.
    fn multiplanar_format(&self) -> Option<MultiplanarFormat> {
        match self.repr {
            Repr::Multi(format) => Some(format),
            _ => None,
        }
    }

    /// The single-plane format, or `None` for a multi-plane or unknown format.
    pub(crate) fn singleplanar_format(&self) -> Option<SingleplanarFormat> {
        match self.repr {
            Repr::Single(format) => Some(format),
            _ => None,
        }
    }

    /// `None` unless the format is multi-plane. C++ has a `DCHECK` here.
    pub fn plane_config(&self) -> Option<PlaneConfig> {
        self.multiplanar_format().map(|format| format.plane_config)
    }

    /// `None` unless the format is multi-plane. C++ has a `DCHECK` here.
    pub fn subsampling(&self) -> Option<Subsampling> {
        self.multiplanar_format().map(|format| format.subsampling)
    }

    /// `None` unless the format is multi-plane. C++ has a `DCHECK` here.
    pub fn channel_format(&self) -> Option<ChannelFormat> {
        self.multiplanar_format()
            .map(|format| format.channel_format)
    }

    pub const fn is_single_plane(&self) -> bool {
        matches!(self.repr, Repr::Single(_))
    }

    pub const fn is_multi_plane(&self) -> bool {
        matches!(self.repr, Repr::Multi(_))
    }

    /// Whether this format needs to be externally sampled. This is supported
    /// only on Ozone, which Linux and ChromeOS use.
    pub fn prefers_external_sampler(&self) -> bool {
        match self.repr {
            Repr::Multi(format) => format.prefers_external_sampler,
            _ => false,
        }
    }

    /// Sets this format as needing external sampling. Returns `false` and does
    /// nothing if the format is not multi-plane. C++ crashes with `CHECK` in
    /// that case.
    pub fn set_prefers_external_sampler(&mut self) -> bool {
        match &mut self.repr {
            Repr::Multi(format) => {
                format.prefers_external_sampler = true;
                true
            }
            _ => false,
        }
    }

    /// Clears the external sampling flag. Returns `false` and does nothing if
    /// the format is not multi-plane with the flag set. C++ crashes with `CHECK`
    /// in that case.
    pub fn clear_prefers_external_sampler(&mut self) -> bool {
        match &mut self.repr {
            Repr::Multi(format) if format.prefers_external_sampler => {
                format.prefers_external_sampler = false;
                true
            }
            _ => false,
        }
    }

    /// The number of planes. The unknown format has none, so this is 0.
    pub fn number_of_planes(&self) -> i32 {
        match self.repr {
            Repr::Unknown => 0,
            Repr::Single(_) => 1,
            Repr::Multi(format) => match format.plane_config {
                PlaneConfig::Y_U_V | PlaneConfig::Y_V_U => 3,
                PlaneConfig::Y_UV => 2,
                PlaneConfig::Y_UV_A => 3,
                PlaneConfig::Y_U_V_A => 4,
            },
        }
    }

    pub fn is_valid_plane_index(&self, plane_index: i32) -> bool {
        plane_index >= 0 && plane_index < self.number_of_planes()
    }

    /// The subsampling width and height scale, or `None` unless the format is
    /// multi-plane.
    pub fn get_subsampling_scale(&self) -> Option<(i32, i32)> {
        let format = self.multiplanar_format()?;
        Some(match format.subsampling {
            Subsampling::K420 => (2, 2),
            Subsampling::K422 => (2, 1),
            Subsampling::K444 => (1, 1),
        })
    }

    /// The size of a plane of an image of `size`.
    pub fn get_plane_size(&self, plane_index: i32, size: Size) -> Size {
        debug_assert!(self.is_valid_plane_index(plane_index));
        if is_uv_plane(self, plane_index) {
            if let Some((width_scale, height_scale)) = self.get_subsampling_scale() {
                return scale_to_ceiled_size(
                    size,
                    1.0 / width_scale as f32,
                    1.0 / height_scale as f32,
                );
            }
        }
        // Single-plane and Y and A planes are always `size`.
        size
    }

    /// The estimated size in bytes of an image of `size` in this format,
    /// including all planes, or `None` if the size overflows.
    pub fn maybe_estimated_size_in_bytes(&self, size: Size) -> Option<usize> {
        debug_assert!(!size.is_empty());
        if self.is_single_plane() {
            return self.maybe_estimated_plane_size_in_bytes(0, size);
        }

        let mut total_estimated_bytes: usize = 0;
        for plane_index in 0..self.number_of_planes() {
            let plane_estimated_bytes =
                self.maybe_estimated_plane_size_in_bytes(plane_index, size)?;
            total_estimated_bytes = total_estimated_bytes.checked_add(plane_estimated_bytes)?;
        }
        Some(total_estimated_bytes)
    }

    /// The estimated size in bytes of a plane of an image of `size`, or `None`
    /// if the size overflows.
    pub fn maybe_estimated_plane_size_in_bytes(
        &self,
        plane_index: i32,
        size: Size,
    ) -> Option<usize> {
        debug_assert!(!size.is_empty());

        if let Some(format) = self.singleplanar_format() {
            debug_assert_eq!(plane_index, 0);

            if format == SingleplanarFormat::ETC1 {
                // ETC stores 4x4 blocks.
                let block_width = (size.width() as usize + 3) >> 2;
                let block_height = (size.height() as usize + 3) >> 2;
                // ETC uses 8 bytes per block.
                return 8usize.checked_mul(block_width)?.checked_mul(block_height);
            }

            let bytes_per_pixel = self.bytes_per_pixel()? as usize;
            return bytes_per_pixel
                .checked_mul(size.width() as usize)?
                .checked_mul(size.height() as usize);
        }

        let bytes_per_element = self.multiplanar_storage_bytes_per_channel()? as usize;
        let plane_size = self.get_plane_size(plane_index, size);
        let num_channels = self.num_channels_in_plane(plane_index)? as usize;

        bytes_per_element
            .checked_mul(num_channels)?
            .checked_mul(plane_size.width() as usize)?
            .checked_mul(plane_size.height() as usize)
    }

    /// The estimated size in bytes of an image of `size` in this format,
    /// including all planes. 0 if the size overflows.
    pub fn estimated_size_in_bytes(&self, size: Size) -> usize {
        self.maybe_estimated_size_in_bytes(size).unwrap_or(0)
    }

    /// Whether the size in bytes does not overflow.
    pub fn verify_size_in_bytes(&self, size: Size) -> bool {
        self.maybe_estimated_size_in_bytes(size).is_some()
    }

    /// The number of channels in a plane of a multi-plane format, or `None`
    /// unless the format is multi-plane.
    pub fn num_channels_in_plane(&self, plane_index: i32) -> Option<i32> {
        debug_assert!(self.is_valid_plane_index(plane_index));
        let format = self.multiplanar_format()?;
        Some(match format.plane_config {
            PlaneConfig::Y_U_V | PlaneConfig::Y_V_U | PlaneConfig::Y_U_V_A => 1,
            PlaneConfig::Y_UV => {
                if plane_index == 1 {
                    2
                } else {
                    1
                }
            }
            PlaneConfig::Y_UV_A => {
                if plane_index == 1 {
                    2
                } else {
                    1
                }
            }
        })
    }

    /// The bit depth of a multi-plane format, or `None` unless it is multi-plane.
    pub fn multiplanar_bit_depth(&self) -> Option<i32> {
        Some(match self.channel_format()? {
            ChannelFormat::K8 => 8,
            ChannelFormat::K10 => 10,
            ChannelFormat::K16 | ChannelFormat::K16F => 16,
        })
    }

    /// The bytes per channel of a multi-plane format, or `None` unless it is
    /// multi-plane. 10 bit formats such as P010 still use 2 bytes.
    pub fn multiplanar_storage_bytes_per_channel(&self) -> Option<u64> {
        Some(match self.channel_format()? {
            ChannelFormat::K8 => 1,
            ChannelFormat::K10 | ChannelFormat::K16 | ChannelFormat::K16F => 2,
        })
    }

    /// `ToTestParamString()`: the name in the form that gtest parameter names
    /// accept.
    pub fn to_test_param_string(&self) -> String {
        match self.repr {
            Repr::Unknown => "Unknown".to_string(),
            Repr::Single(format) => single_plane_format_to_string(format).to_string(),
            Repr::Multi(format) => format!(
                "{}_{}_{}_{}",
                plane_config_to_string(format.plane_config),
                subsampling_to_string(format.subsampling),
                channel_format_to_string(format.channel_format),
                prefers_external_sampler_to_string(self)
            ),
        }
    }

    /// Whether the format contains alpha.
    pub fn has_alpha(&self) -> bool {
        if let Some(format) = self.singleplanar_format() {
            return matches!(
                format,
                SingleplanarFormat::RGBA_8888
                    | SingleplanarFormat::RGBA_4444
                    | SingleplanarFormat::RGBA_1010102
                    | SingleplanarFormat::BGRA_8888
                    | SingleplanarFormat::BGRA_1010102
                    | SingleplanarFormat::RGBA_F16
            );
        }
        matches!(
            self.plane_config(),
            Some(PlaneConfig::Y_UV_A | PlaneConfig::Y_U_V_A)
        )
    }

    /// Whether the format is ETC1 compressed.
    pub fn is_compressed(&self) -> bool {
        self.singleplanar_format() == Some(SingleplanarFormat::ETC1)
    }

    /// Whether the format is a packed single-plane YUV format (Y410, Y210). Its
    /// texels hold YUV samples, not RGBA pixels.
    pub fn is_packed_yuv(&self) -> bool {
        *self == SinglePlaneFormat::Y410 || *self == SinglePlaneFormat::Y210
    }

    /// The bytes per pixel of a single-plane format that has a fixed number of
    /// bytes per pixel. `None` for multi-plane formats and for ETC1, which is
    /// block based.
    pub fn bytes_per_pixel(&self) -> Option<i32> {
        Some(match self.singleplanar_format()? {
            SingleplanarFormat::RGBA_F16 => 8,
            SingleplanarFormat::BGRA_8888
            | SingleplanarFormat::RGBA_8888
            | SingleplanarFormat::RGBX_8888
            | SingleplanarFormat::BGRX_8888
            | SingleplanarFormat::RGBA_1010102
            | SingleplanarFormat::BGRA_1010102
            | SingleplanarFormat::RG_1616
            | SingleplanarFormat::Y410
            | SingleplanarFormat::Y210 => 4,
            SingleplanarFormat::RGBA_4444
            | SingleplanarFormat::R_F16
            | SingleplanarFormat::R_16
            | SingleplanarFormat::BGR_565
            | SingleplanarFormat::RG_88 => 2,
            SingleplanarFormat::R_8 => 1,
            SingleplanarFormat::ETC1 => return None,
        })
    }

    /// The format that matches Skia's `kN32_SkColorType`. It is the optimal
    /// 8 bit format for the Skia CPU backend.
    pub fn n32_format() -> Self {
        // On Android the N32 type is RGBA. Linux and ChromeOS use BGRA.
        Self::single_plane(SingleplanarFormat::BGRA_8888)
    }
}

impl PartialEq for SharedImageFormat {
    fn eq(&self, other: &Self) -> bool {
        match (self.repr, other.repr) {
            (Repr::Unknown, Repr::Unknown) => true,
            (Repr::Single(a), Repr::Single(b)) => a == b,
            (Repr::Multi(a), Repr::Multi(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for SharedImageFormat {}

impl PartialOrd for SharedImageFormat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SharedImageFormat {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.repr, other.repr) {
            (Repr::Unknown, Repr::Unknown) => Ordering::Equal,
            (Repr::Single(a), Repr::Single(b)) => a.cmp(&b),
            (Repr::Multi(a), Repr::Multi(b)) => a.cmp(&b),
            _ => self.plane_type().cmp(&other.plane_type()),
        }
    }
}

impl fmt::Display for SharedImageFormat {
    /// `ToString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.repr {
            Repr::Unknown => f.write_str("Unknown"),
            Repr::Single(format) => f.write_str(single_plane_format_to_string(format)),
            Repr::Multi(format) => write!(
                f,
                "({}, {}, {}, {})",
                plane_config_to_string(format.plane_config),
                subsampling_to_string(format.subsampling),
                channel_format_to_string(format.channel_format),
                prefers_external_sampler_to_string(self)
            ),
        }
    }
}

// The C++ `static_assert`s: the format is small, and can be copied by value.
const _: () = assert!(std::mem::size_of::<SharedImageFormat>() <= 8);

/// `SinglePlaneFormat`: constants for the common single-plane formats.
pub struct SinglePlaneFormat;

impl SinglePlaneFormat {
    pub const RGBA_8888: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::RGBA_8888);
    pub const RGBA_4444: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::RGBA_4444);
    pub const BGRA_8888: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::BGRA_8888);
    pub const BGR_565: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::BGR_565);
    pub const ETC1: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::ETC1);
    pub const R_8: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::R_8);
    pub const RG_88: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::RG_88);
    pub const RGBA_F16: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::RGBA_F16);
    pub const R_16: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::R_16);
    pub const RG_1616: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::RG_1616);
    pub const RGBX_8888: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::RGBX_8888);
    pub const BGRX_8888: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::BGRX_8888);
    pub const RGBA_1010102: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::RGBA_1010102);
    pub const BGRA_1010102: SharedImageFormat =
        SharedImageFormat::single_plane(SingleplanarFormat::BGRA_1010102);
    pub const R_F16: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::R_F16);
    pub const Y410: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::Y410);
    pub const Y210: SharedImageFormat = SharedImageFormat::single_plane(SingleplanarFormat::Y210);

    /// All known single-plane formats.
    pub const ALL: [SharedImageFormat; 17] = [
        Self::RGBA_8888,
        Self::RGBA_4444,
        Self::BGRA_8888,
        Self::BGR_565,
        Self::ETC1,
        Self::R_8,
        Self::RG_88,
        Self::RGBA_F16,
        Self::R_16,
        Self::RG_1616,
        Self::RGBX_8888,
        Self::BGRX_8888,
        Self::RGBA_1010102,
        Self::BGRA_1010102,
        Self::R_F16,
        Self::Y410,
        Self::Y210,
    ];
}

/// `MultiPlaneFormat`: constants for the common multi-plane formats.
pub struct MultiPlaneFormat;

impl MultiPlaneFormat {
    pub const YV12: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_V_U, Subsampling::K420, ChannelFormat::K8);
    pub const NV12: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV, Subsampling::K420, ChannelFormat::K8);
    pub const NV12A: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV_A, Subsampling::K420, ChannelFormat::K8);
    pub const P010: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV, Subsampling::K420, ChannelFormat::K10);
    pub const NV16: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV, Subsampling::K422, ChannelFormat::K8);
    pub const NV24: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV, Subsampling::K444, ChannelFormat::K8);
    pub const P210: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV, Subsampling::K422, ChannelFormat::K10);
    pub const P410: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_UV, Subsampling::K444, ChannelFormat::K10);
    pub const I420: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_U_V, Subsampling::K420, ChannelFormat::K8);
    pub const I420A: SharedImageFormat =
        SharedImageFormat::multi_plane(PlaneConfig::Y_U_V_A, Subsampling::K420, ChannelFormat::K8);
}

/// Whether plane `plane` of a multi-plane format holds UV values.
fn is_uv_plane(format: &SharedImageFormat, plane: i32) -> bool {
    debug_assert!(format.is_valid_plane_index(plane));
    let Some(multi) = format.multiplanar_format() else {
        return false;
    };
    match multi.plane_config {
        PlaneConfig::Y_U_V | PlaneConfig::Y_V_U => plane != 0,
        PlaneConfig::Y_UV | PlaneConfig::Y_UV_A => plane == 1,
        PlaneConfig::Y_U_V_A => plane == 1 || plane == 2,
    }
}

fn single_plane_format_to_string(format: SingleplanarFormat) -> &'static str {
    match format {
        SingleplanarFormat::RGBA_8888 => "RGBA_8888",
        SingleplanarFormat::RGBA_4444 => "RGBA_4444",
        SingleplanarFormat::BGRA_8888 => "BGRA_8888",
        SingleplanarFormat::BGR_565 => "BGR_565",
        SingleplanarFormat::ETC1 => "ETC1",
        SingleplanarFormat::R_8 => "R_8",
        SingleplanarFormat::RG_88 => "RG_88",
        SingleplanarFormat::RGBA_F16 => "RGBA_F16",
        SingleplanarFormat::R_16 => "R_16",
        SingleplanarFormat::RG_1616 => "RG_1616",
        SingleplanarFormat::RGBX_8888 => "RGBX_8888",
        SingleplanarFormat::BGRX_8888 => "BGRX_8888",
        SingleplanarFormat::RGBA_1010102 => "RGBA_1010102",
        SingleplanarFormat::BGRA_1010102 => "BGRA_1010102",
        SingleplanarFormat::R_F16 => "R_F16",
        SingleplanarFormat::Y410 => "Y410",
        SingleplanarFormat::Y210 => "Y210",
    }
}

fn plane_config_to_string(plane: PlaneConfig) -> &'static str {
    match plane {
        PlaneConfig::Y_U_V => "Y_U_V",
        PlaneConfig::Y_V_U => "Y_V_U",
        PlaneConfig::Y_UV => "Y_UV",
        PlaneConfig::Y_UV_A => "Y_UV_A",
        PlaneConfig::Y_U_V_A => "Y_U_V_A",
    }
}

fn subsampling_to_string(subsampling: Subsampling) -> &'static str {
    match subsampling {
        Subsampling::K420 => "420",
        Subsampling::K422 => "422",
        Subsampling::K444 => "444",
    }
}

fn channel_format_to_string(channel: ChannelFormat) -> &'static str {
    match channel {
        ChannelFormat::K8 => "8unorm",
        ChannelFormat::K10 => "10unorm",
        ChannelFormat::K16 => "16unorm",
        ChannelFormat::K16F => "16float",
    }
}

fn prefers_external_sampler_to_string(format: &SharedImageFormat) -> &'static str {
    if format.prefers_external_sampler() {
        "ExtSamplerOn"
    } else {
        "ExtSamplerOff"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_size() -> Size {
        Size::new(100, 100)
    }
    fn odd_size() -> Size {
        Size::new(9, 9)
    }
    fn max_size() -> Size {
        Size::new(i32::MAX, i32::MAX)
    }

    fn test_num_channels_in_plane(expected_channels: &[i32], format: SharedImageFormat) {
        assert_eq!(format.number_of_planes(), expected_channels.len() as i32);
        for plane_index in 0..format.number_of_planes() {
            assert!(format.is_valid_plane_index(plane_index));
            assert_eq!(
                Some(expected_channels[plane_index as usize]),
                format.num_channels_in_plane(plane_index)
            );
        }
    }

    #[test]
    fn single_plane_y410() {
        // Packed 10-bit 4:4:4 YUV, 32bpp.
        let format = SinglePlaneFormat::Y410;
        assert!(format.is_single_plane());
        assert_eq!(format.number_of_planes(), 1);
        assert_eq!(format.bytes_per_pixel(), Some(4));
        assert_eq!(
            format.estimated_size_in_bytes(default_size()),
            100 * 100 * 4
        );
        assert_eq!(format.to_string(), "Y410");
        assert_eq!(SinglePlaneFormat::ALL[15], format);
        assert_eq!(SinglePlaneFormat::ALL[16], SinglePlaneFormat::Y210);
    }

    #[test]
    fn single_plane_y210() {
        // Packed 10-bit 4:2:2 YUV, 32bpp (two pixels in four 16-bit words).
        let format = SinglePlaneFormat::Y210;
        assert!(format.is_single_plane());
        assert_eq!(format.number_of_planes(), 1);
        assert_eq!(format.bytes_per_pixel(), Some(4));
        assert_eq!(
            format.estimated_size_in_bytes(default_size()),
            100 * 100 * 4
        );
        assert_eq!(format.to_string(), "Y210");
    }

    #[test]
    fn multi_plane_nv12() {
        // 8-bit 4:2:0 Y_UV biplanar format (YUV_420_BIPLANAR).
        let format = MultiPlaneFormat::NV12;
        test_num_channels_in_plane(&[1, 2], format);

        // Y: 100 bytes per row * 100 rows = 10000 bytes.
        // UV: 100 bytes per row * 50 rows = 5000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 15000);

        // Y: 81 bytes. UV: 50 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 131);
    }

    #[test]
    fn multi_plane_nv16() {
        // 8-bit 4:2:2 Y_UV biplanar format (YUV_422_BIPLANAR).
        let format = MultiPlaneFormat::NV16;
        test_num_channels_in_plane(&[1, 2], format);

        // Y: 10000 bytes. UV: 10000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 20000);

        // Y: 81 bytes. UV: 90 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 171);
    }

    #[test]
    fn multi_plane_nv24() {
        // 8-bit 4:4:4 Y_UV biplanar format (YUV_444_BIPLANAR).
        let format = MultiPlaneFormat::NV24;
        test_num_channels_in_plane(&[1, 2], format);

        // Y: 10000 bytes. UV: 20000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 30000);

        // Y: 81 bytes. UV: 162 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 243);
    }

    #[test]
    fn multi_plane_yvu() {
        // 8-bit 4:2:0 Y_V_U format (YVU_420).
        let format = MultiPlaneFormat::YV12;
        test_num_channels_in_plane(&[1, 1, 1], format);

        assert_eq!(format.estimated_size_in_bytes(default_size()), 15000);

        // Y: 81 bytes. V: 25 bytes. U: 25 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 131);
    }

    #[test]
    fn multi_plane_i420() {
        // 8-bit 4:2:0 Y_U_V format (I420).
        let format = MultiPlaneFormat::I420;
        test_num_channels_in_plane(&[1, 1, 1], format);

        assert_eq!(format.estimated_size_in_bytes(default_size()), 15000);

        // Y: 81 bytes. U: 25 bytes. V: 25 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 131);
    }

    #[test]
    fn multi_plane_i422() {
        // 8-bit 4:2:2 Y_U_V format (I422).
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_U_V,
            Subsampling::K422,
            ChannelFormat::K8,
        );
        test_num_channels_in_plane(&[1, 1, 1], format);

        // Y: 10000 bytes. U: 5000 bytes. V: 5000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 20000);

        // Y: 81 bytes. U: 45 bytes. V: 45 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 171);
    }

    #[test]
    fn multi_plane_i444() {
        // 8-bit 4:4:4 Y_U_V format (I444).
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_U_V,
            Subsampling::K444,
            ChannelFormat::K8,
        );
        test_num_channels_in_plane(&[1, 1, 1], format);

        // Y, U and V are each 10000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 30000);

        // Y, U and V are each 81 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 243);
    }

    #[test]
    fn multi_plane_p010() {
        // 10-bit 4:2:0 Y_UV biplanar format (P010).
        let format = MultiPlaneFormat::P010;
        test_num_channels_in_plane(&[1, 2], format);

        // Y: 20000 bytes. UV: 10000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 30000);

        // Y: 162 bytes. UV: 100 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 262);
    }

    #[test]
    fn multi_plane_p210() {
        // 10-bit 4:2:2 Y_UV biplanar format (P210).
        let format = MultiPlaneFormat::P210;
        test_num_channels_in_plane(&[1, 2], format);

        // Y: 20000 bytes. UV: 20000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 40000);

        // Y: 162 bytes. UV: 180 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 342);
    }

    #[test]
    fn multi_plane_p410() {
        // 10-bit 4:4:4 Y_UV biplanar format (P410).
        let format = MultiPlaneFormat::P410;
        test_num_channels_in_plane(&[1, 2], format);

        // Y: 20000 bytes. UV: 40000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 60000);

        // Y: 162 bytes. UV: 324 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 486);
    }

    #[test]
    fn multi_plane_yuv_biplanar_16bit() {
        // 16-bit 4:2:0 Y_UV biplanar format.
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_UV,
            Subsampling::K420,
            ChannelFormat::K16,
        );
        test_num_channels_in_plane(&[1, 2], format);

        assert_eq!(format.estimated_size_in_bytes(default_size()), 30000);

        // Y: 162 bytes. UV: 100 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 262);
    }

    #[test]
    fn multi_plane_yuva_triplanar() {
        // 16-bit float 4:2:0 Y_UV_A triplanar format.
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_UV_A,
            Subsampling::K420,
            ChannelFormat::K16F,
        );
        test_num_channels_in_plane(&[1, 2, 1], format);

        assert_eq!(format.estimated_size_in_bytes(default_size()), 50000);

        // Y: 162 bytes. UV: 100 bytes. A: 162 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 424);
    }

    #[test]
    fn multi_plane_yuv420_p10() {
        // 10-bit 4:2:0 Y_U_V format (YUV420P10).
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_U_V,
            Subsampling::K420,
            ChannelFormat::K10,
        );
        test_num_channels_in_plane(&[1, 1, 1], format);

        // Y: 20000 bytes. U: 5000 bytes. V: 5000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 30000);

        // Y: 162 bytes. U: 50 bytes. V: 50 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 262);
    }

    #[test]
    fn multi_plane_yuv422_p10() {
        // 10-bit 4:2:2 Y_U_V format (YUV422P10).
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_U_V,
            Subsampling::K422,
            ChannelFormat::K10,
        );
        test_num_channels_in_plane(&[1, 1, 1], format);

        // Y: 20000 bytes. U: 10000 bytes. V: 10000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 40000);

        // Y: 162 bytes. U: 90 bytes. V: 90 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 342);
    }

    #[test]
    fn multi_plane_yuv444_p10() {
        // 10-bit 4:4:4 Y_U_V format (YUV444P10).
        let format = SharedImageFormat::multi_plane(
            PlaneConfig::Y_U_V,
            Subsampling::K444,
            ChannelFormat::K10,
        );
        test_num_channels_in_plane(&[1, 1, 1], format);

        // Y, U and V are each 20000 bytes.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 60000);

        // Y, U and V are each 162 bytes.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 486);
    }

    #[test]
    fn single_plane_rgba_8888() {
        let format = SinglePlaneFormat::RGBA_8888;
        assert_eq!(1, format.number_of_planes());

        // 4 bytes per pixel.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 40000);
    }

    #[test]
    fn single_plane_red_8() {
        let format = SinglePlaneFormat::R_8;
        assert_eq!(1, format.number_of_planes());

        // 1 byte per pixel.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 10000);

        // 9 bytes per row * 9 rows.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 81);
    }

    #[test]
    fn single_plane_rg_88() {
        let format = SinglePlaneFormat::RG_88;
        assert_eq!(1, format.number_of_planes());

        // 2 bytes per pixel.
        assert_eq!(format.estimated_size_in_bytes(default_size()), 20000);

        // 18 bytes per row * 9 rows.
        assert_eq!(format.estimated_size_in_bytes(odd_size()), 162);
    }

    #[test]
    fn single_plane_etc1() {
        let format = SinglePlaneFormat::ETC1;
        assert_eq!(1, format.number_of_planes());

        // 1 block * 8 bytes = 8 bytes.
        assert_eq!(format.estimated_size_in_bytes(Size::new(4, 4)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(3, 4)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(3, 2)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(2, 1)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(4, 3)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(2, 3)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(1, 2)), 8);
        assert_eq!(format.estimated_size_in_bytes(Size::new(1, 1)), 8);

        // 6 blocks * 8 bytes = 48.
        assert_eq!(format.estimated_size_in_bytes(Size::new(8, 12)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(7, 12)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(7, 10)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(6, 9)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(8, 11)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(6, 10)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(5, 10)), 48);
        assert_eq!(format.estimated_size_in_bytes(Size::new(5, 9)), 48);

        // The largest size does not overflow a 64 bit size_t but does overflow
        // a 32 bit one.
        if cfg!(target_pointer_width = "64") {
            assert_eq!(
                format.estimated_size_in_bytes(max_size()),
                0x2000_0000_0000_0000
            );
        } else {
            assert_eq!(format.estimated_size_in_bytes(max_size()), 0);
            assert!(format.maybe_estimated_size_in_bytes(max_size()).is_none());
        }
    }

    #[test]
    fn estimated_size_in_bytes_overflow() {
        let format = SinglePlaneFormat::RGBA_F16;

        // maybe_estimated_size_in_bytes() returns None on overflow.
        assert!(format.maybe_estimated_size_in_bytes(max_size()).is_none());

        // estimated_size_in_bytes() returns 0 on overflow.
        assert_eq!(format.estimated_size_in_bytes(max_size()), 0);

        // verify_size_in_bytes() returns false on overflow.
        assert!(!format.verify_size_in_bytes(max_size()));
    }

    #[test]
    fn prefers_external_sampler() {
        let singleplanar_format = SinglePlaneFormat::RGBA_F16;
        let mut multiplanar_format = MultiPlaneFormat::NV12;
        assert!(!singleplanar_format.prefers_external_sampler());
        assert!(!multiplanar_format.prefers_external_sampler());

        // Linux and ChromeOS use Ozone.
        assert!(multiplanar_format.set_prefers_external_sampler());
        assert!(multiplanar_format.prefers_external_sampler());
        // The flag is not part of equality.
        assert_eq!(multiplanar_format, MultiPlaneFormat::NV12);
    }

    #[test]
    fn prefers_external_sampler_needs_multi_plane() {
        let mut singleplanar_format = SinglePlaneFormat::RGBA_F16;
        assert!(!singleplanar_format.set_prefers_external_sampler());
        assert!(!singleplanar_format.clear_prefers_external_sampler());
        assert_eq!(singleplanar_format, SinglePlaneFormat::RGBA_F16);
    }

    #[test]
    fn clear_prefers_external_sampler() {
        let mut format = MultiPlaneFormat::NV12;
        assert!(!format.clear_prefers_external_sampler());
        assert!(format.set_prefers_external_sampler());
        assert!(format.clear_prefers_external_sampler());
        assert!(!format.prefers_external_sampler());
    }

    #[test]
    fn packed_yuv_and_compressed() {
        assert!(SinglePlaneFormat::Y410.is_packed_yuv());
        assert!(SinglePlaneFormat::Y210.is_packed_yuv());
        assert!(!SinglePlaneFormat::RGBA_8888.is_packed_yuv());
        assert!(SinglePlaneFormat::ETC1.is_compressed());
        assert!(!SinglePlaneFormat::RGBA_8888.is_compressed());
        // ETC1 has no fixed number of bytes per pixel.
        assert_eq!(SinglePlaneFormat::ETC1.bytes_per_pixel(), None);
        assert_eq!(MultiPlaneFormat::NV12.bytes_per_pixel(), None);
    }

    #[test]
    fn has_alpha() {
        assert!(SinglePlaneFormat::RGBA_8888.has_alpha());
        assert!(!SinglePlaneFormat::RGBX_8888.has_alpha());
        assert!(!MultiPlaneFormat::NV12.has_alpha());
        assert!(MultiPlaneFormat::NV12A.has_alpha());
        assert!(MultiPlaneFormat::I420A.has_alpha());
    }

    #[test]
    fn n32_format() {
        assert_eq!(
            SharedImageFormat::n32_format(),
            SinglePlaneFormat::BGRA_8888
        );
    }

    #[test]
    fn plane_helpers() {
        assert_eq!(
            MultiPlaneFormat::NV12.plane_config(),
            Some(PlaneConfig::Y_UV)
        );
        assert_eq!(MultiPlaneFormat::P010.multiplanar_bit_depth(), Some(10));
        assert_eq!(
            MultiPlaneFormat::P010.multiplanar_storage_bytes_per_channel(),
            Some(2)
        );
        assert_eq!(SinglePlaneFormat::RGBA_8888.plane_config(), None);
        assert_eq!(MultiPlaneFormat::NV12.get_subsampling_scale(), Some((2, 2)));
        assert_eq!(MultiPlaneFormat::NV16.get_subsampling_scale(), Some((2, 1)));
        assert_eq!(MultiPlaneFormat::NV24.get_subsampling_scale(), Some((1, 1)));
    }

    #[test]
    fn to_test_param_string() {
        assert_eq!(
            MultiPlaneFormat::NV12.to_test_param_string(),
            "Y_UV_420_8unorm_ExtSamplerOff"
        );
        assert_eq!(
            SinglePlaneFormat::BGRA_8888.to_test_param_string(),
            "BGRA_8888"
        );
        assert_eq!(
            MultiPlaneFormat::NV12.to_string(),
            "(Y_UV, 420, 8unorm, ExtSamplerOff)"
        );
    }

    #[test]
    fn ordering_and_equality() {
        assert_eq!(SharedImageFormat::default(), SharedImageFormat::default());
        assert_eq!(
            SinglePlaneFormat::RGBA_8888.cmp(&SinglePlaneFormat::RGBA_8888),
            Ordering::Equal
        );
        assert!(SinglePlaneFormat::RGBA_8888 != SinglePlaneFormat::RGBA_4444);
        assert!(SharedImageFormat::default() < SinglePlaneFormat::RGBA_8888);
        assert!(SinglePlaneFormat::RGBA_8888 < MultiPlaneFormat::NV12);
        assert_ne!(MultiPlaneFormat::NV12, MultiPlaneFormat::NV12A);
    }
}
