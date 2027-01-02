// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/mojom/video_encode_accelerator_mojom_traits.h`
//! and `.cc`: how the ARC video encode types (`arc::mojom::VideoEncodeProfile`,
//! `Bitrate`, `VideoEncodeAcceleratorConfig`) map to and from the
//! `media::VideoEncodeAccelerator` types.
//!
//! The C++ `StructTraits` getters are functions here, named after the getter
//! (`config_input_format` and so on). The C++ `Read` functions return an
//! `Option`: `None` where the C++ returns `false`.
//!
//! The mojom types of `chromeos/ash/experiences/arc/mojom/video_encode_accelerator.mojom`
//! and `video_common.mojom` are not generated in this tree. They are mirrored
//! in [`mojom`], with the same fields.

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::bitrate::{Bitrate, Mode};
use media_base_s4::video_types::VideoPixelFormat;
use net_url_request_s2::video_encode_accelerator::{
    Config, ContentType, StorageType, SupportedProfile, DEFAULT_FRAMERATE,
};
use ui_gfx_s1::geometry::size::Size;

/// The mojom types that the traits read and write.
pub mod mojom {
    use media_base_s3::video_codecs::VideoCodecProfile;
    use media_base_s4::video_types::VideoPixelFormat;
    use ui_gfx_s1::geometry::size::Size;

    /// `arc::mojom::VideoFrameStorageType`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum VideoFrameStorageType {
        /// `SHMEM`.
        #[default]
        Shmem,
        /// `DMABUF`.
        Dmabuf,
    }

    /// `arc::mojom::ConstantBitrate`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ConstantBitrate {
        /// `target`.
        pub target: u32,
    }

    /// `arc::mojom::VariableBitrate`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct VariableBitrate {
        /// `target`.
        pub target: u32,
        /// `peak`.
        pub peak: u32,
    }

    /// `arc::mojom::Bitrate`, a union of the two bitrates.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Bitrate {
        /// `constant`.
        Constant(ConstantBitrate),
        /// `variable`.
        Variable(VariableBitrate),
    }

    /// `arc::mojom::VideoEncodeProfile`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct VideoEncodeProfile {
        /// `profile`.
        pub profile: VideoCodecProfile,
        /// `max_resolution`.
        pub max_resolution: Size,
        /// `max_framerate_numerator`.
        pub max_framerate_numerator: u32,
        /// `max_framerate_denominator`.
        pub max_framerate_denominator: u32,
    }

    /// `arc::mojom::VideoEncodeAcceleratorConfig`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct VideoEncodeAcceleratorConfig {
        /// `input_format`.
        pub input_format: VideoPixelFormat,
        /// `input_visible_size`.
        pub input_visible_size: Size,
        /// `output_profile`.
        pub output_profile: VideoCodecProfile,
        /// `initial_bitrate_deprecated`.
        pub initial_bitrate_deprecated: u32,
        /// `initial_framerate`.
        pub initial_framerate: u32,
        /// `has_initial_framerate_deprecated`.
        pub has_initial_framerate_deprecated: bool,
        /// `h264_output_level`.
        pub h264_output_level: u8,
        /// `has_h264_output_level`.
        pub has_h264_output_level: bool,
        /// `storage_type`.
        pub storage_type: VideoFrameStorageType,
        /// `bitrate`: unset in messages from older versions.
        pub bitrate: Option<Bitrate>,
    }
}

/// `EnumTraits<VideoFrameStorageType, Config::StorageType>::ToMojom`.
///
/// The C++ is `NOTIMPLEMENTED()` and returns `SHMEM`. The same value is
/// returned here.
pub fn storage_type_to_mojom(_input: StorageType) -> mojom::VideoFrameStorageType {
    mojom::VideoFrameStorageType::Shmem
}

/// `EnumTraits<VideoFrameStorageType, Config::StorageType>::FromMojom`.
pub fn storage_type_from_mojom(input: mojom::VideoFrameStorageType) -> Option<StorageType> {
    match input {
        mojom::VideoFrameStorageType::Shmem => Some(StorageType::Shmem),
        mojom::VideoFrameStorageType::Dmabuf => Some(StorageType::GpuMemoryBuffer),
    }
}

