// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/focus_mode/sounds/soundscape/playlist_tracker.{h,cc}`.

use ash_system_s2::focus_mode::sounds::soundscape::soundscape_types::{
    SoundscapePlaylist, SoundscapeTrack,
};
use chromium_base::token::{Random, SystemRandom};

/// Tracks the current song in a playlist and gives the next track, chosen at
/// random. All tracks of a playlist are played before it repeats.
pub struct PlaylistTracker<'a> {
    playlist: &'a SoundscapePlaylist,
    /// The tracks that have not been played yet, in shuffled order. The next
    /// track is always at the back.
    remaining_tracks: Vec<&'a SoundscapeTrack>,
    random: Box<dyn Random>,
}

/// `base::RandomShuffle`: a Fisher-Yates shuffle of `items`.
fn random_shuffle<T>(items: &mut [T], random: &dyn Random) {
    for i in (1..items.len()).rev() {
        let j = random.int_in(0, i as i32) as usize;
        items.swap(i, j);
    }
}

impl<'a> PlaylistTracker<'a> {
    /// Creates a shuffle of `playlist`.
    ///
    /// # Panics
    ///
    /// Panics if the playlist has no tracks.
    pub fn new(playlist: &'a SoundscapePlaylist) -> Self {
        Self::with_random(playlist, Box::new(SystemRandom))
    }

    /// Like [`PlaylistTracker::new`], with the source of random numbers given.
    ///
    /// # Panics
    ///
    /// Panics if the playlist has no tracks.
    pub fn with_random(playlist: &'a SoundscapePlaylist, random: Box<dyn Random>) -> Self {
        assert!(!playlist.tracks.is_empty());
        let mut remaining_tracks: Vec<&'a SoundscapeTrack> = playlist.tracks.iter().collect();
        random_shuffle(&mut remaining_tracks, random.as_ref());
        Self {
            playlist,
            remaining_tracks,
            random,
        }
    }

    /// The lowercase UUID of the playlist.
    pub fn id(&self) -> String {
        self.playlist.uuid.value.to_ascii_lowercase()
    }

    pub fn playlist(&self) -> &'a SoundscapePlaylist {
        self.playlist
    }

    /// Returns the next track, until the playlist is exhausted. Then, returns a
    /// new order of the tracks, in which the last played track is the last one
    /// before the tracks repeat.
    pub fn next_track(&mut self) -> &'a SoundscapeTrack {
        let track = match self.remaining_tracks.pop() {
            Some(track) => track,
            None => return self.refill_and_pop(),
        };
        if self.remaining_tracks.is_empty() {
            self.remaining_tracks.push(track);
            // Refill with everything except the last track, so that it does not
            // repeat immediately.
            for entry in &self.playlist.tracks {
                if entry.path != track.path {
                    self.remaining_tracks.push(entry);
                }
            }
            random_shuffle(&mut self.remaining_tracks[1..], self.random.as_ref());
        }
        track
    }

    fn refill_and_pop(&mut self) -> &'a SoundscapeTrack {
        // Not reached while the tracker holds a track, because the list is
        // refilled before it is emptied. Starts over from the playlist otherwise.
        self.remaining_tracks = self.playlist.tracks.iter().collect();
        random_shuffle(&mut self.remaining_tracks, self.random.as_ref());
        match self.remaining_tracks.pop() {
            Some(track) => track,
            None => unreachable_track(self.playlist),
        }
    }
}

fn unreachable_track(playlist: &SoundscapePlaylist) -> &SoundscapeTrack {
    // The constructor checks that the playlist has tracks, so this is not reached.
    assert!(!playlist.tracks.is_empty());
    &playlist.tracks[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::mojo::public::mojom::base::uuid::Uuid;
    use std::cell::Cell;

    /// A source of numbers that counts up, so that the shuffles are predictable.
    struct CountingRandom(Cell<u64>);

    impl Random for CountingRandom {
        fn next_u64(&self) -> u64 {
            let value = self.0.get();
            self.0.set(value.wrapping_add(1));
            value
        }
    }

    fn playlist(tracks: &[&str]) -> SoundscapePlaylist {
        SoundscapePlaylist {
            uuid: Uuid {
                value: "ABCDEF01-2345-6789-ABCD-EF0123456789".to_string(),
            },
            name: "name".to_string(),
            thumbnail: String::new(),
            tracks: tracks
                .iter()
                .map(|path| SoundscapeTrack::new(path, path))
                .collect(),
        }
    }

    #[test]
    fn id_is_lowercase() {
        let playlist = playlist(&["a"]);
        let tracker = PlaylistTracker::new(&playlist);
        assert_eq!(tracker.id(), "abcdef01-2345-6789-abcd-ef0123456789");
    }

    #[test]
    fn every_track_plays_before_a_repeat() {
        let playlist = playlist(&["a", "b", "c"]);
        let mut tracker =
            PlaylistTracker::with_random(&playlist, Box::new(CountingRandom(Cell::new(7))));
        let round: Vec<String> = (0..3).map(|_| tracker.next_track().path.clone()).collect();
        let mut sorted = round.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["a", "b", "c"]);

        // The track that ended the round is not the next one.
        let last = round.last().cloned().unwrap_or_default();
        assert_ne!(tracker.next_track().path, last);
        assert_ne!(tracker.next_track().path, last);
    }

    #[test]
    fn single_track_repeats() {
        let playlist = playlist(&["only"]);
        let mut tracker = PlaylistTracker::new(&playlist);
        assert_eq!(tracker.next_track().path, "only");
        assert_eq!(tracker.next_track().path, "only");
    }

    #[test]
    #[should_panic]
    fn empty_playlist_panics() {
        let playlist = playlist(&[]);
        let _ = PlaylistTracker::new(&playlist);
    }
}
