// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/text/writing_mode.h` and
//! `writing_mode.cc`.

use std::fmt;

/// `enum class WritingMode : uint8_t`, with the CSS keyword names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WritingMode {
    /// `horizontal-tb`.
    HorizontalTb = 0,
    /// `vertical-rl`.
    VerticalRl = 1,
    /// `vertical-lr`.
    VerticalLr = 2,
    /// `sideways-rl`. Only supported by LayoutNG.
    SidewaysRl = 3,
    /// `sideways-lr`. Only supported by LayoutNG.
    SidewaysLr = 4,
}

/// `kMaxWritingMode`.
pub const MAX_WRITING_MODE: WritingMode = WritingMode::SidewaysLr;

/// Lines have horizontal orientation; modes horizontal-tb.
pub fn is_horizontal_writing_mode(writing_mode: WritingMode) -> bool {
    writing_mode == WritingMode::HorizontalTb
}

/// Lines have vertical orientation; modes vertical-lr, vertical-rl.
pub fn is_vertical_writing_mode(writing_mode: WritingMode) -> bool {
    writing_mode == WritingMode::VerticalLr || writing_mode == WritingMode::VerticalRl
}

/// Bottom of the line occurs earlier in the block; modes vertical-lr.
pub fn is_flipped_lines_writing_mode(writing_mode: WritingMode) -> bool {
    writing_mode == WritingMode::VerticalLr
}

/// In flipped-lines writing mode, 'line-over' and 'block-start' don't match.
/// Returns the writing mode that has the same line directions.
/// https://drafts.csswg.org/css-writing-modes-3/#line-directions
pub fn to_line_writing_mode(writing_mode: WritingMode) -> WritingMode {
    if !is_flipped_lines_writing_mode(writing_mode) {
        writing_mode
    } else {
        WritingMode::VerticalRl
    }
}

/// Block progression increases in the opposite direction to normal; modes
/// vertical-rl and sideways-rl.
pub fn is_flipped_blocks_writing_mode(writing_mode: WritingMode) -> bool {
    writing_mode == WritingMode::VerticalRl || writing_mode == WritingMode::SidewaysRl
}

/// Whether the child and the containing block are parallel to each other.
/// Example: vertical-rl and vertical-lr.
pub fn is_parallel_writing_mode(a: WritingMode, b: WritingMode) -> bool {
    (a == WritingMode::HorizontalTb) == (b == WritingMode::HorizontalTb)
}

/// Returns true if the writing mode is a horizontal typographic mode; modes
/// horizontal-tb, sideways-lr, and sideways-rl.
/// https://drafts.csswg.org/css-writing-modes/#horizontal-typographic-mode
pub fn is_horizontal_typographic_mode(writing_mode: WritingMode) -> bool {
    writing_mode == WritingMode::HorizontalTb
        || writing_mode == WritingMode::SidewaysLr
        || writing_mode == WritingMode::SidewaysRl
}

impl fmt::Display for WritingMode {
    /// `operator<<(std::ostream&, WritingMode)`: the CSS keyword.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            WritingMode::HorizontalTb => "horizontal-tb",
            WritingMode::VerticalRl => "vertical-rl",
            WritingMode::VerticalLr => "vertical-lr",
            WritingMode::SidewaysRl => "sideways-rl",
            WritingMode::SidewaysLr => "sideways-lr",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [WritingMode; 5] = [
        WritingMode::HorizontalTb,
        WritingMode::VerticalRl,
        WritingMode::VerticalLr,
        WritingMode::SidewaysRl,
        WritingMode::SidewaysLr,
    ];

    #[test]
    fn display_names() {
        let names: Vec<String> = ALL.iter().map(|m| m.to_string()).collect();
        assert_eq!(
            names,
            [
                "horizontal-tb",
                "vertical-rl",
                "vertical-lr",
                "sideways-rl",
                "sideways-lr"
            ]
        );
    }

    #[test]
    fn discriminants_and_max() {
        for (i, m) in ALL.iter().enumerate() {
            assert_eq!(*m as u8 as usize, i);
        }
        assert_eq!(MAX_WRITING_MODE, WritingMode::SidewaysLr);
    }

    #[test]
    fn predicates() {
        assert!(is_horizontal_writing_mode(WritingMode::HorizontalTb));
        assert!(!is_horizontal_writing_mode(WritingMode::SidewaysLr));
        assert!(is_vertical_writing_mode(WritingMode::VerticalLr));
        assert!(is_vertical_writing_mode(WritingMode::VerticalRl));
        assert!(!is_vertical_writing_mode(WritingMode::SidewaysRl));
        assert!(is_flipped_lines_writing_mode(WritingMode::VerticalLr));
        assert!(!is_flipped_lines_writing_mode(WritingMode::VerticalRl));
        assert_eq!(
            to_line_writing_mode(WritingMode::VerticalLr),
            WritingMode::VerticalRl
        );
        assert_eq!(
            to_line_writing_mode(WritingMode::SidewaysLr),
            WritingMode::SidewaysLr
        );
        assert!(is_flipped_blocks_writing_mode(WritingMode::VerticalRl));
        assert!(is_flipped_blocks_writing_mode(WritingMode::SidewaysRl));
        assert!(!is_flipped_blocks_writing_mode(WritingMode::VerticalLr));
        assert!(is_parallel_writing_mode(
            WritingMode::VerticalRl,
            WritingMode::VerticalLr
        ));
        assert!(!is_parallel_writing_mode(
            WritingMode::HorizontalTb,
            WritingMode::VerticalLr
        ));
        assert!(is_horizontal_typographic_mode(WritingMode::SidewaysRl));
        assert!(!is_horizontal_typographic_mode(WritingMode::VerticalRl));
    }
}
