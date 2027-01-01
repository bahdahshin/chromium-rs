// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/search_provider_logos/logo_common.h` and `logo_common.cc`.
//!
//! The C++ `base::RefCountedString` and `base::RefCountedMemory` are
//! `Rc<Vec<u8>>` here, so several copies can share one encoded image. Encoded
//! image bytes are always `Vec<u8>`, never text.

use std::rc::Rc;

use chromium_base::time::Time;
use third_party_api::skia::Bitmap;
use url_s2::gurl::GURL;

/// `kMaxTimeToLiveMS`: 30 days, in milliseconds.
pub const MAX_TIME_TO_LIVE_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// `LogoType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogoType {
    /// A logo.
    #[default]
    Logo,
    /// A simple doodle.
    Simple,
    Animated,
    Interactive,
}

/// `MuralCoreContentArea`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MuralCoreContentArea {
    pub height_px: i32,
    pub left_px: i32,
    pub top_px: i32,
    pub width_px: i32,
}

/// `MuralMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MuralMetadata {
    pub mural_url: GURL,
    pub core_content_area: MuralCoreContentArea,
    pub is_animated_gif: bool,
    pub width_px: i32,
    pub height_px: i32,
}

/// `LogoMetadata`. The default value is the C++ default: the share button
/// positions are `-1` (`int share_button_x = -1;` and the three others), and
/// every other number and the time are zero.
#[derive(Clone, Debug, PartialEq)]
pub struct LogoMetadata {
    // For use by the client.
    /// `LOGO`, `SIMPLE`, `ANIMATED`, or `INTERACTIVE`.
    pub type_: LogoType,
    /// `LOGO`, `SIMPLE`, `ANIMATED`: the URL to load when the logo is clicked.
    /// `INTERACTIVE`: unused on Desktop.
    pub on_click_url: GURL,
    /// `INTERACTIVE`: the URL of a full-page version of the logo.
    pub full_page_url: GURL,
    /// The accessibility text for the logo, doodle or iframe.
    pub alt_text: String,
    /// The mime type of the logo image.
    pub mime_type: String,
    /// The mime type of the dark logo image. May be empty.
    pub dark_mime_type: String,
    /// The background colour to use in dark mode.
    pub dark_background_color: String,
    /// `ANIMATED`: the URL of the animated image shown after a click.
    pub animated_url: GURL,
    pub dark_animated_url: GURL,
    /// The URL to ping when the CTA image is clicked. May be empty.
    pub cta_log_url: GURL,
    pub dark_cta_log_url: GURL,
    /// The URL to ping when the main image is clicked. May be empty.
    pub log_url: GURL,
    pub dark_log_url: GURL,
    /// The URL used for sharing doodles.
    pub short_link: GURL,
    /// Original dimensions of the image.
    pub width_px: i32,
    pub height_px: i32,
    pub dark_width_px: i32,
    pub dark_height_px: i32,
    /// `INTERACTIVE`: appropriate dimensions for the iframe.
    pub iframe_width_px: i32,
    pub iframe_height_px: i32,
    /// The mural metadata containing the mural information.
    pub mural_metadata: MuralMetadata,
    pub dark_mural_metadata: MuralMetadata,
    /// `SIMPLE`, `ANIMATED`: URLs for the light and dark SuperG doodle icons,
    /// and for the light and dark small wordmark doodle images.
    pub super_g_url: GURL,
    pub dark_super_g_url: GURL,
    pub small_url: GURL,
    pub small_width_px: i32,
    pub small_height_px: i32,
    pub dark_small_url: GURL,
    pub dark_small_width_px: i32,
    pub dark_small_height_px: i32,

    // For use by LogoService.
    /// The URL from which the logo was downloaded, without the fingerprint.
    pub source_url: GURL,
    /// A fingerprint identifying the logo. Used when revalidating the logo.
    /// It is server data, so it stays bytes.
    pub fingerprint: Vec<u8>,
    /// Whether the logo can be shown after it has expired while a fresh logo
    /// is being downloaded.
    pub can_show_after_expiration: bool,
    /// When the logo expires.
    pub expiration_time: Time,

    // Used by the Optional Doodle Share Button.
    pub share_button_x: i32,
    pub dark_share_button_x: i32,
    pub share_button_y: i32,
    pub dark_share_button_y: i32,
    pub share_button_opacity: f64,
    pub dark_share_button_opacity: f64,
    /// Share button icon image, in Data URI format.
    pub share_button_icon: String,
    pub dark_share_button_icon: String,
    /// Share button background colour, in hex format.
    pub share_button_bg: String,
    pub dark_share_button_bg: String,
}

