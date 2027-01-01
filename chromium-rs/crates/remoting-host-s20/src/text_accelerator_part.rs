// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/shortcut_customization_ui/backend/text_accelerator_part.{h,cc}`,
//! with its unit tests.
//!
//! `mojom::TextAcceleratorPart` and its `TextAcceleratorPartType` are in
//! `ash/public/mojom/accelerator_info.mojom`, which no crate has. The struct
//! and the enum are ported here with the same fields and values, and the class
//! adds the `keycode` field to them.

use ui_events_s1::event_constants::{
    EventFlags, EF_ALT_DOWN, EF_COMMAND_DOWN, EF_CONTROL_DOWN, EF_SHIFT_DOWN,
};
use ui_events_s1::keyboard_codes_posix::KeyboardCode;

/// `mojom::TextAcceleratorPartType`, in the order of the mojom file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAcceleratorPartType {
    /// `kPlainText`.
    PlainText = 0,
    /// `kModifier`.
    Modifier = 1,
    /// `kKey`.
    Key = 2,
    /// `kDelimiter`.
    Delimiter = 3,
}

/// `TextAcceleratorDelimiter`. Used to separate text accelerator parts in the
/// UI, e.g. ctrl + 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAcceleratorDelimiter {
    /// `kPlusSign`.
    PlusSign,
}

/// `ash::TextAcceleratorPart`: a replacement for part of a non-configurable
/// accelerator. It holds the text to display, its type (modifier, key, plain
/// text or delimiter), and the keycode when the part is a key.
///
/// `text` is UTF-16, as `std::u16string` in the C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextAcceleratorPart {
    /// `mojom::TextAcceleratorPart::text`.
    pub text: Vec<u16>,
    /// `mojom::TextAcceleratorPart::type`.
    pub type_: TextAcceleratorPartType,
    /// The keycode of a key part, so that the localized key string can always
    /// be found again.
    pub keycode: Option<KeyboardCode>,
}

/// `GetTextForModifier`.
///
/// # Panics
///
/// Panics for a value that is not one of the four modifier flags, as the C++
/// `NOTREACHED()` does.
fn get_text_for_modifier(modifier: EventFlags) -> Vec<u16> {
    let text = match modifier {
        EF_SHIFT_DOWN => "shift",
        EF_CONTROL_DOWN => "ctrl",
        EF_ALT_DOWN => "alt",
        EF_COMMAND_DOWN => "meta",
        _ => panic!("NOTREACHED: modifier {modifier:#x} has no text"),
    };
    text.encode_utf16().collect()
}

/// `GetTextForDelimiter`.
///
/// # Panics
///
/// Panics for a delimiter other than `kPlusSign`, as the C++ `CHECK_EQ` does.
fn get_text_for_delimiter(delimiter: TextAcceleratorDelimiter) -> Vec<u16> {
    // Only one delimiter exists; a switch is needed when more are added.
    assert_eq!(delimiter, TextAcceleratorDelimiter::PlusSign);
    "+".encode_utf16().collect()
}

impl TextAcceleratorPart {
    /// `TextAcceleratorPart(ui::EventFlags modifier)`. The text is the name of
    /// the modifier.
    ///
    /// # Panics
    ///
    /// Panics for a value that is not one of the four modifier flags.
    pub fn from_modifier(modifier: EventFlags) -> Self {
        Self {
            text: get_text_for_modifier(modifier),
            type_: TextAcceleratorPartType::Modifier,
            keycode: None,
        }
    }

    /// `TextAcceleratorPart(ui::KeyboardCode key_code)`. The text is left empty,
    /// because the localized key string is resolved later.
    pub fn from_key_code(key_code: KeyboardCode) -> Self {
        Self {
            text: Vec::new(),
            type_: TextAcceleratorPartType::Key,
            keycode: Some(key_code),
        }
    }

    /// `TextAcceleratorPart(const std::u16string& plain_text)`.
    pub fn from_plain_text(plain_text: &[u16]) -> Self {
        Self {
            text: plain_text.to_vec(),
            type_: TextAcceleratorPartType::PlainText,
            keycode: None,
        }
    }

