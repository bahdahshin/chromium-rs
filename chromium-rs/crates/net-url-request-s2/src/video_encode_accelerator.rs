// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/video_encode_accelerator.h` and
//! `media/video/video_encode_accelerator.cc`, for the Linux side.
//!
//! Three things come from C++ files that are not ported, and the trait takes
//! them as associated types: `media::BitstreamBuffer` (`type BitstreamBuffer`),
//! `CommandBufferHelper` (`type CommandBufferHelper`) and the GPU task runner
//! (`type GpuTaskRunner`).

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use gpu_command_buffer_client_s1::interfaces::SharedImageInterface;
use media_base_s3::video_codecs::{
    get_profile_name, video_codec_profile_to_video_codec, VideoCodec, VideoCodecProfile,
};
use media_base_s4::bitrate::{Bitrate, Mode as BitrateMode};
use media_base_s4::video_types::{
    video_pixel_format_to_string, VideoChromaSampling, VideoPixelFormat,
};
use media_base_s5::encoder_status::EncoderStatus;
use media_base_s5::video_bitrate_allocation::VideoBitrateAllocation;
use media_base_s6::media_log::MediaLog;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::svc_scalability_mode::{SVCInterLayerPredMode, SVCScalabilityMode};
use ui_gfx_s1::geometry::Size;
use ui_gfx_s3::color_space::ColorSpace;

use crate::video_encoder_info::VideoEncoderInfo;

/// `kDefaultFramerate`.
pub const DEFAULT_FRAMERATE: u32 = 30;

/// `DropFrameMetadata`: a frame that the encoder dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropFrameMetadata {
    pub spatial_idx: u8,
    pub end_of_picture: bool,
}

impl Default for DropFrameMetadata {
    fn default() -> Self {
        Self {
            spatial_idx: 0,
            end_of_picture: true,
        }
    }
}

/// `H264Metadata`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct H264Metadata {
    pub temporal_idx: u8,
    pub layer_sync: bool,
}

/// `Vp8Metadata`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vp8Metadata {
    pub non_reference: bool,
    pub temporal_idx: u8,
    pub layer_sync: bool,
}

/// `Vp9Metadata`.
#[derive(Clone, Debug)]
pub struct Vp9Metadata {
    pub inter_pic_predicted: bool,
    pub temporal_up_switch: bool,
    pub referenced_by_upper_spatial_layers: bool,
    pub reference_lower_spatial_layers: bool,
    pub end_of_picture: bool,
    pub temporal_idx: u8,
    pub spatial_idx: u8,
    pub spatial_layer_resolutions: Vec<Size>,
    pub begin_active_spatial_layer_index: u8,
    pub end_active_spatial_layer_index: u8,
    pub p_diffs: Vec<u8>,
}

impl Default for Vp9Metadata {
    fn default() -> Self {
        Self {
            inter_pic_predicted: false,
            temporal_up_switch: false,
            referenced_by_upper_spatial_layers: false,
            reference_lower_spatial_layers: false,
            end_of_picture: true,
            temporal_idx: 0,
            spatial_idx: 0,
            spatial_layer_resolutions: Vec::new(),
            begin_active_spatial_layer_index: 0,
            end_active_spatial_layer_index: 0,
            p_diffs: Vec::new(),
        }
    }
}

/// `SVCGenericMetadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SvcGenericMetadata {
    pub follow_svc_spec: bool,
    pub temporal_idx: u8,
    pub spatial_idx: u8,
    pub reference_flags: Option<u16>,
    pub refresh_flags: Option<u16>,
}

/// `YuvPsnr`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct YuvPsnr {
    pub y: f64,
    pub u: f64,
    pub v: f64,
}

/// `BitstreamBufferMetadata`: the metadata of one encoded bitstream buffer.
#[derive(Clone, Debug)]
pub struct BitstreamBufferMetadata {
    pub payload_size_bytes: usize,
    pub key_frame: bool,
    pub timestamp: TimeDelta,
    pub qp: i32,
    pub drop: Option<DropFrameMetadata>,
    pub h264: Option<H264Metadata>,
    pub vp8: Option<Vp8Metadata>,
    pub vp9: Option<Vp9Metadata>,
    pub svc_generic: Option<SvcGenericMetadata>,
    pub encoded_size: Option<Size>,
    pub encoded_color_space: Option<ColorSpace>,
    pub yuv_psnr: Option<YuvPsnr>,
}

