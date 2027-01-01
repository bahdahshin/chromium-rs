// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/themes/ntp_background_data.h` and `.cc`.
//!
//! The `ntp::background::Collection` and `ntp::background::Image` messages are
//! not in `chromium-proto`. `CreateFromProto` takes the fields it reads through
//! the traits [`CollectionMessage`] and [`ImageMessage`]. The filtering label is
//! the desktop one, as on Linux.

use chromium_base::token::Token;
use third_party_api::skia::Color;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// The filtering label of the desktop NTP, `chrome_desktop_ntp`.
const FILTERING_LABEL: &str = "chrome_desktop_ntp";

/// `GetFilteringLabel()`.
pub fn get_filtering_label() -> String {
    FILTERING_LABEL.to_string()
}

/// `ErrorType`. The values are those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorType {
    /// Data retrieved successfully.
    #[default]
    None = 0,
    /// Network error occurred.
    NetError = 1,
    /// Response from backend couldn't be read.
    ServiceError = 2,
}

impl ErrorType {
    /// `kMaxValue`: the highest value, a copy of the last valid one.
    pub const MAX_VALUE: ErrorType = ErrorType::ServiceError;
}

/// The fields of `ntp::background::Collection` that the port reads.
pub trait CollectionMessage {
    fn collection_id(&self) -> &str;
    fn collection_name(&self) -> &str;
}

/// The fields of `ntp::background::Image` that the port reads.
pub trait ImageMessage {
    fn asset_id(&self) -> u64;
    /// The `text()` of each `attribution()` entry, in order.
    fn attribution_texts(&self) -> Vec<&str>;
    fn action_url(&self) -> &str;
}

/// `CollectionInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollectionInfo {
    /// A unique identifier for the collection.
    pub collection_id: String,
    /// A human-readable name for the collection.
    pub collection_name: String,
    /// A representative image from the collection.
    pub preview_image_url: GURL,
}

impl CollectionInfo {
    /// `CollectionInfo::CreateFromProto(collection, preview_image_url)`.
    pub fn create_from_proto(
        collection: &dyn CollectionMessage,
        preview_image_url: Option<GURL>,
    ) -> Self {
        let mut collection_info = Self {
            collection_id: collection.collection_id().to_string(),
            collection_name: collection.collection_name().to_string(),
            preview_image_url: GURL::default(),
        };
        if let Some(url) = preview_image_url {
            collection_info.preview_image_url = url;
        }
        collection_info
    }
}

/// `CollectionImage`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollectionImage {
    /// A unique identifier for the collection the image is in.
    pub collection_id: String,
    /// A unique identifier for the image.
    pub asset_id: u64,
    /// The thumbnail image URL, typically lower resolution than the image_url.
    pub thumbnail_image_url: GURL,
    /// The image URL.
    pub image_url: GURL,
    /// The attribution list for the image.
    pub attribution: Vec<String>,
    /// A URL that can be accessed to find out more information about the image.
    pub attribution_action_url: GURL,
}

impl CollectionImage {
    /// `CollectionImage::CreateFromProto(collection_id, image, default_image_url,
    /// thumbnail_image_url)`. `default_image_url` is the image URL.
    pub fn create_from_proto(
        collection_id: &str,
        image: &dyn ImageMessage,
        default_image_url: &GURL,
        thumbnail_image_url: &GURL,
    ) -> Self {
        Self {
            collection_id: collection_id.to_string(),
            asset_id: image.asset_id(),
            thumbnail_image_url: thumbnail_image_url.clone(),
            image_url: default_image_url.clone(),
            attribution: image
                .attribution_texts()
                .into_iter()
                .map(str::to_string)
                .collect(),
            attribution_action_url: gurl(image.action_url()),
        }
    }
}

/// `ErrorInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ErrorInfo {
    /// Network error number, listed at chrome://network-errors.
    pub net_error: i32,
    /// Category of error that occurred.
    pub error_type: ErrorType,
}

impl ErrorInfo {
    /// `ClearError()`.
    pub fn clear_error(&mut self) {
        self.error_type = ErrorType::None;
        self.net_error = 0;
    }
}

