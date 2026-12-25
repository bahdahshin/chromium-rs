// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/text_input_type.h`: the kinds of text input fields.

/// `ui::TextInputType`. The values are fixed: `Password` is 2, and macOS reads
/// that number directly.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextInputType {
    /// The input caret is not in an editable node, so no input method is used.
    #[default]
    None = 0,
    /// The input caret is in a normal editable node.
    Text = 1,
    /// The input caret is in a password box.
    Password = 2,
    Search = 3,
    Email = 4,
    Number = 5,
    Telephone = 6,
    Url = 7,
    Date = 8,
    DateTime = 9,
    DateTimeLocal = 10,
    Month = 11,
    Time = 12,
    Week = 13,
    TextArea = 14,
    /// The input caret is in a contenteditable node (not an INPUT field).
    ContentEditable = 15,
    /// The focused node is a date time field. It has no input caret.
    DateTimeField = 16,
    /// The input caret is in an editable node that does not support rich
    /// editing.
    Null = 17,
}

impl TextInputType {
    /// `TEXT_INPUT_TYPE_MAX`.
    pub const MAX: Self = Self::Null;
}
