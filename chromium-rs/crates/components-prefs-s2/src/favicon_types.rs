// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/favicon_base/favicon_types.h` and `favicon_types.cc`.
//!
//! `base::EnumSet<IconType>` is a `BTreeSet`. `scoped_refptr<RefCountedMemory>`
//! is `Option<Rc<[u8]>>`. `LargeIconResult` and `LargeIconImageResult` are
//! generic over the fallback icon style, since `FallbackIconStyle` is in
//! `fallback_icon_style.h`, which no crate has yet.

use std::collections::BTreeSet;
use std::rc::Rc;

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::image::Image;
use url_s2::gurl::GURL;

/// `favicon_base::FaviconID`.
pub type FaviconID = i64;

/// `favicon_base::IconType`.
///
/// The values must stay in sync with the `FaviconType` enum in
/// `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IconType {
    #[default]
    Invalid = 0,
    Favicon = 1,
    TouchIcon = 2,
    TouchPrecomposedIcon = 3,
    WebManifestIcon = 4,
}

impl IconType {
    /// `IconType::kMax`.
    pub const MAX: IconType = IconType::WebManifestIcon;
    /// `IconType::kCount`: the number of values, including `Invalid`.
    pub const COUNT: usize = 5;
}

/// `favicon_base::IconTypeSet`, a `base::EnumSet` over `kInvalid..=kMax`.
pub type IconTypeSet = BTreeSet<IconType>;

/// `favicon_base::FaviconImageResult`: an image made of the representations
/// for each scale factor.
#[derive(Clone, Default)]
pub struct FaviconImageResult {
    /// The resulting image.
    pub image: Image,
    /// The URL of the favicon that holds all representations of `image`.
    pub icon_url: GURL,
}

/// `favicon_base::FaviconRawBitmapResult`: the favicon bitmap that best
/// matches the desired size and scale.
#[derive(Clone)]
pub struct FaviconRawBitmapResult {
    /// Whether `bitmap_data` is expired.
    pub expired: bool,
    /// The bits of the bitmap. `None` when there is no bitmap.
    pub bitmap_data: Option<Rc<[u8]>>,
    /// The pixel dimensions of `bitmap_data`.
    pub pixel_size: Size,
    /// The URL of the containing favicon.
    pub icon_url: GURL,
    /// The icon type of the containing favicon.
    pub icon_type: IconType,
    /// Whether the bitmap was fetched when the page was visited. `false` means
    /// that the UI fetched it on demand, without a visit.
    pub fetched_because_of_page_visit: bool,
}

impl Default for FaviconRawBitmapResult {
    /// `FaviconRawBitmapResult::FaviconRawBitmapResult()`.
    fn default() -> Self {
        Self {
            expired: false,
            bitmap_data: None,
            pixel_size: Size::default(),
            icon_url: GURL::default(),
            icon_type: IconType::Invalid,
            fetched_because_of_page_visit: false,
        }
    }
}

impl FaviconRawBitmapResult {
    /// Whether `bitmap_data` holds a valid bitmap: there are bytes.
    pub fn is_valid(&self) -> bool {
        self.bitmap_data
            .as_ref()
            .is_some_and(|data| !data.is_empty())
    }
}

/// `favicon_base::FaviconRawBitmapData`, which has the same structure as
/// [`FaviconRawBitmapResult`]. It is passed to `HistoryBackend::SetFavicons()`.
pub type FaviconRawBitmapData = FaviconRawBitmapResult;

/// `favicon_base::LargeIconResult`: the bitmap from the favicon database if
/// it is large enough, and the fallback icon style otherwise.
pub struct LargeIconResult<S> {
    /// The bitmap, when the database has one that is large enough.
    pub bitmap: FaviconRawBitmapResult,
    /// The fallback icon style, when no large enough icon is available.
    pub fallback_icon_style: Option<Box<S>>,
}

impl<S> LargeIconResult<S> {
    /// `LargeIconResult::LargeIconResult(const FaviconRawBitmapResult&)`.
    pub fn from_bitmap(bitmap: FaviconRawBitmapResult) -> Self {
        Self {
            bitmap,
            fallback_icon_style: None,
        }
    }

    /// `LargeIconResult::LargeIconResult(std::unique_ptr<FallbackIconStyle>)`.
    pub fn from_fallback_icon_style(fallback_icon_style: Box<S>) -> Self {
        Self {
            bitmap: FaviconRawBitmapResult::default(),
            fallback_icon_style: Some(fallback_icon_style),
        }
    }
}

/// `favicon_base::LargeIconImageResult`: the image from the favicon database
/// if it is large enough, and the fallback icon style otherwise.
pub struct LargeIconImageResult<S> {
    /// The image, when the database has one that is large enough.
    pub image: Image,
    /// The URL of the containing favicon. Set only when `image` is not empty.
    pub icon_url: GURL,
    /// The fallback icon style, when no large enough icon is available.
    pub fallback_icon_style: Option<Box<S>>,
}

