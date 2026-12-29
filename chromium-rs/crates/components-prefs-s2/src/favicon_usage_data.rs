// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/favicon_base/favicon_usage_data.h` and `.cc`.

use std::collections::BTreeSet;

use url_s2::gurl::GURL;

/// `favicon_base::FaviconUsageData`: used to match favicons to imported
/// bookmarks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FaviconUsageData {
    /// The URL of the favicon.
    pub favicon_url: GURL,
    /// The raw PNG-encoded data.
    pub png_data: Vec<u8>,
    /// The URLs that use this favicon.
    pub urls: BTreeSet<GURL>,
}

/// `favicon_base::FaviconUsageDataList`.
pub type FaviconUsageDataList = Vec<FaviconUsageData>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_url_data_or_urls() {
        let data = FaviconUsageData::default();
        assert_eq!(GURL::default(), data.favicon_url);
        assert!(data.png_data.is_empty());
        assert!(data.urls.is_empty());
    }

    #[test]
    fn copy_keeps_all_fields() {
        let mut data = FaviconUsageData::default();
        data.png_data.push(0x89);
        data.urls.insert(GURL::default());
        let copy = data.clone();
        assert_eq!(data, copy);
        assert_eq!(1, copy.urls.len());
    }
}
