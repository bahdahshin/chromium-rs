// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `camera_app_events_sender.rs`, the port of
//! `camera_app_events_sender_unittest.cc`. The expected metrics are the values
//! that the C++ test sets.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::camera_app_events_mojom::{
    AndroidIntentEventParams, AndroidIntentResultType, AspectRatioSet, BarcodeContentType,
    BarcodeDetectedEventParams, CameraModule, CaptureDetails, CaptureEventParams,
    DocScanActionEventParams, DocScanActionType, DocScanFixType, DocScanResultEventParams,
    DocScanResultType, Facing, GifResultType, GifVideoDetails, GridType, LaunchType,
    LowStorageActionEventParams, LowStorageActionType, MemoryUsageEventParams, Mode,
    OcrEventParams, OcrEventType, OpenCameraEventParams, OpenPTZPanelEventParams, PerfEventParams,
    PerfEventType, Pressure, RecordTypeDetails, ResolutionLevel, ShutterType,
    StartSessionEventParams, TimelapseVideoDetails, TimerType, UsbCameraModule, UserBehavior,
    VideoDetails, WifiSecurityType,
};
use crate::camera_app_events_sender::{
    CameraAppEvent, CameraAppEventsSender, MetricValue, StructuredMetricsRecorder,
};

/// `TestStructuredMetricsRecorder`: keeps the events in order.
#[derive(Default)]
struct TestRecorder {
    events: RefCell<Vec<CameraAppEvent>>,
}

impl StructuredMetricsRecorder for TestRecorder {
    fn record(&self, event: CameraAppEvent) {
        self.events.borrow_mut().push(event);
    }
}

const TEST_LANGUAGE: &str = "zh-TW";
/// The 32 bit hash of `TEST_LANGUAGE`.
const TEST_LANGUAGE_VALUE: i64 = -1_735_828_230;

struct Fixture {
    recorder: Rc<TestRecorder>,
    sender: Rc<CameraAppEventsSender>,
}

impl Fixture {
    fn new() -> Self {
        let recorder = Rc::new(TestRecorder::default());
        let sender = CameraAppEventsSender::new(TEST_LANGUAGE.to_string(), recorder.clone());
        Self { recorder, sender }
    }

    fn events(&self) -> Vec<CameraAppEvent> {
        self.recorder.events.borrow().clone()
    }
}

