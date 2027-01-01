// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/vr/elements/draw_phase.{h,cc}`.

/// `DrawPhase`: the phase in which an element draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DrawPhase {
    /// Elements that do not draw, such as layouts.
    PhaseNone = 0,
    PhaseBackground = 1,
    PhaseForeground = 2,
    PhaseOverlayForeground = 3,
}

/// `kNumDrawPhases`: the value of the last phase.
pub const NUM_DRAW_PHASES: i32 = DrawPhase::PhaseOverlayForeground as i32;

/// `DrawPhaseToString()`: the name of the phase, such as "kPhaseNone".
pub fn draw_phase_to_string(phase: DrawPhase) -> String {
    match phase {
        DrawPhase::PhaseNone => "kPhaseNone",
        DrawPhase::PhaseBackground => "kPhaseBackground",
        DrawPhase::PhaseForeground => "kPhaseForeground",
        DrawPhase::PhaseOverlayForeground => "kPhaseOverlayForeground",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        assert_eq!(NUM_DRAW_PHASES, 3);
        assert_eq!(draw_phase_to_string(DrawPhase::PhaseNone), "kPhaseNone");
        assert_eq!(
            draw_phase_to_string(DrawPhase::PhaseBackground),
            "kPhaseBackground"
        );
        assert_eq!(
            draw_phase_to_string(DrawPhase::PhaseForeground),
            "kPhaseForeground"
        );
        assert_eq!(
            draw_phase_to_string(DrawPhase::PhaseOverlayForeground),
            "kPhaseOverlayForeground"
        );
    }
}
