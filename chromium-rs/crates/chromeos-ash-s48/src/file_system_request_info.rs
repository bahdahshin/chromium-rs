// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_system_request_info.{h,cc}`.

use third_party_blink_s3::storage_key::StorageKey;
use url_s2::gurl::GURL;

/// `storage::FileSystemRequestInfo`: what a file system request carries.
#[derive(Clone, Debug)]
pub struct FileSystemRequestInfo {
    /// The original request URL (always set).
    pub url: GURL,
    /// The storage domain (always set).
    pub storage_domain: String,
    /// Set by the network service for use by callbacks. Defaults to 0.
    pub content_id: i32,
    /// The original request `blink::StorageKey` (always set).
    pub storage_key: StorageKey,
}

impl FileSystemRequestInfo {
    /// The constructor. `content_id` is set to the value given, as in the C++
    /// constructor.
    pub fn new(
        url: GURL,
        storage_domain: impl Into<String>,
        content_id: i32,
        storage_key: StorageKey,
    ) -> Self {
        Self {
            url,
            storage_domain: storage_domain.into(),
            content_id,
            storage_key,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_keeps_each_field() {
        let url = GURL::default();
        let storage_key = StorageKey::default();
        let info = FileSystemRequestInfo::new(url.clone(), "a.com", 42, storage_key.clone());
        assert_eq!(url, info.url);
        assert_eq!("a.com", info.storage_domain);
        assert_eq!(42, info.content_id);
        assert_eq!(storage_key, info.storage_key);
    }
}