impl Default for BitstreamBufferMetadata {
    /// `BitstreamBufferMetadata()`: no payload, not a key frame, zero timestamp.
    fn default() -> Self {
        Self::new(0, false, TimeDelta::ZERO)
    }
}

impl BitstreamBufferMetadata {
    /// `BitstreamBufferMetadata(payload_size_bytes, key_frame, timestamp)`.
    pub fn new(payload_size_bytes: usize, key_frame: bool, timestamp: TimeDelta) -> Self {
        Self {
            payload_size_bytes,
            key_frame,
            timestamp,
            qp: -1,
            drop: None,
            h264: None,
            vp8: None,
            vp9: None,
            svc_generic: None,
            encoded_size: None,
            encoded_color_space: None,
            yuv_psnr: None,
        }
    }

    /// `CreateForDropFrame(ts, sid, end_of_picture)`: the metadata of a frame
    /// that was dropped.
    pub fn create_for_drop_frame(
        timestamp: TimeDelta,
        spatial_idx: u8,
        end_of_picture: bool,
    ) -> Self {
        let mut metadata = Self::new(0, false, timestamp);
        metadata.drop = Some(DropFrameMetadata {
            spatial_idx,
            end_of_picture,
        });
        metadata
    }

    /// `end_of_picture()`: from `vp9` if set, else from `drop`, else true.
    pub fn end_of_picture(&self) -> bool {
        if let Some(vp9) = &self.vp9 {
            return vp9.end_of_picture;
        }
        if let Some(drop) = &self.drop {
            return drop.end_of_picture;
        }
        true
    }

    /// `dropped_frame()`: true if `drop` is set.
    pub fn dropped_frame(&self) -> bool {
        self.drop.is_some()
    }

    /// `spatial_idx()`: from `vp9` if set, else from `drop`, else `None`.
    pub fn spatial_idx(&self) -> Option<u8> {
        if let Some(vp9) = &self.vp9 {
            return Some(vp9.spatial_idx);
        }
        self.drop.as_ref().map(|drop| drop.spatial_idx)
    }
}

/// `operator==` for `Vp9Metadata`. It does not compare `end_of_picture`,
/// `begin_active_spatial_layer_index` or `end_active_spatial_layer_index`.
impl PartialEq for Vp9Metadata {
    fn eq(&self, other: &Self) -> bool {
        self.inter_pic_predicted == other.inter_pic_predicted
            && self.temporal_up_switch == other.temporal_up_switch
            && self.referenced_by_upper_spatial_layers == other.referenced_by_upper_spatial_layers
            && self.reference_lower_spatial_layers == other.reference_lower_spatial_layers
            && self.temporal_idx == other.temporal_idx
            && self.spatial_idx == other.spatial_idx
            && self.spatial_layer_resolutions == other.spatial_layer_resolutions
            && self.p_diffs == other.p_diffs
    }
}

/// `BitstreamBufferMetadata::operator==`. It compares the payload, the key
/// frame flag, the timestamp, and the codec metadata. It does not compare
/// `qp`, `drop`, `encoded_size`, `encoded_color_space` or the rest.
impl PartialEq for BitstreamBufferMetadata {
    fn eq(&self, other: &Self) -> bool {
        self.payload_size_bytes == other.payload_size_bytes
            && self.key_frame == other.key_frame
            && self.timestamp == other.timestamp
            && self.vp8 == other.vp8
            && self.vp9 == other.vp9
            && self.h264 == other.h264
            && self.svc_generic == other.svc_generic
            && self.yuv_psnr == other.yuv_psnr
    }
}

/// `VideoEncodeAccelerator::SupportedRateControlMode`: a set of bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportedRateControlMode(u8);

impl SupportedRateControlMode {
    /// `kNoMode`, for uninitialized profiles only.
    pub const NO_MODE: Self = Self(0);
    /// `kConstantMode`.
    pub const CONSTANT_MODE: Self = Self(0b0001);
    /// `kVariableMode`.
    pub const VARIABLE_MODE: Self = Self(0b0010);
    /// `kExternalMode`.
    pub const EXTERNAL_MODE: Self = Self(0b0100);

