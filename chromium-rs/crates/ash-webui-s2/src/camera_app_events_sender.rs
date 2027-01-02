// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/camera_app_ui/camera_app_events_sender.{h,cc}`.
//!
//! The C++ records the events of the Camera app with the generated classes of
//! `components/metrics/structured/structured_events.h`. That header is made at
//! build time from `structured.xml`, which is not in the source tree. So the
//! events are [`CameraAppEvent`]s: the name is the C++ class name, such as
//! `CameraApp_StartSession`, and each metric is named by its C++ setter, such
//! as `LaunchType`. They go to a [`StructuredMetricsRecorder`], which stands in
//! for `StructuredMetricsClient::Record`.
//!
//! The mojo connection is a `ReceiverSet` whose receivers hold a `Weak`
//! reference to the sender, so the sender does not own itself.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::bindings::{self, PendingRemote, ReceiverSet};

use crate::camera_app_events_mojom::{
    AndroidIntentEventParams, BarcodeDetectedEventParams, CameraModule, CaptureDetails,
    CaptureEventParams, DocScanActionEventParams, DocScanResultEventParams, GifResultType,
    LowStorageActionEventParams, MemoryUsageEventParams, OcrEventParams, OpenCameraEventParams,
    OpenPTZPanelEventParams, PerfEventParams, PhotoDetails, RecordType, RecordTypeDetails,
    StartSessionEventParams, VideoDetails,
};

/// A metric value of a [`CameraAppEvent`]. The C++ metrics are `int64_t`,
/// `double` and `std::string`.
#[derive(Clone, Debug, PartialEq)]
pub enum MetricValue {
    Int(i64),
    Double(f64),
    Str(String),
}

/// An event of the Camera app, with its metrics.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraAppEvent {
    /// The C++ class name of the generated event, such as `CameraApp_Capture`.
    pub event_name: &'static str,
    /// The metrics by the C++ setter name without `Set`, such as `Fps`.
    pub metric_values: BTreeMap<&'static str, MetricValue>,
}

impl CameraAppEvent {
    /// An event with no metrics yet.
    pub fn new(event_name: &'static str) -> Self {
        Self {
            event_name,
            metric_values: BTreeMap::new(),
        }
    }

    /// Sets an `int64_t` metric.
    pub fn set_int(mut self, name: &'static str, value: i64) -> Self {
        self.metric_values.insert(name, MetricValue::Int(value));
        self
    }

    /// Sets a `double` metric.
    pub fn set_double(mut self, name: &'static str, value: f64) -> Self {
        self.metric_values.insert(name, MetricValue::Double(value));
        self
    }

    /// Sets a string metric.
    pub fn set_str(mut self, name: &'static str, value: String) -> Self {
        self.metric_values.insert(name, MetricValue::Str(value));
        self
    }
}

/// `metrics::structured::StructuredMetricsClient::Record`: the recorder of the
/// events.
pub trait StructuredMetricsRecorder {
    fn record(&self, event: CameraAppEvent);
}

/// `camera_app::mojom::EventsSender`, the interface of the mojo connection.
pub trait EventsSenderInterface {
    fn send_start_session_event(&self, params: StartSessionEventParams);
    fn send_capture_event(&self, params: CaptureEventParams);
    fn send_android_intent_event(&self, params: AndroidIntentEventParams);
    fn send_open_ptz_panel_event(&self, params: OpenPTZPanelEventParams);
    fn send_doc_scan_action_event(&self, params: DocScanActionEventParams);
    fn send_doc_scan_result_event(&self, params: DocScanResultEventParams);
    fn send_open_camera_event(&self, params: OpenCameraEventParams);
    fn send_low_storage_action_event(&self, params: LowStorageActionEventParams);
    fn send_barcode_detected_event(&self, params: BarcodeDetectedEventParams);
    fn send_perf_event(&self, params: PerfEventParams);
    fn send_unsupported_protocol_event(&self);
    fn update_memory_usage_event_params(&self, params: MemoryUsageEventParams);
    fn send_ocr_event(&self, params: OcrEventParams);
}

/// `base::TimeTicks::Now()`: a monotonic clock that starts at the first call.
fn time_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    TimeTicks::from_origin(TimeDelta::from_secs_f64(start.elapsed().as_secs_f64()))
}

/// `GetPhotoDetails`: the photo details of a capture, if it has them.
fn get_photo_details(params: &CaptureEventParams) -> Option<&PhotoDetails> {
    match &params.capture_details {
        Some(CaptureDetails::PhotoDetails(photo)) => Some(photo),
        _ => None,
    }
}

