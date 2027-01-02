// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/input/browser_controls_snap_hint.h`, which no crate has. Only
//! the data is ported: the hint is passed on to the browser process.

/// `cc::BrowserControlsSnapHint`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserControlsSnapHint {
    pub action: Action,
    /// A factor between 0 and 1 based on how long it would take to animate the
    /// controls to their final position, given the current scroll velocity.
    pub slowness: f32,
    /// True when the hint was produced on scroll end or during an inertial
    /// scroll (i.e. after the user has lifted their finger).
    pub is_scroll_end_or_inertial: bool,
}

impl Default for BrowserControlsSnapHint {
    fn default() -> Self {
        Self {
            action: Action::MustShow,
            slowness: 1.0,
            is_scroll_end_or_inertial: false,
        }
    }
}

/// `BrowserControlsSnapHint::Action`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The viewport is in the always-shown region: the controls must be shown
    /// regardless of scroll direction or threshold.
    MustShow,
    /// The user scrolled up past the trigger threshold: the controls may be
    /// shown.
    CanShow,
    /// The user scrolled down past the trigger threshold in the can-hide
    /// region: the controls may be hidden.
    CanHide,
}
