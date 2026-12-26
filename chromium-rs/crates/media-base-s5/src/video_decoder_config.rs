// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_decoder_config.h` and `.cc`.
//!
//! The configuration of a video decoder: the codec, the profile, the sizes, the
//! color space, the HDR metadata and the encryption scheme.

use media_base_s1::limits::{MAX_CANVAS, MAX_DIMENSION};
use media_base_s2::encryption_scheme::{get_encryption_scheme_name, EncryptionScheme};
use media_base_s2::video_spatial_format::VideoSpatialFormat;
use media_base_s2::video_transformation::{
    video_rotation_to_string, VideoTransformation, NO_TRANSFORMATION,
};
use media_base_s3::video_aspect_ratio::VideoAspectRatio;
use media_base_s3::video_codecs::{
    get_codec_name, get_profile_name, VideoCodec, VideoCodecLevel, VideoCodecProfile,
    NO_VIDEO_CODEC_LEVEL,
};
use media_base_s4::video_color_space::VideoColorSpace;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::color_space::ColorSpaceSkia;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// The gfx calls that the human readable strings need. The color space string
/// needs Skia's color calls ([`ColorSpaceSkia`]), and `gfx::HDRMetadata::ToString`
/// is not in any crate, so the caller provides it.
pub trait GfxToString: ColorSpaceSkia {
    /// `gfx::HDRMetadata::ToString`.
    fn hdr_metadata_to_string(&self, hdr_metadata: &HdrMetadata) -> String;
}

/// The C++ `VideoDecoderConfig::AlphaMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlphaMode {
    HasAlpha,
    #[default]
    IsOpaque,
}

/// `IsValidSize` of the C++ `.cc`: a non-empty size whose area and dimensions
/// are within the limits. The size is never negative, as `gfx::Size` clamps it.
fn is_valid_size(size: Size) -> bool {
    let area = size.get_checked_area().unwrap_or(i32::MAX);
    area != 0
        && area <= MAX_CANVAS
        && size.width() <= MAX_DIMENSION
        && size.height() <= MAX_DIMENSION
}

/// The C++ `VideoDecoderConfig`.
///
/// The C++ members have default initializers, such as `kUnknown` for the codec.
/// `Initialize` must be called before the config is used.
#[derive(Clone, Debug)]
pub struct VideoDecoderConfig {
    codec: VideoCodec,
    profile: VideoCodecProfile,
    // Optional video codec level. `NO_VIDEO_CODEC_LEVEL` means the field is not
    // available.
    level: VideoCodecLevel,
    alpha_mode: AlphaMode,
    transformation: VideoTransformation,

    // Deprecated, and its removal is tracked upstream at crbug.com/665539.
    coded_size: Size,
    visible_rect: Rect,
    natural_size: Size,

    aspect_ratio: VideoAspectRatio,

    extra_data: Vec<u8>,

    encryption_scheme: EncryptionScheme,

    color_space_info: VideoColorSpace,
    hdr_metadata: HdrMetadata,

    spatial_format: VideoSpatialFormat,
}

impl Default for VideoDecoderConfig {
    /// The C++ default constructor: each member has its default initializer.
    /// Clients should call [`VideoDecoderConfig::initialize`] before using it.
    fn default() -> Self {
        Self {
            codec: VideoCodec::Unknown,
            profile: VideoCodecProfile::Unknown,
            level: NO_VIDEO_CODEC_LEVEL,
            alpha_mode: AlphaMode::IsOpaque,
            transformation: NO_TRANSFORMATION,
            coded_size: Size::default(),
            visible_rect: Rect::default(),
            natural_size: Size::default(),
            aspect_ratio: VideoAspectRatio::default(),
            extra_data: Vec::new(),
            encryption_scheme: EncryptionScheme::Unencrypted,
            color_space_info: VideoColorSpace::default(),
            hdr_metadata: HdrMetadata::default(),
            spatial_format: VideoSpatialFormat::default(),
        }
    }
}

