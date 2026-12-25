// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_uploader.h`.
//!
//! [`ReportingUploader::create`] of C++ is not ported here. It needs a
//! `URLRequestContext` and the uploader implementation, which are not in this
//! crate.

use std::rc::Rc;

use net_base_s4::isolation_info::IsolationInfo;
use net_url_request_s3::url_request_job::URLRequest;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The outcome of an upload, from the response to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The reports were accepted.
    Success,
    /// The endpoint should be removed from the cache.
    RemoveEndpoint,
    /// The upload failed.
    Failure,
}

/// Called with the outcome when an upload completes.
pub type UploadCallback = Box<dyn FnOnce(Outcome)>;

/// Called before a payload request starts, and when it follows a redirect, with
/// the URL of the next hop. The request is given so that headers that are not
/// allowed for that URL can be removed.
pub type PrepareUploadRequestCallback = Rc<dyn Fn(&GURL, &mut dyn URLRequest)>;

/// Uploads already-serialized reports and converts responses to one of the
/// specified outcomes.
pub trait ReportingUploader {
    /// Starts to upload the reports in `json` to `url`. Calls `callback` when
    /// complete, whether successful or not.
    ///
    /// All reports in `json` describe requests to the origin `report_origin`.
    /// Credentials may be sent if `eligible_for_credentials` is true. Embedded
    /// URL credentials are never used.
    #[allow(clippy::too_many_arguments)]
    fn start_upload(
        &mut self,
        report_origin: &Origin,
        url: &GURL,
        isolation_info: &IsolationInfo,
        json: &[u8],
        max_depth: i32,
        eligible_for_credentials: bool,
        callback: UploadCallback,
    );

    /// Cancels pending uploads.
    fn on_shutdown(&mut self);

    /// The number of uploads in progress.
    fn get_pending_upload_count_for_testing(&self) -> usize;
}