/// `StructTraits<VideoEncodeProfileDataView, SupportedProfile>::profile`.
pub fn supported_profile_profile(r: &SupportedProfile) -> VideoCodecProfile {
    r.profile
}

/// `StructTraits<VideoEncodeProfileDataView, SupportedProfile>::max_resolution`.
pub fn supported_profile_max_resolution(r: &SupportedProfile) -> Size {
    r.max_resolution
}

/// `StructTraits<VideoEncodeProfileDataView, SupportedProfile>::max_framerate_numerator`.
pub fn supported_profile_max_framerate_numerator(r: &SupportedProfile) -> u32 {
    r.max_framerate_numerator
}

/// `StructTraits<VideoEncodeProfileDataView, SupportedProfile>::max_framerate_denominator`.
pub fn supported_profile_max_framerate_denominator(r: &SupportedProfile) -> u32 {
    r.max_framerate_denominator
}

/// `StructTraits<VideoEncodeProfileDataView, SupportedProfile>::Read`.
///
/// The C++ is `NOTIMPLEMENTED()` and returns `false`. `None` is returned here.
pub fn read_supported_profile(_input: &mojom::VideoEncodeProfile) -> Option<SupportedProfile> {
    None
}

/// `StructTraits<ConstantBitrateDataView, ConstantBitrate>::target`.
pub fn constant_bitrate_target(input: &mojom::ConstantBitrate) -> u32 {
    input.target
}

/// `StructTraits<VariableBitrateDataView, VariableBitrate>::target`.
pub fn variable_bitrate_target(input: &mojom::VariableBitrate) -> u32 {
    input.target
}

/// `StructTraits<VariableBitrateDataView, VariableBitrate>::peak`.
pub fn variable_bitrate_peak(input: &mojom::VariableBitrate) -> u32 {
    input.peak
}

/// The tag of the `arc::mojom::Bitrate` union.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitrateTag {
    /// `kConstant`.
    Constant,
    /// `kVariable`.
    Variable,
}

/// `UnionTraits<BitrateDataView, media::Bitrate>::GetTag`.
///
/// # Panics
///
/// For an external rate control bitrate. The Ash encoder does not need it, and
/// the C++ reaches `NOTREACHED()`.
pub fn bitrate_get_tag(input: &Bitrate) -> BitrateTag {
    match input.mode() {
        Mode::Constant => BitrateTag::Constant,
        Mode::Variable => BitrateTag::Variable,
        Mode::External => panic!("NOTREACHED: external rate control is not supported"),
    }
}

/// `UnionTraits<BitrateDataView, media::Bitrate>::constant`.
pub fn bitrate_constant(input: &Bitrate) -> mojom::ConstantBitrate {
    mojom::ConstantBitrate {
        target: input.target_bps(),
    }
}

/// `UnionTraits<BitrateDataView, media::Bitrate>::variable`.
pub fn bitrate_variable(input: &Bitrate) -> mojom::VariableBitrate {
    mojom::VariableBitrate {
        target: input.target_bps(),
        peak: input.peak_bps(),
    }
}

