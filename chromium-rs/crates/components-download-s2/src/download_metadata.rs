// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/background_service/download_metadata.h`
//! and `download_metadata.cc`.

use std::path::PathBuf;
use std::rc::Rc;

use components_download_s1::download_params::CustomData;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

/// `download::CompletionInfo`: what a finished download reports.
#[derive(Clone, Debug, Default)]
pub struct CompletionInfo {
    /// The file path for the download file. In incognito mode, use
    /// `in_memory_data` to retrieve data.
    pub path: PathBuf,
    /// The in-memory download data. Available after the download completes in
    /// incognito mode.
    pub in_memory_data: Option<Rc<[u8]>>,
    /// Download file size in bytes.
    pub bytes_downloaded: u64,
    /// The url chain of the download. This reflects the initial request's chain
    /// and does not take into account changed values during retries or
    /// resumptions.
    pub url_chain: Vec<GURL>,
    /// The response headers of the initial request, if any.
    pub response_headers: Option<Rc<HttpResponseHeaders>>,
    /// The hex-encoded SHA-256 hash of the file contents, if available. Empty
    /// when there is no hash value.
    pub hash256: String,
    /// The custom data sent back to clients when the download is completed or
    /// failed.
    pub custom_data: CustomData,
}

impl CompletionInfo {
    /// `CompletionInfo(path, bytes_downloaded, url_chain, response_headers)`.
    pub fn new(
        path: PathBuf,
        bytes_downloaded: u64,
        url_chain: Vec<GURL>,
        response_headers: Option<Rc<HttpResponseHeaders>>,
    ) -> Self {
        Self {
            path,
            bytes_downloaded,
            url_chain,
            response_headers,
            ..Self::default()
        }
    }

    /// `CompletionInfo(path, bytes_downloaded)`.
    pub fn with_path(path: PathBuf, bytes_downloaded: u64) -> Self {
        Self {
            path,
            bytes_downloaded,
            ..Self::default()
        }
    }
}

/// `operator==` of `CompletionInfo`. `in_memory_data` is not compared.
impl PartialEq for CompletionInfo {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.bytes_downloaded == other.bytes_downloaded
            && self.url_chain == other.url_chain
            && are_response_headers_equal(
                self.response_headers.as_deref(),
                other.response_headers.as_deref(),
            )
            && self.hash256 == other.hash256
            && self.custom_data == other.custom_data
    }
}

/// `AreResponseHeadersEqual`: both missing, or both present with the same raw
/// header block.
fn are_response_headers_equal(
    h1: Option<&HttpResponseHeaders>,
    h2: Option<&HttpResponseHeaders>,
) -> bool {
    match (h1, h2) {
        (Some(a), Some(b)) => a.raw_headers() == b.raw_headers(),
        (None, None) => true,
        _ => false,
    }
}

/// `download::DownloadMetaData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadMetaData {
    /// The GUID of the download.
    pub guid: String,
    /// Data that has been fetched. Can be used to get the current size of an
    /// uncompleted download.
    pub current_size: u64,
    /// Whether the entry is currently paused by the client.
    pub paused: bool,
    /// Info about a successfully completed download, or `None` for a download in
    /// progress. A failed download is not persisted or exposed as metadata.
    pub completion_info: Option<CompletionInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_info_defaults() {
        let info = CompletionInfo::default();
        assert!(info.path.as_os_str().is_empty());
        assert_eq!(info.bytes_downloaded, 0);
        assert!(info.url_chain.is_empty());
        assert!(info.response_headers.is_none());
        assert!(info.hash256.is_empty());
        assert!(info.custom_data.is_empty());
        assert!(info.in_memory_data.is_none());
    }

    #[test]
    fn completion_info_equality_ignores_in_memory_data() {
        let mut a = CompletionInfo::with_path(PathBuf::from("/x"), 3);
        let mut b = a.clone();
        a.in_memory_data = Some(Rc::from(&b"abc"[..]));
        assert_eq!(a, b);
        b.bytes_downloaded = 4;
        assert_ne!(a, b);
    }

    #[test]
    fn metadata_defaults_and_equality() {
        let meta = DownloadMetaData::default();
        assert!(meta.guid.is_empty());
        assert_eq!(meta.current_size, 0);
        assert!(!meta.paused);
        assert!(meta.completion_info.is_none());
        let mut other = meta.clone();
        assert_eq!(meta, other);
        other.completion_info = Some(CompletionInfo::with_path(PathBuf::from("/f"), 1));
        assert_ne!(meta, other);
    }

    #[test]
    fn custom_data_takes_part_in_equality() {
        let mut a = CompletionInfo::default();
        let mut b = CompletionInfo::default();
        a.custom_data.insert(b"k".to_vec(), vec![0xff]);
        assert_ne!(a, b);
        b.custom_data.insert(b"k".to_vec(), vec![0xff]);
        assert_eq!(a, b);
    }
}