impl<S> LargeIconImageResult<S> {
    /// `LargeIconImageResult::LargeIconImageResult(const gfx::Image&, const GURL&)`.
    pub fn new(image: Image, icon_url: GURL) -> Self {
        Self {
            image,
            icon_url,
            fallback_icon_style: None,
        }
    }

    /// `LargeIconImageResult::LargeIconImageResult(std::unique_ptr<FallbackIconStyle>)`.
    pub fn from_fallback_icon_style(fallback_icon_style: Box<S>) -> Self {
        Self {
            image: Image::default(),
            icon_url: GURL::default(),
            fallback_icon_style: Some(fallback_icon_style),
        }
    }
}

/// `favicon_base::GoogleFaviconServerRequestStatus`: the outcomes of fetches
/// from the Google favicon server. The values are used for the UMA enum, so
/// do not change them. Insert new values at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GoogleFaviconServerRequestStatus {
    /// The request was sent and the favicon was fetched.
    Success = 0,
    /// The request was sent, but no valid HTTP response came back.
    FailureConnectionError = 1,
    /// The request was sent and an HTTP error came back.
    FailureHttpError = 2,
    /// The request was not sent: an HTTP error is cached.
    FailureHttpErrorCached = 3,
    /// The favicon was fetched, but writing it to the database failed.
    FailureOnWrite = 4,
    /// The request was not sent: the request or the fetcher was invalid.
    DeprecatedFailureInvalid = 5,
    /// The request was not sent: the target URL was an IP address, or its
    /// scheme was not http(s).
    FailureTargetUrlSkipped = 6,
    /// The request was not sent: the target URL was not valid.
    FailureTargetUrlInvalid = 7,
    /// The request was not sent: the server URL was not valid.
    FailureServerUrlInvalid = 8,
    /// The request was not sent: the local database already has an icon that
    /// prevents a new one from being stored.
    FailureIconExistsInDb = 9,
}

impl GoogleFaviconServerRequestStatus {
    /// `GoogleFaviconServerRequestStatus::COUNT`: the number of values.
    pub const COUNT: u32 = 10;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_type_values_match_the_histogram_enum() {
        assert_eq!(0, IconType::Invalid as i32);
        assert_eq!(1, IconType::Favicon as i32);
        assert_eq!(4, IconType::MAX as i32);
        assert_eq!(5, IconType::COUNT);
    }

    #[test]
    fn default_raw_bitmap_result_is_invalid() {
        let result = FaviconRawBitmapResult::default();
        assert!(!result.expired);
        assert_eq!(IconType::Invalid, result.icon_type);
        assert!(!result.fetched_because_of_page_visit);
        assert!(!result.is_valid());
    }

    #[test]
    fn raw_bitmap_result_is_valid_only_with_bytes() {
        let empty = FaviconRawBitmapResult {
            bitmap_data: Some(Rc::from(&[][..])),
            ..Default::default()
        };
        assert!(!empty.is_valid());
        let filled = FaviconRawBitmapResult {
            bitmap_data: Some(Rc::from(&[1u8, 2, 3][..])),
            ..Default::default()
        };
        assert!(filled.is_valid());
    }

    #[test]
    fn icon_type_set_holds_each_type_once() {
        let mut set = IconTypeSet::new();
        set.insert(IconType::Favicon);
        set.insert(IconType::Favicon);
        set.insert(IconType::TouchIcon);
        assert_eq!(2, set.len());
        assert!(set.contains(&IconType::Favicon));
        assert!(!set.contains(&IconType::Invalid));
    }

    #[test]
    fn large_icon_results_hold_one_of_bitmap_or_fallback() {
        let from_bitmap: LargeIconResult<u8> =
            LargeIconResult::from_bitmap(FaviconRawBitmapResult::default());
        assert!(from_bitmap.fallback_icon_style.is_none());
        let from_fallback: LargeIconResult<u8> =
            LargeIconResult::from_fallback_icon_style(Box::new(7));
        assert!(!from_fallback.bitmap.is_valid());
        assert_eq!(
            Some(7),
            from_fallback.fallback_icon_style.map(|style| *style)
        );
    }

    #[test]
    fn large_icon_image_result_from_image_has_no_fallback() {
        let result: LargeIconImageResult<u8> =
            LargeIconImageResult::new(Image::default(), GURL::default());
        assert!(result.image.is_empty());
        assert!(result.fallback_icon_style.is_none());
    }

    #[test]
    fn server_status_count_follows_the_last_value() {
        assert_eq!(
            GoogleFaviconServerRequestStatus::FailureIconExistsInDb as u32 + 1,
            GoogleFaviconServerRequestStatus::COUNT
        );
    }
}