/// `GetVideoDetails`: the video details of a capture, if it has them.
fn get_video_details(params: &CaptureEventParams) -> Option<&VideoDetails> {
    match &params.capture_details {
        Some(CaptureDetails::VideoDetails(video)) => Some(video),
        _ => None,
    }
}

/// `GetIsVideoSnapshot`.
fn get_is_video_snapshot(params: &CaptureEventParams) -> bool {
    get_photo_details(params).is_some_and(|photo| photo.is_video_snapshot)
}

/// `GetIsMuted`.
fn get_is_muted(params: &CaptureEventParams) -> bool {
    get_video_details(params).is_some_and(|video| video.is_muted)
}

/// `GetFps`.
fn get_fps(params: &CaptureEventParams) -> i32 {
    get_video_details(params).map_or(0, |video| video.fps)
}

/// `GetEverPaused`.
fn get_ever_paused(params: &CaptureEventParams) -> bool {
    get_video_details(params).is_some_and(|video| video.ever_paused)
}

/// `GetDuration`.
fn get_duration(params: &CaptureEventParams) -> i32 {
    get_video_details(params).map_or(0, |video| video.duration)
}

/// `GetRecordType`.
fn get_record_type(params: &CaptureEventParams) -> RecordType {
    let Some(video) = get_video_details(params) else {
        return RecordType::NotRecording;
    };
    match &video.record_type_details {
        None => RecordType::NotRecording,
        Some(RecordTypeDetails::NormalVideoDetails) => RecordType::Normal,
        Some(RecordTypeDetails::GifVideoDetails(_)) => RecordType::Gif,
        Some(RecordTypeDetails::TimelapseVideoDetails(_)) => RecordType::Timelapse,
    }
}

/// `GetGifResultType`.
fn get_gif_result_type(params: &CaptureEventParams) -> GifResultType {
    let Some(video) = get_video_details(params) else {
        return GifResultType::NotGif;
    };
    match &video.record_type_details {
        Some(RecordTypeDetails::GifVideoDetails(gif)) => gif.gif_result_type,
        _ => GifResultType::NotGif,
    }
}

/// `GetTimelapseSpeed`.
fn get_timelapse_speed(params: &CaptureEventParams) -> i32 {
    let Some(video) = get_video_details(params) else {
        return 0;
    };
    match &video.record_type_details {
        Some(RecordTypeDetails::TimelapseVideoDetails(timelapse)) => timelapse.timelapse_speed,
        _ => 0,
    }
}

/// The state that the mojo receivers reach through a `Weak` reference.
pub struct CameraAppEventsSender {
    recorder: Rc<dyn StructuredMetricsRecorder>,
    queue: TaskQueue,
    system_language: String,
    start_time: Cell<Option<TimeTicks>>,
    session_memory_usage: RefCell<Option<MemoryUsageEventParams>>,
    receivers: ReceiverSet<dyn EventsSenderInterface>,
    weak_self: RefCell<Weak<CameraAppEventsSender>>,
}

/// The target of a mojo receiver. It holds a `Weak` reference.
struct ReceiverTarget {
    sender: Weak<CameraAppEventsSender>,
}

impl EventsSenderInterface for ReceiverTarget {
    fn send_start_session_event(&self, params: StartSessionEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_start_session_event(params);
        }
    }
    fn send_capture_event(&self, params: CaptureEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_capture_event(params);
        }
    }
    fn send_android_intent_event(&self, params: AndroidIntentEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_android_intent_event(params);
        }
    }
    fn send_open_ptz_panel_event(&self, params: OpenPTZPanelEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_open_ptz_panel_event(params);
        }
    }
    fn send_doc_scan_action_event(&self, params: DocScanActionEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_doc_scan_action_event(params);
        }
    }
    fn send_doc_scan_result_event(&self, params: DocScanResultEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_doc_scan_result_event(params);
        }
    }
    fn send_open_camera_event(&self, params: OpenCameraEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_open_camera_event(params);
        }
    }
    fn send_low_storage_action_event(&self, params: LowStorageActionEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_low_storage_action_event(params);
        }
    }
    fn send_barcode_detected_event(&self, params: BarcodeDetectedEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_barcode_detected_event(params);
        }
    }
    fn send_perf_event(&self, params: PerfEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_perf_event(params);
        }
    }
    fn send_unsupported_protocol_event(&self) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_unsupported_protocol_event();
        }
    }
    fn update_memory_usage_event_params(&self, params: MemoryUsageEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.update_memory_usage_event_params(params);
        }
    }
    fn send_ocr_event(&self, params: OcrEventParams) {
        if let Some(sender) = self.sender.upgrade() {
            sender.send_ocr_event(params);
        }
    }
}

