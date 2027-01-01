// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/favicon/core/favicon_types.h` and `favicon_types.cc`.
//!
//! The favicon id and icon type are the ones of `components/favicon_base`,
//! which is `components-prefs-s2`. The `.cc` only has the defaulted special
//! members, which the derives of this file replace.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::Time;
use components_prefs_s2::favicon_types::{FaviconID, FaviconRawBitmapResult, IconType};
use ui_gfx_s1::geometry::Size;
use url_s2::gurl::GURL;

/// `favicon::FaviconBitmapID`: identifies a bitmap in a favicon.
pub type FaviconBitmapId = i64;

/// `favicon::IconMappingID`: identifies a page url and icon mapping.
pub type IconMappingId = i64;

/// `favicon::PageUrlType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageUrlType {
    /// A regular page. This is the default.
    #[default]
    Regular = 0,
    /// The `page_url` in the icon mapping is for a redirect.
    Redirect = 1,
}

impl PageUrlType {
    /// `PageUrlType::kMaxValue`.
    pub const MAX_VALUE: PageUrlType = PageUrlType::Redirect;
}

/// `favicon::IconMapping`: the mapping of a page to an icon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconMapping {
    /// The unique id of the mapping.
    pub mapping_id: IconMappingId,
    /// The url of a web page.
    pub page_url: GURL,
    /// The unique id of the icon.
    pub icon_id: FaviconID,
    /// The url of the icon.
    pub icon_url: GURL,
    /// The type of icon.
    pub icon_type: IconType,
    /// The page url type of the mapping.
    pub page_url_type: PageUrlType,
}

/// `favicon::FaviconBitmapIDSize`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FaviconBitmapIdSize {
    /// The unique id of the favicon bitmap.
    pub bitmap_id: FaviconBitmapId,
    /// The pixel dimensions of the associated bitmap.
    pub pixel_size: Size,
}

/// `favicon::FaviconBitmapType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaviconBitmapType {
    /// The bitmap gets downloaded while visiting its page. Their life-time is
    /// bound to the life-time of the corresponding visit in history.
    OnVisit,
    /// The bitmap gets downloaded because it is demanded by some Chrome UI
    /// (while not visiting its page). Their life-time cannot be bound to the
    /// life-time of the corresponding visit in history. They are evicted based
    /// on the last time they were requested, and are marked as expired at
    /// once.
    OnDemand,
}

/// `favicon::IconMappingsForExpiry`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconMappingsForExpiry {
    /// URL of a given favicon.
    pub icon_url: GURL,
    /// URLs of all pages mapped to a given favicon.
    pub page_urls: Vec<GURL>,
}

/// `favicon::FaviconBitmap`.
#[derive(Clone, Debug, Default)]
pub struct FaviconBitmap {
    /// The unique id of the bitmap.
    pub bitmap_id: FaviconBitmapId,
    /// The id of the favicon to which the bitmap belongs to.
    pub icon_id: FaviconID,
    /// Time at which `bitmap_data` was last updated.
    pub last_updated: Time,
    /// Time at which `bitmap_data` was last requested.
    pub last_requested: Time,
    /// The bits of the bitmap. `None` when there are none.
    pub bitmap_data: Option<Rc<[u8]>>,
    /// The pixel dimensions of `bitmap_data`.
    pub pixel_size: Size,
}

/// `favicon::UpdateFaviconMappingsResult`.
#[derive(Default)]
pub struct UpdateFaviconMappingsResult {
    /// The bitmaps that were updated.
    pub bitmap_results: Vec<FaviconRawBitmapResult>,
    /// The set of page urls that were updated.
    pub updated_page_urls: BTreeSet<GURL>,
}

/// `favicon::MergeFaviconResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeFaviconResult {
    /// If true, the mapping between the page and icon changed.
    pub did_page_to_icon_mapping_change: bool,
    /// True if the icon itself changed.
    pub did_icon_change: bool,
}

/// `favicon::SetFaviconsResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetFaviconsResult {
    /// Set to true if the bitmap in the db was updated.
    pub did_update_bitmap: bool,
    /// Set of page_urls whose mapping was updated.
    pub updated_page_urls: BTreeSet<GURL>,
}

impl SetFaviconsResult {
    /// `SetFaviconsResult::did_change_database()`.
    pub fn did_change_database(&self) -> bool {
        self.did_update_bitmap || !self.updated_page_urls.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_favicons_result_changes_database_on_bitmap_or_mapping() {
        let mut result = SetFaviconsResult::default();
        assert!(!result.did_change_database());
        result.did_update_bitmap = true;
        assert!(result.did_change_database());
        result = SetFaviconsResult::default();
        result
            .updated_page_urls
            .insert(url_parse_s1::gurl("https://a.com/"));
        assert!(result.did_change_database());
    }

    #[test]
    fn page_url_type_default_is_regular() {
        assert_eq!(PageUrlType::default(), PageUrlType::Regular);
        assert_eq!(PageUrlType::MAX_VALUE as i32, 1);
    }
}
