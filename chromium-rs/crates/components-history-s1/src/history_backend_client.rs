// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_backend_client.{h,cc}`.

use url_s2::gurl::GURL;

/// `history::URLAndTitle`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct URLAndTitle {
    pub url: GURL,
    pub title: Vec<u16>,
}

/// `history::HistoryBackendClient`: what the history backend asks its
/// embedder. The constructor and destructor have no work to do in Rust.
pub trait HistoryBackendClient {
    /// Returns true if the specified URL is pinned due to being bookmarked or
    /// used by the password manager.
    fn is_pinned_url(&mut self, url: &GURL) -> bool;

    /// Returns the set of pinned URLs with their titles.
    fn get_pinned_urls(&mut self) -> Vec<URLAndTitle>;

    /// Returns whether `url` should be considered web-safe (see
    /// content::ChildProcessSecurityPolicy).
    fn is_web_safe(&mut self, url: &GURL) -> bool;
}
