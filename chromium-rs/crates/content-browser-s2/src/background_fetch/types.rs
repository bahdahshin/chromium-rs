// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#![allow(non_camel_case_types)]

//! Stand-ins for the Background Fetch mojom types
//! (`third_party/blink/public/mojom/background_fetch/background_fetch.mojom`),
//! which no crate has. They hold the fields that the ported code reads and
//! writes, with the names and the variants of the mojom.

/// `blink::mojom::BackgroundFetchResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BackgroundFetchResult {
    #[default]
    UNSET,
    FAILURE,
    SUCCESS,
}

/// `blink::mojom::BackgroundFetchFailureReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BackgroundFetchFailureReason {
    #[default]
    NONE,
    CANCELLED_FROM_UI,
    CANCELLED_BY_DEVELOPER,
    BAD_STATUS,
    FETCH_ERROR,
    SERVICE_WORKER_UNAVAILABLE,
    QUOTA_EXCEEDED,
    DOWNLOAD_TOTAL_EXCEEDED,
}

/// `blink::mojom::BackgroundFetchRegistrationData`, the fields used here.
///
/// `developer_id` is a byte string (the C++ `std::string` keeps the bytes
/// from storage as they are).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundFetchRegistrationData {
    pub developer_id: Vec<u8>,
    pub upload_total: u64,
    pub uploaded: u64,
    pub download_total: u64,
    pub downloaded: u64,
    pub result: BackgroundFetchResult,
    pub failure_reason: BackgroundFetchFailureReason,
}

/// `blink::mojom::BackgroundFetchOptions`, the fields used here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundFetchOptions {
    pub title: String,
    pub download_total: u64,
}
