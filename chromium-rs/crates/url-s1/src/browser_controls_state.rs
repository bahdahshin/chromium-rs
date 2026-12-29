// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/input/browser_controls_state.h`: which browser controls may hide.

/// Whether the browser controls are shown, hidden, or can move. The C++ enum
/// class `cc::BrowserControlsState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BrowserControlsState {
    /// All browser controls remain fully visible.
    Shown = 1,
    /// All browser controls remain at the minimum allowed shown ratio.
    Hidden = 2,
    /// Both states are allowed. The controls hide when the user scrolls down,
    /// and show when the user scrolls up.
    Both = 3,
}

impl BrowserControlsState {
    /// The largest value, `kMaxValue` in C++.
    pub const MAX_VALUE: BrowserControlsState = BrowserControlsState::Both;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cc() {
        assert_eq!(1, BrowserControlsState::Shown as i32);
        assert_eq!(2, BrowserControlsState::Hidden as i32);
        assert_eq!(BrowserControlsState::Both, BrowserControlsState::MAX_VALUE);
    }
}
