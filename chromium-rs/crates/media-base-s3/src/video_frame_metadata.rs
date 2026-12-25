// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_frame_metadata.h` and `video_frame_metadata.cc`.
//!
//! The Android-only `ycbcr_info` field (`gpu::VulkanYCbCrInfo`) is not
//! ported, and neither is `EffectInfo`'s Android code. The VA-API fields are
//! on, as `BUILDFLAG(USE_VAAPI)` is on in the Linux build.

use std::collections::BTreeMap;

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::{Token, UnguessableToken};
use media_base_s2::video_transformation::VideoTransformation;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use crate::capture_version::CaptureVersion;

/// `media::EffectInfo`: information about an effect applied to a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectInfo {
    pub enabled: bool,
}

/// `media::CaptureMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptureMetadata {
    pub counter: Option<i32>,
    pub update_rect: Option<Rect>,
    pub source_size: Option<Size>,
    pub region_capture_rect: Option<Rect>,
    /// `base::flat_map<base::Token, gfx::Rect>`.
    pub region_capture_bounds: BTreeMap<Token, Rect>,
    pub version: CaptureVersion,
}

impl CaptureMetadata {
    /// `CaptureMetadata::MergeMetadataFrom`: copies the fields of
    /// `metadata_source` that are set, or that differ from the default.
    pub fn merge_metadata_from(&mut self, metadata_source: &CaptureMetadata) {
        let default = CaptureMetadata::default();
        merge_optional(&mut self.counter, metadata_source.counter);
        merge_optional(&mut self.update_rect, metadata_source.update_rect);
        merge_optional(&mut self.source_size, metadata_source.source_size);
        merge_optional(
            &mut self.region_capture_rect,
            metadata_source.region_capture_rect,
        );
        if metadata_source.region_capture_bounds != default.region_capture_bounds {
            self.region_capture_bounds = metadata_source.region_capture_bounds.clone();
        }
        if metadata_source.version != default.version {
            self.version = metadata_source.version;
        }
    }
}

/// `MERGE_OPTIONAL_FIELD`: a field that is set in the source is copied.
fn merge_optional<T: Copy>(field: &mut Option<T>, source: Option<T>) {
    if source.is_some() {
        *field = source;
    }
}

/// `media::VideoFrameMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoFrameMetadata {
    pub capture_begin_time: Option<TimeTicks>,
    pub capture_end_time: Option<TimeTicks>,
    pub capture: CaptureMetadata,
    pub end_of_stream: bool,
    pub frame_duration: Option<TimeDelta>,
    pub frame_rate: Option<f64>,
    pub interactive_content: bool,
    pub reference_time: Option<TimeTicks>,
    pub read_lock_fences_enabled: bool,
    pub transformation: Option<VideoTransformation>,
    pub in_surface_view: bool,
    pub wants_promotion_hint: bool,
    pub dcomp_surface: bool,
    pub protected_video: bool,
    pub hw_protected: bool,
    /// The VA-API protected session that decoded this frame. Not sent over
    /// IPC.
    pub hw_va_protected_session_id: Option<u32>,
    pub needs_detiling: bool,
    pub tracking_token: Option<UnguessableToken>,
    pub power_efficient: bool,
    pub device_scale_factor: Option<f64>,
    pub page_scale_factor: Option<f64>,
    pub root_scroll_offset_x: Option<f64>,
    pub root_scroll_offset_y: Option<f64>,
    pub top_controls_visible_height: Option<f64>,
    pub decode_begin_time: Option<TimeTicks>,
    pub decode_end_time: Option<TimeTicks>,
    pub processing_time: Option<TimeDelta>,
    pub rtp_timestamp: Option<f64>,
    pub receive_time: Option<TimeTicks>,
    pub wallclock_frame_duration: Option<TimeDelta>,
    pub maximum_composition_delay_in_frames: Option<i32>,
    pub frame_sequence: Option<u64>,
    pub source_id: Option<u64>,
    pub background_blur: Option<EffectInfo>,
}

