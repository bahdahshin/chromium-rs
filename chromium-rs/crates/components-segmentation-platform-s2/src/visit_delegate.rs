// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/visit_delegate.{h,cc}`.

use components_history_s1::visited_link::VisitedLink;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `history::VisitDelegate`: is notified about URLs that the history service
/// records as visited.
///
/// The add and delete calls of visited links must run after the history
/// database thread, in order. Otherwise several calls can be applied out of
/// order. `get_or_add_origin_salt` is the exception.
pub trait VisitDelegate {
    /// `history::HistoryService`, which is defined in another slice.
    type HistoryService: ?Sized;

    /// Called once the initialization of the `HistoryService` is complete.
    /// Returns true if the initialization succeeded.
    fn init(&mut self, history_service: &mut Self::HistoryService) -> bool;

    /// Called when a URL is recorded by the `HistoryService`.
    fn add_url(&mut self, url: &GURL);

    /// Called when a list of URLs is recorded by the `HistoryService`.
    fn add_urls(&mut self, urls: &[GURL]);

    /// Called when a list of URLs is removed from the `HistoryService`.
    fn delete_urls(&mut self, urls: &[GURL]);

    /// Called when all URLs are removed from the `HistoryService`.
    fn delete_all_urls(&mut self);

    /// Called when a partitioned visited link is recorded.
    fn add_visited_link(&mut self, link: &VisitedLink);

    /// Called when a list of partitioned visited links is removed.
    fn delete_visited_links(&mut self, links: &[VisitedLink]);

    /// Called when all partitioned visited links are removed.
    fn delete_all_visited_links(&mut self);

    /// Returns the hash salt of `origin`. If the origin was not navigated to
    /// before, a new <origin, salt> pair is made and its salt is returned.
    /// The <origin, salt> map is never pruned, so this is safe to call at any
    /// time.
    fn get_or_add_origin_salt(&mut self, origin: &Origin) -> Option<u64>;
}
