// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/browser_tabs_model.h` and `.cc`.

use std::fmt;

use chromium_base::time::Time;
use ui_gfx_s1::image::Image;
use url_s2::gurl::GURL;

/// A browser tab open on the user's phone.
#[derive(Clone, Default)]
pub struct BrowserTabMetadata {
    pub url: GURL,
    /// `std::u16string`. See the crate documentation for titles that are not
    /// valid UTF-16.
    pub title: String,
    pub last_accessed_timestamp: Time,
    pub favicon: Image,
}

impl BrowserTabMetadata {
    /// The constructor.
    pub fn new(url: GURL, title: String, last_accessed_timestamp: Time, favicon: Image) -> Self {
        Self {
            url,
            title,
            last_accessed_timestamp,
            favicon,
        }
    }

    /// `operator<`. A tab that was visited more recently is less than one that
    /// was visited earlier, so that the most recent tabs sort first.
    pub fn is_less_than(&self, other: &Self) -> bool {
        self.last_accessed_timestamp > other.last_accessed_timestamp
    }
}

/// The favicon is not compared, as in C++: equality of `gfx::Image` is about
/// the storage, not about the picture.
impl PartialEq for BrowserTabMetadata {
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url
            && self.title == other.title
            && self.last_accessed_timestamp == other.last_accessed_timestamp
    }
}

impl fmt::Debug for BrowserTabMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrowserTabMetadata")
            .field("url", &self.url)
            .field("title", &self.title)
            .field("last_accessed_timestamp", &self.last_accessed_timestamp)
            .finish_non_exhaustive()
    }
}

/// `operator<<(std::ostream&, BrowserTabMetadata)`. The timestamp is written with
/// `Debug`, not as the text that `base::Time` prints.
impl fmt::Display for BrowserTabMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{URL: {}, Title: {}, Timestamp: {:?}}}",
            String::from_utf8_lossy(self.url.spec()),
            self.title,
            self.last_accessed_timestamp
        )
    }
}

/// Contains metadata about browser tabs that are open on the user's phone.
#[derive(Clone, Debug, PartialEq)]
pub struct BrowserTabsModel {
    is_tab_sync_enabled: bool,
    /// Sorted from most recently visited to least recently visited.
    most_recent_tabs: Vec<BrowserTabMetadata>,
}

impl BrowserTabsModel {
    /// `BrowserTabsModel::kMaxMostRecentTabs`.
    pub const MAX_MOST_RECENT_TABS: usize = 2;

    /// `is_tab_sync_enabled` says whether the Chrome OS device is syncing tab
    /// metadata. If it is false, `most_recent_tabs` is cleared. Otherwise at most
    /// [`Self::MAX_MOST_RECENT_TABS`] tabs are kept, the most recent first.
    pub fn new(is_tab_sync_enabled: bool, mut most_recent_tabs: Vec<BrowserTabMetadata>) -> Self {
        if !is_tab_sync_enabled && !most_recent_tabs.is_empty() {
            chromeos_ash_s1::pa_log!(
                Warning,
                "Tab sync is not enabled, but tab metadata was provided; clearing metadata."
            );
            most_recent_tabs.clear();
            return Self {
                is_tab_sync_enabled,
                most_recent_tabs,
            };
        }
        // The C++ uses std::sort, which is not stable. Here equal timestamps keep
        // their order.
        most_recent_tabs.sort_by(|a, b| {
            if a.is_less_than(b) {
                std::cmp::Ordering::Less
            } else if b.is_less_than(a) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        if most_recent_tabs.len() > Self::MAX_MOST_RECENT_TABS {
            chromeos_ash_s1::pa_log!(
                Warning,
                "More than the max number of browser tab metadatas were provided; \
                 truncating least recently visited browser tabs' metadatas."
            );
            most_recent_tabs.truncate(Self::MAX_MOST_RECENT_TABS);
        }
        Self {
            is_tab_sync_enabled,
            most_recent_tabs,
        }
    }

    pub fn is_tab_sync_enabled(&self) -> bool {
        self.is_tab_sync_enabled
    }

    pub fn most_recent_tabs(&self) -> &[BrowserTabMetadata] {
        &self.most_recent_tabs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phonehub::phone_model_test_util::{
        create_fake_browser_tab_metadata, create_fake_browser_tabs_model,
    };

    #[test]
    fn initialization() {
        let most_recent_tabs = vec![create_fake_browser_tab_metadata()];
        let success = BrowserTabsModel::new(true, most_recent_tabs.clone());
        assert!(success.is_tab_sync_enabled());
        assert_eq!(most_recent_tabs.as_slice(), success.most_recent_tabs());

        // If tab metadata is provided while tab sync is disabled, the data is
        // cleared.
        let invalid_metadata = BrowserTabsModel::new(false, most_recent_tabs.clone());
        assert!(invalid_metadata.most_recent_tabs().is_empty());

        // If more metadata than kMaxMostRecentTabs is provided, the vector is
        // truncated to that size.
        let exceed_max_offset = BrowserTabsModel::MAX_MOST_RECENT_TABS + 1;
        let most_recent_tabs_exceeded = vec![create_fake_browser_tab_metadata(); exceed_max_offset];
        let truncated_metadata = BrowserTabsModel::new(true, most_recent_tabs_exceeded);
        assert_eq!(
            BrowserTabsModel::MAX_MOST_RECENT_TABS,
            truncated_metadata.most_recent_tabs().len()
        );
    }

    #[test]
    fn most_recent_first() {
        let model = create_fake_browser_tabs_model();
        // The fake tab 2 was visited before tab 1 (3 s before 4 s), so tab 1 is
        // first, as the sort puts the most recent first.
        let urls: Vec<&[u8]> = model
            .most_recent_tabs()
            .iter()
            .map(|tab| tab.url.spec())
            .collect();
        assert_eq!(
            vec![
                crate::phonehub::phone_model_test_util::FAKE_BROWSER_TAB_URL1.as_bytes(),
                crate::phonehub::phone_model_test_util::FAKE_BROWSER_TAB_URL2.as_bytes(),
            ],
            urls
        );
    }
}