impl VideoFrameMetadata {
    /// `VideoFrameMetadata::MergeMetadataFrom`: copies the fields of
    /// `metadata_source` that are set, or that differ from the default.
    pub fn merge_metadata_from(&mut self, metadata_source: &VideoFrameMetadata) {
        let default = VideoFrameMetadata::default();
        merge_optional(
            &mut self.capture_begin_time,
            metadata_source.capture_begin_time,
        );
        merge_optional(&mut self.capture_end_time, metadata_source.capture_end_time);
        self.capture.merge_metadata_from(&metadata_source.capture);
        merge_value(
            &mut self.end_of_stream,
            metadata_source.end_of_stream,
            default.end_of_stream,
        );
        merge_optional(&mut self.frame_duration, metadata_source.frame_duration);
        merge_optional(&mut self.frame_rate, metadata_source.frame_rate);
        merge_value(
            &mut self.interactive_content,
            metadata_source.interactive_content,
            default.interactive_content,
        );
        merge_optional(&mut self.reference_time, metadata_source.reference_time);
        merge_value(
            &mut self.read_lock_fences_enabled,
            metadata_source.read_lock_fences_enabled,
            default.read_lock_fences_enabled,
        );
        merge_optional(&mut self.transformation, metadata_source.transformation);
        merge_value(
            &mut self.in_surface_view,
            metadata_source.in_surface_view,
            default.in_surface_view,
        );
        merge_value(
            &mut self.wants_promotion_hint,
            metadata_source.wants_promotion_hint,
            default.wants_promotion_hint,
        );
        merge_value(
            &mut self.dcomp_surface,
            metadata_source.dcomp_surface,
            default.dcomp_surface,
        );
        merge_value(
            &mut self.protected_video,
            metadata_source.protected_video,
            default.protected_video,
        );
        merge_value(
            &mut self.hw_protected,
            metadata_source.hw_protected,
            default.hw_protected,
        );
        merge_value(
            &mut self.needs_detiling,
            metadata_source.needs_detiling,
            default.needs_detiling,
        );
        merge_optional(
            &mut self.hw_va_protected_session_id,
            metadata_source.hw_va_protected_session_id,
        );
        merge_optional(&mut self.tracking_token, metadata_source.tracking_token);
        merge_value(
            &mut self.power_efficient,
            metadata_source.power_efficient,
            default.power_efficient,
        );
        merge_optional(
            &mut self.device_scale_factor,
            metadata_source.device_scale_factor,
        );
        merge_optional(
            &mut self.page_scale_factor,
            metadata_source.page_scale_factor,
        );
        merge_optional(
            &mut self.root_scroll_offset_x,
            metadata_source.root_scroll_offset_x,
        );
        merge_optional(
            &mut self.root_scroll_offset_y,
            metadata_source.root_scroll_offset_y,
        );
        merge_optional(
            &mut self.top_controls_visible_height,
            metadata_source.top_controls_visible_height,
        );
        merge_optional(
            &mut self.decode_begin_time,
            metadata_source.decode_begin_time,
        );
        merge_optional(&mut self.decode_end_time, metadata_source.decode_end_time);
        merge_optional(&mut self.processing_time, metadata_source.processing_time);
        merge_optional(&mut self.rtp_timestamp, metadata_source.rtp_timestamp);
        merge_optional(&mut self.receive_time, metadata_source.receive_time);
        merge_optional(
            &mut self.wallclock_frame_duration,
            metadata_source.wallclock_frame_duration,
        );
        merge_optional(
            &mut self.maximum_composition_delay_in_frames,
            metadata_source.maximum_composition_delay_in_frames,
        );
        merge_optional(&mut self.frame_sequence, metadata_source.frame_sequence);
        merge_optional(&mut self.source_id, metadata_source.source_id);
        merge_optional(&mut self.background_blur, metadata_source.background_blur);
    }

    /// `VideoFrameMetadata::ClearTextureFrameMetadata`.
    pub fn clear_texture_frame_metadata(&mut self) {
        self.read_lock_fences_enabled = false;
    }
}

/// `MERGE_VALUE_FIELD`: a value field is copied when it differs from the
/// default.
fn merge_value<T: PartialEq + Copy>(field: &mut T, source: T, default: T) {
    if source != default {
        *field = source;
    }
}