/// `UnionTraits<BitrateDataView, media::Bitrate>::Read`. Every tag of the
/// union is read, so the result is always a bitrate.
pub fn read_bitrate(input: &mojom::Bitrate) -> Bitrate {
    match input {
        mojom::Bitrate::Constant(constant_bitrate) => {
            Bitrate::constant_bitrate(constant_bitrate.target)
        }
        mojom::Bitrate::Variable(variable_bitrate) => {
            Bitrate::variable_bitrate(variable_bitrate.target, variable_bitrate.peak)
        }
    }
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::input_format`.
pub fn config_input_format(input: &Config) -> VideoPixelFormat {
    input.input_format
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::input_visible_size`.
pub fn config_input_visible_size(input: &Config) -> Size {
    input.input_visible_size
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::output_profile`.
pub fn config_output_profile(input: &Config) -> VideoCodecProfile {
    input.output_profile
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::initial_bitrate_deprecated`.
pub fn config_initial_bitrate_deprecated(input: &Config) -> u32 {
    input.bitrate.target_bps()
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::initial_framerate`.
pub fn config_initial_framerate(input: &Config) -> u32 {
    input.framerate
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::has_initial_framerate_deprecated`.
/// The C++ returns `true` as a `uint32_t`.
pub fn config_has_initial_framerate_deprecated(_input: &Config) -> bool {
    true
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::gop_length`.
pub fn config_gop_length(input: &Config) -> u32 {
    input.gop_length.unwrap_or(0)
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::has_gop_length`.
pub fn config_has_gop_length(input: &Config) -> bool {
    input.gop_length.is_some()
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::h264_output_level`.
pub fn config_h264_output_level(input: &Config) -> u8 {
    input.h264_output_level.unwrap_or(0)
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::has_h264_output_level`.
pub fn config_has_h264_output_level(input: &Config) -> bool {
    input.h264_output_level.is_some()
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::storage_type`.
pub fn config_storage_type(input: &Config) -> mojom::VideoFrameStorageType {
    match input.storage_type {
        StorageType::Shmem => mojom::VideoFrameStorageType::Shmem,
        StorageType::GpuMemoryBuffer => mojom::VideoFrameStorageType::Dmabuf,
    }
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::bitrate`.
pub fn config_bitrate(input: &Config) -> Bitrate {
    input.bitrate
}

/// `StructTraits<VideoEncodeAcceleratorConfigDataView, Config>::Read`.
///
/// Returns `None` where the C++ returns `false`: a storage type that does not
/// map to a `StorageType`. The bitrate DCHECKs of the C++ are `debug_assert!`s.
/// A message without a bitrate uses the deprecated initial bitrate, as a
/// constant bitrate.
pub fn read_video_encode_accelerator_config(
    input: &mojom::VideoEncodeAcceleratorConfig,
) -> Option<Config> {
    let input_format = input.input_format;
    let input_visible_size = input.input_visible_size;
    let output_profile = input.output_profile;
    let initial_framerate = if input.has_initial_framerate_deprecated {
        Some(input.initial_framerate)
    } else {
        None
    };
    let h264_output_level = if input.has_h264_output_level {
        Some(input.h264_output_level)
    } else {
        None
    };
    let storage_type = storage_type_from_mojom(input.storage_type)?;
    let bitrate = match input.bitrate {
        Some(bitrate) => {
            let bitrate = read_bitrate(&bitrate);
            debug_assert!(bitrate.mode() == Mode::Variable || bitrate.peak_bps() == 0);
            debug_assert!(
                bitrate.mode() == Mode::Constant || bitrate.peak_bps() >= bitrate.target_bps()
            );
            bitrate
        }
        None => Bitrate::constant_bitrate(input.initial_bitrate_deprecated),
    };
    let mut output = Config::new(
        input_format,
        input_visible_size,
        output_profile,
        bitrate,
        initial_framerate.unwrap_or(DEFAULT_FRAMERATE),
        storage_type,
        ContentType::Camera,
    );
    output.h264_output_level = h264_output_level;
    Some(output)
}

#[cfg(test)]
mod tests {
    //! Ports `video_encode_accelerator_mojom_traits_unittest.cc`. The C++
    //! tests serialize with `mojo::test::SerializeAndDeserialize`. Here the
    //! getters build the mojom value and `read_*` reads it back.

    use media_base_s4::video_types::VideoPixelFormat;
    use media_base_s8::svc_scalability_mode::SVCInterLayerPredMode;

    use super::*;

    /// The serialization of a bitrate, with the getters of the traits.
    fn serialize_bitrate(input: &Bitrate) -> mojom::Bitrate {
        match bitrate_get_tag(input) {
            BitrateTag::Constant => mojom::Bitrate::Constant(bitrate_constant(input)),
            BitrateTag::Variable => mojom::Bitrate::Variable(bitrate_variable(input)),
        }
    }

    /// The serialization of a configuration, with the getters of the traits.
    fn serialize_config(input: &Config) -> mojom::VideoEncodeAcceleratorConfig {
        mojom::VideoEncodeAcceleratorConfig {
            input_format: config_input_format(input),
            input_visible_size: config_input_visible_size(input),
            output_profile: config_output_profile(input),
            initial_bitrate_deprecated: config_initial_bitrate_deprecated(input),
            initial_framerate: config_initial_framerate(input),
            has_initial_framerate_deprecated: config_has_initial_framerate_deprecated(input),
            h264_output_level: config_h264_output_level(input),
            has_h264_output_level: config_has_h264_output_level(input),
            storage_type: config_storage_type(input),
            bitrate: Some(serialize_bitrate(&config_bitrate(input))),
        }
    }

    /// `SerializeAndDeserialize<arc::mojom::Bitrate>` for a `media::Bitrate`.
    fn round_trip_bitrate(input: &Bitrate) -> Bitrate {
        read_bitrate(&serialize_bitrate(input))
    }

    #[test]
    fn bitrate_data_view_union_traits_constant_bitrate_round_trip() {
        let input_bitrate = Bitrate::constant_bitrate(1234);
        let output_bitrate = round_trip_bitrate(&input_bitrate);
        assert_eq!(input_bitrate, output_bitrate);
    }

    #[test]
    fn bitrate_data_view_union_traits_variable_bitrate_round_trip() {
        let input_bitrate = Bitrate::variable_bitrate(1000, 2000);
        let output_bitrate = round_trip_bitrate(&input_bitrate);
        assert_eq!(input_bitrate, output_bitrate);
    }

    #[test]
    fn bitrate_data_view_union_traits_constant_bitrate_maximum_target() {
        let input_bitrate = Bitrate::constant_bitrate(u32::MAX);
        let output_bitrate = round_trip_bitrate(&input_bitrate);
        assert_eq!(input_bitrate, output_bitrate);
        assert_eq!(output_bitrate.target_bps(), u32::MAX);
    }

    #[test]
    fn bitrate_data_view_union_traits_variable_bitrate_maximum_target_and_peak() {
        let input_bitrate = Bitrate::variable_bitrate(u32::MAX, u32::MAX);
        let output_bitrate = round_trip_bitrate(&input_bitrate);
        assert_eq!(input_bitrate, output_bitrate);
        assert_eq!(output_bitrate.target_bps(), u32::MAX);
        assert_eq!(output_bitrate.peak_bps(), u32::MAX);
    }

    #[test]
    fn video_encode_accelerator_config_struct_trait_round_trip() {
        // Spatial layers are needed for construction of the configuration, but
        // they are not transported.
        let base_size = Size::new(320, 180);
        const BASE_BITRATE_BPS: u32 = 123_456;
        const BASE_FRAMERATE: u32 = 24;
        let bitrate = Bitrate::constant_bitrate(BASE_BITRATE_BPS);
        let mut input_config = Config::new(
            VideoPixelFormat::Nv12,
            base_size,
            VideoCodecProfile::Vp9Profile0,
            bitrate,
            BASE_FRAMERATE,
            StorageType::GpuMemoryBuffer,
            ContentType::Camera,
        );
        input_config.spatial_layers = Vec::new();
        input_config.inter_layer_pred = SVCInterLayerPredMode::OnKeyPic;

        let output_config = read_video_encode_accelerator_config(&serialize_config(&input_config))
            .expect("the storage type is valid");

        // Arc does not transport the fields is_constrained_h264, gop_length,
        // content_type, spatial_layers, inter_layer_pred and require_low_delay,
        // so the fields are checked one by one.
        assert_eq!(input_config.input_format, output_config.input_format);
        assert_eq!(
            input_config.input_visible_size,
            output_config.input_visible_size
        );
        assert_eq!(input_config.output_profile, output_config.output_profile);
        assert_eq!(input_config.framerate, output_config.framerate);
        assert_eq!(
            input_config.h264_output_level,
            output_config.h264_output_level
        );
        assert_eq!(input_config.storage_type, output_config.storage_type);
        assert_eq!(input_config.bitrate, output_config.bitrate);
    }

    #[test]
    fn video_encode_accelerator_config_struct_trait_round_trip_variable_bitrate() {
        let base_size = Size::new(320, 180);
        const BASE_BITRATE_BPS: u32 = 123_456;
        const MAXIMUM_BITRATE: u32 = 999_999;
        let bitrate = Bitrate::variable_bitrate(BASE_BITRATE_BPS, MAXIMUM_BITRATE);
        let input_config = Config::new(
            VideoPixelFormat::Nv12,
            base_size,
            VideoCodecProfile::Vp9Profile0,
            bitrate,
            DEFAULT_FRAMERATE,
            StorageType::GpuMemoryBuffer,
            ContentType::Camera,
        );

        let output_config = read_video_encode_accelerator_config(&serialize_config(&input_config))
            .expect("the storage type is valid");

        assert_eq!(input_config.bitrate, output_config.bitrate);
    }
}