impl CameraAppEventsSender {
    /// Creates a sender for `system_language` that records with `recorder`.
    /// The sender is shared, since its receivers refer back to it.
    pub fn new(system_language: String, recorder: Rc<dyn StructuredMetricsRecorder>) -> Rc<Self> {
        let sender = Rc::new(Self {
            recorder,
            queue: TaskQueue::default(),
            system_language,
            start_time: Cell::new(None),
            session_memory_usage: RefCell::new(None),
            receivers: ReceiverSet::default(),
            weak_self: RefCell::new(Weak::new()),
        });
        *sender.weak_self.borrow_mut() = Rc::downgrade(&sender);
        // `receivers_.set_disconnect_handler(OnMojoDisconnected)`.
        let weak = Rc::downgrade(&sender);
        sender.receivers.set_disconnect_handler(move |_id| {
            if let Some(sender) = weak.upgrade() {
                sender.on_mojo_disconnected();
            }
        });
        sender
    }

    /// `CreateConnection`: binds a new receiver and returns its remote.
    pub fn create_connection(&self) -> PendingRemote<dyn EventsSenderInterface> {
        let (remote, receiver) = bindings::pipe::<dyn EventsSenderInterface>(&self.queue);
        let target: Rc<dyn EventsSenderInterface> = Rc::new(ReceiverTarget {
            sender: self.weak_self.borrow().clone(),
        });
        self.receivers.add(target, receiver);
        remote
    }

    /// `SendStartSessionEvent`.
    pub fn send_start_session_event(&self, params: StartSessionEventParams) {
        // The language is the 32 bit hash of its name, as `HistogramBase::Sample32`.
        let language = hash_metric_name(&self.system_language) as u32 as i32;
        self.recorder.record(
            CameraAppEvent::new("CameraApp_StartSession")
                .set_int("LaunchType", params.launch_type as i64)
                .set_int("Language", language as i64),
        );
        self.start_time.set(Some(time_ticks_now()));
    }

