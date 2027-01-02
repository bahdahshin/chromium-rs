// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/fileapi/recent_file.{h,cc}`.

use chromium_base::time::Time;
use storage_browser_s1::file_system_url::{Comparator, FileSystemURL};

/// A file of the recent list: its URL and its last modification time.
#[derive(Clone, Debug, Default)]
pub struct RecentFile {
    url: FileSystemURL,
    last_modified: Time,
}

impl RecentFile {
    /// `RecentFile(url, last_modified)`.
    pub fn new(url: FileSystemURL, last_modified: Time) -> Self {
        Self { url, last_modified }
    }

    /// `url()`.
    pub fn url(&self) -> &FileSystemURL {
        &self.url
    }

    /// `last_modified()`.
    pub fn last_modified(&self) -> Time {
        self.last_modified
    }
}

/// `RecentFileComparator`: orders the newest file first, then by URL.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecentFileComparator;

impl RecentFileComparator {
    /// `operator()`: whether `a` comes before `b`.
    pub fn compare(&self, a: &RecentFile, b: &RecentFile) -> bool {
        if a.last_modified() != b.last_modified() {
            return a.last_modified() > b.last_modified();
        }
        Comparator.compare(a.url(), b.url())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn time_at(micros: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    #[test]
    fn newer_file_comes_first() {
        let newer = RecentFile::new(FileSystemURL::default(), time_at(2_000_000));
        let older = RecentFile::new(FileSystemURL::default(), time_at(1_000_000));
        assert!(RecentFileComparator.compare(&newer, &older));
        assert!(!RecentFileComparator.compare(&older, &newer));
    }

    #[test]
    fn default_file_has_null_time() {
        let file = RecentFile::default();
        assert!(file.last_modified().is_null());
    }
}
