// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/history_match.h` and `.cc`.

use std::collections::VecDeque;

use components_history_s1::url_row::URLRow;
use url_s2::gurl::GURL;

/// `std::u16string::npos`, the value of `input_location` for no match.
pub const NPOS: usize = usize::MAX;

/// `history::HistoryMatch`.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryMatch {
    pub url_info: URLRow,
    /// The offset of the user's input within the URL.
    pub input_location: usize,
    /// Whether there is a match within specific URL components. This is used
    /// to prevent hiding the component containing the match. For instance, if
    /// our best match was in the scheme, not showing the scheme is both
    /// confusing and, for inline autocomplete of the fill_into_edit, dangerous.
    /// (If the user types "h" and we match "http://foo/", we need to inline
    /// autocomplete that, not "foo/", which won't show anything at all, and
    /// will mislead the user into thinking the What You Typed match is what's
    /// selected.)
    pub match_in_scheme: bool,
    pub match_in_subdomain: bool,
    /// A match after any scheme/"www.", if the user input could match at both
    /// locations. If the user types "w", an innermost match ("website.com") is
    /// better than a non-innermost match ("www.google.com"). If the user types
    /// "x", no scheme in our prefix list (or "www.") begins with x, so all
    /// matches are, vacuously, "innermost matches".
    pub innermost_match: bool,
}

impl Default for HistoryMatch {
    /// `HistoryMatch::HistoryMatch()`: "Required for STL, we don't use this
    /// directly."
    fn default() -> Self {
        Self {
            url_info: URLRow::new(),
            input_location: NPOS,
            match_in_scheme: false,
            match_in_subdomain: false,
            innermost_match: true,
        }
    }
}

impl HistoryMatch {
    /// `HistoryMatch::EqualsGURL`: whether the URL of `h` is `url`.
    pub fn equals_gurl(h: &HistoryMatch, url: &GURL) -> bool {
        h.url_info.url() == url
    }

    /// `HistoryMatch::IsHostOnly(const GURL&)`: true if the URL has no path
    /// other than `/`, no query and no reference, e.g. "http://www.google.com/".
    pub fn is_host_only_url(gurl: &GURL) -> bool {
        (!gurl.has_path() || gurl.path() == b"/") && !gurl.has_query() && !gurl.has_ref()
    }

    /// `HistoryMatch::IsHostOnly()`: whether the URL of this match is only a
    /// host. `# Panics` in debug builds if the URL is not valid (`DCHECK`).
    pub fn is_host_only(&self) -> bool {
        let gurl = self.url_info.url();
        debug_assert!(gurl.is_valid(), "DCHECK failed: gurl.is_valid()");
        Self::is_host_only_url(gurl)
    }

    /// `HistoryMatch::EstimateMemoryUsage`.
    pub fn estimate_memory_usage(&self) -> usize {
        self.url_info.estimate_memory_usage()
    }
}

/// `history::HistoryMatches`: a `base::circular_deque`.
pub type HistoryMatches = VecDeque<HistoryMatch>;