/// The metrics of the expected event, written out as the C++ test sets them.
fn metrics(pairs: &[(&'static str, i64)]) -> BTreeMap<&'static str, MetricValue> {
    pairs
        .iter()
        .map(|(name, value)| (*name, MetricValue::Int(*value)))
        .collect()
}

/// Checks that exactly one event was recorded, with the name and metrics.
fn expect_single(fixture: &Fixture, name: &str, expected: BTreeMap<&'static str, MetricValue>) {
    let events = fixture.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_name, name);
    assert_eq!(events[0].metric_values, expected);
}

#[test]
fn start_session() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_start_session_event(StartSessionEventParams {
            launch_type: LaunchType::Assistant,
        });
    expect_single(
        &fixture,
        "CameraApp_StartSession",
        metrics(&[("LaunchType", 1), ("Language", TEST_LANGUAGE_VALUE)]),
    );
}

#[test]
fn capture() {
    let fixture = Fixture::new();
    let params = CaptureEventParams {
        mode: Mode::Video,
        facing: Facing::External,
        is_mirrored: true,
        grid_type: GridType::Golden,
        timer_type: TimerType::K10Seconds,
        shutter_type: ShutterType::VolumeKey,
        android_intent_result_type: AndroidIntentResultType::Canceled,
        is_window_maximized: true,
        is_window_portrait: true,
        resolution_width: 1080,
        resolution_height: 1920,
        resolution_level: ResolutionLevel::FullHD,
        aspect_ratio_set: AspectRatioSet::K16To9,
        capture_details: Some(CaptureDetails::VideoDetails(VideoDetails {
            is_muted: true,
            fps: 30,
            ever_paused: true,
            duration: 10000,
            record_type_details: Some(RecordTypeDetails::TimelapseVideoDetails(
                TimelapseVideoDetails {
                    timelapse_speed: 10,
                },
            )),
        })),
        zoom_ratio: 1.0,
    };
    fixture.sender.send_capture_event(params);
    let mut expected = metrics(&[
        ("Mode", 1),
        ("Facing", 2),
        ("IsMirrored", 1),
        ("GridType", 3),
        ("TimerType", 2),
        ("ShutterType", 5),
        ("AndroidIntentResultType", 2),
        ("IsWindowMaximized", 1),
        ("IsWindowPortrait", 1),
        ("ResolutionWidth", 1080),
        ("ResolutionHeight", 1920),
        ("ResolutionLevel", 3),
        ("AspectRatioSet", 2),
        ("IsVideoSnapshot", 0),
        ("IsMuted", 1),
        ("Fps", 30),
        ("EverPaused", 1),
        ("Duration", 10000),
        ("RecordType", 3),
        ("GifResultType", 0),
        ("TimelapseSpeed", 10),
    ]);
    expected.insert("ZoomRatio", MetricValue::Double(1.0));
    expect_single(&fixture, "CameraApp_Capture", expected);
}

#[test]
fn capture_gif_and_photo_details_give_defaults_for_the_other_kind() {
    let fixture = Fixture::new();
    let params = CaptureEventParams {
        capture_details: Some(CaptureDetails::VideoDetails(VideoDetails {
            is_muted: false,
            fps: 24,
            ever_paused: false,
            duration: 500,
            record_type_details: Some(RecordTypeDetails::GifVideoDetails(GifVideoDetails {
                gif_result_type: GifResultType::Share,
            })),
        })),
        ..Default::default()
    };
    fixture.sender.send_capture_event(params);
    let events = fixture.events();
    assert_eq!(
        events[0].metric_values.get("RecordType"),
        Some(&MetricValue::Int(2))
    );
    assert_eq!(
        events[0].metric_values.get("GifResultType"),
        Some(&MetricValue::Int(2))
    );
    assert_eq!(
        events[0].metric_values.get("TimelapseSpeed"),
        Some(&MetricValue::Int(0))
    );
    assert_eq!(
        events[0].metric_values.get("IsVideoSnapshot"),
        Some(&MetricValue::Int(0))
    );
}

#[test]
fn android_intent() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_android_intent_event(AndroidIntentEventParams {
            mode: Mode::Video,
            should_handle_result: true,
            should_downscale: true,
            is_secure: true,
        });
    expect_single(
        &fixture,
        "CameraApp_AndroidIntent",
        metrics(&[
            ("Mode", 1),
            ("ShouldHandleResult", 1),
            ("ShouldDownscale", 1),
            ("IsSecure", 1),
        ]),
    );
}

#[test]
fn open_ptz_panel() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_open_ptz_panel_event(OpenPTZPanelEventParams {
            support_pan: true,
            support_tilt: true,
            support_zoom: true,
        });
    expect_single(
        &fixture,
        "CameraApp_OpenPTZPanel",
        metrics(&[("SupportPan", 1), ("SupportTilt", 1), ("SupportZoom", 1)]),
    );
}

#[test]
fn doc_scan_action() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_doc_scan_action_event(DocScanActionEventParams {
            action_type: DocScanActionType::Fix,
        });
    expect_single(
        &fixture,
        "CameraApp_DocScanAction",
        metrics(&[("ActionType", 2)]),
    );
}

#[test]
fn doc_scan_result() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_doc_scan_result_event(DocScanResultEventParams {
            result_type: DocScanResultType::Share,
            fix_types_mask: DocScanFixType::Corner as u32,
            fix_count: 1,
            page_count: 1,
        });
    expect_single(
        &fixture,
        "CameraApp_DocScanResult",
        metrics(&[
            ("ResultType", 3),
            ("FixTypes", 1),
            ("FixCount", 1),
            ("PageCount", 1),
        ]),
    );
}

#[test]
fn open_camera() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_open_camera_event(OpenCameraEventParams {
            camera_module: Some(CameraModule::UsbCamera(UsbCameraModule {
                id: Some("foo:bar".to_string()),
            })),
        });
    let events = fixture.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_name, "CameraApp_OpenCamera");
    assert_eq!(
        events[0].metric_values.get("CameraModuleId"),
        Some(&MetricValue::Str("foo:bar".to_string()))
    );
}

