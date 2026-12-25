// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_track.h`.
//!
//! A `MediaTrack` describes an audio or video track of a stream, with its ID,
//! kind, label and language. The C++ `base::StrongAlias` types are newtypes
//! here. The `Create*` functions and `TrackTypeToStr` are in `media_track.cc`,
//! which is not in this slice.

use crate::stream_parser::TrackId;
use std::fmt;

/// The C++ `MediaTrack::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaTrackType {
    Audio,
    Video,
}

/// The C++ `MediaTrack::VideoKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum VideoKind {
    #[default]
    None,
    Alternative,
    Captions,
    Main,
    Sign,
    Subtitles,
    Commentary,
}

/// The C++ `MediaTrack::AudioKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AudioKind {
    #[default]
    None,
    Alternative,
    Descriptions,
    Main,
    MainDescriptions,
    Translation,
    Commentary,
}

/// The C++ `MediaTrack::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaTrackState {
    Active,
    Inactive,
}

/// The C++ `MediaTrack::Id`: a strong alias of `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MediaTrackId(String);

/// The C++ `MediaTrack::Kind`: a strong alias of `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MediaTrackKind(String);

/// The C++ `MediaTrack::Label`: a strong alias of `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MediaTrackLabel(String);

/// The C++ `MediaTrack::Language`: a strong alias of `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MediaTrackLanguage(String);

macro_rules! string_alias {
    ($name:ident) => {
        impl $name {
            /// Wraps `value`.
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            /// The C++ `value()`.
            pub fn value(&self) -> &str {
                &self.0
            }

            /// Returns true if the value is empty.
            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }
        }
    };
}

string_alias!(MediaTrackId);
string_alias!(MediaTrackKind);
string_alias!(MediaTrackLabel);
string_alias!(MediaTrackLanguage);

/// `MediaTrack::IntegralId`: the ID of a numeric track ID, as a string.
pub fn integral_id<T>(numeric_track_id: T) -> MediaTrackId
where
    T: Copy + fmt::Display,
{
    MediaTrackId::new(numeric_track_id.to_string())
}

/// The C++ `MediaTrack`.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaTrack {
    track_type: MediaTrackType,
    enabled: bool,
    // A video track is always exclusive. An audio track is exclusive only if it
    // is created that way. Exclusive audio tracks, when enabled, disable other
    // audio tracks.
    exclusive: bool,
    // `stream_id` is read from the bytestream, and is unique only within the
    // scope of a single bytestream's initialization segment. The demuxer makes
    // the `track_id` unique.
    stream_id: TrackId,
    track_id: MediaTrackId,
    // These properties are read from input streams by stream parsers, as
    // specified in https://dev.w3.org/html5/html-sourcing-inband-tracks/.
    kind: MediaTrackKind,
    label: MediaTrackLabel,
    language: MediaTrackLanguage,
}

impl MediaTrack {
    /// The C++ private constructor. The `Create*` functions of `media_track.cc`
    /// call it, and they are in another slice, so it is public here.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        track_type: MediaTrackType,
        stream_id: TrackId,
        track_id: MediaTrackId,
        kind: MediaTrackKind,
        label: MediaTrackLabel,
        language: MediaTrackLanguage,
        enabled: bool,
        exclusive: bool,
    ) -> Self {
        Self {
            track_type,
            enabled,
            exclusive,
            stream_id,
            track_id,
            kind,
            label,
            language,
        }
    }

    /// `MediaTrack::type`.
    pub fn type_(&self) -> MediaTrackType {
        self.track_type
    }

    /// `MediaTrack::track_id`.
    pub fn track_id(&self) -> &MediaTrackId {
        &self.track_id
    }

    /// `MediaTrack::kind`.
    pub fn kind(&self) -> &MediaTrackKind {
        &self.kind
    }

    /// `MediaTrack::label`.
    pub fn label(&self) -> &MediaTrackLabel {
        &self.label
    }

    /// `MediaTrack::language`.
    pub fn language(&self) -> &MediaTrackLanguage {
        &self.language
    }

    /// `MediaTrack::stream_id`.
    pub fn stream_id(&self) -> TrackId {
        self.stream_id
    }

    /// `MediaTrack::enabled`.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// `MediaTrack::exclusive`.
    pub fn exclusive(&self) -> bool {
        self.exclusive
    }

    /// `MediaTrack::set_id`: sets the track ID, which must be empty before and
    /// not empty after (a `DCHECK`).
    pub fn set_id(&mut self, id: MediaTrackId) {
        debug_assert!(self.track_id.is_empty() && !id.is_empty());
        self.track_id = id;
    }
}

