// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/video_encoder_info_mojom_traits.h` and `.cc`.
//!
//! The C++ `StructTraits` getters are the fields of the mojom struct, built by
//! [`resolution_rate_limit_to_mojom`] and [`video_encoder_info_to_mojom`]. The
//! C++ `Read` functions are [`resolution_rate_limit_from_mojom`] and
//! [`video_encoder_info_from_mojom`]. A `Read` that returns false returns
//! `None`.

use chromium_mojom::media::mojo::mojom::media_types::VideoPixelFormat as MojomVideoPixelFormat;
use chromium_mojom::media::mojo::mojom::video_encoder_info as mojom;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use media_base_s4::video_types::VideoPixelFormat;
use net_url_request_s2::video_encoder_info::{ResolutionRateLimit, VideoEncoderInfo};
use ui_gfx_s1::geometry::Size;

/// `StructTraits<gfx::mojom::SizeDataView, gfx::Size>::Read`: a negative width or
/// height is refused.
fn size_from_mojom(input: &MojomSize) -> Option<Size> {
    if input.width < 0 || input.height < 0 {
        return None;
    }
    Some(Size::new(input.width, input.height))
}

/// `StructTraits<ResolutionRateLimitDataView, ResolutionRateLimit>`, the
/// getters of each field, as a mojom struct.
pub fn resolution_rate_limit_to_mojom(input: &ResolutionRateLimit) -> mojom::ResolutionRateLimit {
    mojom::ResolutionRateLimit {
        frame_size: MojomSize {
            width: input.frame_size.width(),
            height: input.frame_size.height(),
        },
        min_start_bitrate_bps: input.min_start_bitrate_bps,
        min_bitrate_bps: input.min_bitrate_bps,
        max_bitrate_bps: input.max_bitrate_bps,
        max_framerate_numerator: input.max_framerate_numerator,
        max_framerate_denominator: input.max_framerate_denominator,
    }
}

/// `StructTraits<ResolutionRateLimitDataView, ResolutionRateLimit>::Read`.
pub fn resolution_rate_limit_from_mojom(
    input: &mojom::ResolutionRateLimit,
) -> Option<ResolutionRateLimit> {
    Some(ResolutionRateLimit {
        frame_size: size_from_mojom(&input.frame_size)?,
        min_start_bitrate_bps: input.min_start_bitrate_bps,
        min_bitrate_bps: input.min_bitrate_bps,
        max_bitrate_bps: input.max_bitrate_bps,
        max_framerate_numerator: input.max_framerate_numerator,
        max_framerate_denominator: input.max_framerate_denominator,
    })
}

/// `StructTraits<VideoEncoderInfoDataView, VideoEncoderInfo>`, the getters of
/// each field, as a mojom struct.
pub fn video_encoder_info_to_mojom(input: &VideoEncoderInfo) -> mojom::VideoEncoderInfo {
    mojom::VideoEncoderInfo {
        implementation_name: input.implementation_name.clone(),
        frame_delay: input.frame_delay,
        input_capacity: input.input_capacity,
        supports_native_handle: input.supports_native_handle,
        has_trusted_rate_controller: input.has_trusted_rate_controller,
        is_hardware_accelerated: input.is_hardware_accelerated,
        supports_simulcast: input.supports_simulcast,
        reports_average_qp: input.reports_average_qp,
        requested_resolution_alignment: input.requested_resolution_alignment,
        apply_alignment_to_all_simulcast_layers: input.apply_alignment_to_all_simulcast_layers,
        supports_frame_size_change: input.supports_frame_size_change,
        number_of_manual_reference_buffers: input.number_of_manual_reference_buffers as u64,
        fps_allocation: input.fps_allocation.clone(),
        resolution_rate_limits: input
            .resolution_rate_limits
            .iter()
            .map(resolution_rate_limit_to_mojom)
            .collect(),
        gpu_supported_pixel_formats: input
            .gpu_supported_pixel_formats
            .iter()
            .map(|format| MojomVideoPixelFormat(*format as i32))
            .collect(),
        supports_gpu_shared_images: input.supports_gpu_shared_images,
    }
}

/// `StructTraits<VideoEncoderInfoDataView, VideoEncoderInfo>::Read`. A rate
/// limit that does not read, or a pixel format that is not a valid one, makes
/// the whole value invalid.
pub fn video_encoder_info_from_mojom(input: &mojom::VideoEncoderInfo) -> Option<VideoEncoderInfo> {
    let resolution_rate_limits = input
        .resolution_rate_limits
        .iter()
        .map(resolution_rate_limit_from_mojom)
        .collect::<Option<Vec<_>>>()?;
    let gpu_supported_pixel_formats = input
        .gpu_supported_pixel_formats
        .iter()
        .map(|format| VideoPixelFormat::from_i32(format.0))
        .collect::<Option<Vec<_>>>()?;
    Some(VideoEncoderInfo {
        implementation_name: input.implementation_name.clone(),
        frame_delay: input.frame_delay,
        input_capacity: input.input_capacity,
        supports_native_handle: input.supports_native_handle,
        has_trusted_rate_controller: input.has_trusted_rate_controller,
        is_hardware_accelerated: input.is_hardware_accelerated,
        supports_simulcast: input.supports_simulcast,
        reports_average_qp: input.reports_average_qp,
        requested_resolution_alignment: input.requested_resolution_alignment,
        apply_alignment_to_all_simulcast_layers: input.apply_alignment_to_all_simulcast_layers,
        supports_frame_size_change: input.supports_frame_size_change,
        number_of_manual_reference_buffers: usize::try_from(
            input.number_of_manual_reference_buffers,
        )
        .ok()?,
        fps_allocation: input.fps_allocation.clone(),
        resolution_rate_limits,
        gpu_supported_pixel_formats,
        supports_gpu_shared_images: input.supports_gpu_shared_images,
    })
}
