// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Uploads of incident reports. Port of
//! `chrome/browser/safe_browsing/incident_reporting/incident_report_uploader.{h,cc}`.
//!
//! The C++ class is the abstract base of the uploaders. It keeps the callback
//! that returns the result. The uploads themselves are in the subclasses, which
//! are not in this slice.

use chromium_proto::components::safe_browsing::core::common::proto::csd::ClientIncidentResponse;

/// `IncidentReportUploader::Result`. The values are used for UMA and must not
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UploadResult {
    /// A response was received.
    UploadSuccess = 0,
    /// The request was suppressed.
    UploadSuppressed = 1,
    /// The request was invalid.
    UploadInvalidRequest = 2,
    /// The upload was cancelled.
    UploadCancelled = 3,
    /// Upload failed.
    UploadRequestFailed = 4,
    /// The response was not recognized.
    UploadInvalidResponse = 5,
    /// No last download was found.
    UploadNoDownload = 6,
}

/// `IncidentReportUploader::NUM_UPLOAD_RESULTS`.
pub const NUM_UPLOAD_RESULTS: i32 = 7;

/// The callback that receives the result of an upload, and the response if
/// there is one (`OnResultCallback`).
pub type OnResultCallback = Box<dyn FnOnce(UploadResult, Option<Box<ClientIncidentResponse>>)>;

/// Base of the uploaders. The callback is run by the subclass, once, and is
/// then taken: `take_callback` returns `None` after that.
pub struct IncidentReportUploader {
    /// The callback by which results are returned.
    callback: Option<OnResultCallback>,
}

impl IncidentReportUploader {
    /// `IncidentReportUploader(OnResultCallback callback)`.
    pub fn new(callback: OnResultCallback) -> Self {
        Self {
            callback: Some(callback),
        }
    }

    /// Takes the callback, so that a subclass can run it.
    pub fn take_callback(&mut self) -> Option<OnResultCallback> {
        self.callback.take()
    }
}
