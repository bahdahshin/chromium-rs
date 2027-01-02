// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/search_provider_logos/logo_cache.h` and `logo_cache.cc`.
//!
//! The cache keeps the encoded logo images in four files and the metadata in a
//! JSON file in one directory. The write order is the C++ order: the metadata
//! file is removed first, then the images are written, then the metadata is
//! written again, so an interrupted write is noticed when the metadata is read.
//!
//! The C++ `SEQUENCE_CHECKER` is not ported: a `LogoCache` is used through
//! `&mut self`, so it is used from one place at a time.
//!
//! `virtual` methods are plain methods here; no trait is defined.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, JsonOptions, Value};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::logo_cache_dir::{strip_trailing_separators, LogoCacheDir};
use crate::logo_common::{EncodedLogo, LogoMetadata, LogoType};

const SOURCE_URL_KEY: &str = "url";
const EXPIRATION_TIME_KEY: &str = "expiration_time";
const CAN_SHOW_AFTER_EXPIRATION_KEY: &str = "can_show_after_expiration";
const FINGERPRINT_KEY: &str = "fingerprint";
const TYPE_KEY: &str = "type";
const ON_CLICK_URL_KEY: &str = "on_click_url";
const FULL_PAGE_URL_KEY: &str = "full_page_url";
const ALT_TEXT_KEY: &str = "alt_text";
const MIME_TYPE_KEY: &str = "mime_type";
const DARK_MIME_TYPE_KEY: &str = "dark_mime_type";
const NUM_BYTES_KEY: &str = "num_bytes";
const DARK_NUM_BYTES_KEY: &str = "dark_num_bytes";
const SUPER_G_NUM_BYTES_KEY: &str = "super_g_num_bytes";
const DARK_SUPER_G_NUM_BYTES_KEY: &str = "dark_super_g_num_bytes";
const ANIMATED_URL_KEY: &str = "animated_url";
const DARK_ANIMATED_URL_KEY: &str = "dark_animated_url";
const LOG_URL_KEY: &str = "log_url";
const DARK_LOG_URL_KEY: &str = "dark_log_url";
const CTA_LOG_URL_KEY: &str = "cta_log_url";
const DARK_CTA_LOG_URL_KEY: &str = "dark_cta_log_url";
const SHORT_LINK_KEY: &str = "short_link";
const WIDTH_PX: &str = "width_px";
const HEIGHT_PX: &str = "height_px";
const DARK_WIDTH_PX: &str = "dark_width_px";
const DARK_HEIGHT_PX: &str = "dark_height_px";
const IFRAME_WIDTH_PX: &str = "iframe_width_px";
const IFRAME_HEIGHT_PX: &str = "iframe_height_px";
const DARK_BACKGROUND_COLOR_KEY: &str = "dark_background_color";
const SHARE_BUTTON_X: &str = "share_button_x";
const SHARE_BUTTON_Y: &str = "share_button_y";
const SHARE_BUTTON_OPACITY: &str = "share_button_opacity";
const SHARE_BUTTON_ICON: &str = "share_button_icon";
const SHARE_BUTTON_BG: &str = "share_button_bg";
const DARK_SHARE_BUTTON_X: &str = "dark_share_button_x";
const DARK_SHARE_BUTTON_Y: &str = "dark_share_button_y";
const DARK_SHARE_BUTTON_OPACITY: &str = "dark_share_button_opacity";
const DARK_SHARE_BUTTON_ICON: &str = "dark_share_button_icon";
const DARK_SHARE_BUTTON_BG: &str = "dark_share_button_bg";
const MURAL_URL: &str = "mural_url";
const DARK_MURAL_URL: &str = "dark_mural_url";
const IS_MURAL_ANIMATED_GIF: &str = "is_mural_animated_gif";
const IS_DARK_MURAL_ANIMATED_GIF: &str = "is_dark_mural_animated_gif";
const MURAL_WIDTH_PX: &str = "mural_width_px";
const MURAL_HEIGHT_PX: &str = "mural_height_px";
const DARK_MURAL_WIDTH_PX: &str = "dark_mural_width_px";
const DARK_MURAL_HEIGHT_PX: &str = "dark_mural_height_px";
const MURAL_CORE_CONTENT_WIDTH_PX: &str = "mural_core_content_width_px";
const MURAL_CORE_CONTENT_HEIGHT_PX: &str = "mural_core_content_height_px";
const MURAL_CORE_CONTENT_LEFT_PX: &str = "mural_core_content_left_px";
const MURAL_CORE_CONTENT_TOP_PX: &str = "mural_core_content_top_px";
const DARK_MURAL_CORE_CONTENT_WIDTH_PX: &str = "dark_mural_core_content_width_px";
const DARK_MURAL_CORE_CONTENT_HEIGHT_PX: &str = "dark_mural_core_content_height_px";
const DARK_MURAL_CORE_CONTENT_LEFT_PX: &str = "dark_mural_core_content_left_px";
const DARK_MURAL_CORE_CONTENT_TOP_PX: &str = "dark_mural_core_content_top_px";
const SUPER_G_URL_KEY: &str = "super_g_url";
const DARK_SUPER_G_URL_KEY: &str = "dark_super_g_url";
const SMALL_URL_KEY: &str = "small_url";
const SMALL_WIDTH_PX_KEY: &str = "small_width_px";
const SMALL_HEIGHT_PX_KEY: &str = "small_height_px";
const DARK_SMALL_URL_KEY: &str = "dark_small_url";
const DARK_SMALL_WIDTH_PX_KEY: &str = "dark_small_width_px";
const DARK_SMALL_HEIGHT_PX_KEY: &str = "dark_small_height_px";

