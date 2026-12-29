// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/uploader.h. The implementation of the
//! uploader and its static functions are in uploader.cc, which is not in this
//! slice: `Create` and `GetURLRequestUploadDepth` are in `Support`, and the
//! caller passes a finished uploader to the monitor.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use net_base_s4::isolation_info::IsolationInfo;
use url_s2::gurl::GURL;

/// The outcome of one upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadStatus {
    Failure,
    Success,
    RetryAfter,
}

/// `DomainReliabilityUploader::UploadResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UploadResult {
    pub status: UploadStatus,
    pub retry_after: TimeDelta,
}

impl UploadResult {
    pub fn is_success(&self) -> bool {
        self.status == UploadStatus::Success
    }

    pub fn is_failure(&self) -> bool {
        self.status == UploadStatus::Failure
    }

    pub fn is_retry_after(&self) -> bool {
        self.status == UploadStatus::RetryAfter
    }
}

/// `DomainReliabilityUploader::UploadCallback`.
pub type UploadCallback = Box<dyn FnOnce(&UploadResult)>;

/// Uploads reports. Implementations are provided by the caller.
pub trait DomainReliabilityUploader {
    /// Uploads `report_json` to `upload_url` and calls `callback` when the
    /// upload has either completed or failed.
    fn upload_report(
        &mut self,
        report_json: &str,
        max_beacon_depth: i32,
        upload_url: &GURL,
        isolation_info: &IsolationInfo,
        callback: UploadCallback,
    );

    /// Shuts the uploader down prior to destruction.
    fn shutdown(&mut self);

    /// Sets whether the uploader discards uploads but pretends they succeeded.
    fn set_discard_uploads(&mut self, discard_uploads: bool);

    /// The number of uploads discarded after `set_discard_uploads(true)`.
    fn get_discarded_upload_count(&self) -> i32;
}

/// An uploader shared by the contexts of one monitor.
pub type SharedUploader = Rc<RefCell<Box<dyn DomainReliabilityUploader>>>;
