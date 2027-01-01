// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/text_constants.h`: the enums that describe cursor movement, selection,
//! wrapping, alignment, directionality, styles and elision of text.

/// `gfx::BreakType`. Stops of the cursor movement on the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BreakType {
    /// Stop cursor movement on neighbouring characters.
    #[default]
    CharacterBreak = 0,
    /// Stop cursor movement on the nearest word boundaries.
    WordBreak,
    /// Stop cursor movement on line ends as shown on screen.
    LineBreak,
    /// Stop cursor movement on text ends.
    FieldBreak,
}

/// `gfx::SelectionBehavior`: the selection behaviour of a move-and-select command.
///
/// For example, with the state "ab|cd|e" (cd is selected, selection direction from
/// left to right), moving to the beginning of the line (`LineBreak`,
/// `CURSOR_LEFT`) gives:
///
/// - "|ab|cde" for `Retain`, selection direction from right to left.
/// - "|abcd|e" for `Extend`, selection direction from right to left.
/// - "ab|cde" for `Caret`.
/// - "|abcde" for `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionBehavior {
    /// The default for a move-and-select command. The selection start point remains
    /// the same, as for Shift + Up in a text field on Mac.
    #[default]
    Retain,
    /// The existing selection is extended in the opposite direction when the
    /// selection direction is reversed, as for Command + Shift + Left on Mac.
    Extend,
    /// The existing selection reduces to a caret when the selection direction is
    /// reversed, as for Alt + Shift + Left on Mac.
    Caret,
    /// No selection. Used by move commands that collapse any existing selection.
    None,
}

/// `gfx::WordWrapBehavior`: what happens to a word that is wider than the
/// available width. The word is put on a new line in every case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WordWrapBehavior {
    /// The overflowing word text is left on that line.
    #[default]
    IgnoreLongWords,
    /// The overflowing word text is truncated.
    TruncateLongWords,
    /// The overflowing word text is elided at the ellipsis.
    ElideLongWords,
    /// The overflowing word text is wrapped over multiple lines.
    WrapLongWords,
}

/// `gfx::HorizontalAlignment`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HorizontalAlignment {
    /// Aligns the text's left edge with that of its display area.
    #[default]
    AlignLeft = 0,
    /// Aligns the text's centre with that of its display area.
    AlignCenter,
    /// Aligns the text's right edge with that of its display area.
    AlignRight,
    /// Aligns the text to its first strong character's direction.
    AlignToHead,
}

/// `gfx::VerticalAlignment`: for multiline text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAlignment {
    /// Aligns the text's top edge with that of its display area.
    #[default]
    AlignTop = 0,
    /// Aligns the text's centre with that of its display area.
    AlignMiddle,
    /// Aligns the text's bottom edge with that of its display area.
    AlignBottom,
}

/// `gfx::DirectionalityMode`: the modes that determine the base text direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirectionalityMode {
    /// Uses the first strong character's direction.
    #[default]
    FromText = 0,
    /// Uses LTR regardless of content or UI locale.
    ForceLtr,
    /// Uses RTL regardless of content or UI locale.
    ForceRtl,
    /// FORCE_LTR with additional rules for URLs. Unless the experimental feature
    /// LeftToRightUrls is enabled, this is the same as `ForceLtr`.
    AsUrl,
}

/// `gfx::TextStyle`: text styles and adornments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextStyle {
    #[default]
    Italic = 0,
    Strike,
    Underline,
    HeavyUnderline,
}

/// `gfx::TEXT_STYLE_COUNT`: the number of `TextStyle` values.
pub const TEXT_STYLE_COUNT: usize = 4;

/// `gfx::BaselineStyle`: baseline offset types. For example, a mathematical
/// exponent is superscript, "th" in "8th" is superior, "2" in "1/2" is inferior,
/// and "2" in "H2O" is subscript.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaselineStyle {
    #[default]
    NormalBaseline = 0,
    Superscript,
    Superior,
    Inferior,
    Subscript,
}

/// `gfx::ElideBehavior`: how text that exceeds the constrained dimensions is
/// elided.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElideBehavior {
    /// Does not modify the text. It may overflow its available bounds.
    #[default]
    NoElide = 0,
    /// Does not elide or fade, just truncates at the end of the string.
    Truncate,
    /// Adds an ellipsis at the start of the string.
    ElideHead,
    /// Adds an ellipsis in the middle of the string.
    ElideMiddle,
    /// Adds an ellipsis at the end of the string.
    ElideTail,
    /// Adds ellipses to the username and domain substrings.
    ElideEmail,
    /// Fades the string's end opposite of its horizontal alignment.
    FadeTail,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_follow_the_c_order() {
        assert_eq!(BreakType::CharacterBreak as i32, 0);
        assert_eq!(BreakType::FieldBreak as i32, 3);
        assert_eq!(HorizontalAlignment::AlignToHead as i32, 3);
        assert_eq!(VerticalAlignment::AlignBottom as i32, 2);
        assert_eq!(DirectionalityMode::AsUrl as i32, 3);
        assert_eq!(TextStyle::HeavyUnderline as usize, TEXT_STYLE_COUNT - 1);
        assert_eq!(BaselineStyle::Subscript as i32, 4);
        assert_eq!(ElideBehavior::FadeTail as i32, 6);
    }

    #[test]
    fn defaults_are_the_first_values() {
        assert_eq!(SelectionBehavior::default(), SelectionBehavior::Retain);
        assert_eq!(
            WordWrapBehavior::default(),
            WordWrapBehavior::IgnoreLongWords
        );
        assert_eq!(ElideBehavior::default(), ElideBehavior::NoElide);
    }
}
