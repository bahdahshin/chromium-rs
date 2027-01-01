// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/base/devtools_instrumentation.h` and `.cc`.
//!
//! Most of this file emits trace events for the DevTools timeline. Trace events
//! are not ported. The functions and scopes that only emit them keep their
//! arguments and do nothing. What the C++ records as UMA histograms in
//! `ScopedImageDecodeTask` is ported, and the histogram sink is an argument.

use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::Value;

/// `cc::devtools_instrumentation::internal`.
pub mod internal {
    /// `CategoryName`. The strings are `TRACE_DISABLED_BY_DEFAULT` of the C++,
    /// which adds the prefix `disabled-by-default-`, as
    /// `base/trace_event/builtin_categories.h` documents. The macro itself is
    /// not in the source tree. The strings are used only for trace events, which
    /// are not ported.
    pub struct CategoryName;

    impl CategoryName {
        pub const TIMELINE: &'static str = "disabled-by-default-devtools.timeline";
        pub const TIMELINE_FRAME: &'static str = "disabled-by-default-devtools.timeline.frame";
    }

    pub const DATA: &str = "data";
    pub const FRAME_ID: &str = "frameId";
    pub const LAYER_ID: &str = "layerId";
    pub const LAYER_TREE_ID: &str = "layerTreeId";
    pub const PIXEL_REF_ID: &str = "pixelRefId";
    pub const FRAME_SEQUENCE_NUMBER: &str = "frameSeqId";
    pub const HAS_PARTIAL_UPDATE: &str = "hasPartialUpdate";
    pub const IMAGE_UPLOAD_TASK: &str = "ImageUploadTask";
    pub const IMAGE_DECODE_TASK: &str = "ImageDecodeTask";
    pub const BEGIN_FRAME: &str = "BeginFrame";
    pub const NEEDS_BEGIN_FRAME_CHANGED: &str = "NeedsBeginFrameChanged";
    pub const ACTIVATE_LAYER_TREE: &str = "ActivateLayerTree";
    pub const REQUEST_MAIN_THREAD_FRAME: &str = "RequestMainThreadFrame";
    pub const DROPPED_FRAME: &str = "DroppedFrame";
    pub const BEGIN_MAIN_THREAD_FRAME: &str = "BeginMainThreadFrame";
    pub const DRAW_FRAME: &str = "DrawFrame";
    pub const COMMIT: &str = "Commit";
}

/// `PaintSetup`.
pub const PAINT_SETUP: &str = "PaintSetup";
/// `UpdateLayer`.
pub const UPDATE_LAYER: &str = "UpdateLayer";

/// `ScopedImageTask::ImageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageType {
    Avif,
    Bmp,
    Gif,
    Ico,
    Jpeg,
    Jxl,
    Png,
    WebP,
    Other,
}

/// `ScopedImageTask`: the start time and the metric settings that the image
/// tasks share.
#[derive(Debug)]
pub struct ScopedImageTask {
    suppress_metrics: bool,
    image_type: ImageType,
    start_time: Instant,
    /// `bucket_count_` of the histograms. Not sent to `Histograms`, which only
    /// keeps samples.
    bucket_count: u32,
    /// `hist_min_` of the histograms. Not sent to `Histograms`.
    hist_min: TimeDelta,
    /// `hist_max_` of the histograms. Not sent to `Histograms`.
    hist_max: TimeDelta,
}

impl ScopedImageTask {
    /// Starts the timing of an image task now.
    pub fn new(image_type: ImageType) -> Self {
        Self {
            suppress_metrics: false,
            image_type,
            start_time: Instant::now(),
            bucket_count: 50,
            hist_min: TimeDelta::from_micros(1),
            hist_max: TimeDelta::from_millis(1000),
        }
    }

    /// Prevents logging duration metrics. Used when a task did uninteresting
    /// work or was ended early.
    pub fn suppress_metrics(&mut self) {
        self.suppress_metrics = true;
    }

    /// The image type given to the constructor.
    pub fn image_type(&self) -> ImageType {
        self.image_type
    }

    /// The time since the task started, as a `TimeDelta`.
    fn elapsed(&self) -> TimeDelta {
        let micros = i64::try_from(self.start_time.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeDelta::from_micros(micros)
    }
}

/// `ScopedImageUploadTask`. Its trace event is not ported, and it records no
/// histogram.
#[derive(Debug)]
pub struct ScopedImageUploadTask {
    base: ScopedImageTask,
}

impl ScopedImageUploadTask {
    /// Starts an upload task for the image at `image_ptr`, which is only used
    /// for the trace event.
    pub fn new(_image_ptr: *const (), image_type: ImageType) -> Self {
        Self {
            base: ScopedImageTask::new(image_type),
        }
    }

