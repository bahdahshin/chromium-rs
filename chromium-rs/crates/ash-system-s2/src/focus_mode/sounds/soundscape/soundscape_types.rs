// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/focus_mode/sounds/soundscape/soundscape_types.{h,cc}`.
//!
//! `base::Uuid` is `chromium_mojom::mojo::public::mojom::base::uuid::Uuid`
//! with the methods of [`BaseUuid`]. An empty value is an invalid uuid.

use chromium_base::value::{List, Value};
use chromium_mojom::mojo::public::mojom::base::uuid::Uuid;

const STRING_MAX: usize = 255;
const MAX_TRACKS: usize = 100;
const NUM_PLAYLISTS: usize = 4;
const DEFAULT_LOCALE: &str = "en-US";

/// The parts of `base::Uuid` that this crate uses.
pub trait BaseUuid: Sized {
    /// `base::Uuid::ParseLowercase`. The text must be 36 characters, with
    /// hyphens at positions 8, 13, 18 and 23, and lowercase hexadecimal digits
    /// elsewhere. Otherwise the result is invalid.
    fn parse_lowercase(text: &str) -> Self;

    /// `base::Uuid::is_valid`.
    fn is_valid(&self) -> bool;
}

impl BaseUuid for Uuid {
    fn parse_lowercase(text: &str) -> Self {
        Uuid {
            value: canonical_lowercase_uuid(text.as_bytes()).unwrap_or_default(),
        }
    }

    fn is_valid(&self) -> bool {
        !self.value.is_empty()
    }
}

/// `GetCanonicalUuidInternal` with `strict` set.
fn canonical_lowercase_uuid(input: &[u8]) -> Option<String> {
    const UUID_LENGTH: usize = 36;
    if input.len() != UUID_LENGTH {
        return None;
    }
    let mut lowercase = String::with_capacity(UUID_LENGTH);
    for (i, &byte) in input.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if byte != b'-' {
                return None;
            }
            lowercase.push('-');
        } else {
            if !matches!(byte, b'0'..=b'9' | b'a'..=b'f') {
                return None;
            }
            lowercase.push(char::from(byte));
        }
    }
    Some(lowercase)
}

/// A string that is not empty and at most 255 bytes long.
fn valid_string(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty() && text.len() <= STRING_MAX)
}

fn valid_list(list: Option<&List>) -> Option<&List> {
    list.filter(|list| !list.is_empty())
}

/// The first two bytes of a locale, which is the language.
fn language_of(locale: &str) -> &[u8] {
    let bytes = locale.as_bytes();
    &bytes[..bytes.len().min(2)]
}

/// Picks the name for `locale` among `localized_names`. An exact match is
/// best, then a match of the language, then the `en-US` name.
fn best_localized_name<'a>(locale: &str, localized_names: &'a List) -> Option<&'a str> {
    let mut default_name = None;
    let mut language_match = None;
    for localized_name in localized_names {
        let Some(dict) = localized_name.as_dict() else {
            continue;
        };
        let Some(candidate_locale) = dict.get("locale").and_then(Value::as_str) else {
            continue;
        };
        let Some(candidate_name) = valid_string(dict.get("name").and_then(Value::as_str)) else {
            continue;
        };
        if candidate_locale == locale {
            // Exact matches are best. We're done.
            return Some(candidate_name);
        }
        if language_of(candidate_locale) == language_of(locale) {
            // The first 2 letters of the locale represent the language. Try to
            // match this in the case that there is no exact match.
            language_match = Some(candidate_name);
            continue;
        }
        if candidate_locale == DEFAULT_LOCALE {
            default_name = Some(candidate_name);
        }
    }
    language_match.or(default_name)
}

/// One track of a soundscape playlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundscapeTrack {
    pub name: String,
    /// Relative path to the audio file, relative to the configuration origin.
    pub path: String,
}