    /// The raw bits.
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for SupportedRateControlMode {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for SupportedRateControlMode {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl std::ops::BitAnd for SupportedRateControlMode {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::BitAndAssign for SupportedRateControlMode {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// `VideoEncodeAccelerator::SupportedProfile`.
#[derive(Clone, Debug)]
pub struct SupportedProfile {
    pub profile: VideoCodecProfile,
    pub min_resolution: Size,
    pub max_resolution: Size,
    pub max_framerate_numerator: u32,
    pub max_framerate_denominator: u32,
    pub rate_control_modes: SupportedRateControlMode,
    pub scalability_modes: Vec<SVCScalabilityMode>,
    pub is_software_codec: bool,
    pub gpu_supported_pixel_formats: Vec<VideoPixelFormat>,
    pub supports_gpu_shared_images: bool,
    pub chroma_sampling: Option<VideoChromaSampling>,
    pub bit_depth: Option<u8>,
}

impl Default for SupportedProfile {
    /// `SupportedProfile()`: an unknown profile, with the framerate denominator
    /// of 0 as in the C++ member initialization.
    fn default() -> Self {
        Self {
            profile: VideoCodecProfile::Unknown,
            min_resolution: Size::default(),
            max_resolution: Size::default(),
            max_framerate_numerator: 0,
            max_framerate_denominator: 0,
            rate_control_modes: SupportedRateControlMode::NO_MODE,
            scalability_modes: Vec::new(),
            is_software_codec: false,
            gpu_supported_pixel_formats: Vec::new(),
            supports_gpu_shared_images: false,
            chroma_sampling: None,
            bit_depth: None,
        }
    }
}

impl SupportedProfile {
    /// `SupportedProfile(profile, max_resolution, ...)`. The framerate
    /// denominator defaults to 1 and the rate control mode to constant in C++.
    /// It has the same arguments as the C++ constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        profile: VideoCodecProfile,
        max_resolution: Size,
        max_framerate_numerator: u32,
        max_framerate_denominator: u32,
        rc_modes: SupportedRateControlMode,
        scalability_modes: Vec<SVCScalabilityMode>,
        gpu_supported_pixel_formats: Vec<VideoPixelFormat>,
        supports_gpu_shared_images: bool,
    ) -> Self {
        Self {
            profile,
            min_resolution: Size::default(),
            max_resolution,
            max_framerate_numerator,
            max_framerate_denominator,
            rate_control_modes: rc_modes,
            scalability_modes,
            is_software_codec: false,
            gpu_supported_pixel_formats,
            supports_gpu_shared_images,
            chroma_sampling: None,
            bit_depth: None,
        }
    }
}

/// `operator==` for `SupportedProfile`. It does not compare
/// `gpu_supported_pixel_formats` or `supports_gpu_shared_images`.
impl PartialEq for SupportedProfile {
    fn eq(&self, other: &Self) -> bool {
        self.profile == other.profile
            && self.min_resolution == other.min_resolution
            && self.max_resolution == other.max_resolution
            && self.max_framerate_numerator == other.max_framerate_numerator
            && self.max_framerate_denominator == other.max_framerate_denominator
            && self.rate_control_modes == other.rate_control_modes
            && self.scalability_modes == other.scalability_modes
            && self.is_software_codec == other.is_software_codec
            && self.chroma_sampling == other.chroma_sampling
            && self.bit_depth == other.bit_depth
    }
}

/// `VideoEncodeAccelerator::Config`.
#[derive(Clone, Debug)]
pub struct Config {
    pub input_format: VideoPixelFormat,
    pub input_visible_size: Size,
    pub output_profile: VideoCodecProfile,
    pub bitrate: Bitrate,
    pub framerate: u32,
    pub storage_type: StorageType,
    pub content_type: ContentType,
    pub gop_length: Option<u32>,
    pub h264_output_level: Option<u8>,
    pub is_constrained_h264: bool,
    pub drop_frame_thresh_percentage: u8,
    pub spatial_layers: Vec<SpatialLayer>,
    pub inter_layer_pred: SVCInterLayerPredMode,
    pub require_low_delay: bool,
    pub required_encoder_type: EncoderType,
    pub manual_reference_buffer_control: bool,
}

/// `Config::ContentType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContentType {
    #[default]
    Camera,
    Display,
}

/// `Config::StorageType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StorageType {
    #[default]
    Shmem,
    GpuMemoryBuffer,
}

/// `Config::EncoderType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EncoderType {
    #[default]
    Hardware,
    Software,
    NoPreference,
}

/// `Config::SpatialLayer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpatialLayer {
    pub width: i32,
    pub height: i32,
    pub bitrate_bps: u32,
    pub framerate: u32,
    pub max_qp: u8,
    pub num_of_temporal_layers: u8,
}

