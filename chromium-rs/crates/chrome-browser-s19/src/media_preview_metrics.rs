// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/media_preview/media_preview_metrics.h` and
//! `.cc`.
//!
//! The custom-range histograms record the lower bound of the bucket that the
//! sample falls into, so a sample below the first range is recorded as 0 and a
//! sample above the last range is recorded as the last range. The linear
//! histograms record the sample as given. Their bucket layout is not modelled.

use crate::uma;
use ash_system_s1::video_capture_types::VideoCaptureError;
use chromium_base::time::TimeDelta;

/// `media_preview_metrics::UiLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiLocation {
    PermissionPrompt,
    PageInfo,
}

/// `media_preview_metrics::PreviewType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewType {
    Camera,
    Mic,
    CameraAndMic,
}

/// `media_preview_metrics::Context`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub ui_location: UiLocation,
    pub preview_type: PreviewType,
}

impl Context {
    /// `Context(UiLocation, PreviewType)`.
    pub fn new(ui_location: UiLocation, preview_type: PreviewType) -> Self {
        Self {
            ui_location,
            preview_type,
        }
    }
}

/// `media_preview_metrics::MediaPreviewDeviceSelectionUserAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MediaPreviewDeviceSelectionUserAction {
    NoAction = 0,
    Opened = 1,
    Selection = 2,
}

impl MediaPreviewDeviceSelectionUserAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Selection;
}

const UI_PREFIX: &str = "MediaPreviews.UI.";
const DEVICE_SELECTION: &str = "DeviceSelection.";
const PREVIEW: &str = "Preview.";

/// Duration buckets as powers of 2.
const DURATION_RANGES: [i64; 10] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512];
/// Duration buckets in milliseconds.
const VISIBLE_DURATION_RANGES: [i64; 12] = [
    50, 125, 250, 500, 750, 1000, 1333, 1666, 2000, 2500, 3000, 4000,
];

/// The lower bound of the bucket of `sample`. Ranges are ascending. A sample
/// below the first range is in the underflow bucket, recorded as 0.
fn bucket_lower_bound(ranges: &[i64], sample: i64) -> i64 {
    ranges
        .iter()
        .copied()
        .filter(|&range| range <= sample)
        .max()
        .unwrap_or(0)
}

fn location_string(location: UiLocation) -> &'static str {
    match location {
        UiLocation::PermissionPrompt => "Permissions",
        UiLocation::PageInfo => "PageInfo",
    }
}

fn preview_type_string(context: &Context) -> &'static str {
    match context.preview_type {
        PreviewType::Camera => "Camera",
        PreviewType::Mic => "Mic",
        PreviewType::CameraAndMic => "CameraAndMic",
    }
}

/// `GetUiLocationAndPreviewTypeString`: the preview type must not be both.
fn ui_location_and_preview_type_string(context: &Context) -> String {
    assert_ne!(context.preview_type, PreviewType::CameraAndMic);
    format!(
        "{}.{}",
        location_string(context.ui_location),
        preview_type_string(context)
    )
}

/// `GetUiLocationAndPreviewTypeStringAllowingBoth`: both types are allowed
/// only in the permission prompt.
fn ui_location_and_preview_type_string_allowing_both(context: &Context) -> String {
    if context.preview_type == PreviewType::CameraAndMic {
        assert_eq!(context.ui_location, UiLocation::PermissionPrompt);
    }
    format!(
        "{}.{}",
        location_string(context.ui_location),
        preview_type_string(context)
    )
}

/// `UmaHistogramLinearCounts`. The bucket layout is not modelled: the sample
/// is recorded as given.
fn uma_histogram_linear_counts(
    name: &str,
    sample: i32,
    _minimum: i32,
    _maximum: i32,
    _bucket_count: usize,
) {
    uma::record(name, i64::from(sample));
}

/// `RecordPageInfoNumInUseDevices`.
pub fn record_page_info_num_in_use_devices(context: &Context, devices: i32) {
    assert_eq!(context.ui_location, UiLocation::PageInfo);
    let metric_name = format!(
        "{UI_PREFIX}{}.NumInUseDevices",
        ui_location_and_preview_type_string(context)
    );
    // Exact linear histogram with exclusive_max 5.
    uma::record(&metric_name, i64::from(devices));
}

/// `RecordMediaPreviewDuration`.
pub fn record_media_preview_duration(context: &Context, delta: TimeDelta) {
    let location_plus_type = ui_location_and_preview_type_string_allowing_both(context);
    let metric_name = format!("{UI_PREFIX}{location_plus_type}.Duration");
    uma::record(
        &metric_name,
        bucket_lower_bound(&DURATION_RANGES, delta.in_secs()),
    );
}

/// `RecordDeviceSelectionTotalDevices`.
pub fn record_device_selection_total_devices(context: &Context, devices: i32) {
    let metric_name = format!(
        "{UI_PREFIX}{DEVICE_SELECTION}{}.NumDevices",
        ui_location_and_preview_type_string(context)
    );
    uma::record(&metric_name, i64::from(devices));
}

/// `RecordDeviceSelectionAction`.
pub fn record_device_selection_action(
    context: &Context,
    user_action: MediaPreviewDeviceSelectionUserAction,
) {
    let metric_name = format!(
        "{UI_PREFIX}{DEVICE_SELECTION}{}.Action",
        ui_location_and_preview_type_string(context)
    );
    uma::record(&metric_name, i64::from(user_action as i32));
}

