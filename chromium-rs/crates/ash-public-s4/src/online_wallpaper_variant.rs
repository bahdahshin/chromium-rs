// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! One variant of an online wallpaper, from
//! `ash/public/cpp/wallpaper/online_wallpaper_variant.h` and `.cc`.

use url_s2::gurl::GURL;

use crate::backdrop_wallpaper::ImageType;

/// A variant of an online wallpaper, such as its light or dark mode image.
#[derive(Clone, Debug, PartialEq)]
pub struct OnlineWallpaperVariant {
    /// The unique identifier of the wallpaper.
    pub asset_id: u64,
    /// The wallpaper url.
    pub raw_url: GURL,
    /// The image type. `r#type` in the C++ struct.
    pub r#type: ImageType,
}

impl OnlineWallpaperVariant {
    /// The constructor. The URL must not be empty (a `DCHECK` in C++).
    pub fn new(asset_id: u64, raw_url: GURL, image_type: ImageType) -> Self {
        debug_assert!(!raw_url.is_empty());
        OnlineWallpaperVariant {
            asset_id,
            raw_url,
            r#type: image_type,
        }
    }
}