const LOGO_TYPE: &str = "LOGO";
const SIMPLE_TYPE: &str = "SIMPLE";
const ANIMATED_TYPE: &str = "ANIMATED";
const INTERACTIVE_TYPE: &str = "INTERACTIVE";

const LOGO_FILE_NAME: &str = "logo";
const DARK_LOGO_FILE_NAME: &str = "dark_logo";
const SUPER_G_LOGO_FILE_NAME: &str = "super_g_logo";
const DARK_SUPER_G_LOGO_FILE_NAME: &str = "dark_super_g_logo";
const METADATA_FILE_NAME: &str = "metadata";

/// `SetTimeValue`: stores the internal value of `time` as a decimal string.
fn set_time_value(dict: &mut Dict, key: &str, time: Time) {
    let internal = time.since_origin().in_micros();
    dict.insert(key.to_string(), Value::String(internal.to_string()));
}

/// `GetTimeValue`: reads a time stored by `set_time_value`.
fn get_time_value(dict: &Dict, key: &str) -> Option<Time> {
    let text = dict.get(key)?.as_str()?;
    let internal: i64 = text.parse().ok()?;
    Some(Time::from_origin(TimeDelta::from_micros(internal)))
}

/// `LogoTypeFromString`. An unknown type is logged and read as `LOGO`.
fn logo_type_from_string(text: &str) -> LogoType {
    match text {
        LOGO_TYPE => LogoType::Logo,
        SIMPLE_TYPE => LogoType::Simple,
        ANIMATED_TYPE => LogoType::Animated,
        INTERACTIVE_TYPE => LogoType::Interactive,
        _ => LogoType::Logo,
    }
}

/// `LogoTypeToString`.
fn logo_type_to_string(logo_type: LogoType) -> &'static str {
    match logo_type {
        LogoType::Logo => LOGO_TYPE,
        LogoType::Simple => SIMPLE_TYPE,
        LogoType::Animated => ANIMATED_TYPE,
        LogoType::Interactive => INTERACTIVE_TYPE,
    }
}

/// `set_str`: sets a string entry of a dictionary.
fn set_str(dict: &mut Dict, key: &str, value: &str) {
    dict.insert(key.to_string(), Value::String(value.to_string()));
}

/// `set_int`: sets an integer entry of a dictionary.
fn set_int(dict: &mut Dict, key: &str, value: i32) {
    dict.insert(key.to_string(), Value::Int(value));
}