impl Default for Config {
    /// `Config()`: unknown formats and profile, a zero constant bitrate, the
    /// default framerate, shared memory storage and a camera.
    fn default() -> Self {
        Self::new(
            VideoPixelFormat::Unknown,
            Size::default(),
            VideoCodecProfile::Unknown,
            Bitrate::constant_bitrate(0),
            DEFAULT_FRAMERATE,
            StorageType::Shmem,
            ContentType::Camera,
        )
    }
}

impl Config {
    /// `Config(input_format, input_visible_size, output_profile, bitrate,
    /// framerate, storage_type, content_type)`.
    pub fn new(
        input_format: VideoPixelFormat,
        input_visible_size: Size,
        output_profile: VideoCodecProfile,
        bitrate: Bitrate,
        framerate: u32,
        storage_type: StorageType,
        content_type: ContentType,
    ) -> Self {
        Self {
            input_format,
            input_visible_size,
            output_profile,
            bitrate,
            framerate,
            storage_type,
            content_type,
            gop_length: None,
            h264_output_level: None,
            is_constrained_h264: false,
            drop_frame_thresh_percentage: 0,
            spatial_layers: Vec::new(),
            inter_layer_pred: SVCInterLayerPredMode::OnKeyPic,
            require_low_delay: true,
            required_encoder_type: EncoderType::Hardware,
            manual_reference_buffer_control: false,
        }
    }

    /// `AsHumanReadableString()`. The text has the same fields in the same
    /// order as the C++ `StringPrintf` calls.
    pub fn as_human_readable_string(&self) -> String {
        let mut text = format!(
            "input_format: {}, input_visible_size: {}, output_profile: {}, bitrate: {}, framerate: {}",
            video_pixel_format_to_string(self.input_format),
            self.input_visible_size,
            get_profile_name(self.output_profile),
            self.bitrate.to_string_form(),
            self.framerate,
        );
        text += ", storage_type: ";
        match self.storage_type {
            StorageType::Shmem => text += "SharedMemory",
            StorageType::GpuMemoryBuffer => text += "GpuMemoryBuffer",
        }
        text += ", content_type: ";
        match self.content_type {
            ContentType::Camera => text += "camera",
            ContentType::Display => text += "display",
        }
        if let Some(gop_length) = self.gop_length {
            text += &format!(", gop_length: {gop_length}");
        }
        if video_codec_profile_to_video_codec(self.output_profile) == VideoCodec::H264 {
            if let Some(level) = self.h264_output_level {
                text += &format!(", h264_output_level: {level}");
            }
            text += &format!(
                ", is_constrained_h264: {}",
                u8::from(self.is_constrained_h264)
            );
        }
        text += ", required_encoder_type: ";
        match self.required_encoder_type {
            EncoderType::Hardware => text += "hardware",
            EncoderType::Software => text += "software",
            EncoderType::NoPreference => text += "no-preference",
        }
        text += &format!(
            ", drop_frame_thresh_percentage: {}",
            self.drop_frame_thresh_percentage
        );
        if self.spatial_layers.is_empty() {
            return text;
        }
        for (i, layer) in self.spatial_layers.iter().enumerate() {
            // The C++ prints the framerate with PRId32, so it is signed.
            text += &format!(
                ", {{SpatialLayer#{}: width={}, height={}, bitrate_bps={}, framerate={}, max_qp={}, num_of_temporal_layers={}}}",
                i,
                layer.width,
                layer.height,
                layer.bitrate_bps,
                layer.framerate as i32,
                layer.max_qp,
                layer.num_of_temporal_layers,
            );
        }
        text += ", InterLayerPredMode::";
        match self.inter_layer_pred {
            SVCInterLayerPredMode::Off => text += "kOff",
            SVCInterLayerPredMode::On => text += "kOn",
            SVCInterLayerPredMode::OnKeyPic => text += "kOnKeyPic",
        }
        text
    }

