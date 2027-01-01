// Copyright 2010 Google Inc. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_text_input_type.h`.

/// The type of the focused text input. The discriminants are those of the
/// C++ enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WebTextInputType {
    /// The input caret is not in an editable node, no input method is used.
    None = 0,
    /// The input caret is in a normal editable node, any input method can be used.
    Text = 1,
    /// The input caret is in a specific input field, and an input method may
    /// be used only if it is suitable for that field.
    Password = 2,
    Search = 3,
    Email = 4,
    Number = 5,
    Telephone = 6,
    Url = 7,
    /// These types are not used in IME, but by the Android date picker.
    Date = 8,
    DateTime = 9,
    DateTimeLocal = 10,
    Month = 11,
    Time = 12,
    Week = 13,
    TextArea = 14,
    /// The input caret is in a contenteditable node (not an INPUT field).
    ContentEditable = 15,
    /// The focused node is a date time field. It has no input caret, but it
    /// is distinct from `None` for the on-screen keyboard.
    DateTimeField = 16,
}

/// A set of `WebTextInputFlags` flags.
pub type WebTextInputFlags = u32;

/// No flags.
pub const WEB_TEXT_INPUT_FLAG_NONE: WebTextInputFlags = 0;
pub const WEB_TEXT_INPUT_FLAG_AUTOCOMPLETE_ON: WebTextInputFlags = 1 << 0;
pub const WEB_TEXT_INPUT_FLAG_AUTOCOMPLETE_OFF: WebTextInputFlags = 1 << 1;
pub const WEB_TEXT_INPUT_FLAG_AUTOCORRECT_ON: WebTextInputFlags = 1 << 2;
pub const WEB_TEXT_INPUT_FLAG_AUTOCORRECT_OFF: WebTextInputFlags = 1 << 3;
pub const WEB_TEXT_INPUT_FLAG_SPELLCHECK_ON: WebTextInputFlags = 1 << 4;
pub const WEB_TEXT_INPUT_FLAG_SPELLCHECK_OFF: WebTextInputFlags = 1 << 5;
pub const WEB_TEXT_INPUT_FLAG_AUTOCAPITALIZE_NONE: WebTextInputFlags = 1 << 6;
pub const WEB_TEXT_INPUT_FLAG_AUTOCAPITALIZE_CHARACTERS: WebTextInputFlags = 1 << 7;
pub const WEB_TEXT_INPUT_FLAG_AUTOCAPITALIZE_WORDS: WebTextInputFlags = 1 << 8;
pub const WEB_TEXT_INPUT_FLAG_AUTOCAPITALIZE_SENTENCES: WebTextInputFlags = 1 << 9;
pub const WEB_TEXT_INPUT_FLAG_HAVE_NEXT_FOCUSABLE_ELEMENT: WebTextInputFlags = 1 << 10;
pub const WEB_TEXT_INPUT_FLAG_HAVE_PREVIOUS_FOCUSABLE_ELEMENT: WebTextInputFlags = 1 << 11;
/// Whether an input field is, or has ever been, a password. For such a field
/// the autocomplete or keyboard must not memorize the content.
pub const WEB_TEXT_INPUT_FLAG_HAS_BEEN_PASSWORD_FIELD: WebTextInputFlags = 1 << 12;
pub const WEB_TEXT_INPUT_FLAG_VERTICAL: WebTextInputFlags = 1 << 13;
/// Whether an input field is, or has been, a custom password field. This is a
/// weak heuristic, useful only for masking in captures and for selection.
pub const WEB_TEXT_INPUT_FLAG_HAS_BEEN_CUSTOM_PASSWORD: WebTextInputFlags = 1 << 14;
