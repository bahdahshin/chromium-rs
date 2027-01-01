// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/media/media_stream_metrics.{h,cc}`.
//!
//! The blink enums `MediaStreamType`, `MediaStreamRequestType` and
//! `MediaStreamRequestResult` are defined in
//! `third_party/blink/public/mojom/mediastream/media_stream.mojom` and
//! `third_party/blink/public/common/mediastream/media_stream_request.h`, which
//! `chromium-mojom` does not generate. The variants that the C++ code names are
//! defined here, with the C++ names. `MediaStreamRequestResult` is passed to the
//! functions as the number that the C++ enum holds.

use chromium_base::metrics::Histograms;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;

/// `blink::mojom::MediaStreamType`, for the variants that this file names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum MediaStreamType {
    GUM_DESKTOP_VIDEO_CAPTURE,
    DISPLAY_VIDEO_CAPTURE,
    DISPLAY_VIDEO_CAPTURE_SET,
    DEVICE_VIDEO_CAPTURE,
    /// Any other value. The C++ switches have a `default:` for these.
    Other,
}

/// `blink::MediaStreamRequestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum MediaStreamRequestType {
    MEDIA_DEVICE_UPDATE,
    MEDIA_DEVICE_ACCESS,
    MEDIA_GENERATE_STREAM,
    MEDIA_GET_OPEN_DEVICE,
}

/// Name of the `Media.MediaStreamManager.DesktopVideoDeviceUpdate4` histogram.
const DESKTOP_VIDEO_DEVICE_UPDATE_HISTOGRAM: &str =
    "Media.MediaStreamManager.DesktopVideoDeviceUpdate4";
/// Name of the `Media.MediaStreamManager.DisplayVideoDeviceUpdate4` histogram.
const DISPLAY_VIDEO_DEVICE_UPDATE_HISTOGRAM: &str =
    "Media.MediaStreamManager.DisplayVideoDeviceUpdate4";

/// `RecordMediaDeviceUpdateResponseMetric`. `result` is the value of the
/// `MediaStreamRequestResult` enum.
fn record_media_device_update_response_metric(
    histograms: &Histograms,
    video_type: MediaStreamType,
    result: i64,
) {
    match video_type {
        MediaStreamType::GUM_DESKTOP_VIDEO_CAPTURE => {
            histograms.record(DESKTOP_VIDEO_DEVICE_UPDATE_HISTOGRAM, result);
        }
        MediaStreamType::DISPLAY_VIDEO_CAPTURE | MediaStreamType::DISPLAY_VIDEO_CAPTURE_SET => {
            histograms.record(DISPLAY_VIDEO_DEVICE_UPDATE_HISTOGRAM, result);
        }
        MediaStreamType::DEVICE_VIDEO_CAPTURE | MediaStreamType::Other => {}
    }
}

/// `RecordMediaStreamRequestResponseMetric`: records the UMA enumeration of
/// the result for device updates. The other request types are not recorded.
pub fn record_media_stream_request_response_metric(
    histograms: &Histograms,
    video_type: MediaStreamType,
    request_type: MediaStreamRequestType,
    result: i64,
) {
    match request_type {
        MediaStreamRequestType::MEDIA_DEVICE_UPDATE => {
            record_media_device_update_response_metric(histograms, video_type, result);
        }
        MediaStreamRequestType::MEDIA_DEVICE_ACCESS
        | MediaStreamRequestType::MEDIA_GENERATE_STREAM
        | MediaStreamRequestType::MEDIA_GET_OPEN_DEVICE => {}
    }
}

/// The condition of [`record_media_stream_request_response_ukm`]: only a
/// generated stream of a device video capture is recorded.
fn should_record_generate_stream_ukm(
    video_type: MediaStreamType,
    request_type: MediaStreamRequestType,
) -> bool {
    video_type == MediaStreamType::DEVICE_VIDEO_CAPTURE
        && request_type == MediaStreamRequestType::MEDIA_GENERATE_STREAM
}

/// `RecordMediaStreamRequestResponseUKM`: for a generated stream of a device
/// video capture, records the result in the `MediaStream.Device` event. The
/// recorder is `ukm::UkmRecorder::Get()` in the C++ code, which may be null.
pub fn record_media_stream_request_response_ukm(
    ukm_source_id: SourceId,
    video_type: MediaStreamType,
    request_type: MediaStreamRequestType,
    result: i64,
    recorder: Option<&dyn UkmRecorder>,
) {
    if should_record_generate_stream_ukm(video_type, request_type) {
        let mut builder = UkmEntryBuilder::new(ukm_source_id, "MediaStream.Device");
        builder
            .set_metric("VideoCaptureGenerateStreamResult3", result)
            .record(recorder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_device_update_is_recorded_in_its_histogram() {
        let histograms = Histograms::default();
        record_media_stream_request_response_metric(
            &histograms,
            MediaStreamType::GUM_DESKTOP_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_DEVICE_UPDATE,
            3,
        );
        assert_eq!(
            histograms.samples(DESKTOP_VIDEO_DEVICE_UPDATE_HISTOGRAM),
            vec![3]
        );
        assert_eq!(histograms.total(DISPLAY_VIDEO_DEVICE_UPDATE_HISTOGRAM), 0);
    }

    #[test]
    fn display_device_update_is_recorded_for_both_display_types() {
        let histograms = Histograms::default();
        for video_type in [
            MediaStreamType::DISPLAY_VIDEO_CAPTURE,
            MediaStreamType::DISPLAY_VIDEO_CAPTURE_SET,
        ] {
            record_media_stream_request_response_metric(
                &histograms,
                video_type,
                MediaStreamRequestType::MEDIA_DEVICE_UPDATE,
                5,
            );
        }
        assert_eq!(
            histograms.samples(DISPLAY_VIDEO_DEVICE_UPDATE_HISTOGRAM),
            vec![5, 5]
        );
    }

    #[test]
    fn other_requests_and_types_record_nothing() {
        let histograms = Histograms::default();
        record_media_stream_request_response_metric(
            &histograms,
            MediaStreamType::DEVICE_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_DEVICE_UPDATE,
            1,
        );
        record_media_stream_request_response_metric(
            &histograms,
            MediaStreamType::GUM_DESKTOP_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_GENERATE_STREAM,
            1,
        );
        assert_eq!(histograms.total(DESKTOP_VIDEO_DEVICE_UPDATE_HISTOGRAM), 0);
        assert_eq!(histograms.total(DISPLAY_VIDEO_DEVICE_UPDATE_HISTOGRAM), 0);
    }

    #[test]
    fn ukm_is_recorded_only_for_device_capture_generating_a_stream() {
        assert!(should_record_generate_stream_ukm(
            MediaStreamType::DEVICE_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_GENERATE_STREAM,
        ));
        assert!(!should_record_generate_stream_ukm(
            MediaStreamType::GUM_DESKTOP_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_GENERATE_STREAM,
        ));
        assert!(!should_record_generate_stream_ukm(
            MediaStreamType::DEVICE_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_DEVICE_UPDATE,
        ));
        // Without a recorder the call must still be safe.
        record_media_stream_request_response_ukm(
            42,
            MediaStreamType::DEVICE_VIDEO_CAPTURE,
            MediaStreamRequestType::MEDIA_GENERATE_STREAM,
            9,
            None,
        );
    }
}