impl Default for LogoMetadata {
    fn default() -> Self {
        LogoMetadata {
            type_: LogoType::default(),
            on_click_url: GURL::default(),
            full_page_url: GURL::default(),
            alt_text: String::new(),
            mime_type: String::new(),
            dark_mime_type: String::new(),
            dark_background_color: String::new(),
            animated_url: GURL::default(),
            dark_animated_url: GURL::default(),
            cta_log_url: GURL::default(),
            dark_cta_log_url: GURL::default(),
            log_url: GURL::default(),
            dark_log_url: GURL::default(),
            short_link: GURL::default(),
            width_px: 0,
            height_px: 0,
            dark_width_px: 0,
            dark_height_px: 0,
            iframe_width_px: 0,
            iframe_height_px: 0,
            mural_metadata: MuralMetadata::default(),
            dark_mural_metadata: MuralMetadata::default(),
            super_g_url: GURL::default(),
            dark_super_g_url: GURL::default(),
            small_url: GURL::default(),
            small_width_px: 0,
            small_height_px: 0,
            dark_small_url: GURL::default(),
            dark_small_width_px: 0,
            dark_small_height_px: 0,
            source_url: GURL::default(),
            fingerprint: Vec::new(),
            can_show_after_expiration: false,
            expiration_time: Time::default(),
            // `int share_button_x = -1;` in logo_common.h, and likewise for
            // `dark_share_button_x`, `share_button_y` and `dark_share_button_y`.
            share_button_x: -1,
            dark_share_button_x: -1,
            share_button_y: -1,
            dark_share_button_y: -1,
            share_button_opacity: 0.0,
            dark_share_button_opacity: 0.0,
            share_button_icon: String::new(),
            dark_share_button_icon: String::new(),
            share_button_bg: String::new(),
            dark_share_button_bg: String::new(),
        }
    }
}

/// `LogoCallbackReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogoCallbackReason {
    /// The default search engine does not support logos. No logo should be
    /// displayed.
    Disabled,
    /// The logo was successfully determined. If the logo is `Some`, it should
    /// be displayed. If `None`, any visible logo should be cleared.
    Determined,
    /// The fresh logo is the same as the cached logo. Only used for fresh logos.
    Revalidated,
    /// The default search engine could not be contacted, or provided invalid
    /// logo data. Only used for fresh logos. The cached logo should be kept.
    Failed,
    /// The default search engine was changed while fetching the logo.
    Canceled,
}

/// `EncodedLogo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EncodedLogo {
    /// The jpeg- or png-encoded image.
    pub encoded_image: Option<Rc<Vec<u8>>>,
    /// The jpeg- or png-encoded dark image. May be absent.
    pub dark_encoded_image: Option<Rc<Vec<u8>>>,
    /// Sanitized png-encoded light and dark SuperG doodle images. May be absent.
    pub super_g_encoded_image: Option<Rc<Vec<u8>>>,
    pub dark_super_g_encoded_image: Option<Rc<Vec<u8>>>,
    /// Metadata about the logo.
    pub metadata: LogoMetadata,
}

/// `EncodedLogoCallback`. `logo` is `None` when the C++ `std::optional` is
/// empty.
pub type EncodedLogoCallback = Box<dyn FnOnce(LogoCallbackReason, Option<&EncodedLogo>)>;

/// `Logo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logo {
    /// The light mode logo image.
    pub image: Bitmap,
    /// The dark mode logo image.
    pub dark_image: Bitmap,
    /// Metadata about the logo.
    pub metadata: LogoMetadata,
}

/// `LogoCallback`.
pub type LogoCallback = Box<dyn FnOnce(LogoCallbackReason, Option<&Logo>)>;

/// `LogoCallbacks`. Each callback may be absent, as the C++ null callback.
#[derive(Default)]
pub struct LogoCallbacks {
    pub on_cached_encoded_logo_available: Option<EncodedLogoCallback>,
    pub on_cached_decoded_logo_available: Option<LogoCallback>,
    pub on_fresh_encoded_logo_available: Option<EncodedLogoCallback>,
    pub on_fresh_decoded_logo_available: Option<LogoCallback>,
}

/// `ParseLogoResponse`. The response is the raw body of the server reply.
/// `parsing_failed` is set to `true` when the response could not be parsed.
pub type ParseLogoResponse = Box<dyn Fn(Vec<u8>, Time, &mut bool) -> Option<EncodedLogo>>;

/// `AppendQueryparamsToLogoURL`.
pub type AppendQueryparamsToLogoUrl = Box<dyn Fn(&GURL, &[u8]) -> GURL>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_share_button_positions_are_minus_one() {
        let metadata = LogoMetadata::default();
        assert_eq!(metadata.share_button_x, -1);
        assert_eq!(metadata.dark_share_button_x, -1);
        assert_eq!(metadata.share_button_y, -1);
        assert_eq!(metadata.dark_share_button_y, -1);
        assert_eq!(metadata.share_button_opacity, 0.0);
        assert_eq!(metadata.dark_share_button_opacity, 0.0);
        assert_eq!(metadata.width_px, 0);
        assert_eq!(metadata.type_, LogoType::Logo);
        assert!(metadata.fingerprint.is_empty());
    }
}