/// `GURL::spec()` as text. A canonical spec is ASCII.
fn spec_of(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// The size of an encoded image as the `int` that the metadata stores:
/// `base::checked_cast<int>(size)`, or 0 for no image.
///
/// # Panics
///
/// Panics if the size does not fit in an `i32` (`base::checked_cast` CHECKs).
fn checked_num_bytes(image: Option<&Vec<u8>>) -> i32 {
    image.map_or(0, |data| {
        i32::try_from(data.len()).unwrap_or_else(|_| panic!("image size does not fit in an int"))
    })
}

/// `DeleteLogoAndMetadataInDir`.
fn delete_logo_and_metadata_in_dir(dir: &LogoCacheDir) {
    dir.remove_file(OsStr::new(LOGO_FILE_NAME));
    dir.remove_file(OsStr::new(DARK_LOGO_FILE_NAME));
    dir.remove_file(OsStr::new(SUPER_G_LOGO_FILE_NAME));
    dir.remove_file(OsStr::new(DARK_SUPER_G_LOGO_FILE_NAME));
    dir.remove_file(OsStr::new(METADATA_FILE_NAME));
}

/// `ReadImageInDir`. Returns `None` when the file cannot be read or is not the
/// size in the metadata; `Some(None)` when no image is expected.
///
/// # Panics
///
/// Panics if `expected_bytes` is negative (`CHECK_GE`).
fn read_image_in_dir(
    dir: &LogoCacheDir,
    filename: &str,
    expected_bytes: i32,
) -> Option<Option<Rc<Vec<u8>>>> {
    assert!(expected_bytes >= 0, "expected_bytes must not be negative");
    if expected_bytes == 0 {
        return Some(None);
    }
    let mut data = Vec::new();
    if !dir.read_file(OsStr::new(filename), &mut data) {
        return None;
    }
    if data.len() != expected_bytes as usize {
        // Delete corrupt metadata and logo.
        delete_logo_and_metadata_in_dir(dir);
        return None;
    }
    Some(Some(Rc::new(data)))
}

#[cfg(test)]
mod tests;

/// `LogoCache`.
#[derive(Debug)]
pub struct LogoCache {
    /// The directory in which the cached logo and metadata are saved.
    cache_directory: PathBuf,
    /// The metadata describing the cached logo, or `None` if no logo is
    /// cached. Meaningful only when `metadata_is_valid` is `true`.
    metadata: Option<LogoMetadata>,
    metadata_is_valid: bool,
    /// The number of bytes in the logo files, as recorded in the metadata
    /// file. Valid only when `metadata_is_valid`.
    logo_num_bytes: i32,
    dark_logo_num_bytes: i32,
    super_g_num_bytes: i32,
    dark_super_g_num_bytes: i32,
}

impl LogoCache {
    /// Constructs a logo cache that stores data in `cache_directory`. The
    /// directory is created when it is first written.
    pub fn new(cache_directory: &Path) -> LogoCache {
        LogoCache {
            cache_directory: strip_trailing_separators(cache_directory),
            metadata: None,
            metadata_is_valid: false,
            logo_num_bytes: 0,
            dark_logo_num_bytes: 0,
            super_g_num_bytes: 0,
            dark_super_g_num_bytes: 0,
        }
    }

    /// Updates the metadata for the cached logo.
    ///
    /// # Panics
    ///
    /// Debug builds panic when no logo is cached or the fingerprint differs
    /// (`DCHECK`).
    pub fn update_cached_logo_metadata(&mut self, metadata: &LogoMetadata) {
        debug_assert!(self.metadata.is_some());
        debug_assert_eq!(
            self.metadata.as_ref().map(|m| &m.fingerprint),
            Some(&metadata.fingerprint)
        );
        self.update_metadata(Some(metadata.clone()));
        self.write_metadata();
    }

    /// Returns the metadata for the cached logo, or `None` if no logo is
    /// cached.
    pub fn cached_logo_metadata(&mut self) -> Option<&LogoMetadata> {
        self.read_metadata_if_needed();
        self.metadata.as_ref()
    }

    /// Sets the cached logo and metadata. `None` clears the cached logo and
    /// metadata.
    pub fn set_cached_logo(&mut self, logo: Option<&EncodedLogo>) {
        let Some(logo) = logo else {
            self.update_metadata(None);
            self.delete_logo_and_metadata();
            return;
        };
        self.logo_num_bytes = checked_num_bytes(logo.encoded_image.as_deref());
        self.dark_logo_num_bytes = checked_num_bytes(logo.dark_encoded_image.as_deref());
        self.super_g_num_bytes = checked_num_bytes(logo.super_g_encoded_image.as_deref());
        self.dark_super_g_num_bytes = checked_num_bytes(logo.dark_super_g_encoded_image.as_deref());
        self.update_metadata(Some(logo.metadata.clone()));
        self.write_logo(
            logo.encoded_image.as_deref(),
            logo.dark_encoded_image.as_deref(),
            logo.super_g_encoded_image.as_deref(),
            logo.dark_super_g_encoded_image.as_deref(),
        );
    }

    /// Returns the cached logo, or `None` if no logo is cached or the cached
    /// logo is corrupt.
    pub fn cached_logo(&mut self) -> Option<EncodedLogo> {
        self.read_metadata_if_needed();
        let metadata = self.metadata.clone()?;
        let dir = LogoCacheDir::open(&self.cache_directory, false);
        if !dir.is_valid() {
            self.update_metadata(None);
            return None;
        }
        let encoded_image = read_image_in_dir(&dir, LOGO_FILE_NAME, self.logo_num_bytes);
        let dark_encoded_image =
            read_image_in_dir(&dir, DARK_LOGO_FILE_NAME, self.dark_logo_num_bytes);
        let super_g_encoded_image =
            read_image_in_dir(&dir, SUPER_G_LOGO_FILE_NAME, self.super_g_num_bytes);
        let dark_super_g_encoded_image = read_image_in_dir(
            &dir,
            DARK_SUPER_G_LOGO_FILE_NAME,
            self.dark_super_g_num_bytes,
        );
        let (
            Some(encoded_image),
            Some(dark_encoded_image),
            Some(super_g_encoded_image),
            Some(dark_super_g_encoded_image),
        ) = (
            encoded_image,
            dark_encoded_image,
            super_g_encoded_image,
            dark_super_g_encoded_image,
        )
        else {
            self.update_metadata(None);
            return None;
        };
        Some(EncodedLogo {
            encoded_image,
            dark_encoded_image,
            super_g_encoded_image,
            dark_super_g_encoded_image,
            metadata,
        })
    }

    /// `LogoMetadataFromString`. Returns `None` if `text` cannot be read as
    /// metadata. The four byte counts are written as they are read, as the C++
    /// writes them through its out parameters.
    fn logo_metadata_from_string(text: &[u8], num_bytes: &mut [i32; 4]) -> Option<LogoMetadata> {
        let text = std::str::from_utf8(text).ok()?;
        let value = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)?;
        let dict = value.as_dict()?;
        let string = |key: &str| dict.get(key).and_then(Value::as_str).map(str::to_string);
        let boolean = |key: &str| dict.get(key).and_then(Value::as_bool);
        let integer = |key: &str| dict.get(key).and_then(Value::as_int);
        let double = |key: &str| dict.get(key).and_then(Value::as_double);

        let mut metadata = LogoMetadata::default();
        let source_url = string(SOURCE_URL_KEY)?;
        metadata.fingerprint = string(FINGERPRINT_KEY)?.into_bytes();
        let type_ = string(TYPE_KEY)?;
        let on_click_url = string(ON_CLICK_URL_KEY)?;
        let full_page_url = string(FULL_PAGE_URL_KEY)?;
        metadata.alt_text = string(ALT_TEXT_KEY)?;
        let animated_url = string(ANIMATED_URL_KEY)?;
        let dark_animated_url = string(DARK_ANIMATED_URL_KEY)?;
        let log_url = string(LOG_URL_KEY)?;
        let dark_log_url = string(DARK_LOG_URL_KEY)?;
        let cta_log_url = string(CTA_LOG_URL_KEY)?;
        let dark_cta_log_url = string(DARK_CTA_LOG_URL_KEY)?;
        let short_link = string(SHORT_LINK_KEY)?;
        metadata.mime_type = string(MIME_TYPE_KEY)?;
        metadata.dark_mime_type = string(DARK_MIME_TYPE_KEY)?;
        metadata.can_show_after_expiration = boolean(CAN_SHOW_AFTER_EXPIRATION_KEY)?;
        num_bytes[0] = integer(NUM_BYTES_KEY)?;
        num_bytes[1] = integer(DARK_NUM_BYTES_KEY)?;
        num_bytes[2] = integer(SUPER_G_NUM_BYTES_KEY)?;
        num_bytes[3] = integer(DARK_SUPER_G_NUM_BYTES_KEY)?;
        metadata.share_button_x = integer(SHARE_BUTTON_X)?;
        metadata.share_button_y = integer(SHARE_BUTTON_Y)?;
        metadata.share_button_opacity = double(SHARE_BUTTON_OPACITY)?;
        metadata.share_button_icon = string(SHARE_BUTTON_ICON)?;
        metadata.share_button_bg = string(SHARE_BUTTON_BG)?;
        metadata.dark_share_button_x = integer(DARK_SHARE_BUTTON_X)?;
        metadata.dark_share_button_y = integer(DARK_SHARE_BUTTON_Y)?;
        metadata.dark_share_button_opacity = double(DARK_SHARE_BUTTON_OPACITY)?;
        metadata.dark_share_button_icon = string(DARK_SHARE_BUTTON_ICON)?;
        metadata.dark_share_button_bg = string(DARK_SHARE_BUTTON_BG)?;
        let mural_url = string(MURAL_URL)?;
        let dark_mural_url = string(DARK_MURAL_URL)?;
        metadata.mural_metadata.is_animated_gif = boolean(IS_MURAL_ANIMATED_GIF)?;
        metadata.dark_mural_metadata.is_animated_gif = boolean(IS_DARK_MURAL_ANIMATED_GIF)?;
        metadata.mural_metadata.width_px = integer(MURAL_WIDTH_PX)?;
        metadata.mural_metadata.height_px = integer(MURAL_HEIGHT_PX)?;
        metadata.dark_mural_metadata.width_px = integer(DARK_MURAL_WIDTH_PX)?;
        metadata.dark_mural_metadata.height_px = integer(DARK_MURAL_HEIGHT_PX)?;
        metadata.mural_metadata.core_content_area.width_px = integer(MURAL_CORE_CONTENT_WIDTH_PX)?;
        metadata.mural_metadata.core_content_area.height_px =
            integer(MURAL_CORE_CONTENT_HEIGHT_PX)?;
        metadata.mural_metadata.core_content_area.left_px = integer(MURAL_CORE_CONTENT_LEFT_PX)?;
        metadata.mural_metadata.core_content_area.top_px = integer(MURAL_CORE_CONTENT_TOP_PX)?;
        metadata.dark_mural_metadata.core_content_area.width_px =
            integer(DARK_MURAL_CORE_CONTENT_WIDTH_PX)?;
        metadata.dark_mural_metadata.core_content_area.height_px =
            integer(DARK_MURAL_CORE_CONTENT_HEIGHT_PX)?;
        metadata.dark_mural_metadata.core_content_area.left_px =
            integer(DARK_MURAL_CORE_CONTENT_LEFT_PX)?;
        metadata.dark_mural_metadata.core_content_area.top_px =
            integer(DARK_MURAL_CORE_CONTENT_TOP_PX)?;
        let super_g_url = string(SUPER_G_URL_KEY)?;
        let dark_super_g_url = string(DARK_SUPER_G_URL_KEY)?;
        let small_url = string(SMALL_URL_KEY)?;
        metadata.small_width_px = integer(SMALL_WIDTH_PX_KEY)?;
        metadata.small_height_px = integer(SMALL_HEIGHT_PX_KEY)?;
        let dark_small_url = string(DARK_SMALL_URL_KEY)?;
        metadata.dark_small_width_px = integer(DARK_SMALL_WIDTH_PX_KEY)?;
        metadata.dark_small_height_px = integer(DARK_SMALL_HEIGHT_PX_KEY)?;
        metadata.width_px = integer(WIDTH_PX)?;
        metadata.height_px = integer(HEIGHT_PX)?;
        metadata.dark_width_px = integer(DARK_WIDTH_PX)?;
        metadata.dark_height_px = integer(DARK_HEIGHT_PX)?;
        metadata.iframe_width_px = integer(IFRAME_WIDTH_PX)?;
        metadata.iframe_height_px = integer(IFRAME_HEIGHT_PX)?;
        metadata.dark_background_color = string(DARK_BACKGROUND_COLOR_KEY)?;
        metadata.expiration_time = get_time_value(dict, EXPIRATION_TIME_KEY)?;

        if num_bytes.iter().any(|&n| n < 0) {
            return None;
        }

        metadata.type_ = logo_type_from_string(&type_);
        metadata.source_url = gurl(&source_url);
        metadata.on_click_url = gurl(&on_click_url);
        metadata.full_page_url = gurl(&full_page_url);
        metadata.animated_url = gurl(&animated_url);
        metadata.dark_animated_url = gurl(&dark_animated_url);
        metadata.log_url = gurl(&log_url);
        metadata.dark_log_url = gurl(&dark_log_url);
        metadata.cta_log_url = gurl(&cta_log_url);
        metadata.dark_cta_log_url = gurl(&dark_cta_log_url);
        metadata.short_link = gurl(&short_link);
        metadata.mural_metadata.mural_url = gurl(&mural_url);
        metadata.dark_mural_metadata.mural_url = gurl(&dark_mural_url);
        metadata.super_g_url = gurl(&super_g_url);
        metadata.dark_super_g_url = gurl(&dark_super_g_url);
        metadata.small_url = gurl(&small_url);
        metadata.dark_small_url = gurl(&dark_small_url);
        Some(metadata)
    }

    /// `LogoMetadataToString`. Returns the JSON text, or an empty string when
    /// the metadata cannot be written as JSON (`WriteJson` failed), such as a
    /// fingerprint that is not UTF-8.
    fn logo_metadata_to_string(metadata: &LogoMetadata, num_bytes: [i32; 4]) -> String {
        let mut dict = Dict::new();
        set_str(&mut dict, SOURCE_URL_KEY, &spec_of(&metadata.source_url));
        let Ok(fingerprint) = String::from_utf8(metadata.fingerprint.clone()) else {
            return String::new();
        };
        set_str(&mut dict, FINGERPRINT_KEY, &fingerprint);
        set_str(&mut dict, TYPE_KEY, logo_type_to_string(metadata.type_));
        set_str(
            &mut dict,
            ON_CLICK_URL_KEY,
            &spec_of(&metadata.on_click_url),
        );
        set_str(
            &mut dict,
            FULL_PAGE_URL_KEY,
            &spec_of(&metadata.full_page_url),
        );
        set_str(&mut dict, ALT_TEXT_KEY, &metadata.alt_text);
        set_str(
            &mut dict,
            ANIMATED_URL_KEY,
            &spec_of(&metadata.animated_url),
        );
        set_str(
            &mut dict,
            DARK_ANIMATED_URL_KEY,
            &spec_of(&metadata.dark_animated_url),
        );
        set_str(&mut dict, LOG_URL_KEY, &spec_of(&metadata.log_url));
        set_str(
            &mut dict,
            DARK_LOG_URL_KEY,
            &spec_of(&metadata.dark_log_url),
        );
        set_str(&mut dict, CTA_LOG_URL_KEY, &spec_of(&metadata.cta_log_url));
        set_str(
            &mut dict,
            DARK_CTA_LOG_URL_KEY,
            &spec_of(&metadata.dark_cta_log_url),
        );
        set_str(&mut dict, SHORT_LINK_KEY, &spec_of(&metadata.short_link));
        set_str(&mut dict, MIME_TYPE_KEY, &metadata.mime_type);
        set_str(&mut dict, DARK_MIME_TYPE_KEY, &metadata.dark_mime_type);
        set_str(&mut dict, SHARE_BUTTON_ICON, &metadata.share_button_icon);
        set_str(&mut dict, SHARE_BUTTON_BG, &metadata.share_button_bg);
        set_str(
            &mut dict,
            DARK_SHARE_BUTTON_ICON,
            &metadata.dark_share_button_icon,
        );
        set_str(
            &mut dict,
            DARK_SHARE_BUTTON_BG,
            &metadata.dark_share_button_bg,
        );
        set_str(
            &mut dict,
            DARK_BACKGROUND_COLOR_KEY,
            &metadata.dark_background_color,
        );
        set_str(
            &mut dict,
            MURAL_URL,
            &spec_of(&metadata.mural_metadata.mural_url),
        );
        set_str(
            &mut dict,
            DARK_MURAL_URL,
            &spec_of(&metadata.dark_mural_metadata.mural_url),
        );
        set_str(&mut dict, SUPER_G_URL_KEY, &spec_of(&metadata.super_g_url));
        set_str(
            &mut dict,
            DARK_SUPER_G_URL_KEY,
            &spec_of(&metadata.dark_super_g_url),
        );
        set_str(&mut dict, SMALL_URL_KEY, &spec_of(&metadata.small_url));
        set_str(
            &mut dict,
            DARK_SMALL_URL_KEY,
            &spec_of(&metadata.dark_small_url),
        );

        set_int(&mut dict, NUM_BYTES_KEY, num_bytes[0]);
        set_int(&mut dict, DARK_NUM_BYTES_KEY, num_bytes[1]);
        set_int(&mut dict, SUPER_G_NUM_BYTES_KEY, num_bytes[2]);
        set_int(&mut dict, DARK_SUPER_G_NUM_BYTES_KEY, num_bytes[3]);
        set_int(&mut dict, SHARE_BUTTON_X, metadata.share_button_x);
        set_int(&mut dict, SHARE_BUTTON_Y, metadata.share_button_y);
        set_int(&mut dict, DARK_SHARE_BUTTON_X, metadata.dark_share_button_x);
        set_int(&mut dict, DARK_SHARE_BUTTON_Y, metadata.dark_share_button_y);
        set_int(&mut dict, WIDTH_PX, metadata.width_px);
        set_int(&mut dict, HEIGHT_PX, metadata.height_px);
        set_int(&mut dict, DARK_WIDTH_PX, metadata.dark_width_px);
        set_int(&mut dict, DARK_HEIGHT_PX, metadata.dark_height_px);
        set_int(&mut dict, IFRAME_WIDTH_PX, metadata.iframe_width_px);
        set_int(&mut dict, IFRAME_HEIGHT_PX, metadata.iframe_height_px);
        set_int(&mut dict, MURAL_WIDTH_PX, metadata.mural_metadata.width_px);
        set_int(
            &mut dict,
            MURAL_HEIGHT_PX,
            metadata.mural_metadata.height_px,
        );
        set_int(
            &mut dict,
            DARK_MURAL_WIDTH_PX,
            metadata.dark_mural_metadata.width_px,
        );
        set_int(
            &mut dict,
            DARK_MURAL_HEIGHT_PX,
            metadata.dark_mural_metadata.height_px,
        );
        set_int(
            &mut dict,
            MURAL_CORE_CONTENT_WIDTH_PX,
            metadata.mural_metadata.core_content_area.width_px,
        );
        set_int(
            &mut dict,
            MURAL_CORE_CONTENT_HEIGHT_PX,
            metadata.mural_metadata.core_content_area.height_px,
        );
        set_int(
            &mut dict,
            MURAL_CORE_CONTENT_LEFT_PX,
            metadata.mural_metadata.core_content_area.left_px,
        );
        set_int(
            &mut dict,
            MURAL_CORE_CONTENT_TOP_PX,
            metadata.mural_metadata.core_content_area.top_px,
        );
        set_int(
            &mut dict,
            DARK_MURAL_CORE_CONTENT_WIDTH_PX,
            metadata.dark_mural_metadata.core_content_area.width_px,
        );
        set_int(
            &mut dict,
            DARK_MURAL_CORE_CONTENT_HEIGHT_PX,
            metadata.dark_mural_metadata.core_content_area.height_px,
        );
        set_int(
            &mut dict,
            DARK_MURAL_CORE_CONTENT_LEFT_PX,
            metadata.dark_mural_metadata.core_content_area.left_px,
        );
        set_int(
            &mut dict,
            DARK_MURAL_CORE_CONTENT_TOP_PX,
            metadata.dark_mural_metadata.core_content_area.top_px,
        );
        set_int(&mut dict, SMALL_WIDTH_PX_KEY, metadata.small_width_px);
        set_int(&mut dict, SMALL_HEIGHT_PX_KEY, metadata.small_height_px);
        set_int(
            &mut dict,
            DARK_SMALL_WIDTH_PX_KEY,
            metadata.dark_small_width_px,
        );
        set_int(
            &mut dict,
            DARK_SMALL_HEIGHT_PX_KEY,
            metadata.dark_small_height_px,
        );

        dict.insert(
            CAN_SHOW_AFTER_EXPIRATION_KEY.to_string(),
            Value::Bool(metadata.can_show_after_expiration),
        );
        dict.insert(
            IS_MURAL_ANIMATED_GIF.to_string(),
            Value::Bool(metadata.mural_metadata.is_animated_gif),
        );
        dict.insert(
            IS_DARK_MURAL_ANIMATED_GIF.to_string(),
            Value::Bool(metadata.dark_mural_metadata.is_animated_gif),
        );
        dict.insert(
            SHARE_BUTTON_OPACITY.to_string(),
            Value::Double(metadata.share_button_opacity),
        );
        dict.insert(
            DARK_SHARE_BUTTON_OPACITY.to_string(),
            Value::Double(metadata.dark_share_button_opacity),
        );
        set_time_value(&mut dict, EXPIRATION_TIME_KEY, metadata.expiration_time);
        Value::Dict(dict).to_json()
    }

    fn update_metadata(&mut self, metadata: Option<LogoMetadata>) {
        self.metadata = metadata;
        self.metadata_is_valid = true;
    }

    /// If the metadata is not in memory, reads it from disk. If no logo is
    /// cached, the metadata becomes `None`.
    fn read_metadata_if_needed(&mut self) {
        if self.metadata_is_valid {
            return;
        }
        let mut metadata = None;
        let dir = LogoCacheDir::open(&self.cache_directory, false);
        let mut text = Vec::new();
        if dir.is_valid() && dir.read_file(OsStr::new(METADATA_FILE_NAME), &mut text) {
            let mut num_bytes = [
                self.logo_num_bytes,
                self.dark_logo_num_bytes,
                self.super_g_num_bytes,
                self.dark_super_g_num_bytes,
            ];
            metadata = Self::logo_metadata_from_string(&text, &mut num_bytes);
            [
                self.logo_num_bytes,
                self.dark_logo_num_bytes,
                self.super_g_num_bytes,
                self.dark_super_g_num_bytes,
            ] = num_bytes;
            if metadata.is_none() {
                // Delete corrupt metadata and logo.
                delete_logo_and_metadata_in_dir(&dir);
            }
        }
        self.update_metadata(metadata);
    }

    /// Writes the metadata for the cached logo to disk.
    fn write_metadata(&mut self) {
        let dir = LogoCacheDir::open(&self.cache_directory, true);
        if !dir.is_valid() {
            return;
        }
        let Some(metadata) = self.metadata.as_ref() else {
            return;
        };
        let text = Self::logo_metadata_to_string(metadata, self.num_bytes());
        dir.write_file(OsStr::new(METADATA_FILE_NAME), text.as_bytes());
    }

    fn num_bytes(&self) -> [i32; 4] {
        [
            self.logo_num_bytes,
            self.dark_logo_num_bytes,
            self.super_g_num_bytes,
            self.dark_super_g_num_bytes,
        ]
    }

    /// Writes `metadata` to the metadata file and the encoded images to the
    /// logo files.
    fn write_logo(
        &mut self,
        encoded_image: Option<&Vec<u8>>,
        dark_encoded_image: Option<&Vec<u8>>,
        super_g_encoded_image: Option<&Vec<u8>>,
        dark_super_g_encoded_image: Option<&Vec<u8>>,
    ) {
        if self.metadata.is_none() {
            self.delete_logo_and_metadata();
            return;
        }
        let dir = LogoCacheDir::open(&self.cache_directory, true);
        if !dir.is_valid() {
            return;
        }
        // To minimize the chances of ending up in an undetectably broken state:
        // first delete the metadata file, then update the logo files, then
        // update the metadata file.
        if !dir.remove_file(OsStr::new(METADATA_FILE_NAME)) {
            return;
        }
        let write_if_present = |filename: &str, data: Option<&Vec<u8>>| -> bool {
            match data {
                None => true,
                Some(data) => dir.write_file(OsStr::new(filename), data),
            }
        };
        if !write_if_present(LOGO_FILE_NAME, encoded_image)
            || !write_if_present(DARK_LOGO_FILE_NAME, dark_encoded_image)
            || !write_if_present(SUPER_G_LOGO_FILE_NAME, super_g_encoded_image)
            || !write_if_present(DARK_SUPER_G_LOGO_FILE_NAME, dark_super_g_encoded_image)
        {
            delete_logo_and_metadata_in_dir(&dir);
            return;
        }
        if let Some(metadata) = self.metadata.as_ref() {
            let text = Self::logo_metadata_to_string(metadata, self.num_bytes());
            dir.write_file(OsStr::new(METADATA_FILE_NAME), text.as_bytes());
        }
    }

    /// Deletes all the cache files.
    fn delete_logo_and_metadata(&mut self) {
        let dir = LogoCacheDir::open(&self.cache_directory, false);
        if dir.is_valid() {
            delete_logo_and_metadata_in_dir(&dir);
        }
    }

    /// `LogoCache::GetLogoPath`.
    pub fn logo_path(&self) -> PathBuf {
        self.cache_directory.join(LOGO_FILE_NAME)
    }

    /// `LogoCache::GetDarkLogoPath`.
    pub fn dark_logo_path(&self) -> PathBuf {
        self.cache_directory.join(DARK_LOGO_FILE_NAME)
    }

    /// `LogoCache::GetSuperGLogoPathForTesting`.
    pub fn super_g_logo_path_for_testing(&self) -> PathBuf {
        self.cache_directory.join(SUPER_G_LOGO_FILE_NAME)
    }

    /// `LogoCache::GetDarkSuperGLogoPathForTesting`.
    pub fn dark_super_g_logo_path_for_testing(&self) -> PathBuf {
        self.cache_directory.join(DARK_SUPER_G_LOGO_FILE_NAME)
    }

    /// `LogoCache::GetMetadataPath`.
    pub fn metadata_path(&self) -> PathBuf {
        self.cache_directory.join(METADATA_FILE_NAME)
    }
}
