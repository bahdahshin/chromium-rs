// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/browser_tabs_metadata_fetcher.h`: collects
//! the metadata of the most recently visited tabs from a session, and fetches their
//! favicons.
//!
//! `sync_sessions::SyncedSession` is in no crate, so the session is the type
//! parameter `S`.

use chromeos_ash_s8::phonehub::browser_tabs_model::BrowserTabMetadata;

/// `BrowserTabsMetadataFetcher::BrowserTabsMetadataResponse`: `None` when the fetch
/// was superseded by another one.
pub type BrowserTabsMetadataResponse = Option<Vec<BrowserTabMetadata>>;

/// `phonehub::BrowserTabsMetadataFetcher`. Only one fetch can run at a time. When a
/// new fetch starts, the previous one is called back with `None`.
pub trait BrowserTabsMetadataFetcher<S: ?Sized> {
    /// Fetches the metadata of the most recently visited tabs of `session`, and then
    /// calls `callback`.
    fn fetch(&self, session: &S, callback: Box<dyn FnOnce(BrowserTabsMetadataResponse)>);
}
