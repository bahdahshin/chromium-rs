// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/tab_url_provider.h`.

use chromium_base::time::TimeDelta;
use url_s2::gurl::GURL;

/// Queries the tab URLs of a user.
pub trait TabUrlProvider {
    /// Returns the URLs of the tabs that are considered active for the user.
    /// A tab is active if it was last shown within `duration_since_last_shown`.
    /// The result is sorted by descending time since the tab was last shown.
    fn get_urls_of_active_tabs(&mut self, duration_since_last_shown: TimeDelta) -> Vec<GURL>;
}
