// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/url_load_stats.{h,cc}`.

/// `bookmarks::UrlLoadStats`: stats about the number of URL bookmarks stored, for
/// UMA purposes.
///
/// The C++ `SIZE_MAX` default is `usize::MAX`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlLoadStats {
    /// Number of bookmarks in the index, excluding folders.
    pub total_url_bookmark_count: usize,
    /// Average number of days since each bookmark was added.
    pub avg_num_days_since_added: usize,
    /// Number of bookmarks that have a non-default time since they were opened.
    /// This hints that the bookmark has been used before, but it is not
    /// conclusive, because this number is reset with history clear events.
    pub used_url_bookmark_count: usize,
    /// Number of days since each bookmark was last used. This is only logged for
    /// URL bookmarks, and falls back on the number of days since the bookmark was
    /// added if the bookmark has never been used.
    pub per_bookmark_num_days_since_used: Vec<usize>,
    /// The most recent time any bookmark was opened, in days.
    pub most_recently_used_bookmark_days: usize,
    /// The most recent time any bookmark was created, in days.
    pub most_recently_saved_bookmark_days: usize,
    /// The most recent time any folder was created, in days.
    pub most_recently_saved_folder_days: usize,
}

impl Default for UrlLoadStats {
    fn default() -> Self {
        Self {
            total_url_bookmark_count: 0,
            avg_num_days_since_added: 0,
            used_url_bookmark_count: 0,
            per_bookmark_num_days_since_used: Vec::new(),
            most_recently_used_bookmark_days: usize::MAX,
            most_recently_saved_bookmark_days: usize::MAX,
            most_recently_saved_folder_days: usize::MAX,
        }
    }
}