impl SoundscapeTrack {
    /// Returns a fully populated track from `value`, or `None`.
    pub fn from_value(value: &Value) -> Option<Self> {
        let dict = value.as_dict()?;
        let name = valid_string(dict.get("name").and_then(Value::as_str));
        let path = valid_string(dict.get("path").and_then(Value::as_str));
        match (name, path) {
            (Some(name), Some(path)) => Some(Self::new(name, path)),
            _ => None,
        }
    }

    pub fn new(name: &str, path: &str) -> Self {
        Self {
            name: name.to_string(),
            path: path.to_string(),
        }
    }
}

/// A soundscape playlist.
#[derive(Debug, Default, PartialEq)]
pub struct SoundscapePlaylist {
    /// Uniquely identifies a playlist. Playlists which share a uuid have the
    /// same contents.
    pub uuid: Uuid,
    pub name: String,
    /// A relative path to the thumbnail image, relative to the origin URL of
    /// the configuration.
    pub thumbnail: String,
    pub tracks: Vec<SoundscapeTrack>,
}

impl SoundscapePlaylist {
    /// Returns a fully populated playlist from `value` if all fields are
    /// available. Uses the name for `locale` if found, else the `en-US` name.
    /// Returns `None` if `value` does not make a fully populated playlist.
    pub fn from_value(locale: &str, value: &Value) -> Option<Self> {
        if locale.len() != 2 && locale.len() != 5 {
            // Locales are either 2 or 5 characters representing just the
            // language (e.g. "en") or the language and country with a dash
            // ("en-US") as described in RFC 5646.
            return None;
        }
        let dict = value.as_dict()?;
        let localized_names = valid_list(dict.get("name").and_then(Value::as_list));
        let thumbnail = valid_string(dict.get("thumbnail").and_then(Value::as_str));
        let uuid = valid_string(dict.get("uuid").and_then(Value::as_str));
        let tracks = valid_list(dict.get("tracks").and_then(Value::as_list));
        let (Some(localized_names), Some(tracks), Some(thumbnail), Some(uuid)) =
            (localized_names, tracks, thumbnail, uuid)
        else {
            return None;
        };
        if tracks.len() > MAX_TRACKS {
            // LOG(WARNING) is not ported.
            return None;
        }
        let name = best_localized_name(locale, localized_names)?;
        let parsed_uuid = Uuid::parse_lowercase(uuid);
        if !parsed_uuid.is_valid() {
            return None;
        }
        let mut parsed_tracks = Vec::with_capacity(tracks.len());
        for track in tracks {
            parsed_tracks.push(SoundscapeTrack::from_value(track)?);
        }
        Some(Self {
            uuid: parsed_uuid,
            name: name.to_string(),
            thumbnail: thumbnail.to_string(),
            tracks: parsed_tracks,
        })
    }
}

/// The soundscape configuration: its playlists.
#[derive(Debug, Default, PartialEq)]
pub struct SoundscapeConfiguration {
    pub playlists: Vec<SoundscapePlaylist>,
}