impl VideoDecoderConfig {
    /// The C++ constructor that initializes the object. The extra data is
    /// copied.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        codec: VideoCodec,
        profile: VideoCodecProfile,
        alpha_mode: AlphaMode,
        color_space: VideoColorSpace,
        transformation: VideoTransformation,
        coded_size: Size,
        visible_rect: Rect,
        natural_size: Size,
        extra_data: &[u8],
        encryption_scheme: EncryptionScheme,
    ) -> Self {
        let mut config = Self::default();
        config.initialize(
            codec,
            profile,
            alpha_mode,
            color_space,
            transformation,
            coded_size,
            visible_rect,
            natural_size,
            extra_data,
            encryption_scheme,
        );
        config
    }

    /// `VideoDecoderConfig::Initialize`: resets the internal state of this object.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize(
        &mut self,
        codec: VideoCodec,
        profile: VideoCodecProfile,
        alpha_mode: AlphaMode,
        color_space: VideoColorSpace,
        transformation: VideoTransformation,
        coded_size: Size,
        visible_rect: Rect,
        natural_size: Size,
        extra_data: &[u8],
        encryption_scheme: EncryptionScheme,
    ) {
        self.codec = codec;
        self.profile = profile;
        self.alpha_mode = alpha_mode;
        self.transformation = transformation;
        self.coded_size = coded_size;
        self.visible_rect = visible_rect;
        self.natural_size = natural_size;
        self.aspect_ratio = VideoAspectRatio::from_natural_size(&visible_rect, &natural_size);
        self.extra_data = extra_data.to_vec();
        self.encryption_scheme = encryption_scheme;
        self.color_space_info = color_space;
    }

    /// `VideoDecoderConfig::IsValidConfig`: true if the config has appropriate
    /// values.
    pub fn is_valid_config(&self) -> bool {
        self.codec != VideoCodec::Unknown
            && is_valid_size(self.coded_size)
            && is_valid_size(self.natural_size)
            && Rect::from_size(self.coded_size).contains_rect(&self.visible_rect)
    }

    /// `VideoDecoderConfig::Matches`: true if all fields in `config` match this
    /// config. The contents of the extra data are compared, not the pointers.
    pub fn matches(&self, config: &VideoDecoderConfig) -> bool {
        self.codec() == config.codec()
            && self.profile() == config.profile()
            && self.alpha_mode() == config.alpha_mode()
            && self.video_transformation() == config.video_transformation()
            && self.coded_size() == config.coded_size()
            && self.visible_rect() == config.visible_rect()
            && self.natural_size() == config.natural_size()
            && self.aspect_ratio() == config.aspect_ratio()
            && self.extra_data() == config.extra_data()
            && self.encryption_scheme() == config.encryption_scheme()
            && self.color_space_info() == config.color_space_info()
            && self.hdr_metadata() == config.hdr_metadata()
            && self.level() == config.level()
            && self.spatial_format() == config.spatial_format()
    }

    /// `VideoDecoderConfig::AsHumanReadableString`.
    ///
    /// The color space is written with `gfx::ColorSpace::ToString`, which needs
    /// Skia's color calls, and the HDR metadata with `gfx::HDRMetadata::ToString`.
    /// Both are in the [`GfxToString`] trait, which the caller implements.
    pub fn as_human_readable_string<S: GfxToString>(&self, gfx: &S) -> String {
        let level = if self.level > NO_VIDEO_CODEC_LEVEL {
            self.level.to_string()
        } else {
            "not available".to_owned()
        };
        let alpha_mode = if self.alpha_mode == AlphaMode::HasAlpha {
            "has_alpha"
        } else {
            "is_opaque"
        };
        let visible = self.visible_rect;
        let mut s = format!(
            "codec: {}, profile: {}, level: {}, alpha_mode: {}, coded size: [{},{}], \
             visible rect: [{},{},{},{}], natural size: [{},{}], has extra data: {}, \
             encryption scheme: {}, rotation: {}, flipped: {}, color space: {}, \
             spatial format: [{}]",
            get_codec_name(self.codec()),
            get_profile_name(self.profile()),
            level,
            alpha_mode,
            self.coded_size().width(),
            self.coded_size().height(),
            visible.x(),
            visible.y(),
            visible.width(),
            visible.height(),
            self.natural_size().width(),
            self.natural_size().height(),
            !self.extra_data().is_empty(),
            get_encryption_scheme_name(self.encryption_scheme()),
            video_rotation_to_string(self.video_transformation().rotation),
            // The C++ `ostream` writes a bool as 0 or 1.
            u8::from(self.video_transformation().mirrored),
            self.color_space_info()
                .to_gfx_color_space()
                .to_string_with(gfx),
            self.spatial_format(),
        );

        if !self.hdr_metadata().is_empty() {
            s.push_str(", hdr metadata: ");
            s.push_str(&gfx.hdr_metadata_to_string(self.hdr_metadata()));
        }

        s
    }

    /// `VideoDecoderConfig::GetHumanReadableCodecName`.
    pub fn get_human_readable_codec_name(&self) -> String {
        get_codec_name(self.codec()).to_owned()
    }

    /// `VideoDecoderConfig::SetExtraData`.
    pub fn set_extra_data(&mut self, extra_data: &[u8]) {
        self.extra_data = extra_data.to_vec();
    }

    /// `VideoDecoderConfig::SetIsEncrypted`: sets the config to be encrypted or
    /// not encrypted manually. This is for decryptors that decrypt an encrypted
    /// stream to a clear stream.
    pub fn set_is_encrypted(&mut self, is_encrypted: bool) {
        if !is_encrypted {
            debug_assert_ne!(
                self.encryption_scheme,
                EncryptionScheme::Unencrypted,
                "Config is already clear."
            );
            self.encryption_scheme = EncryptionScheme::Unencrypted;
        } else {
            debug_assert_eq!(
                self.encryption_scheme,
                EncryptionScheme::Unencrypted,
                "Config is already encrypted."
            );
            // This is only used to guide decoder selection, so set a common
            // encryption scheme that should be supported by all decrypting
            // decoders. See http://crbug.com/695595.
            self.encryption_scheme = EncryptionScheme::Cenc;
        }
    }

    /// `VideoDecoderConfig::codec`.
    pub fn codec(&self) -> VideoCodec {
        self.codec
    }

    /// `VideoDecoderConfig::profile`.
    pub fn profile(&self) -> VideoCodecProfile {
        self.profile
    }

    /// `VideoDecoderConfig::set_profile`.
    pub fn set_profile(&mut self, profile: VideoCodecProfile) {
        self.profile = profile;
    }

    /// `VideoDecoderConfig::alpha_mode`.
    pub fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    /// `VideoDecoderConfig::video_transformation`: the difference between the
    /// encoded and the display orientation. The rotation is applied after
    /// scaling to `natural_size`.
    pub fn video_transformation(&self) -> VideoTransformation {
        self.transformation
    }

    /// `VideoDecoderConfig::coded_size`. Deprecated: the width and height of the
    /// frame right after decoding. Not all pixels in this region are valid.
    pub fn coded_size(&self) -> Size {
        self.coded_size
    }

    /// `VideoDecoderConfig::set_coded_size`.
    pub fn set_coded_size(&mut self, coded_size: Size) {
        self.coded_size = coded_size;
    }

    /// `VideoDecoderConfig::visible_rect`: the region of `coded_size` that
    /// contains image data, also known as the clean aperture.
    pub fn visible_rect(&self) -> Rect {
        self.visible_rect
    }

    /// `VideoDecoderConfig::set_visible_rect`.
    pub fn set_visible_rect(&mut self, visible_rect: Rect) {
        self.visible_rect = visible_rect;
    }

    /// `VideoDecoderConfig::natural_size`. Deprecated: use
    /// `aspect_ratio().get_natural_size()`.
    pub fn natural_size(&self) -> Size {
        self.natural_size
    }

    /// `VideoDecoderConfig::set_natural_size`.
    pub fn set_natural_size(&mut self, natural_size: Size) {
        self.natural_size = natural_size;
    }

    /// `VideoDecoderConfig::aspect_ratio`: the aspect ratio parsed from the
    /// container. Decoders may override it with in-band metadata only if it is
    /// not valid.
    pub fn aspect_ratio(&self) -> VideoAspectRatio {
        self.aspect_ratio
    }

    /// `VideoDecoderConfig::set_aspect_ratio`.
    pub fn set_aspect_ratio(&mut self, aspect_ratio: VideoAspectRatio) {
        self.aspect_ratio = aspect_ratio;
    }

    /// `VideoDecoderConfig::extra_data`: optional decoder initialization data,
    /// such as H.264 AVCC.
    pub fn extra_data(&self) -> &[u8] {
        &self.extra_data
    }

    /// `VideoDecoderConfig::is_encrypted`: whether the stream is potentially
    /// encrypted. Individual buffers can be encrypted or not.
    pub fn is_encrypted(&self) -> bool {
        self.encryption_scheme != EncryptionScheme::Unencrypted
    }

    /// `VideoDecoderConfig::encryption_scheme`: the scheme of the encrypted
    /// buffers.
    pub fn encryption_scheme(&self) -> EncryptionScheme {
        self.encryption_scheme
    }

    /// `VideoDecoderConfig::set_color_space_info`.
    pub fn set_color_space_info(&mut self, color_space: VideoColorSpace) {
        self.color_space_info = color_space;
    }

    /// `VideoDecoderConfig::color_space_info`: the color space of the image data.
    pub fn color_space_info(&self) -> VideoColorSpace {
        self.color_space_info
    }

    /// `VideoDecoderConfig::set_hdr_metadata`.
    pub fn set_hdr_metadata(&mut self, hdr_metadata: HdrMetadata) {
        self.hdr_metadata = hdr_metadata;
    }

    /// `VideoDecoderConfig::hdr_metadata`: the dynamic range of the image data.
    pub fn hdr_metadata(&self) -> &HdrMetadata {
        &self.hdr_metadata
    }

    /// `VideoDecoderConfig::set_level`.
    pub fn set_level(&mut self, level: VideoCodecLevel) {
        self.level = level;
    }

    /// `VideoDecoderConfig::level`: the codec level.
    pub fn level(&self) -> VideoCodecLevel {
        self.level
    }

    /// `VideoDecoderConfig::set_spatial_format`.
    pub fn set_spatial_format(&mut self, spatial_format: VideoSpatialFormat) {
        self.spatial_format = spatial_format;
    }

    /// `VideoDecoderConfig::spatial_format`.
    pub fn spatial_format(&self) -> VideoSpatialFormat {
        self.spatial_format
    }
}

/// The C++ `operator==` of `VideoDecoderConfig`, defined in
/// `decoder_buffer_side_data.cc`: it is `Matches`.
impl PartialEq for VideoDecoderConfig {
    fn eq(&self, other: &Self) -> bool {
        self.matches(other)
    }
}

#[cfg(test)]
#[path = "video_decoder_config_tests.rs"]
mod tests;
