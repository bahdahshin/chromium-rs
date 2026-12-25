// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/picture_in_picture_events_info.h` and `.cc`.
//!
//! The C++ class holds no data. Its nested types are top-level items here:
//! `AutoPipReason` and `AutoPipInfo`. The class keeps the static function
//! `AutoPipReasonToString`, as `PictureInPictureEventsInfo`.

use std::rc::Rc;

/// The reason for entering picture in picture automatically. The values are
/// persisted to logs, so they are never renumbered or reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AutoPipReason {
    /// The reason is not known, or auto picture in picture has not been
    /// triggered.
    #[default]
    Unknown = 0,
    /// Entered auto picture in picture due to video conferencing (usage of
    /// camera or microphone).
    VideoConferencing = 1,
    /// Entered auto picture in picture due to media playback.
    MediaPlayback = 2,
    /// Entered auto picture in picture due to browser initiated action.
    BrowserInitiated = 3,
}

impl AutoPipReason {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BrowserInitiated;
}

/// `PictureInPictureEventsInfo::AutoPipInfo`: the state that decides whether
/// auto picture in picture is entered. Compared field by field, as the C++
/// `operator<=>` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AutoPipInfo {
    pub auto_pip_reason: AutoPipReason,
    pub has_audio_focus: bool,
    pub is_playing: bool,
    pub was_recently_audible: bool,
    pub has_safe_url: bool,
    pub meets_media_engagement_conditions: bool,
    pub blocked_due_to_content_setting: bool,
}

/// `PictureInPictureEventsInfo::AutoPipReasonCallback`: a `RepeatingCallback`,
/// as `Rc<dyn Fn>`.
pub type AutoPipReasonCallback = Rc<dyn Fn() -> AutoPipReason>;

/// `PictureInPictureEventsInfo`: the names of picture in picture events.
#[derive(Clone, Copy, Debug, Default)]
pub struct PictureInPictureEventsInfo;

impl PictureInPictureEventsInfo {
    /// `AutoPipReasonToString`: the name of the reason, without a prefix.
    pub fn auto_pip_reason_to_string(auto_pip_reason: AutoPipReason) -> &'static str {
        match auto_pip_reason {
            AutoPipReason::Unknown => "Unknown",
            AutoPipReason::VideoConferencing => "VideoConferencing",
            AutoPipReason::MediaPlayback => "MediaPlayback",
            AutoPipReason::BrowserInitiated => "BrowserInitiated",
        }
    }
}
