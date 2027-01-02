// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_data_importer/common/importer_url_row.{h,cc}`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `user_data_importer::ImporterURLRow`: a URL row of an imported history.
#[derive(Clone, Debug, PartialEq)]
pub struct ImporterUrlRow {
    pub url: GURL,
    pub title: Vec<u16>,
    /// Total number of times this URL has been visited.
    pub visit_count: i32,
    /// Number of times this URL has been typed into the URL bar.
    pub typed_count: i32,
    /// The date of the last visit.
    pub last_visit: Time,
    /// Whether the entry is hidden from the typical UI and queries. Usually
    /// true for subframes.
    pub hidden: bool,
}

impl Default for ImporterUrlRow {
    fn default() -> Self {
        Self::with_url(GURL::default())
    }
}

impl ImporterUrlRow {
    /// `ImporterURLRow(const GURL& url)`.
    pub fn with_url(url: GURL) -> Self {
        Self {
            url,
            title: Vec::new(),
            visit_count: 0,
            typed_count: 0,
            last_visit: Time::default(),
            hidden: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn default_row_has_zero_counts_and_is_shown() {
        let row = ImporterUrlRow::default();
        assert_eq!(row.visit_count, 0);
        assert_eq!(row.typed_count, 0);
        assert!(!row.hidden);
        assert!(row.title.is_empty());
        assert_eq!(row.last_visit, Time::default());
    }

    #[test]
    fn row_with_url_keeps_the_url() {
        let url = gurl("https://example.com/");
        let row = ImporterUrlRow::with_url(url.clone());
        assert_eq!(row.url, url);
        assert_eq!(row.visit_count, 0);
        assert!(!row.hidden);
        assert_eq!(row.clone(), row);
    }
}
