// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/states.h` and `states.cc`.

use std::fmt;

/// `ttc::ServiceState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    /// TTC is unavailable for this profile.
    ProfileIneligible,
    /// TTC is available but no session is in progress.
    SessionInactive,
    /// A session is in progress.
    SessionActive,
}

/// `ttc::SessionLifecycle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionLifecycle {
    /// The session has been created but the backend isn't yet connected.
    Initializing,
    /// The backend is connected and the session is interactive.
    Live,
    /// The session has been disconnected and is no longer usable.
    Finished,
}

impl fmt::Display for SessionLifecycle {
    /// `operator<<(std::ostream&, SessionLifecycle)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SessionLifecycle::Initializing => "Initializing",
            SessionLifecycle::Live => "Live",
            SessionLifecycle::Finished => "Finished",
        };
        f.write_str(text)
    }
}

/// `ttc::UiState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiState {
    /// The session is starting.
    Initializing,
    /// The session is active and the user can interact.
    Live,
    /// The session is active but the user's microphone is muted.
    MicMuted,
}

impl fmt::Display for UiState {
    /// `operator<<(std::ostream&, UiState)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            UiState::Initializing => "Initializing",
            UiState::Live => "Live",
            UiState::MicMuted => "MicMuted",
        };
        f.write_str(text)
    }
}

/// `ttc::Speaker`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    /// Neither the user nor the model is currently speaking.
    Idle,
    /// The user is taking their turn (e.g. speaking).
    User,
    /// The model is taking its turn (e.g. generating or playing back a response).
    Model,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lifecycle_text() {
        assert_eq!(SessionLifecycle::Initializing.to_string(), "Initializing");
        assert_eq!(SessionLifecycle::Live.to_string(), "Live");
        assert_eq!(SessionLifecycle::Finished.to_string(), "Finished");
    }

    #[test]
    fn ui_state_text() {
        assert_eq!(UiState::Initializing.to_string(), "Initializing");
        assert_eq!(UiState::Live.to_string(), "Live");
        assert_eq!(UiState::MicMuted.to_string(), "MicMuted");
    }

    #[test]
    fn enum_variants_are_distinct() {
        assert_ne!(ServiceState::SessionActive, ServiceState::SessionInactive);
        assert_ne!(Speaker::User, Speaker::Model);
        assert_ne!(Speaker::Idle, Speaker::User);
    }
}