    /// The common state of the task.
    pub fn base(&self) -> &ScopedImageTask {
        &self.base
    }
}

/// `ScopedImageDecodeTask::DecodeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeType {
    Software,
    Gpu,
}

/// `ScopedImageDecodeTask::TaskType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskType {
    InRaster,
    OutOfRaster,
}

/// `ScopedImageDecodeTask`. When it is dropped it records the duration of the
/// decode in microseconds, by image type, by decode type, and by task type.
#[derive(Debug)]
pub struct ScopedImageDecodeTask {
    base: ScopedImageTask,
    decode_type: DecodeType,
    task_type: TaskType,
    histograms: Histograms,
}

impl ScopedImageDecodeTask {
    /// Starts a decode task. The durations are recorded into `histograms`.
    pub fn new(
        histograms: Histograms,
        _image_ptr: *const (),
        decode_type: DecodeType,
        task_type: TaskType,
        image_type: ImageType,
    ) -> Self {
        Self {
            base: ScopedImageTask::new(image_type),
            decode_type,
            task_type,
            histograms,
        }
    }

    /// The common state of the task.
    pub fn base(&self) -> &ScopedImageTask {
        &self.base
    }
}

impl Drop for ScopedImageDecodeTask {
    fn drop(&mut self) {
        if self.base.suppress_metrics {
            return;
        }
        let duration = self.base.elapsed();
        let histogram_name = match self.base.image_type {
            ImageType::Avif => "Renderer4.ImageDecodeTaskDurationUs.Avif",
            ImageType::Bmp => "Renderer4.ImageDecodeTaskDurationUs.Bmp",
            ImageType::Gif => "Renderer4.ImageDecodeTaskDurationUs.Gif",
            ImageType::Ico => "Renderer4.ImageDecodeTaskDurationUs.Ico",
            ImageType::Jpeg => "Renderer4.ImageDecodeTaskDurationUs.Jpeg",
            ImageType::Jxl => "Renderer4.ImageDecodeTaskDurationUs.Jxl",
            ImageType::Png => "Renderer4.ImageDecodeTaskDurationUs.Png",
            ImageType::WebP => "Renderer4.ImageDecodeTaskDurationUs.WebP",
            ImageType::Other => "Renderer4.ImageDecodeTaskDurationUs.Other",
        };
        record_microsecond_times_uma_by_decode_type(
            &self.histograms,
            histogram_name,
            duration,
            self.base.hist_min,
            self.base.hist_max,
            self.base.bucket_count,
            self.decode_type,
        );
        let task_prefix = match self.task_type {
            TaskType::InRaster => "Renderer4.ImageDecodeTaskDurationUs",
            TaskType::OutOfRaster => "Renderer4.ImageDecodeTaskDurationUs.OutOfRaster",
        };
        record_microsecond_times_uma_by_decode_type(
            &self.histograms,
            task_prefix,
            duration,
            self.base.hist_min,
            self.base.hist_max,
            self.base.bucket_count,
            self.decode_type,
        );
    }
}

/// `RecordMicrosecondTimesUmaByDecodeType`: records `duration` under
/// `prefix.Software` or `prefix.Gpu`. The bucket limits are accepted but not
/// stored, since `Histograms` keeps only the samples.
#[allow(clippy::too_many_arguments)]
fn record_microsecond_times_uma_by_decode_type(
    histograms: &Histograms,
    metric_prefix: &str,
    duration: TimeDelta,
    _min: TimeDelta,
    _max: TimeDelta,
    _bucket_count: u32,
    decode_type: DecodeType,
) {
    let suffix = match decode_type {
        DecodeType::Software => ".Software",
        DecodeType::Gpu => ".Gpu",
    };
    let name = format!("{metric_prefix}{suffix}");
    histograms.record(&name, duration.in_micros());
}

/// `ScopedLayerTreeTask`: a timeline scope. Only its trace event exists, so
/// the scope has no state.
#[derive(Debug)]
pub struct ScopedLayerTreeTask;

