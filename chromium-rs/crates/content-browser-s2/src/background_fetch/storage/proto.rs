// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for the `content.proto` messages of
//! `content/browser/background_fetch/background_fetch.proto` that the
//! database helpers read. No crate in `chromium-proto` has them.
//!
//! The proto `bytes` fields keep their bytes (`Vec<u8>`), as the C++ keeps
//! `std::string`.

/// `proto::BackgroundFetchRegistration`, the fields read by the helpers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundFetchRegistration {
    pub developer_id: Vec<u8>,
    pub upload_total: u64,
    pub uploaded: u64,
    pub download_total: u64,
    pub downloaded: u64,
    pub result: ProtoBackgroundFetchResult,
    pub failure_reason: ProtoBackgroundFetchFailureReason,
}

/// `proto::BackgroundFetchRegistration::BackgroundFetchResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProtoBackgroundFetchResult {
    /// `UNSET = 0`, the default value.
    #[default]
    Unset,
    /// `FAILURE = 1`.
    Failure,
    /// `SUCCESS = 2`.
    Success,
}

/// `proto::BackgroundFetchRegistration::BackgroundFetchFailureReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProtoBackgroundFetchFailureReason {
    /// `NONE = 0`, the default value.
    #[default]
    None,
    /// `CANCELLED_FROM_UI = 1`.
    CancelledFromUi,
    /// `CANCELLED_BY_DEVELOPER = 2`.
    CancelledByDeveloper,
    /// `BAD_STATUS = 3`.
    BadStatus,
    /// `FETCH_ERROR = 4`.
    FetchError,
    /// `SERVICE_WORKER_UNAVAILABLE = 5`.
    ServiceWorkerUnavailable,
    /// `QUOTA_EXCEEDED = 6`.
    QuotaExceeded,
    /// `DOWNLOAD_TOTAL_EXCEEDED = 7`.
    DownloadTotalExceeded,
}

/// `proto::BackgroundFetchMetadata`, the fields read by the helpers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundFetchMetadata {
    /// `has_origin()` and `origin()`: the deprecated origin serialization.
    pub origin: Option<String>,
    /// `registration()`; the default message when unset.
    pub registration: BackgroundFetchRegistration,
    /// `has_storage_key()` and `storage_key()`: the serialized storage key.
    pub storage_key: Option<Vec<u8>>,
}