/// `CustomBackground`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomBackground {
    /// Url of the custom background selected by the user.
    pub custom_background_url: GURL,
    /// Url of snapshot for the custom background selected by the user.
    pub custom_background_snapshot_url: GURL,
    /// Whether the image is a local resource.
    pub is_uploaded_image: bool,
    /// Id for local custom background. This can be empty if it is an uploaded
    /// local background, rather than from wallpaper search.
    pub local_background_id: Option<Token>,
    /// Whether the image is an inspiration image. This information is only
    /// used if local_background_id is set.
    pub is_inspiration_image: bool,
    /// First attribution string for custom background.
    pub custom_background_attribution_line_1: String,
    /// Second attribution string for custom background.
    pub custom_background_attribution_line_2: String,
    /// Url to learn more info about the custom background.
    pub custom_background_attribution_action_url: GURL,
    /// Id of the collection being used.
    pub collection_id: String,
    /// Main color of the image.
    pub custom_background_main_color: Option<Color>,
    /// Whether daily refresh is enabled.
    pub daily_refresh_enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeCollection;

    impl CollectionMessage for FakeCollection {
        fn collection_id(&self) -> &str {
            "abstract"
        }
        fn collection_name(&self) -> &str {
            "Abstract art"
        }
    }

    struct FakeImage;

    impl ImageMessage for FakeImage {
        fn asset_id(&self) -> u64 {
            42
        }
        fn attribution_texts(&self) -> Vec<&str> {
            vec!["Artist", "Gallery"]
        }
        fn action_url(&self) -> &str {
            "https://example.com/more"
        }
    }

    #[test]
    fn filtering_label_is_the_desktop_one() {
        assert_eq!("chrome_desktop_ntp", get_filtering_label());
    }

    #[test]
    fn collection_info_copies_the_fields() {
        let info = CollectionInfo::create_from_proto(&FakeCollection, None);
        assert_eq!("abstract", info.collection_id);
        assert_eq!("Abstract art", info.collection_name);
        assert_eq!(GURL::default(), info.preview_image_url);

        let preview = gurl("https://example.com/preview.jpg");
        let with_preview =
            CollectionInfo::create_from_proto(&FakeCollection, Some(preview.clone()));
        assert_eq!(preview, with_preview.preview_image_url);
    }

    #[test]
    fn collection_image_copies_the_attribution() {
        let image_url = gurl("https://example.com/full=w3840");
        let thumbnail = gurl("https://example.com/thumb=w156");
        let image =
            CollectionImage::create_from_proto("abstract", &FakeImage, &image_url, &thumbnail);
        assert_eq!("abstract", image.collection_id);
        assert_eq!(42, image.asset_id);
        assert_eq!(image_url, image.image_url);
        assert_eq!(thumbnail, image.thumbnail_image_url);
        assert_eq!(
            vec!["Artist".to_string(), "Gallery".to_string()],
            image.attribution
        );
        assert_eq!(
            gurl("https://example.com/more"),
            image.attribution_action_url
        );
    }

    #[test]
    fn error_info_defaults_and_clears() {
        let mut info = ErrorInfo::default();
        assert_eq!(0, info.net_error);
        assert_eq!(ErrorType::None, info.error_type);

        info.net_error = -105;
        info.error_type = ErrorType::NetError;
        info.clear_error();
        assert_eq!(0, info.net_error);
        assert_eq!(ErrorType::None, info.error_type);
    }

    #[test]
    fn error_type_values_and_max() {
        assert_eq!(0, ErrorType::None as i32);
        assert_eq!(1, ErrorType::NetError as i32);
        assert_eq!(2, ErrorType::ServiceError as i32);
        assert_eq!(ErrorType::ServiceError, ErrorType::MAX_VALUE);
    }

    #[test]
    fn custom_background_defaults_to_off() {
        let background = CustomBackground::default();
        assert!(!background.is_uploaded_image);
        assert!(background.local_background_id.is_none());
        assert!(background.custom_background_main_color.is_none());
        assert!(!background.daily_refresh_enabled);
    }
}