impl ScopedLayerTreeTask {
    /// Begins the trace event `event_name` for a layer tree.
    pub fn new(_event_name: &str, _layer_id: i32, _layer_tree_host_id: i32) -> Self {
        Self
    }
}

/// `ScopedCommitTrace`: a trace scope for a commit. It has no state.
#[derive(Debug)]
pub struct ScopedCommitTrace;

impl ScopedCommitTrace {
    /// Begins the commit trace event.
    pub fn new(_layer_tree_host_id: i32, _sequence_number: u64) -> Self {
        Self
    }
}

/// `ScopedLayerObjectTracker`: traces the creation and deletion of a layer.
#[derive(Debug)]
pub struct ScopedLayerObjectTracker {
    layer_id: i32,
}

impl ScopedLayerObjectTracker {
    /// Traces the creation of the layer.
    pub fn new(layer_id: i32) -> Self {
        Self { layer_id }
    }

    /// The id of the traced layer.
    pub fn layer_id(&self) -> i32 {
        self.layer_id
    }
}

/// `DidActivateLayerTree`: traces an activation.
pub fn did_activate_layer_tree(_layer_tree_host_id: i32, _frame_id: i32) {}

/// `DidBeginFrame`: traces the start of a frame.
pub fn did_begin_frame(
    _layer_tree_host_id: i32,
    _begin_frame_timestamp: TimeTicks,
    _sequence_number: u64,
) {
}

/// `DidDrawFrame`: traces the drawing of a frame.
pub fn did_draw_frame(_layer_tree_host_id: i32, _sequence_number: u64) {}

/// `DidRequestMainThreadFrame`: traces a request for a main-thread frame.
pub fn did_request_main_thread_frame(_layer_tree_host_id: i32) {}

/// `DidDropSmoothnessFrame`: traces a frame that was dropped.
pub fn did_drop_smoothness_frame(
    _layer_tree_host_id: i32,
    _dropped_frame_timestamp: TimeTicks,
    _sequence_number: u64,
    _has_partial_update: bool,
) {
}

/// `BeginMainThreadFrameData`: the trace argument of a main-thread frame, a
/// dictionary with `frameId`.
pub fn begin_main_thread_frame_data(frame_id: i32) -> Value {
    let mut dict = chromium_base::value::Dict::new();
    dict.insert(String::from("frameId"), Value::Int(frame_id));
    Value::Dict(dict)
}

/// `WillBeginMainThreadFrame`: traces the start of a main-thread frame.
pub fn will_begin_main_thread_frame(_layer_tree_host_id: i32, _frame_id: i32) {}

/// `NeedsBeginFrameData`: the trace argument of a change of the BeginFrame
/// need, a dictionary with `needsBeginFrame` set to 1 or 0.
pub fn needs_begin_frame_data(needs_begin_frame: bool) -> Value {
    let mut dict = chromium_base::value::Dict::new();
    dict.insert(
        String::from("needsBeginFrame"),
        Value::Int(i32::from(needs_begin_frame)),
    );
    Value::Dict(dict)
}

