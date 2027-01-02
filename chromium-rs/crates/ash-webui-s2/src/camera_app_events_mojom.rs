// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `ash/webui/camera_app_ui/events_sender.mojom` and of its
//! import `types.mojom`. They are not in `chromium-mojom`, so they are defined
//! here with the values of the mojom files.
//!
//! The C++ code casts these enums to the generated metrics enums by value.
//! Here each enum is cast to `i64` with `as`, which is the same value.

/// `camera_app::mojom::LaunchType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LaunchType {
    #[default]
    Default = 0,
    Assistant = 1,
}

/// `camera_app::mojom::Mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Photo = 0,
    Video = 1,
    Scan = 2,
    Portrait = 3,
}

/// `camera_app::mojom::Facing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Facing {
    #[default]
    Environment = 0,
    User = 1,
    External = 2,
    Unknown = 3,
}

/// `camera_app::mojom::GridType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridType {
    #[default]
    None = 0,
    K3X3 = 1,
    K4X4 = 2,
    Golden = 3,
}

/// `camera_app::mojom::TimerType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimerType {
    #[default]
    None = 0,
    K3Seconds = 1,
    K10Seconds = 2,
}

/// `camera_app::mojom::ShutterType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShutterType {
    #[default]
    Unknown = 0,
    Assistant = 1,
    Keyboard = 2,
    Mouse = 3,
    Touch = 4,
    VolumeKey = 5,
}

/// `camera_app::mojom::Pressure`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pressure {
    #[default]
    Nominal = 0,
    Fair = 1,
    Serious = 2,
    Critical = 3,
}

/// `camera_app::mojom::AndroidIntentResultType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AndroidIntentResultType {
    #[default]
    NotIntent = 0,
    Confirmed = 1,
    Canceled = 2,
}

/// `camera_app::mojom::ResolutionLevel`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResolutionLevel {
    #[default]
    Unknown = 0,
    K4K = 1,
    QuadHD = 2,
    FullHD = 3,
    HD = 4,
    K360P = 5,
    Full = 6,
    Medium = 7,
}

/// `camera_app::mojom::AspectRatioSet`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AspectRatioSet {
    #[default]
    Others = 0,
    K4To3 = 1,
    K16To9 = 2,
    Square = 3,
}

/// `camera_app::mojom::RecordType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordType {
    #[default]
    NotRecording = 0,
    Normal = 1,
    Gif = 2,
    Timelapse = 3,
}

/// `camera_app::mojom::GifResultType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GifResultType {
    #[default]
    NotGif = 0,
    Retake = 1,
    Share = 2,
    Save = 3,
}

/// `camera_app::mojom::DocScanActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DocScanActionType {
    #[default]
    AddPage = 0,
    DeletePage = 1,
    Fix = 2,
}

/// `camera_app::mojom::DocScanResultType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DocScanResultType {
    #[default]
    Cancel = 0,
    SaveAsPdf = 1,
    SaveAsPhoto = 2,
    Share = 3,
}

/// `camera_app::mojom::DocScanFixType`. The mask of the fix types is the sum
/// of these values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DocScanFixType {
    #[default]
    Corner = 1,
    Rotation = 2,
}

/// `camera_app::mojom::LowStorageActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LowStorageActionType {
    #[default]
    ManageStorageAutoStop = 0,
    ManageStorageCannotStart = 1,
    ShowAutoStopDialog = 2,
    ShowCannotStartDialog = 3,
    ShowWarningMessage = 4,
}

/// `camera_app::mojom::BarcodeContentType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarcodeContentType {
    #[default]
    Text = 0,
    Url = 1,
    WiFi = 2,
}

/// `camera_app::mojom::WifiSecurityType` from `types.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WifiSecurityType {
    #[default]
    None = 0,
    Eap = 1,
    Wep = 2,
    Wpa = 3,
}

/// `camera_app::mojom::PerfEventType`. The values skip 8, as the mojom does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PerfEventType {
    #[default]
    CameraSwitching = 0,
    GifCapturePostProcessing = 1,
    LaunchingFromLaunchAppCold = 2,
    LaunchingFromLaunchAppWarm = 3,
    LaunchingFromWindowCreation = 4,
    ModeSwitching = 5,
    PhotoCapturePostProcessingSaving = 6,
    PhotoCaptureShutter = 7,
    PortraitModeCapturePostProcessingSaving = 9,
    TimelapseCapturePostProcessingSaving = 10,
    VideoCapturePostProcessingSaving = 11,
    SnapshotTaking = 12,
    DocumentCapturePostProcessing = 13,
    DocumentPdfSaving = 14,
    OcrScanning = 15,
    GifCaptureSaving = 16,
}

