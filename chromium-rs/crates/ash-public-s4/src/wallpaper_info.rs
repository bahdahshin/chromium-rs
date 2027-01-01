// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The wallpaper that is shown for a user, and its preference dictionary, from
//! `ash/public/cpp/wallpaper/wallpaper_info.h` and `wallpaper_info.cc`.

use std::fmt;
use std::time::SystemTime;

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use ui_gfx_s1::image_skia::ImageSkia;
use url_parse_s1::gurl;

use crate::backdrop_wallpaper::ImageType;
use crate::google_photos_wallpaper_params::GooglePhotosWallpaperParams;
use crate::online_wallpaper_params::OnlineWallpaperParams;
use crate::online_wallpaper_variant::OnlineWallpaperVariant;
use crate::wallpaper_types::{
    is_allowed_in_prefs, WallpaperLayout, WallpaperType, NUM_WALLPAPER_LAYOUT,
};

// Names of nodes with wallpaper info in the `kUserWallpaperInfo` dictionary.
pub const NEW_WALLPAPER_ASSET_ID_NODE_NAME: &str = "asset_id";
pub const NEW_WALLPAPER_COLLECTION_ID_NODE_NAME: &str = "collection_id";
pub const NEW_WALLPAPER_DATE_NODE_NAME: &str = "date";
pub const NEW_WALLPAPER_DEDUP_KEY_NODE_NAME: &str = "dedup_key";
pub const NEW_WALLPAPER_LOCATION_NODE_NAME: &str = "file";
pub const NEW_WALLPAPER_USER_FILE_PATH_NODE_NAME: &str = "file_path";
pub const NEW_WALLPAPER_LAYOUT_NODE_NAME: &str = "layout";
pub const NEW_WALLPAPER_TYPE_NODE_NAME: &str = "type";
pub const NEW_WALLPAPER_UNIT_ID_NODE_NAME: &str = "unit_id";
pub const NEW_WALLPAPER_VARIANT_LIST_NODE_NAME: &str = "variants";

// Names of nodes for the online wallpaper variant dictionary.
pub const ONLINE_WALLPAPER_TYPE_NODE_NAME: &str = "online_image_type";
pub const ONLINE_WALLPAPER_URL_NODE_NAME: &str = "url";

/// The wallpaper of a user, and what is saved about it in the preferences.
#[derive(Clone)]
pub struct WallpaperInfo {
    /// Either file name of migrated wallpaper including first directory level
    /// (corresponding to user wallpaper_files_id), online wallpaper URL, or
    /// Google Photos id. For SeaPen wallpaper, location is a uint32 id as a
    /// string.
    pub location: String,
    /// `user_file_path` is the full path of the wallpaper file and is used as
    /// the new CurrentWallpaper key.
    pub user_file_path: String,
    pub layout: WallpaperLayout,
    /// The type. `r#type` in the C++ struct.
    pub r#type: WallpaperType,
    /// The timestamp at which this wallpaper was first rendered. Re-rendering
    /// this wallpaper, or rendering another variant of it, does not change it.
    pub date: Time,
    /// Applicable if the type is `OnceGooglePhotos` or `DailyGooglePhotos`.
    pub dedup_key: Option<String>,
    /// Applicable if the type is `Online` or `Daily`.
    pub asset_id: Option<u64>,
    /// Applicable if the type is `Online` or `Daily`.
    pub collection_id: String,
    /// Applicable if the type is `Online` or `Daily`.
    pub unit_id: Option<u64>,
    /// Applicable if the type is `Online` or `Daily`.
    pub variants: Vec<OnlineWallpaperVariant>,
    /// Not empty if the type is `OneShot`. Filled in by `ShowWallpaperImage`
    /// when the image is already decoded.
    pub one_shot_wallpaper: ImageSkia,
}

/// `base::Time::Now()`: the system clock, in the `Time` of chromium-base.
fn time_now() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(TimeDelta::ZERO, |elapsed| {
            TimeDelta::from_micros(i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX))
        });
    Time::UNIX_EPOCH + since_unix_epoch
}