/// `RecordPreviewCameraPixelHeight`.
pub fn record_preview_camera_pixel_height(context: &Context, pixel_height: i32) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{}.Camera.PixelHeight",
        location_string(context.ui_location)
    );
    // This really has 8 buckets for 1-1080, but we have to add 2 for underflow
    // and overflow.
    uma_histogram_linear_counts(&metric_name, pixel_height, 1, 1080, 10);
}

/// `RecordPreviewVideoExpectedFPS`.
pub fn record_preview_video_expected_fps(context: &Context, expected_fps: i32) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.Video.ExpectedFPS",
        location_string(context.ui_location)
    );
    // Exact linear histogram with exclusive_max 61.
    uma::record(&metric_name, i64::from(expected_fps));
}

/// `RecordPreviewVideoActualFPS`.
pub fn record_preview_video_actual_fps(context: &Context, actual_fps: i32) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.Video.ActualFPS",
        location_string(context.ui_location)
    );
    // Exact linear histogram with exclusive_max 61.
    uma::record(&metric_name, i64::from(actual_fps));
}

/// `RecordPreviewVideoFramesRenderedPercent`. The fraction is clamped to
/// 0 to 1 and recorded as a whole percentage.
pub fn record_preview_video_frames_rendered_percent(context: &Context, percent: f32) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.Video.RenderedPercent",
        location_string(context.ui_location)
    );
    // Convert percentage to 0-100 integer.
    let integer_percent = (percent.clamp(0.0, 1.0) * 100.0) as i64;
    uma::record(&metric_name, integer_percent);
}

/// `RecordTotalVisiblePreviewDuration`.
pub fn record_total_visible_preview_duration(context: &Context, delta: TimeDelta) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.Video.TotalVisibleDuration",
        location_string(context.ui_location)
    );
    uma::record(
        &metric_name,
        bucket_lower_bound(&VISIBLE_DURATION_RANGES, delta.in_millis()),
    );
}

/// `RecordTimeToActionWithoutPreview`.
pub fn record_time_to_action_without_preview(context: &Context, delta: TimeDelta) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.Video.TimeToActionWithoutPreview",
        location_string(context.ui_location)
    );
    uma::record(
        &metric_name,
        bucket_lower_bound(&VISIBLE_DURATION_RANGES, delta.in_millis()),
    );
}

/// `RecordPreviewDelayTime`.
pub fn record_preview_delay_time(context: &Context, delta: TimeDelta) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.Video.Delay",
        location_string(context.ui_location)
    );
    uma::record(
        &metric_name,
        bucket_lower_bound(&VISIBLE_DURATION_RANGES, delta.in_millis()),
    );
}

/// `RecordVideoCaptureError`.
pub fn record_video_capture_error(context: &Context, received_error: VideoCaptureError) {
    assert_eq!(context.preview_type, PreviewType::Camera);
    let metric_name = format!(
        "{UI_PREFIX}{PREVIEW}{}.VideoCaptureError",
        location_string(context.ui_location)
    );
    uma::record(&metric_name, i64::from(received_error as i32));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_duration_histogram_permission_prompt() {
        let context = Context::new(UiLocation::PermissionPrompt, PreviewType::CameraAndMic);
        let metric_name = "MediaPreviews.UI.Permissions.CameraAndMic.Duration";
        let histograms = uma::histograms();
        assert_eq!(histograms.total(metric_name), 0);

        // Add one sample to bucket with min_value = 2.
        record_media_preview_duration(&context, TimeDelta::from_secs(3));
        assert_eq!(histograms.total(metric_name), 1);
        assert_eq!(histograms.count(metric_name, 2), 1);

        // Add one sample to bucket with min_value = 0.
        record_media_preview_duration(&context, TimeDelta::from_micros(5340));
        assert_eq!(histograms.total(metric_name), 2);
        assert_eq!(histograms.count(metric_name, 0), 1);
        assert_eq!(histograms.count(metric_name, 2), 1);

        // Add one sample to bucket with min_value = 1.
        record_media_preview_duration(&context, TimeDelta::from_millis(1400));
        assert_eq!(histograms.total(metric_name), 3);
        assert_eq!(histograms.count(metric_name, 0), 1);
        assert_eq!(histograms.count(metric_name, 1), 1);
        assert_eq!(histograms.count(metric_name, 2), 1);
    }

    #[test]
    fn custom_duration_histogram_page_info() {
        let context = Context::new(UiLocation::PageInfo, PreviewType::Camera);
        let metric_name = "MediaPreviews.UI.PageInfo.Camera.Duration";
        let histograms = uma::histograms();
        assert_eq!(histograms.total(metric_name), 0);

        // Add one sample to bucket with min_value = 8.
        record_media_preview_duration(&context, TimeDelta::from_secs(10));
        assert_eq!(histograms.total(metric_name), 1);
        assert_eq!(histograms.count(metric_name, 8), 1);

        // Add one sample to bucket with min_value = 512 (overflow bucket).
        record_media_preview_duration(&context, TimeDelta::from_minutes(10));
        assert_eq!(histograms.total(metric_name), 2);
        assert_eq!(histograms.count(metric_name, 8), 1);
        assert_eq!(histograms.count(metric_name, 512), 1);
    }
}
