// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/vr/elements/ui_element_type.{h,cc}`.

/// `UiElementType`: the kind of a UI element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum UiElementType {
    TypeNone = 0,
    TypeScaledDepthAdjuster = 1,
    TypePromptBackground = 2,
    TypePromptIcon = 3,
    TypePromptText = 4,
    TypeSpacer = 5,
}

/// `kNumUiElementTypes`: the number of element types. The last entry, which
/// is not a type, is not counted.
pub const NUM_UI_ELEMENT_TYPES: i32 = 6;

/// `UiElementTypeToString()`: the name of the type, such as "kTypeNone".
pub fn ui_element_type_to_string(element_type: UiElementType) -> String {
    match element_type {
        UiElementType::TypeNone => "kTypeNone",
        UiElementType::TypeScaledDepthAdjuster => "kTypeScaledDepthAdjuster",
        UiElementType::TypePromptBackground => "kTypePromptBackground",
        UiElementType::TypePromptIcon => "kTypePromptIcon",
        UiElementType::TypePromptText => "kTypePromptText",
        UiElementType::TypeSpacer => "kTypeSpacer",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_all_types() {
        assert_eq!(NUM_UI_ELEMENT_TYPES, 6);
        assert_eq!(
            ui_element_type_to_string(UiElementType::TypeNone),
            "kTypeNone"
        );
        assert_eq!(
            ui_element_type_to_string(UiElementType::TypeScaledDepthAdjuster),
            "kTypeScaledDepthAdjuster"
        );
        assert_eq!(
            ui_element_type_to_string(UiElementType::TypePromptBackground),
            "kTypePromptBackground"
        );
        assert_eq!(
            ui_element_type_to_string(UiElementType::TypePromptIcon),
            "kTypePromptIcon"
        );
        assert_eq!(
            ui_element_type_to_string(UiElementType::TypePromptText),
            "kTypePromptText"
        );
        assert_eq!(
            ui_element_type_to_string(UiElementType::TypeSpacer),
            "kTypeSpacer"
        );
    }
}