/// `camera_app::mojom::UserBehavior`. The bits of the behaviors mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserBehavior {
    TakeNormalPhoto = 1,
    TakePortraitPhoto = 2,
    ScanBarcode = 4,
    ScanDocument = 8,
    RecordNormalVideo = 16,
    RecordGifVideo = 32,
    RecordTimelapseVideo = 64,
}

/// `camera_app::mojom::OcrEventType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OcrEventType {
    #[default]
    CopyText = 0,
    TextDetected = 1,
}

/// `camera_app::mojom::StartSessionEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartSessionEventParams {
    pub launch_type: LaunchType,
}

/// `camera_app::mojom::PhotoDetails`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhotoDetails {
    pub is_video_snapshot: bool,
}

/// `camera_app::mojom::GifVideoDetails`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GifVideoDetails {
    pub gif_result_type: GifResultType,
}

/// `camera_app::mojom::TimelapseVideoDetails`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelapseVideoDetails {
    pub timelapse_speed: i32,
}

/// `camera_app::mojom::RecordTypeDetails`, a union. The C++ field can be null.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordTypeDetails {
    NormalVideoDetails,
    GifVideoDetails(GifVideoDetails),
    TimelapseVideoDetails(TimelapseVideoDetails),
}

/// `camera_app::mojom::VideoDetails`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoDetails {
    pub is_muted: bool,
    pub fps: i32,
    pub ever_paused: bool,
    pub duration: i32,
    pub record_type_details: Option<RecordTypeDetails>,
}

/// `camera_app::mojom::CaptureDetails`, a union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureDetails {
    PhotoDetails(PhotoDetails),
    VideoDetails(VideoDetails),
}

/// `camera_app::mojom::CaptureEventParams`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptureEventParams {
    pub mode: Mode,
    pub facing: Facing,
    pub is_mirrored: bool,
    pub grid_type: GridType,
    pub timer_type: TimerType,
    pub shutter_type: ShutterType,
    pub android_intent_result_type: AndroidIntentResultType,
    pub is_window_maximized: bool,
    pub is_window_portrait: bool,
    pub resolution_width: i32,
    pub resolution_height: i32,
    pub resolution_level: ResolutionLevel,
    pub aspect_ratio_set: AspectRatioSet,
    pub capture_details: Option<CaptureDetails>,
    pub zoom_ratio: f64,
}

/// `camera_app::mojom::AndroidIntentEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AndroidIntentEventParams {
    pub mode: Mode,
    pub should_handle_result: bool,
    pub should_downscale: bool,
    pub is_secure: bool,
}

/// `camera_app::mojom::OpenPTZPanelEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenPTZPanelEventParams {
    pub support_pan: bool,
    pub support_tilt: bool,
    pub support_zoom: bool,
}

/// `camera_app::mojom::DocScanActionEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocScanActionEventParams {
    pub action_type: DocScanActionType,
}

/// `camera_app::mojom::DocScanResultEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocScanResultEventParams {
    pub result_type: DocScanResultType,
    pub fix_types_mask: u32,
    pub fix_count: i32,
    pub page_count: i32,
}

/// `camera_app::mojom::UsbCameraModule`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsbCameraModule {
    pub id: Option<String>,
}

/// `camera_app::mojom::CameraModule`, a union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CameraModule {
    MipiCamera,
    UsbCamera(UsbCameraModule),
}

/// `camera_app::mojom::OpenCameraEventParams`. The C++ field can be null.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenCameraEventParams {
    pub camera_module: Option<CameraModule>,
}

/// `camera_app::mojom::LowStorageActionEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LowStorageActionEventParams {
    pub action_type: LowStorageActionType,
}

/// `camera_app::mojom::BarcodeDetectedEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BarcodeDetectedEventParams {
    pub content_type: BarcodeContentType,
    pub wifi_security_type: WifiSecurityType,
}

/// `camera_app::mojom::PerfEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PerfEventParams {
    pub event_type: PerfEventType,
    pub duration: i32,
    pub facing: Facing,
    pub resolution_width: i32,
    pub resolution_height: i32,
    pub page_count: u32,
    pub pressure: Pressure,
}

/// `camera_app::mojom::MemoryUsageEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryUsageEventParams {
    pub behaviors_mask: u32,
    pub memory_usage: u64,
}

/// `camera_app::mojom::OcrEventParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OcrEventParams {
    pub event_type: OcrEventType,
    pub is_primary_language: bool,
    pub line_count: u32,
    pub word_count: u32,
}
