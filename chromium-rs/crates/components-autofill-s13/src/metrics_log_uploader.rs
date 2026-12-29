// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/metrics_log_uploader.h`. The class is an interface, so
//! it is a trait. `LogMetadata` is in no crate, so it is an associated type.

use std::rc::Rc;

use chromium_proto::third_party::metrics_proto::reporting_info::ReportingInfo;

/// `metrics::MetricsLogUploader::UploadCallback`. Receives a response code, a
/// net error code, whether the connection was secure, whether the log should
/// be discarded, and the reason for discarding it (empty if none).
pub type UploadCallback = Rc<dyn Fn(i32, i32, bool, bool, &[u8])>;

/// `metrics::MetricsLogUploader::MetricServiceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MetricServiceType {
    Uma = 0,
    Ukm = 1,
    StructuredMetrics = 2,
    Dwa = 3,
    PrivateMetrics = 4,
}

/// `metrics::MetricsLogUploader`.
pub trait MetricsLogUploader {
    /// `metrics::LogMetadata`, which is in no crate.
    type LogMetadata;

    /// `UploadLog()`. `log_hash` is the hex-encoded SHA-1 of the log data
    /// before compression, and `log_signature` is the base64-encoded
    /// HMAC-SHA256 of it. An uploader to a server that does not check them
    /// can ignore them.
    fn upload_log(
        &self,
        compressed_log_data: &[u8],
        log_metadata: &Self::LogMetadata,
        log_hash: &[u8],
        log_signature: &[u8],
        reporting_info: &ReportingInfo,
    );
}
