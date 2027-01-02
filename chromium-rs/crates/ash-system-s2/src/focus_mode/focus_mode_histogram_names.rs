// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/focus_mode/focus_mode_histogram_names.h`.

pub const SHORT_SUFFIX: &str = "Short";
pub const MEDIUM_SUFFIX: &str = "Medium";
pub const LONG_SUFFIX: &str = "Long";

// Histograms recorded when starting a session.
pub const INITIAL_DURATION_ON_SESSION_STARTS_HISTOGRAM_NAME: &str =
    "Ash.FocusMode.StartSession.InitialDuration";
pub const START_SESSION_SOURCE_HISTOGRAM_NAME: &str = "Ash.FocusMode.StartSession.ToggleSource";
pub const STARTED_WITH_TASK_STATE_HISTOGRAM_NAME: &str = "Ash.FocusMode.StartSession.TaskState";
pub const STARTED_WITH_EXISTING_MEDIA_PLAYING_HISTOGRAM_NAME: &str =
    "Ash.FocusMode.StartSession.ExistingMediaPlaying";

// Histograms recorded during a session.
pub const TOGGLE_END_BUTTON_DURING_SESSION_HISTOGRAM_NAME: &str =
    "Ash.FocusMode.DuringSession.ToggleEndSessionSource";
pub const SOUNDSCAPE_LATENCY_IN_MILLISECONDS_HISTOGRAM_NAME: &str =
    "Ash.FocusMode.SoundscapeLatency";
pub const YOUTUBE_MUSIC_LATENCY_IN_MILLISECONDS_HISTOGRAM_NAME: &str =
    "Ash.FocusMode.YouTubeMusicLatency";
pub const PLAYLIST_CHOSEN_HISTOGRAM: &str = "Ash.FocusMode.PlaylistChosen";

// Histograms recorded when a session ends.
pub const TASKS_SELECTED_HISTOGRAM_NAME: &str = "Ash.FocusMode.TasksSelected";
pub const DND_STATE_ON_FOCUS_END_HISTOGRAM_NAME: &str = "Ash.FocusMode.DNDStateOnFocusEnd";
pub const TIME_ADDED_ON_SESSION_END_PREFIX: &str = "Ash.FocusMode.TimeAdded.";
pub const PERCENT_COMPLETED_PREFIX: &str = "Ash.FocusMode.PercentOfSessionCompleted.";
pub const TASKS_COMPLETED_HISTOGRAM_NAME: &str = "Ash.FocusMode.TasksCompleted";
pub const SESSION_DURATION_HISTOGRAM_NAME: &str = "Ash.FocusMode.SessionDuration";
pub const ENDING_MOMENT_BUBBLE_ACTION_HISTOGRAM: &str = "Ash.FocusMode.EndingMomentBubbleAction";
pub const PLAYLIST_TYPES_SELECTED_DURING_SESSION: &str =
    "Ash.FocusMode.PlaylistTypesSelectedDuringSession";
pub const COUNT_PLAYLISTS_PLAYED_DURING_SESSION: &str = "Ash.FocusMode.PlaylistsDuringSession";
pub const MUSIC_PAUSED_EVENTS_COUNT: &str = "Ash.FocusMode.MusicPausedSessionCount";

// Format strings for API related histograms. `%s` is replaced by the API name.
pub const API_STATUS: &str = "Ash.FocusMode.Api.%s.Status";
pub const API_LATENCY: &str = "Ash.FocusMode.Api.%s.Latency";
pub const API_RESULT: &str = "Ash.FocusMode.Api.%s.Result";
pub const API_RETRY_COUNT: &str = "Ash.FocusMode.Api.%s.RetryCount";

/// Toggle focus mode through one of these. Values are used for metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToggleSource {
    FocusPanel = 0,
    ContextualPanel = 1,
    FeaturePod = 2,
}

impl ToggleSource {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::FeaturePod;
}

/// Start focus mode through one of these. Values are used for metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartSessionSource {
    FocusPanel = 0,
    FeaturePod = 1,
}

impl StartSessionSource {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::FeaturePod;
}

/// The state of Do Not Disturb when a session ends. Values are used for
/// metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DndStateOnFocusEndType {
    /// DND enabled by FocusMode (default behavior).
    FocusModeOn = 0,
    /// DND was already on before FocusMode started and was on when it finished,
    /// with no user interaction during the session.
    AlreadyOn = 1,
    /// DND was off when FocusMode started, and is still off, with no user
    /// interactions during the session.
    AlreadyOff = 2,
    /// The user toggled DND during the session, and the session ends with DND
    /// on.
    TurnedOn = 3,
    /// The user toggled DND during the session, and the session ends with DND
    /// off.
    TurnedOff = 4,
}

impl DndStateOnFocusEndType {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::TurnedOff;
}

/// How the ending moment bubble was closed. Values are used for metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndingMomentBubbleClosedReason {
    /// The bubble was never opened.
    Ignored = 0,
    /// The bubble was opened and minutes were added to the session.
    Extended = 1,
    /// The bubble was opened but no action was taken. The C++ name is
    /// `kOpended`.
    Opended = 2,
}

impl EndingMomentBubbleClosedReason {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::Opended;
}

/// The task state when a session starts. Values are used for metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartedWithTaskState {
    /// Start a session without a selected task.
    NoTask = 0,
    /// Start a session with a task that was selected in the previous session
    /// and is not completed yet.
    PreviouslySelectedTask = 1,
    /// Start a session with a selected task that is not
    /// [`StartedWithTaskState::PreviouslySelectedTask`].
    NewlySelectedTask = 2,
}

impl StartedWithTaskState {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::NewlySelectedTask;
}

/// The playlist types selected during a session. Values are used for metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaylistTypesSelectedDuringFocusSessionType {
    None = 0,
    YouTubeMusic = 1,
    Soundscapes = 2,
    YouTubeMusicAndSoundscapes = 3,
}

impl PlaylistTypesSelectedDuringFocusSessionType {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::YouTubeMusicAndSoundscapes;
}

/// The playlist chosen in a session. Values are used for metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FocusModePlaylistChosen {
    None = 0,
    Soundscapes1 = 1,
    Soundscapes2 = 2,
    Soundscapes3 = 3,
    Soundscapes4 = 4,
    YouTubeMusic1 = 5,
    YouTubeMusic2 = 6,
    YouTubeMusic3 = 7,
    YouTubeMusic4 = 8,
}

impl FocusModePlaylistChosen {
    /// `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::YouTubeMusic4;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_values_are_the_last_entries() {
        assert_eq!(ToggleSource::MAX_VALUE as i32, 2);
        assert_eq!(StartSessionSource::MAX_VALUE as i32, 1);
        assert_eq!(DndStateOnFocusEndType::MAX_VALUE as i32, 4);
        assert_eq!(EndingMomentBubbleClosedReason::MAX_VALUE as i32, 2);
        assert_eq!(StartedWithTaskState::MAX_VALUE as i32, 2);
        assert_eq!(
            PlaylistTypesSelectedDuringFocusSessionType::MAX_VALUE as i32,
            3
        );
        assert_eq!(FocusModePlaylistChosen::MAX_VALUE as i32, 8);
    }
}