/// `NeedsBeginFrameChanged`: traces a change of the BeginFrame need.
pub fn needs_begin_frame_changed(_layer_tree_host_id: i32, _new_value: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_name(image_type: &str) -> String {
        format!("Renderer4.ImageDecodeTaskDurationUs.{image_type}")
    }

    #[test]
    fn category_and_string_constants() {
        assert_eq!("data", internal::DATA);
        assert_eq!("frameSeqId", internal::FRAME_SEQUENCE_NUMBER);
        assert_eq!("ImageDecodeTask", internal::IMAGE_DECODE_TASK);
        assert_eq!("Commit", internal::COMMIT);
        assert_eq!("PaintSetup", PAINT_SETUP);
        assert_eq!("UpdateLayer", UPDATE_LAYER);
        assert_eq!(
            "disabled-by-default-devtools.timeline",
            internal::CategoryName::TIMELINE
        );
    }

    #[test]
    fn decode_task_records_by_image_and_task_type() {
        let histograms = Histograms::default();
        {
            let _task = ScopedImageDecodeTask::new(
                histograms.clone(),
                std::ptr::null(),
                DecodeType::Software,
                TaskType::InRaster,
                ImageType::Png,
            );
        }
        assert_eq!(1, histograms.total(&decode_name("Png.Software")));
        assert_eq!(
            1,
            histograms.total("Renderer4.ImageDecodeTaskDurationUs.Software")
        );
        assert_eq!(
            0,
            histograms.total("Renderer4.ImageDecodeTaskDurationUs.Gpu")
        );
        assert_eq!(0, histograms.total(&decode_name("Jpeg.Software")));
    }

    #[test]
    fn out_of_raster_gpu_decode_uses_its_own_prefix() {
        let histograms = Histograms::default();
        {
            let _task = ScopedImageDecodeTask::new(
                histograms.clone(),
                std::ptr::null(),
                DecodeType::Gpu,
                TaskType::OutOfRaster,
                ImageType::WebP,
            );
        }
        assert_eq!(1, histograms.total(&decode_name("WebP.Gpu")));
        assert_eq!(
            1,
            histograms.total("Renderer4.ImageDecodeTaskDurationUs.OutOfRaster.Gpu")
        );
        assert_eq!(
            0,
            histograms.total("Renderer4.ImageDecodeTaskDurationUs.Gpu")
        );
    }

    #[test]
    fn every_image_type_has_its_own_name() {
        let cases = [
            (ImageType::Avif, "Avif"),
            (ImageType::Bmp, "Bmp"),
            (ImageType::Gif, "Gif"),
            (ImageType::Ico, "Ico"),
            (ImageType::Jpeg, "Jpeg"),
            (ImageType::Jxl, "Jxl"),
            (ImageType::Png, "Png"),
            (ImageType::WebP, "WebP"),
            (ImageType::Other, "Other"),
        ];
        for (image_type, name) in cases {
            let histograms = Histograms::default();
            {
                let _task = ScopedImageDecodeTask::new(
                    histograms.clone(),
                    std::ptr::null(),
                    DecodeType::Software,
                    TaskType::InRaster,
                    image_type,
                );
            }
            assert_eq!(
                1,
                histograms.total(&decode_name(&format!("{name}.Software")))
            );
        }
    }

    #[test]
    fn suppressed_decode_task_records_nothing() {
        let histograms = Histograms::default();
        {
            let mut task = ScopedImageDecodeTask::new(
                histograms.clone(),
                std::ptr::null(),
                DecodeType::Software,
                TaskType::InRaster,
                ImageType::Gif,
            );
            task.base.suppress_metrics();
        }
        assert_eq!(0, histograms.total(&decode_name("Gif.Software")));
        assert_eq!(
            0,
            histograms.total("Renderer4.ImageDecodeTaskDurationUs.Software")
        );
    }

    #[test]
    fn upload_task_records_no_histogram() {
        let task = ScopedImageUploadTask::new(std::ptr::null(), ImageType::Jxl);
        assert_eq!(ImageType::Jxl, task.base().image_type());
        assert!(!task.base().suppress_metrics);
    }

    #[test]
    fn image_task_defaults_match_the_cc_constants() {
        let task = ScopedImageTask::new(ImageType::Other);
        assert_eq!(50, task.bucket_count);
        assert_eq!(TimeDelta::from_micros(1), task.hist_min);
        assert_eq!(TimeDelta::from_millis(1000), task.hist_max);
        assert!(!task.suppress_metrics);
    }

    #[test]
    fn frame_data_values() {
        match begin_main_thread_frame_data(42) {
            Value::Dict(dict) => assert_eq!(Some(&Value::Int(42)), dict.get("frameId")),
            _ => panic!("expected a dictionary"),
        }
        match needs_begin_frame_data(true) {
            Value::Dict(dict) => assert_eq!(Some(&Value::Int(1)), dict.get("needsBeginFrame")),
            _ => panic!("expected a dictionary"),
        }
        match needs_begin_frame_data(false) {
            Value::Dict(dict) => assert_eq!(Some(&Value::Int(0)), dict.get("needsBeginFrame")),
            _ => panic!("expected a dictionary"),
        }
    }

    #[test]
    fn layer_object_tracker_keeps_its_layer() {
        assert_eq!(7, ScopedLayerObjectTracker::new(7).layer_id());
        let _scope = ScopedLayerTreeTask::new("Paint", 1, 2);
        let _commit = ScopedCommitTrace::new(3, 4);
        did_activate_layer_tree(1, 2);
        did_begin_frame(1, TimeTicks::default(), 3);
        did_draw_frame(1, 3);
        did_request_main_thread_frame(1);
        did_drop_smoothness_frame(1, TimeTicks::default(), 3, true);
        will_begin_main_thread_frame(1, 2);
        needs_begin_frame_changed(1, true);
    }
}
