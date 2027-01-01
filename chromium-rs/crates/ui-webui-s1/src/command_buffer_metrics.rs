// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/public/cpp/gpu/command_buffer_metrics.{h,cc}`.
//!
//! The `UMA_HISTOGRAM_ENUMERATION` calls record into the [`Histograms`] that
//! the caller passes in, instead of the process-wide histograms of C++.

use chromium_base::metrics::Histograms;
use components_viz_s3::context_lost_reason::{get_context_lost_reason, ContextLostReason};
use gpu_command_buffer_s1::constants::error::{ContextLostReason as GpuContextLostReason, Error};

/// The kind of GPU command buffer context that is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextType {
    BrowserCompositor,
    BrowserMainThread,
    BrowserRasterWorker,
    RendererBlinkWorker,
    RendererCompositor,
    RendererMainThread,
    RendererMediaWorker,
    RendererRasterWorker,
    VideoAccelerator,
    VideoCapture,
    VideoTrackRecorder,
    WebCodecsReadback,
    WebGL,
    WebGPU,
    Media,
    Unknown,
    ForTesting,
    XRCompositing,
}

/// Returns the name of `context_type` as it appears in the histogram names.
pub fn context_type_to_string(context_type: ContextType) -> String {
    let name = match context_type {
        ContextType::BrowserCompositor => "BrowserCompositor",
        ContextType::BrowserMainThread => "BrowserMainThread",
        ContextType::BrowserRasterWorker => "BrowserRasterWorker",
        ContextType::RendererBlinkWorker => "RendererBlinkWorker",
        ContextType::RendererCompositor => "RendererCompositor",
        ContextType::RendererMainThread => "RendererMainThread",
        ContextType::RendererMediaWorker => "RendererMediaWorker",
        ContextType::RendererRasterWorker => "RendererRasterWorker",
        ContextType::VideoAccelerator => "VideoAccelerator",
        ContextType::VideoCapture => "VideoCapture",
        ContextType::VideoTrackRecorder => "VideoTrackRecorder",
        ContextType::WebCodecsReadback => "WebCodecsReadback",
        ContextType::WebGL => "WebGL",
        ContextType::WebGPU => "WebGPU",
        ContextType::Media => "Media",
        ContextType::Unknown => "Unknown",
        ContextType::ForTesting => "ForTesting",
        ContextType::XRCompositing => "XRCompositing",
    };
    name.to_string()
}

/// The histogram that records the context lost reasons of `context_type`, or
/// `None` for the testing context, which records nothing.
fn context_lost_histogram(context_type: ContextType) -> Option<&'static str> {
    Some(match context_type {
        ContextType::BrowserCompositor => "GPU.ContextLost.BrowserCompositor",
        ContextType::BrowserMainThread => "GPU.ContextLost.BrowserMainThread",
        ContextType::BrowserRasterWorker => "GPU.ContextLost.BrowserRasterWorker",
        ContextType::RendererBlinkWorker => "GPU.ContextLost.RendererBlinkWorker",
        ContextType::RendererCompositor => "GPU.ContextLost.RendererCompositor",
        ContextType::RendererMainThread => "GPU.ContextLost.RendererMainThread",
        ContextType::RendererMediaWorker => "GPU.ContextLost.RendererMediaWorker",
        ContextType::RendererRasterWorker => "GPU.ContextLost.RendererRasterWorker",
        ContextType::VideoAccelerator => "GPU.ContextLost.VideoAccelerator",
        ContextType::VideoCapture => "GPU.ContextLost.VideoCapture",
        ContextType::VideoTrackRecorder => "GPU.ContextLost.VideoTrackRecorder",
        ContextType::WebCodecsReadback => "GPU.ContextLost.WebCodecsReadback",
        ContextType::WebGL => "GPU.ContextLost.WebGL",
        ContextType::WebGPU => "GPU.ContextLost.WebGPU",
        ContextType::Media => "GPU.ContextLost.Media",
        ContextType::Unknown => "GPU.ContextLost.Unknown",
        ContextType::ForTesting => return None,
        ContextType::XRCompositing => "GPU.ContextLost.XRCompositing",
    })
}

