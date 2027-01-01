// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/focus_mode/sounds/focus_mode_sounds_delegate.{h,cc}`.

use std::fmt;

use url_s2::gurl::GURL;

/// A playlist of focus mode sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub thumbnail_url: GURL,
}

impl Playlist {
    pub fn new(id: &str, title: &str, thumbnail_url: GURL) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            thumbnail_url,
        }
    }
}

impl fmt::Display for Playlist {
    /// `Playlist::ToString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Playlist(id=\"{}\", title=\"{}\", thumbnail_url=\"{}\")",
            self.id,
            self.title,
            String::from_utf8_lossy(self.thumbnail_url.spec()),
        )
    }
}

/// A track of focus mode sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub source: String,
    pub thumbnail_url: GURL,
    pub source_url: GURL,
    pub enable_playback_reporting: bool,
}

impl Track {
    pub fn new(
        title: &str,
        artist: &str,
        source: &str,
        thumbnail_url: GURL,
        source_url: GURL,
        enable_playback_reporting: bool,
    ) -> Self {
        Self {
            title: title.to_string(),
            artist: artist.to_string(),
            source: source.to_string(),
            thumbnail_url,
            source_url,
            enable_playback_reporting,
        }
    }
}

impl fmt::Display for Track {
    /// `Track::ToString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Track(title=\"{}\", artist=\"{}\", source=\"{}\", thumbnail_url=\"{}\", \
             source_url=\"{}\")",
            self.title,
            self.artist,
            self.source,
            String::from_utf8_lossy(self.thumbnail_url.spec()),
            String::from_utf8_lossy(self.source_url.spec()),
        )
    }
}

/// Provides the sounds of focus mode.
pub trait FocusModeSoundsDelegate {
    /// Requests the next track in `playlist_id`. The next track in a playlist
    /// depends on the implementation. `callback` is called when the next track
    /// is ready and playable. If the next track is unavailable because of a
    /// service failure, the value is `None`.
    fn get_next_track(&self, playlist_id: &str, callback: Box<dyn FnOnce(Option<Track>)>);

    /// Requests the list of playlists for focus mode. If the request fails, the
    /// list is empty.
    fn get_playlists(&self, callback: Box<dyn FnOnce(Vec<Playlist>)>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_to_string() {
        let playlist = Playlist::new("id", "Title", GURL::default());
        assert_eq!(
            playlist.to_string(),
            "Playlist(id=\"id\", title=\"Title\", thumbnail_url=\"\")"
        );
    }

    #[test]
    fn track_to_string() {
        let track = Track::new("t", "a", "s", GURL::default(), GURL::default(), true);
        assert_eq!(
            track.to_string(),
            "Track(title=\"t\", artist=\"a\", source=\"s\", thumbnail_url=\"\", source_url=\"\")"
        );
    }
}
