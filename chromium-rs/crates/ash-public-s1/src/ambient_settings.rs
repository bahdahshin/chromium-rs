// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ambient mode settings, `ash/public/cpp/ambient/common/ambient_settings.h`.

/// The source of ambient images. This stands in for
/// `personalization_app::mojom::TopicSource`, which no crate has yet. The values
/// are persisted, so they match the mojom enum.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TopicSource {
    /// Google Photos.
    GooglePhotos = 0,
    /// Art related sources in Backdrop server.
    ArtGallery = 1,
    /// For all video screensavers.
    Video = 2,
}

pub const AMBIENT_MODE_RECENT_HIGHLIGHTS_ALBUM_ID: &str = "RecentHighlights";
pub const AMBIENT_MODE_FEATURED_PHOTO_ALBUM_ID: &str = "FeaturedPhoto";
pub const AMBIENT_MODE_FINE_ART_ALBUM_ID: &str = "FineArt";
pub const AMBIENT_MODE_EARTH_AND_SPACE_ALBUM_ID: &str = "EarthAndSpace";
pub const AMBIENT_MODE_STREET_ART_ALBUM_ID: &str = "StreetArt";
pub const AMBIENT_MODE_CAPTURED_ON_PIXEL_ALBUM_ID: &str = "CapturedOnPixel";

/// A setting of the Art gallery topic source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArtSetting {
    pub setting_id: i32,
    /// Album ID for Art category, used in Settings UI to select Art categories.
    pub album_id: String,
    /// Whether the setting is enabled in the Art gallery topic source.
    pub enabled: bool,
    /// Whether the setting is visible to the user. This is controlled by feature
    /// parameters to allow remotely disabling certain categories.
    pub visible: bool,
    /// UTF-8 encoded.
    pub title: String,
    /// UTF-8 encoded.
    pub description: String,
    pub preview_image_url: String,
}

/// The unit of the temperature that the weather section shows. The values are
/// recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmbientModeTemperatureUnit {
    Fahrenheit = 0,
    Celsius = 1,
}

impl AmbientModeTemperatureUnit {
    /// The smallest value of the enum.
    pub const MIN_VALUE: Self = Self::Fahrenheit;
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::Celsius;
}

/// The ambient mode settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmbientSettings {
    pub topic_source: TopicSource,
    /// Only a subset Settings of Art gallery.
    pub art_settings: Vec<ArtSetting>,
    /// Only selected album.
    pub selected_album_ids: Vec<String>,
    /// This setting is not exposed to the user as right now we are expecting
    /// weather info to always show on ambient.
    pub show_weather: bool,
    pub temperature_unit: AmbientModeTemperatureUnit,
}

impl Default for AmbientSettings {
    fn default() -> Self {
        Self {
            topic_source: TopicSource::ArtGallery,
            art_settings: Vec::new(),
            selected_album_ids: Vec::new(),
            show_weather: true,
            temperature_unit: AmbientModeTemperatureUnit::Fahrenheit,
        }
    }
}

/// An album of the user's Google Photos. It is not copyable, as in C++.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PersonalAlbum {
    /// ID of this album.
    pub album_id: String,
    /// UTF-8 encoded.
    pub album_name: String,
    /// Whether the album is selected in the Google Photos topic source.
    pub selected: bool,
    /// UTF-8 encoded.
    pub description: String,
    pub number_of_photos: i32,
    /// Preview image of this album.
    pub banner_image_url: String,
    /// Preview images if this album is Recent highlights.
    pub preview_image_urls: Vec<String>,
}

/// A page of the user's albums. It is not copyable, as in C++.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PersonalAlbums {
    pub albums: Vec<PersonalAlbum>,
    /// A token that the client application can use to retrieve the next batch of
    /// albums. If the token is empty, there are no more albums.
    pub resume_token: String,
}
