// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The state of a dictation session.
//!
//! Port of `chrome/browser/dictation/session_state.{h,cc}`.

use std::fmt;

/// `dictation::SessionState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// `kInactive`: dictation is not active, and no stream provider is attached.
    Inactive,
    /// `kStreamInitializing`: a stream provider is attached, starting up and not
    /// yet active.
    StreamInitializing,
    /// `kTranscribing`: a stream provider is attached and transcribing.
    Transcribing,
    /// `kFinalizing`: the provider has finished transcribing and is finalizing.
    Finalizing,
    /// `kEnded`: the session has ended and is about to be destroyed. No other
    /// state can follow.
    Ended,
}

impl SessionState {
    /// `ToString(SessionState)`: the name of the state, as the C++ enumerator.
    pub fn to_name(self) -> &'static str {
        match self {
            SessionState::Inactive => "kInactive",
            SessionState::StreamInitializing => "kStreamInitializing",
            SessionState::Transcribing => "kTranscribing",
            SessionState::Finalizing => "kFinalizing",
            SessionState::Ended => "kEnded",
        }
    }
}

/// `operator<<(std::ostream&, SessionState)`: writes [`SessionState::to_name`].
impl fmt::Display for SessionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.to_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_enumerators() {
        assert_eq!(SessionState::Inactive.to_name(), "kInactive");
        assert_eq!(
            SessionState::StreamInitializing.to_name(),
            "kStreamInitializing"
        );
        assert_eq!(SessionState::Transcribing.to_name(), "kTranscribing");
        assert_eq!(SessionState::Finalizing.to_name(), "kFinalizing");
        assert_eq!(SessionState::Ended.to_name(), "kEnded");
    }

    #[test]
    fn display_writes_the_name() {
        assert_eq!(SessionState::Finalizing.to_string(), "kFinalizing");
    }
}