/// The text of a GURL spec. A canonical spec is ASCII, so no byte is replaced.
fn spec_string(url: &url_s2::gurl::GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `PopulateOnlineWallpaperInfo`: fills in the online fields of `info`.
fn populate_online_wallpaper_info(info: &mut WallpaperInfo, info_dict: &Dict) {
    let asset_id_str = find_string(info_dict, NEW_WALLPAPER_ASSET_ID_NODE_NAME);
    let collection_id = find_string(info_dict, NEW_WALLPAPER_COLLECTION_ID_NODE_NAME);
    let dedup_key = find_string(info_dict, NEW_WALLPAPER_DEDUP_KEY_NODE_NAME);
    let unit_id_str = find_string(info_dict, NEW_WALLPAPER_UNIT_ID_NODE_NAME);
    let variant_list = match info_dict.get(NEW_WALLPAPER_VARIANT_LIST_NODE_NAME) {
        Some(Value::List(list)) => Some(list),
        _ => None,
    };

    info.collection_id = collection_id.unwrap_or_default().to_string();
    info.dedup_key = dedup_key.map(str::to_string);

    if let Some(asset_id) = asset_id_str.and_then(string_to_int::<u64>) {
        info.asset_id = Some(asset_id);
    }
    if let Some(unit_id) = unit_id_str.and_then(string_to_int::<u64>) {
        info.unit_id = Some(unit_id);
    }

    if let Some(variant_list) = variant_list {
        info.variants = parse_variants(variant_list);
    }
}

/// The variants of a `variants` list. An entry that is not a dictionary, or
/// that lacks a field, is skipped, as in C++.
fn parse_variants(variant_list: &List) -> Vec<OnlineWallpaperVariant> {
    let mut variants = Vec::new();
    for variant_info_value in variant_list {
        let Value::Dict(variant_info) = variant_info_value else {
            continue;
        };
        let variant_asset_id_str = find_string(variant_info, NEW_WALLPAPER_ASSET_ID_NODE_NAME);
        let url = find_string(variant_info, ONLINE_WALLPAPER_URL_NODE_NAME);
        let image_type = match variant_info.get(ONLINE_WALLPAPER_TYPE_NODE_NAME) {
            Some(Value::Int(value)) => Some(*value),
            _ => None,
        };
        if let (Some(asset_text), Some(url), Some(image_type)) =
            (variant_asset_id_str, url, image_type)
        {
            if let Some(variant_asset_id) = string_to_int::<u64>(asset_text) {
                variants.push(OnlineWallpaperVariant::new(
                    variant_asset_id,
                    gurl(url),
                    ImageType(image_type),
                ));
            }
        }
    }
    variants
}

/// `FindString`: the string at `key`, if the value there is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

impl Default for WallpaperInfo {
    /// The C++ default constructor: the center layout, and the type `Count`
    /// that means that no wallpaper is set.
    fn default() -> Self {
        WallpaperInfo {
            location: String::new(),
            user_file_path: String::new(),
            layout: WallpaperLayout::Center,
            r#type: WallpaperType::Count,
            date: Time::default(),
            dedup_key: None,
            asset_id: None,
            collection_id: String::new(),
            unit_id: None,
            variants: Vec::new(),
            one_shot_wallpaper: ImageSkia::default(),
        }
    }
}

impl WallpaperInfo {
    /// The constructor for an online wallpaper. `target_variant` must be one of
    /// `online_wallpaper_params.variants`.
    pub fn from_online(
        online_wallpaper_params: &OnlineWallpaperParams,
        target_variant: &OnlineWallpaperVariant,
    ) -> Self {
        WallpaperInfo {
            location: spec_string(&target_variant.raw_url),
            layout: online_wallpaper_params.layout,
            r#type: if online_wallpaper_params.daily_refresh_enabled {
                WallpaperType::Daily
            } else {
                WallpaperType::Online
            },
            date: time_now(),
            asset_id: Some(target_variant.asset_id),
            collection_id: online_wallpaper_params.collection_id.clone(),
            unit_id: Some(online_wallpaper_params.unit_id),
            variants: online_wallpaper_params.variants.clone(),
            ..WallpaperInfo::default()
        }
    }

    /// The constructor for a Google Photos wallpaper.
    pub fn from_google_photos(
        google_photos_wallpaper_params: &GooglePhotosWallpaperParams,
    ) -> Self {
        let mut info = WallpaperInfo {
            layout: google_photos_wallpaper_params.layout,
            date: time_now(),
            ..WallpaperInfo::default()
        };
        if google_photos_wallpaper_params.daily_refresh_enabled {
            info.r#type = WallpaperType::DailyGooglePhotos;
            info.collection_id = google_photos_wallpaper_params.id.clone();
        } else {
            info.r#type = WallpaperType::OnceGooglePhotos;
            info.location = google_photos_wallpaper_params.id.clone();
            info.dedup_key = google_photos_wallpaper_params.dedup_key.clone();
        }
        info
    }

    /// The constructor that takes the fields.
    pub fn new(
        location: String,
        layout: WallpaperLayout,
        wallpaper_type: WallpaperType,
        date: Time,
        user_file_path: String,
    ) -> Self {
        WallpaperInfo {
            location,
            user_file_path,
            layout,
            r#type: wallpaper_type,
            date,
            ..WallpaperInfo::default()
        }
    }

    /// Tells whether the same wallpaper has been selected. The `location` is
    /// not compared for every type: see the comments on each case.
    pub fn matches_selection(&self, other: &WallpaperInfo) -> bool {
        match self.r#type {
            WallpaperType::Online | WallpaperType::Daily => {
                self.r#type == other.r#type
                    && self.layout == other.layout
                    && self.collection_id == other.collection_id
                    && self.unit_id == other.unit_id
                    && self.variants == other.variants
            }
            WallpaperType::OnceGooglePhotos | WallpaperType::DailyGooglePhotos => {
                self.location == other.location
                    && self.layout == other.layout
                    && self.collection_id == other.collection_id
            }
            // `location` is skipped for customized wallpaper as it includes
            // files id which is different between devices even it refers to
            // the same file. Comparing `user_file_path` is enough.
            WallpaperType::Customized => {
                self.r#type == other.r#type
                    && self.layout == other.layout
                    && self.user_file_path == other.user_file_path
            }
            WallpaperType::SeaPen
            | WallpaperType::Default
            | WallpaperType::Policy
            | WallpaperType::ThirdParty
            | WallpaperType::Device
            | WallpaperType::OneShot
            | WallpaperType::Oobe
            | WallpaperType::Count => {
                self.r#type == other.r#type
                    && self.layout == other.layout
                    && self.location == other.location
            }
        }
    }

    /// Tells whether the exact same wallpaper image is active. This takes the
    /// current variant into account, unlike `matches_selection`.
    pub fn matches_asset(&self, other: &WallpaperInfo) -> bool {
        if !self.matches_selection(other) {
            return false;
        }
        match self.r#type {
            WallpaperType::Online | WallpaperType::Daily => self.location == other.location,
            WallpaperType::OnceGooglePhotos
            | WallpaperType::DailyGooglePhotos
            | WallpaperType::Customized
            | WallpaperType::Default
            | WallpaperType::Policy
            | WallpaperType::ThirdParty
            | WallpaperType::Device
            | WallpaperType::OneShot
            | WallpaperType::Oobe
            | WallpaperType::SeaPen
            | WallpaperType::Count => true,
        }
    }

    /// Converts a local or remote syncable pref dictionary to a `WallpaperInfo`.
    /// Returns `None` if the dictionary has an invalid value, which may come
    /// from a future version, such as an unknown wallpaper type.
    pub fn from_dict(dict: &Dict) -> Option<WallpaperInfo> {
        let location = find_string(dict, NEW_WALLPAPER_LOCATION_NODE_NAME);
        let file_path = find_string(dict, NEW_WALLPAPER_USER_FILE_PATH_NODE_NAME);
        let layout = find_int(dict, NEW_WALLPAPER_LAYOUT_NODE_NAME);
        let type_value = find_int(dict, NEW_WALLPAPER_TYPE_NODE_NAME);
        let date_string = find_string(dict, NEW_WALLPAPER_DATE_NODE_NAME);

        let (Some(location), Some(layout), Some(type_value), Some(date_string)) =
            (location, layout, type_value, date_string)
        else {
            return None;
        };

        // A type from a newer release is skipped, and so is a negative value,
        // which is no type at all.
        let wallpaper_type = match wallpaper_type_from_i32(type_value) {
            Some(wallpaper_type) if wallpaper_type != WallpaperType::Count => wallpaper_type,
            _ => return None,
        };
        debug_assert!(
            is_allowed_in_prefs(wallpaper_type),
            "Invalid WallpaperType={} in prefs",
            wallpaper_type.as_i32()
        );

        let date_val: i64 = string_to_int(date_string)?;
        let layout = WallpaperLayout::from_i32(layout)
            .filter(|layout| layout.as_i32() < NUM_WALLPAPER_LAYOUT)?;

        let mut info = WallpaperInfo {
            r#type: wallpaper_type,
            location: location.to_string(),
            // The old wallpaper didn't include file path information. For
            // migration, a missing `file_path` gives an empty path.
            user_file_path: file_path.unwrap_or_default().to_string(),
            layout,
            date: Time::from_origin(TimeDelta::from_micros(date_val)),
            ..WallpaperInfo::default()
        };
        populate_online_wallpaper_info(&mut info, dict);
        Some(info)
    }

    /// The dictionary representation of the wallpaper, to save in the prefs.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        if let Some(asset_id) = self.asset_id {
            dict.insert(
                NEW_WALLPAPER_ASSET_ID_NODE_NAME.to_string(),
                Value::String(asset_id.to_string()),
            );
        }
        if let Some(unit_id) = self.unit_id {
            dict.insert(
                NEW_WALLPAPER_UNIT_ID_NODE_NAME.to_string(),
                Value::String(unit_id.to_string()),
            );
        }

        let mut online_wallpaper_variant_list = List::new();
        for variant in &self.variants {
            let mut online_wallpaper_variant_dict = Dict::new();
            online_wallpaper_variant_dict.insert(
                NEW_WALLPAPER_ASSET_ID_NODE_NAME.to_string(),
                Value::String(variant.asset_id.to_string()),
            );
            online_wallpaper_variant_dict.insert(
                ONLINE_WALLPAPER_URL_NODE_NAME.to_string(),
                Value::String(spec_string(&variant.raw_url)),
            );
            online_wallpaper_variant_dict.insert(
                ONLINE_WALLPAPER_TYPE_NODE_NAME.to_string(),
                Value::Int(variant.r#type.0),
            );
            online_wallpaper_variant_list.push(Value::Dict(online_wallpaper_variant_dict));
        }
        dict.insert(
            NEW_WALLPAPER_VARIANT_LIST_NODE_NAME.to_string(),
            Value::List(online_wallpaper_variant_list),
        );

        dict.insert(
            NEW_WALLPAPER_COLLECTION_ID_NODE_NAME.to_string(),
            Value::String(self.collection_id.clone()),
        );
        dict.insert(
            NEW_WALLPAPER_DATE_NODE_NAME.to_string(),
            Value::String(self.date.since_origin().in_micros().to_string()),
        );
        if let Some(dedup_key) = &self.dedup_key {
            dict.insert(
                NEW_WALLPAPER_DEDUP_KEY_NODE_NAME.to_string(),
                Value::String(dedup_key.clone()),
            );
        }
        dict.insert(
            NEW_WALLPAPER_LOCATION_NODE_NAME.to_string(),
            Value::String(self.location.clone()),
        );
        dict.insert(
            NEW_WALLPAPER_USER_FILE_PATH_NODE_NAME.to_string(),
            Value::String(self.user_file_path.clone()),
        );
        dict.insert(
            NEW_WALLPAPER_LAYOUT_NODE_NAME.to_string(),
            Value::Int(self.layout.as_i32()),
        );
        dict.insert(
            NEW_WALLPAPER_TYPE_NODE_NAME.to_string(),
            Value::Int(self.r#type.as_i32()),
        );
        dict
    }
}