    /// `HasTemporalLayer()`: some spatial layer has more than one temporal
    /// layer.
    pub fn has_temporal_layer(&self) -> bool {
        self.spatial_layers
            .iter()
            .any(|layer| layer.num_of_temporal_layers > 1)
    }

    /// `HasSpatialLayer()`: more than one spatial layer.
    pub fn has_spatial_layer(&self) -> bool {
        self.spatial_layers.len() > 1
    }
}

/// `operator==` for `Config`. It does not compare `required_encoder_type`,
/// `is_constrained_h264`, `drop_frame_thresh_percentage`, `require_low_delay`
/// or `manual_reference_buffer_control`.
impl PartialEq for Config {
    fn eq(&self, other: &Self) -> bool {
        self.input_format == other.input_format
            && self.input_visible_size == other.input_visible_size
            && self.output_profile == other.output_profile
            && self.bitrate == other.bitrate
            && self.framerate == other.framerate
            && self.gop_length == other.gop_length
            && self.h264_output_level == other.h264_output_level
            && self.storage_type == other.storage_type
            && self.content_type == other.content_type
            && self.spatial_layers == other.spatial_layers
            && self.inter_layer_pred == other.inter_layer_pred
    }
}

/// `VideoEncodeAccelerator::Client`: the calls from the encoder to its client.
pub trait VideoEncodeAcceleratorClient {
    /// `RequireBitstreamBuffers`.
    fn require_bitstream_buffers(
        &self,
        input_count: u32,
        input_coded_size: Size,
        output_buffer_size: usize,
    );
    /// `BitstreamBufferReady`.
    fn bitstream_buffer_ready(&self, bitstream_buffer_id: i32, metadata: &BitstreamBufferMetadata);
    /// `NotifyErrorStatus`.
    fn notify_error_status(&self, status: &EncoderStatus);
    /// `NotifyEncoderInfoChange`. The default does nothing, as in C++.
    fn notify_encoder_info_change(&self, _info: &VideoEncoderInfo) {}
}

/// `VideoEncodeAccelerator`: the interface of a video encoder.
pub trait VideoEncodeAccelerator {
    /// `media::BitstreamBuffer`, which is not ported.
    type BitstreamBuffer;
    /// `CommandBufferHelper`, which is not ported here.
    type CommandBufferHelper: ?Sized;
    /// The GPU task runner, `base::SingleThreadTaskRunner`, which is not in
    /// the Rust `chromium-base`.
    type GpuTaskRunner: ?Sized;

    /// `GetSupportedProfiles()`.
    fn get_supported_profiles(&mut self) -> Vec<SupportedProfile>;

    /// `Initialize(config, client, media_log)`.
    fn initialize(
        &mut self,
        config: &Config,
        client: Rc<dyn VideoEncodeAcceleratorClient>,
        media_log: Box<MediaLog>,
    ) -> EncoderStatus;

    /// `Encode(frame, force_keyframe)`.
    fn encode(&mut self, frame: Rc<VideoFrame>, force_keyframe: bool);

    /// `Encode(frame, options)`: the default passes on `options.key_frame`.
    fn encode_with_options(
        &mut self,
        frame: Rc<VideoFrame>,
        options: &media_base_s8::video_encoder::EncodeOptions,
    ) {
        self.encode(frame, options.key_frame);
    }

    /// `UseOutputBitstreamBuffer(buffer)`.
    fn use_output_bitstream_buffer(&mut self, buffer: Self::BitstreamBuffer);

    /// `RequestEncodingParametersChange(bitrate, framerate, size)`.
    fn request_encoding_parameters_change(
        &mut self,
        bitrate: &Bitrate,
        framerate: u32,
        size: Option<Size>,
    );

    /// `RequestEncodingParametersChange(bitrate_allocation, framerate, size)`:
    /// the default uses the sum of the allocation as a constant bitrate.
    fn request_encoding_parameters_change_allocation(
        &mut self,
        bitrate_allocation: &VideoBitrateAllocation,
        framerate: u32,
        size: Option<Size>,
    ) {
        self.request_encoding_parameters_change(
            &Bitrate::constant_bitrate(bitrate_allocation.get_sum_bps()),
            framerate,
            size,
        );
    }