/// The C++ `TrackManager` interface.
pub trait TrackManager {
    fn add_track(&mut self, track: &MediaTrack);
    fn remove_track(&mut self, track: &MediaTrack);
    fn set_track_state(&mut self, track: &MediaTrack, state: MediaTrackState);
}

/// The update callback of a [`ForwardingTrackManager`]: the track and its new
/// state.
pub type MediaTrackUpdateCb = Box<dyn FnMut(&MediaTrack, MediaTrackState)>;

/// The C++ `ForwardingTrackManager`: forwards each call to a callback.
pub struct ForwardingTrackManager {
    add: Box<dyn FnMut(&MediaTrack)>,
    remove: Box<dyn FnMut(&MediaTrack)>,
    update: MediaTrackUpdateCb,
}

impl ForwardingTrackManager {
    /// The C++ constructor.
    pub fn new(
        add: Box<dyn FnMut(&MediaTrack)>,
        remove: Box<dyn FnMut(&MediaTrack)>,
        update: MediaTrackUpdateCb,
    ) -> Self {
        Self {
            add,
            remove,
            update,
        }
    }
}

impl TrackManager for ForwardingTrackManager {
    fn add_track(&mut self, track: &MediaTrack) {
        (self.add)(track);
    }

    fn remove_track(&mut self, track: &MediaTrack) {
        (self.remove)(track);
    }

    fn set_track_state(&mut self, track: &MediaTrack, state: MediaTrackState) {
        (self.update)(track, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integral_id_is_decimal() {
        assert_eq!(integral_id(42i32).value(), "42");
        assert_eq!(integral_id(-7i64).value(), "-7");
    }

    #[test]
    fn set_id_on_empty_track() {
        let mut track = MediaTrack::new(
            MediaTrackType::Video,
            3,
            MediaTrackId::default(),
            MediaTrackKind::default(),
            MediaTrackLabel::default(),
            MediaTrackLanguage::default(),
            true,
            true,
        );
        track.set_id(MediaTrackId::new("video-1"));
        assert_eq!(track.track_id().value(), "video-1");
        assert_eq!(track.stream_id(), 3);
        assert!(track.exclusive());
    }

    #[test]
    fn forwarding_track_manager_forwards() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let add_log = Rc::clone(&log);
        let remove_log = Rc::clone(&log);
        let update_log = Rc::clone(&log);
        let mut manager = ForwardingTrackManager::new(
            Box::new(move |track| {
                add_log
                    .borrow_mut()
                    .push(format!("add {}", track.track_id().value()))
            }),
            Box::new(move |track| {
                remove_log
                    .borrow_mut()
                    .push(format!("remove {}", track.track_id().value()))
            }),
            Box::new(move |track, state| {
                update_log.borrow_mut().push(format!(
                    "update {} {:?}",
                    track.track_id().value(),
                    state
                ))
            }),
        );
        let track = MediaTrack::new(
            MediaTrackType::Audio,
            0,
            MediaTrackId::new("a"),
            MediaTrackKind::default(),
            MediaTrackLabel::default(),
            MediaTrackLanguage::default(),
            false,
            false,
        );
        manager.add_track(&track);
        manager.set_track_state(&track, MediaTrackState::Inactive);
        manager.remove_track(&track);
        assert_eq!(
            *log.borrow(),
            vec!["add a", "update a Inactive", "remove a"]
        );
    }
}
