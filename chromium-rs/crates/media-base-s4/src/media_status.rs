// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_status.h` and `.cc`.
//!
//! The C++ `MediaStatus` has a copy constructor, an assignment and an equality
//! that are all defaulted. In Rust they are `Clone` and `PartialEq`.

use chromium_base::time::TimeDelta;
use std::rc::Rc;

/// `MediaStatus::State`: the playback state of the media.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MediaStatusState {
    #[default]
    Unknown,
    Playing,
    Paused,
    Buffering,
    Stopped,
}

impl MediaStatusState {
    /// The C++ `kStateMax`.
    pub const STATE_MAX: Self = Self::Stopped;
}

/// `MediaStatus`: the state of a media session, such as a cast session.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaStatus {
    /// The main title of the media. For example, in a `MediaStatus`
    /// representing a YouTube Cast session, this could be the title of the
    /// video.
    pub title: String,
    /// If this is true, the media can be played and paused.
    pub can_play_pause: bool,
    /// If this is true, the media can be muted and unmuted.
    pub can_mute: bool,
    /// If this is true, the media's volume can be changed.
    pub can_set_volume: bool,
    /// If this is true, the media's current playback position can be changed.
    pub can_seek: bool,
    pub state: MediaStatusState,
    pub is_muted: bool,
    /// Current volume of the media, with 1 being the highest and 0 being the
    /// lowest or no sound. When `is_muted` is true, there should be no sound
    /// regardless of `volume`.
    pub volume: f32,
    /// The length of the media. A value of zero indicates that this is a media
    /// with no set duration (e.g. a live stream).
    pub duration: TimeDelta,
    /// Current playback position. Must be less than or equal to `duration`.
    pub current_time: TimeDelta,
    /// True if the end of the stream has been reached.
    pub reached_end_of_stream: bool,
}

impl Default for MediaStatus {
    /// The C++ default constructor: no title, no capabilities, the state
    /// unknown, and zero volume and times.
    fn default() -> Self {
        Self {
            title: String::new(),
            can_play_pause: false,
            can_mute: false,
            can_set_volume: false,
            can_seek: false,
            state: MediaStatusState::Unknown,
            is_muted: false,
            volume: 0.0,
            duration: TimeDelta::default(),
            current_time: TimeDelta::default(),
            reached_end_of_stream: false,
        }
    }
}

/// `RemotePlayStateChangeCB`: a `RepeatingCallback`, as `Rc<dyn Fn>`.
pub type RemotePlayStateChangeCb = Rc<dyn Fn(MediaStatusState)>;

/// `RequestRemotePlayStateChangeCB`: a `OnceCallback`, as `Box<dyn FnOnce>`.
pub type RequestRemotePlayStateChangeCb = Box<dyn FnOnce(RemotePlayStateChangeCb)>;