    /// `TextAcceleratorPart(TextAcceleratorDelimiter delimiter)`.
    ///
    /// # Panics
    ///
    /// Panics for a delimiter other than `kPlusSign`.
    pub fn from_delimiter(delimiter: TextAcceleratorDelimiter) -> Self {
        Self {
            text: get_text_for_delimiter(delimiter),
            type_: TextAcceleratorPartType::Delimiter,
            keycode: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `ModifierCase`.
    struct ModifierCase {
        modifier: EventFlags,
        expected_text: &'static str,
    }

    /// `TextAcceleratorPartModifierTest.ProducesExpectedModifierText`, for the
    /// four values of `All`.
    #[test]
    fn modifier_produces_expected_modifier_text() {
        let cases = [
            ModifierCase {
                modifier: EF_SHIFT_DOWN,
                expected_text: "shift",
            },
            ModifierCase {
                modifier: EF_CONTROL_DOWN,
                expected_text: "ctrl",
            },
            ModifierCase {
                modifier: EF_ALT_DOWN,
                expected_text: "alt",
            },
            ModifierCase {
                modifier: EF_COMMAND_DOWN,
                expected_text: "meta",
            },
        ];
        for case in cases {
            let part = TextAcceleratorPart::from_modifier(case.modifier);
            assert_eq!(part.text, utf16(case.expected_text));
            assert_eq!(part.type_, TextAcceleratorPartType::Modifier);
            assert!(part.keycode.is_none());
        }
    }

    #[test]
    fn key_code_stores_keycode_and_leaves_text_empty() {
        let part = TextAcceleratorPart::from_key_code(ui_events_s1::keyboard_codes_posix::VKEY_A);
        assert_eq!(part.type_, TextAcceleratorPartType::Key);
        assert_eq!(
            part.keycode,
            Some(ui_events_s1::keyboard_codes_posix::VKEY_A)
        );
        // The localized key string is resolved later, so no text is stored here.
        assert!(part.text.is_empty());
    }

    /// `TextAcceleratorPartKeyCodeTest.StoresKeycodeForAllKinds`, for the twelve
    /// values of `All`.
    #[test]
    fn key_code_stores_keycode_for_all_kinds() {
        use ui_events_s1::keyboard_codes_posix::{
            VKEY_0, VKEY_9, VKEY_A, VKEY_ESCAPE, VKEY_F1, VKEY_LEFT, VKEY_RETURN, VKEY_RIGHT,
            VKEY_SPACE, VKEY_TAB, VKEY_UNKNOWN, VKEY_Z,
        };
        let key_codes = [
            VKEY_A,
            VKEY_Z,
            VKEY_0,
            VKEY_9,
            VKEY_SPACE,
            VKEY_RETURN,
            VKEY_TAB,
            VKEY_ESCAPE,
            VKEY_LEFT,
            VKEY_RIGHT,
            VKEY_F1,
            VKEY_UNKNOWN,
        ];
        for key_code in key_codes {
            let part = TextAcceleratorPart::from_key_code(key_code);
            assert_eq!(part.type_, TextAcceleratorPartType::Key);
            assert_eq!(part.keycode, Some(key_code));
            assert!(part.text.is_empty());
        }
    }

    #[test]
    fn plain_text() {
        let plain_text = utf16("and");
        let part = TextAcceleratorPart::from_plain_text(&plain_text);
        assert_eq!(part.text, plain_text);
        assert_eq!(part.type_, TextAcceleratorPartType::PlainText);
        assert!(part.keycode.is_none());
    }

    #[test]
    fn plain_text_empty() {
        let part = TextAcceleratorPart::from_plain_text(&[]);
        assert!(part.text.is_empty());
        assert_eq!(part.type_, TextAcceleratorPartType::PlainText);
        assert!(part.keycode.is_none());
    }

    #[test]
    fn plain_text_unicode() {
        let unicode = utf16("press 日本語 ✧");
        let part = TextAcceleratorPart::from_plain_text(&unicode);
        assert_eq!(part.text, unicode);
        assert_eq!(part.type_, TextAcceleratorPartType::PlainText);
        assert!(part.keycode.is_none());
    }

    #[test]
    fn plain_text_whitespace_is_preserved() {
        let whitespace = utf16("  then  ");
        let part = TextAcceleratorPart::from_plain_text(&whitespace);
        assert_eq!(part.text, whitespace);
        assert_eq!(part.type_, TextAcceleratorPartType::PlainText);
        assert!(part.keycode.is_none());
    }

    #[test]
    fn delimiter_plus_sign() {
        let part = TextAcceleratorPart::from_delimiter(TextAcceleratorDelimiter::PlusSign);
        assert_eq!(part.text, utf16("+"));
        assert_eq!(part.type_, TextAcceleratorPartType::Delimiter);
        assert!(part.keycode.is_none());
    }

    #[test]
    fn copy_constructor_key_part() {
        let original =
            TextAcceleratorPart::from_key_code(ui_events_s1::keyboard_codes_posix::VKEY_B);
        let copy = original.clone();
        assert_eq!(copy.type_, original.type_);
        assert_eq!(copy.text, original.text);
        assert_eq!(
            copy.keycode,
            Some(ui_events_s1::keyboard_codes_posix::VKEY_B)
        );
    }

    #[test]
    fn copy_constructor_modifier_part() {
        let original = TextAcceleratorPart::from_modifier(EF_CONTROL_DOWN);
        let copy = original.clone();
        assert_eq!(copy.type_, TextAcceleratorPartType::Modifier);
        assert_eq!(copy.text, utf16("ctrl"));
        assert!(copy.keycode.is_none());
    }

    #[test]
    fn copy_constructor_plain_text_part() {
        let original = TextAcceleratorPart::from_plain_text(&utf16("or"));
        let copy = original.clone();
        assert_eq!(copy.type_, TextAcceleratorPartType::PlainText);
        assert_eq!(copy.text, utf16("or"));
        assert!(copy.keycode.is_none());
    }

    #[test]
    fn copy_constructor_delimiter_part() {
        let original = TextAcceleratorPart::from_delimiter(TextAcceleratorDelimiter::PlusSign);
        let copy = original.clone();
        assert_eq!(copy.type_, TextAcceleratorPartType::Delimiter);
        assert_eq!(copy.text, utf16("+"));
        assert!(copy.keycode.is_none());
    }

    #[test]
    fn copy_assignment_overwrites_modifier_with_plain_text() {
        let original = TextAcceleratorPart::from_plain_text(&utf16("then"));
        let mut assigned = TextAcceleratorPart::from_modifier(EF_SHIFT_DOWN);
        assigned.clone_from(&original);
        assert_eq!(assigned.type_, TextAcceleratorPartType::PlainText);
        assert_eq!(assigned.text, utf16("then"));
        assert!(assigned.keycode.is_none());
    }

    #[test]
    fn copy_assignment_clears_keycode_when_source_has_none() {
        let original = TextAcceleratorPart::from_modifier(EF_ALT_DOWN);
        let mut assigned =
            TextAcceleratorPart::from_key_code(ui_events_s1::keyboard_codes_posix::VKEY_C);
        assert!(assigned.keycode.is_some());
        assigned = original;
        assert_eq!(assigned.type_, TextAcceleratorPartType::Modifier);
        assert_eq!(assigned.text, utf16("alt"));
        assert!(assigned.keycode.is_none());
    }

    #[test]
    fn copy_assignment_copies_keycode() {
        let original =
            TextAcceleratorPart::from_key_code(ui_events_s1::keyboard_codes_posix::VKEY_LEFT);
        let mut assigned = TextAcceleratorPart::from_plain_text(&utf16("plain"));
        assigned.clone_from(&original);
        assert_eq!(assigned.type_, TextAcceleratorPartType::Key);
        assert_eq!(
            assigned.keycode,
            Some(ui_events_s1::keyboard_codes_posix::VKEY_LEFT)
        );
        assert!(assigned.text.is_empty());
    }

    #[test]
    fn self_assignment_is_safe() {
        let mut part =
            TextAcceleratorPart::from_key_code(ui_events_s1::keyboard_codes_posix::VKEY_A);
        let alias = part.clone();
        part.clone_from(&alias);
        assert_eq!(part.type_, TextAcceleratorPartType::Key);
        assert_eq!(
            part.keycode,
            Some(ui_events_s1::keyboard_codes_posix::VKEY_A)
        );
        assert!(part.text.is_empty());
    }

    #[test]
    fn mojom_enum_values_match_the_mojom_order() {
        assert_eq!(TextAcceleratorPartType::PlainText as i32, 0);
        assert_eq!(TextAcceleratorPartType::Modifier as i32, 1);
        assert_eq!(TextAcceleratorPartType::Key as i32, 2);
        assert_eq!(TextAcceleratorPartType::Delimiter as i32, 3);
    }

    #[test]
    #[should_panic]
    fn unknown_modifier_panics_like_notreached() {
        let _ = TextAcceleratorPart::from_modifier(0);
    }
}