impl SoundscapeConfiguration {
    /// Builds a configuration from `json`, parsed with `JSON_PARSE_RFC`. If a
    /// field is missing or invalid, returns `None`.
    pub fn parse_configuration(locale: &str, json: &str) -> Option<Self> {
        if locale.len() != 2 && locale.len() != 5 {
            // LOG(ERROR) is not ported.
            return None;
        }
        if json.is_empty() {
            return None;
        }
        let value = Value::from_json(json)?;
        let dict = value.as_dict()?;
        // We always expect exactly 4 playlists.
        let playlists = dict
            .get("playlists")
            .and_then(Value::as_list)
            .filter(|playlists| playlists.len() == NUM_PLAYLISTS)?;
        let mut config = Self {
            playlists: Vec::with_capacity(NUM_PLAYLISTS),
        };
        for playlist in playlists {
            config
                .playlists
                .push(SoundscapePlaylist::from_value(locale, playlist)?);
        }
        Some(config)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const LOCALE: &str = "en-US";
    const TRACK_URL: &str = "/tracks/track.mp3";
    const UUID: &str = "bee58263-412c-4f6c-9eb5-7abacc89b2e8";

    /// `test_data.cc`: the configuration fixture.
    const TEST_CONFIG: &str = r#"
{
  "version": "20240426",
  "playlists": [
    {
      "name": [
        {
          "locale": "en-US",
          "name": "Classical"
        },
        {
          "locale": "fr-CA",
          "name": "Classique"
        },
        {
          "locale": "he",
          "name": "מוזיקה קלאסית"
        }
      ],
      "uuid": "a58d4418-c835-4254-b5d6-cca909046202",
      "thumbnail": "/thumbnails/classical_20240426.png",
      "tracks": [
        {
          "name": "Violins",
          "artist": "Artist",
          "path": "/tracks/violins_20240426.mp3"
        },
        {
          "name": "Cello",
          "artist": "Artist",
          "path": "/tracks/cello_20240426.mp3"
        }
      ]
    },
    {
      "name": [
        {
          "locale": "en-US",
          "name": "Nature"
        },
        {
          "locale": "fr-CA",
          "name": "Nature"
        },
        {
          "locale": "he",
          "name": "צלילי טבע"
        }
      ],
      "uuid": "1c25911f-d847-4500-94e3-6e2d9a52846a",
      "thumbnail": "/thumbnails/nature_20240426.png",
      "tracks": [
        {
          "name": "Bears",
          "artist": "Artist",
          "path": "/tracks/bears_20240426.mp3"
        },
        {
          "name": "Penguins",
          "artist": "Artist",
          "path": "/tracks/penguins_20240426.mp3"
        }
      ]
    },
    {
      "name": [
        {
          "locale": "en-US",
          "name": "Flow"
        },
        {
          "locale": "fr-CA",
          "name": "Flux"
        },
        {
          "locale": "he",
          "name": "מוזיקה מרגיעה"
        }
      ],
      "uuid": "921c4f5c-ccd8-4f1a-ba19-0b3c2685aa92",
      "thumbnail": "/thumbnails/flow_20240426.png",
      "tracks": [
        {
          "name": "A Longer Song Name",
          "artist": "Artist",
          "path": "/tracks/track_20240426.mp3"
        },
        {
          "name": "Release",
          "artist": "Artist",
          "path": "/tracks/release_20240426.mp3"
        }
      ]
    },
    {
      "name": [
        {
          "locale": "en-US",
          "name": "Ambiance"
        },
        {
          "locale": "fr-CA",
          "name": "Ambiance"
        },
        {
          "locale": "he",
          "name": "מוזיקת אמביינט"
        }
      ],
      "uuid": "1b12ce3a-4857-4aae-95df-65cef1c4d4f3",
      "thumbnail": "/thumbnails/ambiance_20240426.png",
      "tracks": [
        {
          "name": "Rain",
          "artist": "Artist",
          "path": "/tracks/rain_20240426.mp3"
        },
        {
          "name": "Coffee Shop",
          "artist": "Artist",
          "path": "/tracks/coffee_shop_20240426.mp3"
        }
      ]
    }
  ]
}
"#;

    fn dict(entries: Vec<(&str, Value)>) -> Value {
        let map: BTreeMap<String, Value> = entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect();
        Value::Dict(map)
    }

    fn test_track() -> Value {
        // The JSON format supports an artist field but it's currently unused.
        dict(vec![
            ("name", Value::from("Test Track")),
            ("path", Value::from(TRACK_URL)),
            ("artist", Value::from("Not parsed")),
        ])
    }

    fn test_playlist() -> Value {
        let track_list: List = (0..3).map(|_| test_track()).collect();
        let name_list: List = vec![
            dict(vec![
                ("locale", Value::from("en-US")),
                ("name", Value::from("World's Most Awesome Playlist")),
            ]),
            dict(vec![
                ("locale", Value::from("es-US")),
                (
                    "name",
                    Value::from("La lista de reproducción más impresionante del mundo"),
                ),
            ]),
        ];
        dict(vec![
            ("uuid", Value::from(UUID)),
            ("name", Value::List(name_list)),
            ("thumbnail", Value::from("/thumbs/pic_123453.png")),
            ("tracks", Value::List(track_list)),
        ])
    }

    #[test]
    fn parse_track() {
        let test_value = test_track();
        let track = SoundscapeTrack::from_value(&test_value).expect("valid track");
        assert_eq!(track.name, "Test Track");
        assert_eq!(track.path, TRACK_URL);
    }

    #[test]
    fn parse_track_empty() {
        // Not a dictionary.
        assert_eq!(
            SoundscapeTrack::from_value(&Value::String(String::new())),
            None
        );
        // Empty dictionary.
        assert_eq!(SoundscapeTrack::from_value(&dict(vec![])), None);
    }

    #[test]
    fn parse_playlist() {
        let test_value = test_playlist();
        let playlist = SoundscapePlaylist::from_value(LOCALE, &test_value).expect("valid");
        assert_eq!(playlist.name, "World's Most Awesome Playlist");
        assert!(playlist.uuid.is_valid());
        assert_eq!(playlist.uuid, Uuid::parse_lowercase(UUID));
        assert_eq!(playlist.tracks.len(), 3);
        assert!(playlist
            .tracks
            .iter()
            .all(|track| track.name == "Test Track"));
    }

    #[test]
    fn parse_playlist_non_english() {
        let test_value = test_playlist();
        let playlist = SoundscapePlaylist::from_value("es-US", &test_value).expect("valid");
        assert_eq!(
            playlist.name,
            "La lista de reproducción más impresionante del mundo"
        );
    }

    #[test]
    fn parse_playlist_english_fallback() {
        // ZZ is a user defined country code and ia is the language code for
        // Interlingua (for which we do not have a mapping).
        let test_value = test_playlist();
        let playlist = SoundscapePlaylist::from_value("ia-ZZ", &test_value).expect("valid");
        assert_eq!(playlist.name, "World's Most Awesome Playlist");
    }

    #[test]
    fn parse_playlist_empty() {
        assert_eq!(SoundscapePlaylist::from_value(LOCALE, &Value::Null), None);
        assert_eq!(SoundscapePlaylist::from_value(LOCALE, &dict(vec![])), None);
    }

    #[test]
    fn parse_configuration() {
        let config = SoundscapeConfiguration::parse_configuration("fr-CA", TEST_CONFIG)
            .expect("valid configuration");
        let names: Vec<&str> = config.playlists.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Classique", "Nature", "Flux", "Ambiance"]);
    }

    #[test]
    fn parse_configuration_lang_only() {
        let config = SoundscapeConfiguration::parse_configuration("fr", TEST_CONFIG)
            .expect("valid configuration");
        assert_eq!(config.playlists.len(), 4);
        assert!(config.playlists.iter().any(|p| p.name == "Classique"));
    }

    #[test]
    fn parse_configuration_rtl() {
        let config = SoundscapeConfiguration::parse_configuration("he", TEST_CONFIG)
            .expect("valid configuration");
        let names: Vec<&str> = config.playlists.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "מוזיקה קלאסית",
                "צלילי טבע",
                "מוזיקה מרגיעה",
                "מוזיקת אמביינט"
            ]
        );
    }

    #[test]
    fn parse_configuration_empty() {
        assert_eq!(
            SoundscapeConfiguration::parse_configuration(LOCALE, ""),
            None
        );
    }

    #[test]
    fn parse_configuration_malformed() {
        assert_eq!(
            SoundscapeConfiguration::parse_configuration(LOCALE, "{lksjdfksjdfj}"),
            None
        );
    }

    #[test]
    fn parse_configuration_invalid_locale() {
        assert_eq!(
            SoundscapeConfiguration::parse_configuration("foo", TEST_CONFIG),
            None
        );
    }

    #[test]
    fn uuid_must_be_lowercase_canonical() {
        assert!(Uuid::parse_lowercase(UUID).is_valid());
        assert!(!Uuid::parse_lowercase("BEE58263-412C-4F6C-9EB5-7ABACC89B2E8").is_valid());
        assert!(!Uuid::parse_lowercase("bee58263412c4f6c9eb57abacc89b2e8").is_valid());
    }
}