    /// `SendCaptureEvent`.
    pub fn send_capture_event(&self, params: CaptureEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_Capture")
                .set_int("Mode", params.mode as i64)
                .set_int("Facing", params.facing as i64)
                .set_int("IsMirrored", params.is_mirrored as i64)
                .set_int("GridType", params.grid_type as i64)
                .set_int("TimerType", params.timer_type as i64)
                .set_int("ShutterType", params.shutter_type as i64)
                .set_int(
                    "AndroidIntentResultType",
                    params.android_intent_result_type as i64,
                )
                .set_int("IsWindowMaximized", params.is_window_maximized as i64)
                .set_int("IsWindowPortrait", params.is_window_portrait as i64)
                .set_int("ResolutionWidth", params.resolution_width as i64)
                .set_int("ResolutionHeight", params.resolution_height as i64)
                .set_int("ResolutionLevel", params.resolution_level as i64)
                .set_int("AspectRatioSet", params.aspect_ratio_set as i64)
                .set_int("IsVideoSnapshot", get_is_video_snapshot(&params) as i64)
                .set_int("IsMuted", get_is_muted(&params) as i64)
                .set_int("Fps", get_fps(&params) as i64)
                .set_int("EverPaused", get_ever_paused(&params) as i64)
                .set_int("Duration", get_duration(&params) as i64)
                .set_int("RecordType", get_record_type(&params) as i64)
                .set_int("GifResultType", get_gif_result_type(&params) as i64)
                .set_int("TimelapseSpeed", get_timelapse_speed(&params) as i64)
                .set_double("ZoomRatio", params.zoom_ratio),
        );
    }

    /// `SendAndroidIntentEvent`.
    pub fn send_android_intent_event(&self, params: AndroidIntentEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_AndroidIntent")
                .set_int("Mode", params.mode as i64)
                .set_int("ShouldHandleResult", params.should_handle_result as i64)
                .set_int("ShouldDownscale", params.should_downscale as i64)
                .set_int("IsSecure", params.is_secure as i64),
        );
    }

    /// `SendOpenPTZPanelEvent`.
    pub fn send_open_ptz_panel_event(&self, params: OpenPTZPanelEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_OpenPTZPanel")
                .set_int("SupportPan", params.support_pan as i64)
                .set_int("SupportTilt", params.support_tilt as i64)
                .set_int("SupportZoom", params.support_zoom as i64),
        );
    }

    /// `SendDocScanActionEvent`.
    pub fn send_doc_scan_action_event(&self, params: DocScanActionEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_DocScanAction")
                .set_int("ActionType", params.action_type as i64),
        );
    }

    /// `SendDocScanResultEvent`.
    pub fn send_doc_scan_result_event(&self, params: DocScanResultEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_DocScanResult")
                .set_int("ResultType", params.result_type as i64)
                .set_int("FixTypes", params.fix_types_mask as i64)
                .set_int("FixCount", params.fix_count as i64)
                .set_int("PageCount", params.page_count as i64),
        );
    }

    /// `SendOpenCameraEvent`.
    pub fn send_open_camera_event(&self, params: OpenCameraEventParams) {
        let camera_module_id = match &params.camera_module {
            Some(CameraModule::MipiCamera) => "MIPI".to_string(),
            Some(CameraModule::UsbCamera(usb_camera)) => match &usb_camera.id {
                Some(id) => id.clone(),
                None => "others".to_string(),
            },
            // The C++ has no case for a missing camera module.
            None => unreachable!("Unexpected camera module type"),
        };
        self.recorder.record(
            CameraAppEvent::new("CameraApp_OpenCamera").set_str("CameraModuleId", camera_module_id),
        );
    }

    /// `SendLowStorageActionEvent`.
    pub fn send_low_storage_action_event(&self, params: LowStorageActionEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_LowStorageAction")
                .set_int("ActionType", params.action_type as i64),
        );
    }

    /// `SendBarcodeDetectedEvent`.
    pub fn send_barcode_detected_event(&self, params: BarcodeDetectedEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_BarcodeDetected")
                .set_int("ContentType", params.content_type as i64)
                .set_int("WifiSecurityType", params.wifi_security_type as i64),
        );
    }

    /// `SendPerfEvent`.
    pub fn send_perf_event(&self, params: PerfEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_Perf")
                .set_int("EventType", params.event_type as i64)
                .set_int("Duration", params.duration as i64)
                .set_int("Facing", params.facing as i64)
                .set_int("ResolutionWidth", params.resolution_width as i64)
                .set_int("ResolutionHeight", params.resolution_height as i64)
                .set_int("PageCount", params.page_count as i64)
                .set_int("Pressure", params.pressure as i64),
        );
    }

    /// `SendUnsupportedProtocolEvent`.
    pub fn send_unsupported_protocol_event(&self) {
        self.recorder
            .record(CameraAppEvent::new("CameraApp_UnsupportedProtocol"));
    }

    /// `UpdateMemoryUsageEventParams`: the memory usage is sent with the end
    /// of the session.
    pub fn update_memory_usage_event_params(&self, params: MemoryUsageEventParams) {
        *self.session_memory_usage.borrow_mut() = Some(params);
    }

    /// `SendOcrEvent`.
    pub fn send_ocr_event(&self, params: OcrEventParams) {
        self.recorder.record(
            CameraAppEvent::new("CameraApp_Ocr")
                .set_int("EventType", params.event_type as i64)
                .set_int("LineCount", params.line_count as i64)
                .set_int("WordCount", params.word_count as i64)
                .set_int("IsPrimaryLanguage", params.is_primary_language as i64),
        );
    }

    /// `OnMojoDisconnected`: when the last connection is gone, records the end
    /// of the session and the memory usage.
    pub fn on_mojo_disconnected(&self) {
        if !self.receivers.is_empty() {
            return;
        }
        let Some(start_time) = self.start_time.get() else {
            return;
        };
        let duration = (time_ticks_now() - start_time).in_millis();
        self.recorder
            .record(CameraAppEvent::new("CameraApp_EndSession").set_int("Duration", duration));

        let memory_usage = self.session_memory_usage.borrow().clone();
        let Some(memory_usage) = memory_usage else {
            return;
        };
        self.recorder.record(
            CameraAppEvent::new("CameraApp_MemoryUsage")
                .set_int("Behaviors", memory_usage.behaviors_mask as i64)
                .set_int("MemoryUsage", memory_usage.memory_usage as i64),
        );
    }
}
