// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/top_sites_observer.h`.

/// `history::TopSites`, which is not ported here. Observers get it by reference.
pub trait TopSites {}

/// `history::TopSitesObserver`.
pub trait TopSitesObserver {
    /// `TopSitesLoaded`.
    fn top_sites_loaded(&self, top_sites: &dyn TopSites);

    /// `TopSitesChanged`.
    fn top_sites_changed(&self, top_sites: &dyn TopSites, change_reason: ChangeReason);
}

/// `TopSitesObserver::ChangeReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeReason {
    MostVisited,
    BlockedUrls,
    ForcedUrl,
}
