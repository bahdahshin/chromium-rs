// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/actor/ui/states/handoff_button_state.h`.
//!
//! The C++ `operator<<` is the [`std::fmt::Display`] implementation.

use std::fmt;

/// `HandoffButtonState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandoffButtonState {
    /// Whether or not the component is active. This is used alongside the
    /// relevant tab's visibility status to decide whether the handoff button
    /// is shown.
    pub is_active: bool,
    pub controller: ControlOwnership,
}

/// `HandoffButtonState::ControlOwnership`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlOwnership {
    /// The client has control over the tab.
    #[default]
    Client,
    /// The actor has control over the tab.
    Actor,
}

impl fmt::Display for HandoffButtonState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let controller = match self.controller {
            ControlOwnership::Client => "kClient",
            ControlOwnership::Actor => "kActor",
        };
        write!(
            f,
            "HandoffButtonState{{is_active: {}, controller: {}}}",
            self.is_active, controller
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_inactive_and_client_controlled() {
        let state = HandoffButtonState::default();
        assert!(!state.is_active);
        assert_eq!(state.controller, ControlOwnership::Client);
    }

    #[test]
    fn display_matches_cpp_stream_output() {
        let state = HandoffButtonState {
            is_active: true,
            controller: ControlOwnership::Actor,
        };
        assert_eq!(
            state.to_string(),
            "HandoffButtonState{is_active: true, controller: kActor}"
        );
        assert_eq!(
            HandoffButtonState::default().to_string(),
            "HandoffButtonState{is_active: false, controller: kClient}"
        );
    }
}