/// `FindInt`: the integer at `key`, if the value there is an integer.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// The wallpaper type with the integer value `value`. Returns `None` for a
/// value that no type has, which includes every negative number.
fn wallpaper_type_from_i32(value: i32) -> Option<WallpaperType> {
    let wallpaper_type = match value {
        0 => WallpaperType::Daily,
        1 => WallpaperType::Customized,
        2 => WallpaperType::Default,
        4 => WallpaperType::Online,
        5 => WallpaperType::Policy,
        6 => WallpaperType::ThirdParty,
        7 => WallpaperType::Device,
        8 => WallpaperType::OneShot,
        10 => WallpaperType::DailyGooglePhotos,
        11 => WallpaperType::OnceGooglePhotos,
        12 => WallpaperType::Oobe,
        13 => WallpaperType::SeaPen,
        14 => WallpaperType::Count,
        _ => return None,
    };
    Some(wallpaper_type)
}

/// For logging use only: the text representation of the wallpaper info, as the
/// C++ `operator<<` writes it. The date is written as microseconds since the
/// Windows epoch, not as `base::Time` prints it.
impl fmt::Display for WallpaperInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "WallpaperInfo:")?;
        writeln!(f, "  location: {}", self.location)?;
        writeln!(f, "  user_file_path: {}", self.user_file_path)?;
        writeln!(f, "  layout: {}", self.layout.as_i32())?;
        writeln!(f, "  type: {}", self.r#type.as_i32())?;
        writeln!(f, "  date: {}", self.date.since_origin().in_micros())?;
        writeln!(
            f,
            "  dedup_key: {}",
            self.dedup_key.as_deref().unwrap_or("")
        )?;
        // `value_or(-1)` on a `uint64_t` gives the largest value.
        writeln!(f, "  asset_id: {}", self.asset_id.unwrap_or(u64::MAX))?;
        writeln!(f, "  collection_id: {}", self.collection_id)?;
        writeln!(f, "  unit_id: {}", self.unit_id.unwrap_or(u64::MAX))?;
        writeln!(f, "  variants_size: {}", self.variants.len())
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use components_user_manager_s1::account_id::AccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::*;
    use crate::google_photos_wallpaper_params::GooglePhotosWallpaperParams;
    use crate::online_wallpaper_params::OnlineWallpaperParams;
    use crate::online_wallpaper_variant::OnlineWallpaperVariant;
    use crate::wallpaper_types::WallpaperLayout;

    const ASSET_ID: u64 = 1;
    const UNIT_ID: u64 = 1;

    fn account_id_1() -> AccountId {
        AccountId::from_user_email_gaia_id("user1@test.com", GaiaId::new("11111".to_string()))
    }

    #[test]
    fn from_dict_returns_none_for_invalid_values() {
        {
            // Invalid type.
            let actual_info = WallpaperInfo::new(
                String::new(),
                WallpaperLayout::CenterCropped,
                WallpaperType::Count,
                time_now(),
                String::new(),
            );
            let dict = actual_info.to_dict();
            assert!(WallpaperInfo::from_dict(&dict).is_none());
        }
        {
            // Invalid layout.
            let layout = WallpaperLayout::from_i32(NUM_WALLPAPER_LAYOUT);
            assert!(layout.is_none());
            let actual_info = WallpaperInfo::new(
                String::new(),
                WallpaperLayout::Tile,
                WallpaperType::Online,
                time_now(),
                String::new(),
            );
            let mut dict = actual_info.to_dict();
            dict.insert(
                NEW_WALLPAPER_LAYOUT_NODE_NAME.to_string(),
                Value::Int(NUM_WALLPAPER_LAYOUT),
            );
            assert!(WallpaperInfo::from_dict(&dict).is_none());
        }
    }

    #[test]
    fn to_and_from_dict() {
        {
            // WallpaperType::Online
            let params = OnlineWallpaperParams::new(
                account_id_1(),
                String::new(),
                WallpaperLayout::CenterCropped,
                false,
                false,
                false,
                UNIT_ID,
                vec![OnlineWallpaperVariant::new(
                    ASSET_ID,
                    gurl("https://example.com/image.png"),
                    ImageType::IMAGE_TYPE_UNKNOWN,
                )],
            );
            let actual_info = WallpaperInfo::from_online(&params, &params.variants[0]);
            let dict = actual_info.to_dict();
            let expected_info = WallpaperInfo::from_dict(&dict);
            let expected_info = expected_info.as_ref();
            assert!(expected_info.is_some());
            if let Some(expected_info) = expected_info {
                assert!(actual_info.matches_asset(expected_info));
            }
        }
        {
            // WallpaperType::OnceGooglePhotos
            let params = GooglePhotosWallpaperParams::new(
                account_id_1(),
                "id".to_string(),
                false,
                WallpaperLayout::CenterCropped,
                false,
                Some("dedup_key".to_string()),
            );
            let actual_info = WallpaperInfo::from_google_photos(&params);
            let dict = actual_info.to_dict();
            let expected_info = WallpaperInfo::from_dict(&dict);
            assert!(expected_info.is_some());
            if let Some(expected_info) = expected_info {
                assert!(actual_info.matches_asset(&expected_info));
            }
        }
        {
            // WallpaperType::Customized
            let actual_info = WallpaperInfo::new(
                String::new(),
                WallpaperLayout::CenterCropped,
                WallpaperType::Customized,
                time_now(),
                String::new(),
            );
            let dict = actual_info.to_dict();
            let expected_info = WallpaperInfo::from_dict(&dict);
            assert!(expected_info.is_some());
            if let Some(expected_info) = expected_info {
                assert!(actual_info.matches_asset(&expected_info));
            }
        }
    }

    #[test]
    fn date_is_kept_in_microseconds() {
        let date = Time::from_origin(TimeDelta::from_micros(13_000_000_000_123_456));
        let info = WallpaperInfo::new(
            "file".to_string(),
            WallpaperLayout::Stretch,
            WallpaperType::Customized,
            date,
            "/path".to_string(),
        );
        let dict = info.to_dict();
        assert_eq!(
            dict.get(NEW_WALLPAPER_DATE_NODE_NAME),
            Some(&Value::String("13000000000123456".to_string()))
        );
        let parsed = WallpaperInfo::from_dict(&dict);
        assert!(parsed.is_some());
        if let Some(parsed) = parsed {
            assert_eq!(parsed.date, date);
            assert_eq!(parsed.user_file_path, "/path");
            assert_eq!(parsed.layout, WallpaperLayout::Stretch);
        }
    }
}
