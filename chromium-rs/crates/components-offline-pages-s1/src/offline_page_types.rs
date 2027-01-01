// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_page_types.h`.
//!
//! The callbacks are boxed `FnOnce` values, as the C++ `OnceCallback`s are.
//! The `kMaxValue` entries of the C++ enums are the last variant, and are
//! given as associated constants.

use std::path::Path;

use url_s2::gurl::GURL;

use crate::offline_page_item::OfflinePageItem;
use crate::offline_page_visuals::OfflinePageVisuals;

/// `SavePageResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavePageResult {
    Success = 0,
    Cancelled = 1,
    DeviceFull = 2,
    ContentUnavailable = 3,
    ArchiveCreationFailed = 4,
    StoreFailure = 5,
    AlreadyExists = 6,
    /// Certain pages, i.e. file URL or NTP, will not be saved because these
    /// are already locally accessible.
    Skipped = 7,
    DeprecatedSecurityCertificateError = 8,
    DeprecatedErrorPage = 9,
    DeprecatedInterstitialPage = 10,
    /// Failed to compute digest for the archive file.
    DigestCalculationFailed = 11,
    /// Unable to move the file into a public directory.
    FileMoveFailed = 12,
    /// Unable to add the file to the system download manager.
    AddToDownloadManagerFailed = 13,
    /// Unable to get write permission on public directory.
    StoragePermissionDenied = 14,
    /// The URL from the tab or saved page doesn't match the requested page URL.
    IncorrectUrl = 15,
}

impl SavePageResult {
    /// `SavePageResult::kMaxValue`.
    pub const MAX_VALUE: SavePageResult = SavePageResult::IncorrectUrl;
}

/// `AddPageResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddPageResult {
    Success,
    StoreFailure,
    AlreadyExists,
}

impl AddPageResult {
    /// `AddPageResult::kMaxValue`.
    pub const MAX_VALUE: AddPageResult = AddPageResult::AlreadyExists;
}

/// `DeletePageResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletePageResult {
    Success,
    Cancelled,
    StoreFailure,
    DeviceFailure,
    /// Deprecated. Deleting pages which are not in metadata store would be
    /// returning `Success`. Should not be used anymore.
    DeprecatedNotFound,
}

impl DeletePageResult {
    /// `DeletePageResult::kMaxValue`.
    pub const MAX_VALUE: DeletePageResult = DeletePageResult::DeprecatedNotFound;
}

/// `ShareResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareResult {
    /// Successfully shared.
    Success,
    /// Failed due to no file access permission.
    FileAccessPermissionDenied,
}

/// `VisualsAvailability`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisualsAvailability {
    pub has_thumbnail: bool,
    pub has_favicon: bool,
}

/// `MultipleOfflineIdResult`.
pub type MultipleOfflineIdResult = Vec<i64>;

/// `MultipleOfflinePageItemResult`.
pub type MultipleOfflinePageItemResult = Vec<OfflinePageItem>;

/// `SavePageCallback`.
pub type SavePageCallback = Box<dyn FnOnce(SavePageResult, i64)>;

/// `AddPageCallback`.
pub type AddPageCallback = Box<dyn FnOnce(AddPageResult, i64)>;

/// `DeletePageCallback`.
pub type DeletePageCallback = Box<dyn FnOnce(DeletePageResult)>;

/// `MultipleOfflineIdCallback`.
pub type MultipleOfflineIdCallback = Box<dyn FnOnce(&MultipleOfflineIdResult)>;

/// `SingleOfflinePageItemCallback`: `None` when there is no such page.
pub type SingleOfflinePageItemCallback = Box<dyn FnOnce(Option<&OfflinePageItem>)>;

/// `MultipleOfflinePageItemCallback`.
pub type MultipleOfflinePageItemCallback = Box<dyn FnOnce(&MultipleOfflinePageItemResult)>;

/// `UrlPredicate`.
pub type UrlPredicate = Box<dyn Fn(&GURL) -> bool>;

/// `SizeInBytesCallback`.
pub type SizeInBytesCallback = Box<dyn FnOnce(i64)>;

/// `GetVisualsCallback`: `None` when there are no visuals.
pub type GetVisualsCallback = Box<dyn FnOnce(Option<Box<OfflinePageVisuals>>)>;

/// `CleanupVisualsCallback`.
pub type CleanupVisualsCallback = Box<dyn FnOnce(bool)>;

/// `PublishPageCallback`.
pub type PublishPageCallback = Box<dyn FnOnce(&Path, SavePageResult)>;