    /// `Destroy()`.
    fn destroy(&mut self);

    /// `Flush(flush_callback)`. The default is not implemented, so it runs the
    /// callback with `false`.
    fn flush(&mut self, flush_callback: Box<dyn FnOnce(bool)>) {
        flush_callback(false);
    }

    /// `IsFlushSupported()`: false by default.
    fn is_flush_supported(&self) -> bool {
        false
    }

    /// `IsGpuFrameResizeSupported()`. This is the Linux answer: false. The
    /// C++ returns true on ChromeOS and Windows.
    fn is_gpu_frame_resize_supported(&self) -> bool {
        false
    }

    /// `SetCommandBufferHelperCB(...)`: the default does nothing.
    fn set_command_buffer_helper_cb(
        &mut self,
        _get_command_buffer_helper_cb: Rc<dyn Fn() -> Rc<Self::CommandBufferHelper>>,
        _gpu_task_runner: Rc<Self::GpuTaskRunner>,
    ) {
    }

    /// `SetSharedImageInterfaceForTesting(sii)`: the default does nothing.
    fn set_shared_image_interface_for_testing(&mut self, _sii: Rc<dyn SharedImageInterface>) {}
}

/// `default_delete<VideoEncodeAccelerator>`: deleting a encoder destroys it.
pub fn delete_video_encode_accelerator<V: VideoEncodeAccelerator + ?Sized>(vea: &mut V) {
    vea.destroy();
}

