// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/layout/selection_state.h` and
//! `selection_state.cc`.

use std::fmt;

/// The selection state of a layout object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectionState {
    /// The LayoutObject is not selected.
    #[default]
    None,
    /// The start of a selection.
    Start,
    /// Inside a selection.
    Inside,
    /// The end of a selection.
    End,
    /// The LayoutObject contains an entire selection.
    StartAndEnd,
    /// The LayoutObject has at least one child whose state is not `None`.
    Contain,
}

/// `operator<<(std::ostream&, SelectionState)`.
impl fmt::Display for SelectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SelectionState::None => "None",
            SelectionState::Start => "Start",
            SelectionState::Inside => "Inside",
            SelectionState::End => "End",
            SelectionState::StartAndEnd => "StartAndEnd",
            SelectionState::Contain => "Contain",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_the_names() {
        assert_eq!(SelectionState::None.to_string(), "None");
        assert_eq!(SelectionState::Start.to_string(), "Start");
        assert_eq!(SelectionState::Inside.to_string(), "Inside");
        assert_eq!(SelectionState::End.to_string(), "End");
        assert_eq!(SelectionState::StartAndEnd.to_string(), "StartAndEnd");
        assert_eq!(SelectionState::Contain.to_string(), "Contain");
    }
}
