// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_constants.{h,cc}`.
//!
//! The C++ file names are `base::FilePath::CharType` strings. They are
//! `&str` here, because `base::FilePath` is not in the crates yet.

use chromium_base::time::TimeDelta;

/// `kFaviconsFilename`.
pub const FAVICONS_FILENAME: &str = "Favicons";
/// `kHistoryFilename`.
pub const HISTORY_FILENAME: &str = "History";
/// `kTopSitesFilename`.
pub const TOP_SITES_FILENAME: &str = "Top Sites";
/// `kMaxTitleChanges`.
pub const MAX_TITLE_CHANGES: i32 = 10;

/// `GetTitleSettingWindow()`: five seconds.
pub fn get_title_setting_window() -> TimeDelta {
    TimeDelta::from_secs(5)
}
