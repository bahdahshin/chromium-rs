// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/history_bookmark_model.h`.
//!
//! The C++ class is ref-counted and thread-safe, because history calls it on a
//! background thread. [`crate::url_index::UrlIndex`], the only implementation,
//! is not thread-safe in this port, so the trait takes `&self` and has no
//! thread bounds.

use components_bookmarks_s1::url_and_title::UrlAndTitle;
use url_s2::gurl::GURL;

/// `bookmarks::HistoryBookmarkModel`: the calls that history makes into the
/// bookmarks.
pub trait HistoryBookmarkModel {
    /// Returns true if `url` is bookmarked.
    fn is_bookmarked(&self, url: &GURL) -> bool;

    /// Returns the bookmarked URLs with their titles. Each URL appears once,
    /// even if several bookmarks have it.
    fn get_unique_urls(&self) -> Vec<UrlAndTitle>;
}
