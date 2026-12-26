// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/video_encoder_info.h` and
//! `media/video/video_encoder_info.cc`.

use gpu_command_buffer_client_s1::shared_image_usage::SharedImageUsageSet;
use media_base_s4::video_types::VideoPixelFormat;
use ui_gfx_s1::geometry::Size;

/// The number of spatial layers that `fps_allocation` has room for.
pub const MAX_SPATIAL_LAYERS: usize = 5;

/// The corresponding class in the webrtc project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResolutionRateLimit {
    pub frame_size: Size,
    pub min_start_bitrate_bps: i32,
    pub min_bitrate_bps: i32,
    pub max_bitrate_bps: i32,
    pub max_framerate_numerator: u32,
    pub max_framerate_denominator: u32,
}

impl ResolutionRateLimit {
    /// Creates a limit with every field given.
    pub fn new(
        frame_size: Size,
        min_start_bitrate_bps: i32,
        min_bitrate_bps: i32,
        max_bitrate_bps: i32,
        max_framerate_numerator: u32,
        max_framerate_denominator: u32,
    ) -> Self {
        Self {
            frame_size,
            min_start_bitrate_bps,
            min_bitrate_bps,
            max_bitrate_bps,
            max_framerate_numerator,
            max_framerate_denominator,
        }
    }
}

/// The corresponding class in the webrtc project. See
/// `third_party/webrtc/api/video_codecs/video_encoder.h`.
#[derive(Clone, Debug)]
pub struct VideoEncoderInfo {
    pub implementation_name: String,
    /// The number of additional input frames that must be enqueued before the
    /// encoder starts producing output for the first frame. If `None`, the
    /// encoder client assumes some default value.
    pub frame_delay: Option<i32>,
    /// The number of input frames the encoder can queue internally. If `None`,
    /// the encoder client assumes some default value.
    pub input_capacity: Option<i32>,
    pub supports_native_handle: bool,
    pub has_trusted_rate_controller: bool,
    pub is_hardware_accelerated: bool,
    pub supports_simulcast: bool,
    /// True if the encoder uses the same QP for all macroblocks of a picture
    /// without per-macroblock QP adjustment.
    pub reports_average_qp: bool,
    pub requested_resolution_alignment: u32,
    pub apply_alignment_to_all_simulcast_layers: bool,
    /// True if the encoder supports frame size change without
    /// re-initialization.
    pub supports_frame_size_change: bool,
    /// The number of encoder buffers (encoded frame slots) that are kept for
    /// future reference.
    pub number_of_manual_reference_buffers: usize,
    pub fps_allocation: [Vec<u8>; MAX_SPATIAL_LAYERS],
    pub resolution_rate_limits: Vec<ResolutionRateLimit>,
    /// The pixel formats that this encoder can handle on the GPU without
    /// readback.
    pub gpu_supported_pixel_formats: Vec<VideoPixelFormat>,
    /// True if the encoder can handle shared image video frames.
    pub supports_gpu_shared_images: bool,
}

impl Default for VideoEncoderInfo {
    fn default() -> Self {
        Self {
            implementation_name: String::new(),
            frame_delay: None,
            input_capacity: None,
            supports_native_handle: true,
            has_trusted_rate_controller: false,
            is_hardware_accelerated: true,
            supports_simulcast: false,
            reports_average_qp: true,
            requested_resolution_alignment: 1,
            apply_alignment_to_all_simulcast_layers: false,
            supports_frame_size_change: false,
            number_of_manual_reference_buffers: 0,
            fps_allocation: Default::default(),
            resolution_rate_limits: Vec::new(),
            gpu_supported_pixel_formats: Vec::new(),
            supports_gpu_shared_images: false,
        }
    }
}

impl VideoEncoderInfo {
    /// Returns true if the encoder can take shared image frames of `format`
    /// with `usage` on the GPU.
    ///
    /// The C++ checks `usage` for the video encode accelerator usage only on
    /// Android. On Linux and ChromeOS, `usage` is not checked.
    pub fn does_support_gpu_shared_images(
        &self,
        _usage: SharedImageUsageSet,
        format: VideoPixelFormat,
    ) -> bool {
        if !self.supports_gpu_shared_images {
            return false;
        }
        self.gpu_supported_pixel_formats.contains(&format)
    }
}

/// Compares the fields that the C++ `operator==` compares. The fields
/// `supports_frame_size_change` and `number_of_manual_reference_buffers` are
/// not compared, as in C++. That is why this is not derived.
impl PartialEq for VideoEncoderInfo {
    fn eq(&self, other: &Self) -> bool {
        self.implementation_name == other.implementation_name
            && self.frame_delay == other.frame_delay
            && self.input_capacity == other.input_capacity
            && self.supports_native_handle == other.supports_native_handle
            && self.has_trusted_rate_controller == other.has_trusted_rate_controller
            && self.is_hardware_accelerated == other.is_hardware_accelerated
            && self.supports_simulcast == other.supports_simulcast
            && self.reports_average_qp == other.reports_average_qp
            && self.requested_resolution_alignment == other.requested_resolution_alignment
            && self.apply_alignment_to_all_simulcast_layers
                == other.apply_alignment_to_all_simulcast_layers
            && self.fps_allocation == other.fps_allocation
            && self.resolution_rate_limits == other.resolution_rate_limits
            && self.supports_gpu_shared_images == other.supports_gpu_shared_images
            && self.gpu_supported_pixel_formats == other.gpu_supported_pixel_formats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu_command_buffer_client_s1::shared_image_usage::SHARED_IMAGE_USAGE_VIDEO_ENCODE_ACCELERATOR;

    #[test]
    fn default_values() {
        let info = VideoEncoderInfo::default();
        assert!(info.supports_native_handle);
        assert!(info.is_hardware_accelerated);
        assert!(info.reports_average_qp);
        assert_eq!(info.requested_resolution_alignment, 1);
        assert_eq!(info.fps_allocation.len(), MAX_SPATIAL_LAYERS);
    }

    #[test]
    fn equality_ignores_frame_size_change_and_reference_buffers() {
        let a = VideoEncoderInfo::default();
        let mut b = a.clone();
        b.supports_frame_size_change = true;
        b.number_of_manual_reference_buffers = 4;
        assert!(a == b);
        b.supports_simulcast = true;
        assert!(a != b);
    }

    #[test]
    fn gpu_shared_images_need_support_and_format() {
        let usage = SharedImageUsageSet::from(SHARED_IMAGE_USAGE_VIDEO_ENCODE_ACCELERATOR);
        let mut info = VideoEncoderInfo {
            gpu_supported_pixel_formats: vec![VideoPixelFormat::I420],
            ..VideoEncoderInfo::default()
        };
        assert!(!info.does_support_gpu_shared_images(usage, VideoPixelFormat::I420));
        info.supports_gpu_shared_images = true;
        assert!(info.does_support_gpu_shared_images(usage, VideoPixelFormat::I420));
        assert!(!info.does_support_gpu_shared_images(usage, VideoPixelFormat::Nv12));
    }

    #[test]
    fn resolution_rate_limit_default_is_zero() {
        let limit = ResolutionRateLimit::default();
        assert_eq!(limit.frame_size, Size::new(0, 0));
        assert_eq!(limit.max_framerate_denominator, 0);
    }
}
