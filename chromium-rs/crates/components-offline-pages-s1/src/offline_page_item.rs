// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_page_item.h` and `.cc`.
//!
//! `base::FilePath` is a `PathBuf`, and `std::u16string` is a `Vec<u16>`, so
//! that the units are kept as they are.

use std::cmp::Ordering;
use std::path::PathBuf;

use chromium_base::time::Time;
use url_s2::gurl::GURL;

use crate::client_id::ClientId;

/// `OfflinePageItem::Flags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flags {
    #[default]
    NoFlag = 0,
    MarkedForDeletion = 0x1,
}

/// `OfflinePageItem`: the metadata of one saved offline page.
#[derive(Clone, Debug, Default)]
pub struct OfflinePageItem {
    /// The URL of the page. This is the last committed URL. In the case that
    /// redirects occur, access `get_original_url` for the original URL.
    pub url: GURL,
    /// The primary key/ID for this page in offline pages internal database.
    pub offline_id: i64,
    /// The Client ID (external) related to the offline page.
    pub client_id: ClientId,
    /// The file path to the archive with a local copy of the page.
    pub file_path: PathBuf,
    /// The size of the offline copy.
    pub file_size: i64,
    /// The time when the offline archive was created.
    pub creation_time: Time,
    /// The time when the offline archive was last accessed.
    pub last_access_time: Time,
    /// Number of times that the offline archive has been accessed.
    pub access_count: i32,
    /// The title of the page at the time it was saved.
    pub title: Vec<u16>,
    /// Flags about the state and behavior of the offline page.
    pub flags: Flags,
    /// The original URL of the page if not empty. Otherwise, this is empty and
    /// `url` should be accessed instead.
    pub original_url_if_different: GURL,
    /// The app, if any, that the item was saved on behalf of. Empty string
    /// implies Chrome.
    pub request_origin: String,
    /// System download id.
    pub system_download_id: i64,
    /// The most recent time when the file was discovered missing. The null
    /// time implies the file is not missing.
    pub file_missing_time: Time,
    /// Digest of the page calculated when page is saved, in order to tell if
    /// the page can be trusted. Empty for temporary and shared pages.
    pub digest: Vec<u8>,
    /// Snippet from the article.
    pub snippet: String,
    /// Text indicating the article's publisher.
    pub attribution: String,
}

impl OfflinePageItem {
    /// `OfflinePageItem(url, offline_id, client_id, file_path, file_size)`.
    pub fn new(
        url: GURL,
        offline_id: i64,
        client_id: ClientId,
        file_path: PathBuf,
        file_size: i64,
    ) -> Self {
        Self {
            url,
            offline_id,
            client_id,
            file_path,
            file_size,
            ..Self::default()
        }
    }

    /// `OfflinePageItem(url, offline_id, client_id, file_path, file_size,
    /// creation_time)`. The last access time starts as the creation time.
    pub fn with_creation_time(
        url: GURL,
        offline_id: i64,
        client_id: ClientId,
        file_path: PathBuf,
        file_size: i64,
        creation_time: Time,
    ) -> Self {
        Self {
            creation_time,
            last_access_time: creation_time,
            ..Self::new(url, offline_id, client_id, file_path, file_size)
        }
    }

    /// `GetOriginalUrl()`: the original URL if it is set, else `url`.
    pub fn get_original_url(&self) -> &GURL {
        if self.original_url_if_different.is_empty() {
            &self.url
        } else {
            &self.original_url_if_different
        }
    }
}

impl PartialEq for OfflinePageItem {
    /// `OfflinePageItem::operator==`. It compares these fields only: not the
    /// snippet or the attribution.
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url
            && self.offline_id == other.offline_id
            && self.client_id == other.client_id
            && self.file_path == other.file_path
            && self.file_size == other.file_size
            && self.creation_time == other.creation_time
            && self.last_access_time == other.last_access_time
            && self.access_count == other.access_count
            && self.title == other.title
            && self.flags == other.flags
            && self.original_url_if_different == other.original_url_if_different
            && self.request_origin == other.request_origin
            && self.system_download_id == other.system_download_id
            && self.file_missing_time == other.file_missing_time
            && self.digest == other.digest
    }
}

impl PartialOrd for OfflinePageItem {
    /// `OfflinePageItem::operator<`: orders by the offline id only.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.offline_id.partial_cmp(&other.offline_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_url_falls_back_to_url() {
        let url = url_parse_s1::gurl("https://a.com/");
        let mut item = OfflinePageItem::new(
            url.clone(),
            1,
            ClientId::new("ns", "id"),
            PathBuf::from("/tmp/x.mhtml"),
            10,
        );
        assert_eq!(item.get_original_url(), &url);
        item.original_url_if_different = url_parse_s1::gurl("https://b.com/");
        assert_eq!(item.get_original_url(), &item.original_url_if_different);
    }

    #[test]
    fn equality_ignores_snippet_and_ordering_uses_offline_id() {
        let url = url_parse_s1::gurl("https://a.com/");
        let a = OfflinePageItem::new(url.clone(), 1, ClientId::default(), PathBuf::new(), 0);
        let mut b = a.clone();
        b.snippet = "other".to_owned();
        assert!(a == b);
        b.access_count = 2;
        assert!(a != b);
        let c = OfflinePageItem::new(url, 2, ClientId::default(), PathBuf::new(), 0);
        assert!(a < c);
    }
}
