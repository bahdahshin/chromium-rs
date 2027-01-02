// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/birch/birch_client.h`: the interface of the birch keyed service, which
//! gives the data providers, the refresh tokens, the removed items, and the
//! icons.
//!
//! The providers are [`ash_webui_s1::birch_data_provider::BirchDataProvider`].
//! The C++ returns them as raw pointers that the client owns, so the methods
//! return references that last as long as the client.

use std::path::{Path, PathBuf};

use ash_webui_s1::birch_data_provider::BirchDataProvider;
use ui_base_s1::image_model::ImageModel;
use url_s2::gurl::GURL;

/// `BirchClient`.
pub trait BirchClient {
    fn get_calendar_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_file_suggest_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_recent_tabs_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_last_active_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_most_visited_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_self_share_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_lost_media_provider(&self) -> Option<&dyn BirchDataProvider>;
    fn get_release_notes_provider(&self) -> Option<&dyn BirchDataProvider>;

    /// Waits for refresh tokens to be loaded, then calls `callback`. Calls
    /// `callback` immediately if the tokens are already loaded. Only one waiter
    /// at a time is supported.
    fn wait_for_refresh_tokens(&self, callback: Box<dyn FnOnce()>);

    /// The path on disk where removed items are read from and written to.
    fn get_removed_items_file_path(&self) -> PathBuf;

    /// Prevents a file item from showing up in launcher zero suggest. For
    /// Google Drive files the path looks like
    /// `/media/fuse/drivefs-48de6bc248c2f6d8e809521347ef6190/root/Test doc.gdoc`.
    fn remove_file_item_from_launcher(&self, path: &Path);

    /// Loads the favicon at `url` with the FaviconService. The callback gets
    /// either a valid image (success) or an empty image (failure).
    fn get_favicon_image(
        &self,
        url: &GURL,
        is_page_url: bool,
        callback: Box<dyn FnOnce(&ImageModel)>,
    );

    /// The chrome icon to use as a backup icon when favicon loading fails. Used
    /// by the Birch Coral item.
    fn get_chrome_backup_icon(&self) -> ImageModel;
}
