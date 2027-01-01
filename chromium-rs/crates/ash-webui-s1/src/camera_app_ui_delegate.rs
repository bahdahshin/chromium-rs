// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/camera_app_ui/camera_app_ui_delegate.h`: the interfaces
//! [`ProgressivePdf`] and [`CameraAppUIDelegate`], with their types.
//!
//! This header has no `.cc`: the browser code that implements the delegate is
//! not in any slice. Classes that the C++ only names are associated types:
//! `content::WebContents` and `content::WebUIDataSource` (content-public-s3 has
//! only the trait of the first), `camera_app::mojom::OcrResult` and the pending
//! receiver of `camera_app::mojom::PdfBuilder`, which have no crate yet.

use std::path::PathBuf;

use ui_gfx_s1::image::Image;

/// `ash::ProgressivePdf`: a PDF that pages are added to and deleted from.
pub trait ProgressivePdf {
    /// `NewPage`: adds a new page to the PDF at `page_index`. If a page at
    /// `page_index` already exists, it is replaced.
    fn new_page(&mut self, jpg: &[u8], page_index: u32);

    /// `DeletePage`: deletes the page of the PDF at `page_index`.
    fn delete_page(&mut self, page_index: u32);

    /// `Save`: calls `callback` with the PDF produced by the preceding
    /// operations.
    fn save(&mut self, callback: Box<dyn FnOnce(Vec<u8>)>);
}

/// `CameraAppUIDelegate::FileMonitorResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileMonitorResult {
    /// The file is deleted.
    Deleted = 0,
    /// The request is canceled since there is another monitor request.
    Canceled = 1,
    /// Fails to monitor the file due to errors.
    Error = 2,
}

/// `CameraAppUIDelegate::StorageMonitorStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageMonitorStatus {
    /// Storage has enough space to operate CCA functions.
    Normal = 0,
    /// Storage is getting low, display warning to users.
    Low = 1,
    /// Storage is almost full. Should stop ongoing recording and don't allow
    /// new recording.
    CriticallyLow = 2,
    /// Monitoring got canceled since there is another monitor request.
    Canceled = 3,
    /// Monitoring get errors.
    Error = 4,
}

/// `CameraAppUIDelegate::WifiConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiConfig {
    pub ssid: String,
    pub security: String,
    pub password: Option<String>,
    pub eap_method: Option<String>,
    pub eap_phase2_method: Option<String>,
    pub eap_identity: Option<String>,
    pub eap_anonymous_identity: Option<String>,
}

/// `ash::CameraAppUIDelegate`: exposes browser functionality from //chrome to
/// the camera app ui page handler.
pub trait CameraAppUIDelegate {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::WebUIDataSource`.
    type WebUiDataSource: ?Sized;
    /// `camera_app::mojom::OcrResultPtr`, the result of `PerformOcr`.
    type OcrResult;
    /// `mojo::PendingReceiver<camera_app::mojom::PdfBuilder>`.
    type PdfBuilderReceiver;

    /// `PopulateLoadTimeData`: adds load time data into `source`.
    fn populate_load_time_data(&self, source: &mut Self::WebUiDataSource);

    /// `IsMetricsAndCrashReportingEnabled`: whether the logging consent option
    /// is enabled.
    fn is_metrics_and_crash_reporting_enabled(&self) -> bool;

    /// `OpenFileInGallery`: opens the file in the Downloads folder by its
    /// `name` in gallery.
    fn open_file_in_gallery(&self, name: &str);

    /// `OpenFeedbackDialog`: opens the native chrome feedback dialog scoped to
    /// chrome://camera-app, with `placeholder` in the description field.
    fn open_feedback_dialog(&self, placeholder: &str);

    /// `GetFilePathInArcByName`: the file path in the ARC file system.
    fn get_file_path_in_arc_by_name(&self, name: &str) -> String;

    /// `OpenDevToolsWindow`: opens the dev tools window.
    fn open_dev_tools_window(&self, web_contents: &Self::WebContents);

    /// `MonitorFileDeletion`: `callback` is called when the file is deleted,
    /// when the monitor is canceled, or when an error occurs.
    fn monitor_file_deletion(&self, name: &str, callback: Box<dyn FnOnce(FileMonitorResult)>);

    /// `UploadFile`: uploads the file to the cloud. `callback` is called with
    /// true if the upload is successful.
    fn upload_file(&self, name: &str, thumbnail: &Image, callback: Box<dyn FnOnce(bool)>);

    /// `MaybeTriggerSurvey`: triggers the HaTS survey if all the conditions
    /// match.
    fn maybe_trigger_survey(&self);

    /// `StartStorageMonitor`: `monitor_callback` is called at the start and
    /// every time the status changes.
    fn start_storage_monitor(&self, monitor_callback: Box<dyn Fn(StorageMonitorStatus)>);

    /// `StopStorageMonitor`: stops ongoing storage monitoring, if there is
    /// one. Does nothing otherwise.
    fn stop_storage_monitor(&self);

    /// `OpenStorageManagement`: opens the "Storage management" page in the
    /// system's Settings app.
    fn open_storage_management(&self);

    /// `GetFilePathByName`: the file path by its `name`.
    fn get_file_path_by_name(&self, name: &str) -> PathBuf;

    /// `OpenWifiDialog`: opens a Wi-Fi connection dialog.
    fn open_wifi_dialog(&self, wifi_config: WifiConfig);

    /// `GetSystemLanguage`: the system language of the current profile.
    fn get_system_language(&self) -> String;

    /// `RenderPdfAsJpeg`: calls `callback` with the first page of `pdf` as a
    /// JPEG.
    fn render_pdf_as_jpeg(&self, pdf: &[u8], callback: Box<dyn FnOnce(Vec<u8>)>);

    /// `PerformOcr`: calls `callback` with the OCR result of the image.
    fn perform_ocr(&self, jpeg_data: &[u8], callback: Box<dyn FnOnce(Self::OcrResult)>);

    /// `CreatePdfBuilder`: creates a PDF with operations to add and delete
    /// pages, and to save the searchified PDF.
    fn create_pdf_builder(&self, receiver: Self::PdfBuilderReceiver);
}