/// Records `reason` in the histogram of `context_type`. The testing context
/// records nothing.
fn record_context_lost(
    histograms: &Histograms,
    context_type: ContextType,
    reason: ContextLostReason,
) {
    if let Some(name) = context_lost_histogram(context_type) {
        histograms.record(name, reason as i64);
    }
}

/// Records that the context of `context_type` failed to initialize.
pub fn uma_record_context_init_failed(histograms: &Histograms, context_type: ContextType) {
    record_context_lost(
        histograms,
        context_type,
        ContextLostReason::ContextInitFailed,
    );
}

/// Records that the context of `context_type` was lost because of `error` and
/// `reason`.
///
/// # Panics
///
/// Panics where [`get_context_lost_reason`] panics.
pub fn uma_record_context_lost(
    histograms: &Histograms,
    context_type: ContextType,
    error: Error,
    reason: GpuContextLostReason,
) {
    let converted_reason = get_context_lost_reason(error, reason);
    record_context_lost(histograms, context_type, converted_reason);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_type_names() {
        assert_eq!(
            context_type_to_string(ContextType::BrowserCompositor),
            "BrowserCompositor"
        );
        assert_eq!(
            context_type_to_string(ContextType::WebCodecsReadback),
            "WebCodecsReadback"
        );
        assert_eq!(context_type_to_string(ContextType::WebGL), "WebGL");
        assert_eq!(context_type_to_string(ContextType::WebGPU), "WebGPU");
        assert_eq!(
            context_type_to_string(ContextType::ForTesting),
            "ForTesting"
        );
        assert_eq!(
            context_type_to_string(ContextType::XRCompositing),
            "XRCompositing"
        );
        assert_eq!(context_type_to_string(ContextType::Unknown), "Unknown");
    }

    #[test]
    fn histogram_names_follow_context_names() {
        for context_type in [
            ContextType::BrowserCompositor,
            ContextType::RendererMediaWorker,
            ContextType::VideoTrackRecorder,
            ContextType::WebCodecsReadback,
            ContextType::Media,
            ContextType::XRCompositing,
        ] {
            let name = context_lost_histogram(context_type).unwrap_or_default();
            assert_eq!(
                name,
                format!("GPU.ContextLost.{}", context_type_to_string(context_type))
            );
        }
        assert_eq!(context_lost_histogram(ContextType::ForTesting), None);
    }

    #[test]
    fn init_failed_records_context_init_failed_value() {
        let histograms = Histograms::default();
        uma_record_context_init_failed(&histograms, ContextType::WebGL);
        assert_eq!(histograms.samples("GPU.ContextLost.WebGL"), vec![0]);
        assert_eq!(histograms.total("GPU.ContextLost.WebGL"), 1);
    }

    #[test]
    fn lost_context_records_converted_reason() {
        let histograms = Histograms::default();
        uma_record_context_lost(
            &histograms,
            ContextType::Media,
            Error::LostContext,
            GpuContextLostReason::Guilty,
        );
        uma_record_context_lost(
            &histograms,
            ContextType::Media,
            Error::InvalidSize,
            GpuContextLostReason::Unknown,
        );
        assert_eq!(histograms.samples("GPU.ContextLost.Media"), vec![7, 2]);
    }

    #[test]
    fn for_testing_records_nothing() {
        let histograms = Histograms::default();
        uma_record_context_init_failed(&histograms, ContextType::ForTesting);
        uma_record_context_lost(
            &histograms,
            ContextType::ForTesting,
            Error::LostContext,
            GpuContextLostReason::MakeCurrentFailed,
        );
        assert_eq!(histograms.total("GPU.ContextLost.ForTesting"), 0);
        assert_eq!(histograms.total("GPU.ContextLost.Unknown"), 0);
    }

    #[test]
    fn unknown_context_records_under_unknown_name() {
        let histograms = Histograms::default();
        uma_record_context_lost(
            &histograms,
            ContextType::Unknown,
            Error::LostContext,
            GpuContextLostReason::GpuChannelLost,
        );
        assert_eq!(histograms.samples("GPU.ContextLost.Unknown"), vec![1]);
    }
}
