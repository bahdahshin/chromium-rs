// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history/core/browser/download_row.{h,cc}`.
//!
//! `base::FilePath` is a [`PathBuf`]. A `std::string` that can hold binary data
//! (a serialized proto, a digest, an ETag or a Last-Modified header) is a
//! `Vec<u8>`.

use std::path::PathBuf;

use chromium_base::time::Time;
use url_s2::gurl::GURL;

use crate::download_constants::{DownloadDangerType, DownloadState};
use crate::download_slice_info::DownloadSliceInfo;
use crate::download_types::{DownloadId, DownloadInterruptReason, K_INVALID_DOWNLOAD_ID};

/// `history::DownloadRow`: the information that is stored in the download
/// system's persistent store, or refers to it.
#[derive(Clone, Debug, PartialEq)]
pub struct DownloadRow {
    /// The current path to the download (potentially different from the final
    /// path if the download is in progress or interrupted).
    pub current_path: PathBuf,
    /// The target path where the download goes when it is complete.
    pub target_path: PathBuf,
    /// The URL redirect chain. The front is the URL of the initial request, and
    /// the back is the URL that the data came from. `UpdateDownload()` does not
    /// change it.
    pub url_chain: Vec<GURL>,
    /// The URL that referred us. Not changed by `UpdateDownload()`.
    pub referrer_url: GURL,
    /// The site URL of the site instance that started the download.
    pub site_url: GURL,
    /// The serialized proto of the embedder's data for the site instance.
    pub embedder_download_data: Vec<u8>,
    /// The URL of the tab that started the download, if any. Not changed by
    /// `UpdateDownload()`.
    pub tab_url: GURL,
    /// The referrer of that tab, if any. Not changed by `UpdateDownload()`.
    pub tab_referrer_url: GURL,
    /// The HTTP method of the request. GET is assumed when it was not stored.
    pub http_method: String,
    /// The MIME type of the download, which may come from heuristics.
    pub mime_type: String,
    /// The original MIME type of the download.
    pub original_mime_type: String,
    /// The time when the download started. Not changed by `UpdateDownload()`.
    pub start_time: Time,
    /// The time when the download completed.
    pub end_time: Time,
    /// The contents of the most recently seen ETag header.
    pub etag: Vec<u8>,
    /// The contents of the most recently seen Last-Modified header.
    pub last_modified: Vec<u8>,
    /// The number of bytes received so far.
    pub received_bytes: i64,
    /// The total number of bytes. Not changed by `UpdateDownload()`.
    pub total_bytes: i64,
    /// The current state of the download.
    pub state: DownloadState,
    /// Whether and how the download is dangerous.
    pub danger_type: DownloadDangerType,
    /// The reason the download was interrupted, when `state` is
    /// `Interrupted`.
    pub interrupt_reason: DownloadInterruptReason,
    /// The raw SHA-256 hash of the complete or partial contents. Not hex.
    pub hash: Vec<u8>,
    /// The id of the download in the database. Not changed by
    /// `UpdateDownload()`. Deprecated in favor of `guid` (crbug.com/593020).
    pub id: DownloadId,
    /// The GUID of the download in the database. Not changed by
    /// `UpdateDownload()`.
    pub guid: String,
    /// Whether this download was ever opened from the browser.
    pub opened: bool,
    /// The time when the download was last accessed.
    pub last_access_time: Time,
    /// Whether the download is transient. Transient items are cleaned up after
    /// completion and are not shown in the UI.
    pub transient: bool,
    /// The id and name of the extension that created this download.
    pub by_ext_id: String,
    pub by_ext_name: String,
    /// The id of the web app that created this download.
    pub by_web_app_id: String,
    /// The data slices downloaded so far, ordered by their offset.
    pub download_slice_info: Vec<DownloadSliceInfo>,
}

impl Default for DownloadRow {
    /// The C++ default constructor, with the in-class initializers.
    fn default() -> Self {
        Self {
            current_path: PathBuf::new(),
            target_path: PathBuf::new(),
            url_chain: Vec::new(),
            referrer_url: GURL::default(),
            site_url: GURL::default(),
            embedder_download_data: Vec::new(),
            tab_url: GURL::default(),
            tab_referrer_url: GURL::default(),
            http_method: String::new(),
            mime_type: String::new(),
            original_mime_type: String::new(),
            start_time: Time::default(),
            end_time: Time::default(),
            etag: Vec::new(),
            last_modified: Vec::new(),
            received_bytes: 0,
            total_bytes: 0,
            state: DownloadState::InProgress,
            danger_type: DownloadDangerType::NotDangerous,
            interrupt_reason: 0,
            hash: Vec::new(),
            id: K_INVALID_DOWNLOAD_ID,
            guid: String::new(),
            opened: false,
            last_access_time: Time::default(),
            transient: false,
            by_ext_id: String::new(),
            by_ext_name: String::new(),
            by_web_app_id: String::new(),
            download_slice_info: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_row_has_in_progress_defaults() {
        let row = DownloadRow::default();
        assert_eq!(row.state, DownloadState::InProgress);
        assert_eq!(row.danger_type, DownloadDangerType::NotDangerous);
        assert_eq!(row.id, K_INVALID_DOWNLOAD_ID);
        assert_eq!(row.received_bytes, 0);
        assert_eq!(row.total_bytes, 0);
        assert_eq!(row.interrupt_reason, 0);
        assert!(!row.opened);
        assert!(!row.transient);
        assert!(row.download_slice_info.is_empty());
    }

    #[test]
    fn equality_compares_every_field() {
        let a = DownloadRow::default();
        let mut b = a.clone();
        assert_eq!(a, b);
        b.hash = vec![0xff, 0x00];
        assert_ne!(a, b);
    }
}