/// `VideoEncodeAccelerator::EstimateBitstreamBufferSize(bitrate, framerate,
/// input_format, coded_size)`: the size of one output buffer, in bytes.
pub fn estimate_bitstream_buffer_size(
    bitrate: &Bitrate,
    framerate: u32,
    input_format: VideoPixelFormat,
    coded_size: &Size,
) -> usize {
    // The C++ adds to a size_t, which wraps around on overflow.
    let raw_frame_size = VideoFrame::allocation_size(input_format, coded_size).wrapping_add(2048);
    let mut expected_bitrate: usize = 0;
    match bitrate.mode() {
        BitrateMode::Variable => expected_bitrate = bitrate.peak_bps() as usize,
        BitrateMode::Constant => expected_bitrate = bitrate.target_bps() as usize,
        BitrateMode::External => {}
    }
    const OVERSHOOT_ALLOWANCE: usize = 5;
    const MAX_AVERAGE_BITRATE: usize = 50_000_000;
    expected_bitrate = expected_bitrate.min(MAX_AVERAGE_BITRATE) * OVERSHOOT_ALLOWANCE;
    // CHAR_BIT is 8.
    let expected_chunk_size = expected_bitrate / (framerate.max(1) as usize) / 8;
    expected_chunk_size.max(raw_frame_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bitstream_buffer_metadata() {
        let metadata = BitstreamBufferMetadata::default();
        assert_eq!(metadata.payload_size_bytes, 0);
        assert!(!metadata.key_frame);
        assert_eq!(metadata.qp, -1);
        assert!(metadata.end_of_picture());
        assert!(!metadata.dropped_frame());
        assert_eq!(metadata.spatial_idx(), None);
    }

    #[test]
    fn drop_frame_metadata_reports_its_spatial_index() {
        let metadata = BitstreamBufferMetadata::create_for_drop_frame(TimeDelta::ZERO, 2, false);
        assert!(metadata.dropped_frame());
        assert!(!metadata.end_of_picture());
        assert_eq!(metadata.spatial_idx(), Some(2));
    }

    #[test]
    fn vp9_takes_precedence_over_drop() {
        let mut metadata =
            BitstreamBufferMetadata::create_for_drop_frame(TimeDelta::ZERO, 2, false);
        metadata.vp9 = Some(Vp9Metadata {
            spatial_idx: 1,
            end_of_picture: true,
            ..Vp9Metadata::default()
        });
        assert!(metadata.end_of_picture());
        assert_eq!(metadata.spatial_idx(), Some(1));
    }

    #[test]
    fn metadata_equality_ignores_qp_and_drop() {
        let a = BitstreamBufferMetadata::new(10, true, TimeDelta::ZERO);
        let mut b = a.clone();
        b.qp = 30;
        b.drop = Some(DropFrameMetadata::default());
        assert!(a == b);
        b.key_frame = false;
        assert!(a != b);
    }

    #[test]
    fn rate_control_mode_bits() {
        let mode =
            SupportedRateControlMode::CONSTANT_MODE | SupportedRateControlMode::VARIABLE_MODE;
        assert_eq!(mode.bits(), 0b0011);
        assert_eq!(
            (mode & SupportedRateControlMode::VARIABLE_MODE).bits(),
            0b0010
        );
        let mut assigned = SupportedRateControlMode::NO_MODE;
        assigned |= SupportedRateControlMode::EXTERNAL_MODE;
        assert_eq!(assigned.bits(), 0b0100);
    }

    #[test]
    fn default_config_is_camera_shmem_with_default_framerate() {
        let config = Config::default();
        assert_eq!(config.framerate, DEFAULT_FRAMERATE);
        assert_eq!(config.storage_type, StorageType::Shmem);
        assert_eq!(config.content_type, ContentType::Camera);
        assert_eq!(config.input_format, VideoPixelFormat::Unknown);
        assert!(!config.has_spatial_layer());
        assert!(!config.has_temporal_layer());
    }

    #[test]
    fn human_readable_string_without_spatial_layers() {
        let config = Config::default();
        let text = config.as_human_readable_string();
        assert!(text.starts_with("input_format: "));
        assert!(text.contains(", framerate: 30, storage_type: SharedMemory"));
        assert!(text.ends_with(", drop_frame_thresh_percentage: 0"));
    }

    #[test]
    fn spatial_layer_count_and_temporal_layers() {
        let config = Config {
            spatial_layers: vec![
                SpatialLayer {
                    num_of_temporal_layers: 1,
                    ..SpatialLayer::default()
                },
                SpatialLayer {
                    num_of_temporal_layers: 2,
                    ..SpatialLayer::default()
                },
            ],
            ..Config::default()
        };
        assert!(config.has_spatial_layer());
        assert!(config.has_temporal_layer());
        let text = config.as_human_readable_string();
        assert!(text.contains("{SpatialLayer#1: width=0"));
        assert!(text.ends_with(", InterLayerPredMode::kOnKeyPic"));
    }

    #[test]
    fn estimate_for_constant_bitrate() {
        // 0 bps gives only the raw frame size plus 2048.
        let size = Size::new(16, 16);
        let raw = VideoFrame::allocation_size(VideoPixelFormat::I420, &size) + 2048;
        assert_eq!(
            estimate_bitstream_buffer_size(
                &Bitrate::constant_bitrate(0),
                30,
                VideoPixelFormat::I420,
                &size
            ),
            raw
        );
        // 1 Mbps at 30 fps, times 5, divided by 30 and by 8 bits.
        let expected = 1_000_000usize * 5 / 30 / 8;
        assert_eq!(
            estimate_bitstream_buffer_size(
                &Bitrate::constant_bitrate(1_000_000),
                30,
                VideoPixelFormat::I420,
                &size
            ),
            expected.max(raw)
        );
    }

    #[test]
    fn estimate_caps_the_bitrate_and_uses_one_fps_minimum() {
        let size = Size::new(2, 2);
        let raw = VideoFrame::allocation_size(VideoPixelFormat::I420, &size) + 2048;
        // Capped at 50 Mbps, times 5, divided by a framerate of 1 (not 0), by 8.
        let expected = 50_000_000usize * 5 / 8;
        assert_eq!(
            estimate_bitstream_buffer_size(
                &Bitrate::constant_bitrate(u32::MAX),
                0,
                VideoPixelFormat::I420,
                &size
            ),
            expected.max(raw)
        );
    }

    #[test]
    fn supported_profile_equality_ignores_gpu_formats() {
        let a = SupportedProfile::new(
            VideoCodecProfile::H264Main,
            Size::new(1920, 1080),
            30,
            1,
            SupportedRateControlMode::CONSTANT_MODE,
            Vec::new(),
            vec![VideoPixelFormat::I420],
            true,
        );
        let mut b = a.clone();
        b.gpu_supported_pixel_formats.clear();
        b.supports_gpu_shared_images = false;
        assert!(a == b);
        b.is_software_codec = true;
        assert!(a != b);
    }
}
