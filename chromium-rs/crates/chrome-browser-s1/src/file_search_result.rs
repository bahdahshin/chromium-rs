// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/local_image_search/file_search_result.h`
//! and `.cc`.

use chromium_base::time::Time;
use storage_browser_s1::file_path::FilePath;

/// A search result with `relevance` to the supplied query.
#[derive(Clone, Debug, PartialEq)]
pub struct FileSearchResult {
    /// The full path to the file.
    pub file_path: FilePath,
    /// The file's last modified time.
    pub last_modified: Time,
    /// The file's relevance on the scale from 0-1. It represents how closely a
    /// query matches the file's annotation.
    pub relevance: f64,
}

impl FileSearchResult {
    /// Creates a result for `file_path`, last modified at `last_modified`, with
    /// `relevance`.
    pub fn new(file_path: FilePath, last_modified: Time, relevance: f64) -> Self {
        Self {
            file_path,
            last_modified,
            relevance,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_keeps_the_fields() {
        let path = FilePath::from_utf8_unsafe("/home/user/photo.jpg");
        let time = Time::from_time_t(1_700_000_000);
        let result = FileSearchResult::new(path.clone(), time, 0.5);
        assert_eq!(result.file_path, path);
        assert_eq!(result.last_modified, time);
        assert_eq!(result.relevance, 0.5);
    }
}
