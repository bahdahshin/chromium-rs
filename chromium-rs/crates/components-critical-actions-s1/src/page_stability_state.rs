// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_stability_state.h`
//! and `.cc`.

use std::fmt;

/// `page_content_annotations::PageStabilityState`: the lifecycle states of one
/// page stability monitoring session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageStabilityState {
    #[default]
    Initial,
    /// If a delay is specified, wait in this state before starting monitoring.
    MonitorStartDelay,
    /// Before starting the monitor, if a navigation is in progress, wait for it
    /// to commit or fail.
    WaitForNavigation,
    /// Entry point into the state machine. Decides which state to start in.
    StartMonitoring,
    /// The monitor has determined that the page stability has been reached.
    MonitorCompleted,
    /// Timeout state: this just moves to the invoke callback state.
    Timeout,
    /// Delay the callback until the min wait time is reached.
    DelayCallback,
    /// Invoke the callback passed to NotifyWhenStable and clean up.
    InvokeCallback,
    /// The render frame is about to be deleted.
    RenderFrameGoingAway,
    /// The mojo pipeline gets disconnected. This just moves to `Done`.
    MojoDisconnected,
    Done,
}

/// `PageStabilityStateToString`.
pub fn page_stability_state_to_string(state: PageStabilityState) -> &'static str {
    match state {
        PageStabilityState::Initial => "Initial",
        PageStabilityState::MonitorStartDelay => "MonitorStartDelay",
        PageStabilityState::WaitForNavigation => "WaitForNavigation",
        PageStabilityState::StartMonitoring => "StartMonitoring",
        PageStabilityState::MonitorCompleted => "MonitorCompleted",
        PageStabilityState::Timeout => "Timeout",
        PageStabilityState::DelayCallback => "DelayCallback",
        PageStabilityState::InvokeCallback => "InvokeCallback",
        PageStabilityState::RenderFrameGoingAway => "RenderFrameGoingAway",
        PageStabilityState::MojoDisconnected => "MojoDisconnected",
        PageStabilityState::Done => "Done",
    }
}

impl fmt::Display for PageStabilityState {
    /// `operator<<(std::ostream&, const PageStabilityState&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(page_stability_state_to_string(*self))
    }
}