#[test]
fn open_camera_without_usb_id_and_for_mipi() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_open_camera_event(OpenCameraEventParams {
            camera_module: Some(CameraModule::UsbCamera(UsbCameraModule { id: None })),
        });
    fixture
        .sender
        .send_open_camera_event(OpenCameraEventParams {
            camera_module: Some(CameraModule::MipiCamera),
        });
    let events = fixture.events();
    assert_eq!(
        events[0].metric_values.get("CameraModuleId"),
        Some(&MetricValue::Str("others".to_string()))
    );
    assert_eq!(
        events[1].metric_values.get("CameraModuleId"),
        Some(&MetricValue::Str("MIPI".to_string()))
    );
}

#[test]
fn low_storage_action() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_low_storage_action_event(LowStorageActionEventParams {
            action_type: LowStorageActionType::ShowWarningMessage,
        });
    expect_single(
        &fixture,
        "CameraApp_LowStorageAction",
        metrics(&[("ActionType", 4)]),
    );
}

#[test]
fn barcode_detected() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_barcode_detected_event(BarcodeDetectedEventParams {
            content_type: BarcodeContentType::WiFi,
            wifi_security_type: WifiSecurityType::Wpa,
        });
    expect_single(
        &fixture,
        "CameraApp_BarcodeDetected",
        metrics(&[("ContentType", 2), ("WifiSecurityType", 3)]),
    );
}

#[test]
fn perf() {
    let fixture = Fixture::new();
    fixture.sender.send_perf_event(PerfEventParams {
        event_type: PerfEventType::VideoCapturePostProcessingSaving,
        duration: 10000,
        facing: Facing::Unknown,
        resolution_width: 1920,
        resolution_height: 1080,
        page_count: 10,
        pressure: Pressure::Fair,
    });
    expect_single(
        &fixture,
        "CameraApp_Perf",
        metrics(&[
            ("EventType", 11),
            ("Duration", 10000),
            ("Facing", 3),
            ("ResolutionWidth", 1920),
            ("ResolutionHeight", 1080),
            ("PageCount", 10),
            ("Pressure", 1),
        ]),
    );
}

#[test]
fn unsupported_protocol() {
    let fixture = Fixture::new();
    fixture.sender.send_unsupported_protocol_event();
    expect_single(&fixture, "CameraApp_UnsupportedProtocol", BTreeMap::new());
}

#[test]
fn end_session() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_start_session_event(StartSessionEventParams {
            launch_type: LaunchType::Assistant,
        });
    // The end session event is sent when the mojo connection is dropped.
    fixture.sender.on_mojo_disconnected();
    let events = fixture.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].event_name, "CameraApp_StartSession");
    assert_eq!(events[1].event_name, "CameraApp_EndSession");
}

#[test]
fn memory_usage() {
    let fixture = Fixture::new();
    fixture
        .sender
        .send_start_session_event(StartSessionEventParams {
            launch_type: LaunchType::Assistant,
        });
    // The memory usage is brought with the end session event.
    let params = MemoryUsageEventParams {
        behaviors_mask: UserBehavior::RecordTimelapseVideo as u32,
        memory_usage: 10000,
    };
    fixture.sender.update_memory_usage_event_params(params);
    fixture.sender.on_mojo_disconnected();
    let events = fixture.events();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].event_name, "CameraApp_StartSession");
    assert_eq!(events[1].event_name, "CameraApp_EndSession");
    assert_eq!(events[2].event_name, "CameraApp_MemoryUsage");
    assert_eq!(
        events[2].metric_values,
        metrics(&[("Behaviors", 64), ("MemoryUsage", 10000)])
    );
}

#[test]
fn ocr() {
    let fixture = Fixture::new();
    fixture.sender.send_ocr_event(OcrEventParams {
        event_type: OcrEventType::CopyText,
        is_primary_language: true,
        line_count: 10,
        word_count: 20,
    });
    expect_single(
        &fixture,
        "CameraApp_Ocr",
        metrics(&[
            ("EventType", 0),
            ("IsPrimaryLanguage", 1),
            ("LineCount", 10),
            ("WordCount", 20),
        ]),
    );
}

#[test]
fn end_session_without_start_records_nothing() {
    let fixture = Fixture::new();
    fixture.sender.on_mojo_disconnected();
    assert!(fixture.events().is_empty());
}
