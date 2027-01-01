// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/editing/state_machines/`
//! `text_segmentation_machine_state.h` and `.cc`.

use std::fmt;

/// The state of a text segmentation state machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextSegmentationMachineState {
    /// The state machine is in an invalid state.
    #[default]
    Invalid,
    /// The state machine needs more code units to transit the state.
    NeedMoreCodeUnit,
    /// The state machine needs following code units to transit the state.
    NeedFollowingCodeUnit,
    /// The state machine found a boundary.
    Finished,
}

/// `operator<<`: the names of the states.
impl fmt::Display for TextSegmentationMachineState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            TextSegmentationMachineState::Invalid => "Invalid",
            TextSegmentationMachineState::NeedMoreCodeUnit => "NeedMoreCodeUnit",
            TextSegmentationMachineState::NeedFollowingCodeUnit => "NeedFollowingCodeUnit",
            TextSegmentationMachineState::Finished => "Finished",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_the_names() {
        assert_eq!(TextSegmentationMachineState::Invalid.to_string(), "Invalid");
        assert_eq!(
            TextSegmentationMachineState::NeedMoreCodeUnit.to_string(),
            "NeedMoreCodeUnit"
        );
        assert_eq!(
            TextSegmentationMachineState::NeedFollowingCodeUnit.to_string(),
            "NeedFollowingCodeUnit"
        );
        assert_eq!(
            TextSegmentationMachineState::Finished.to_string(),
            "Finished"
        );
    }
}
