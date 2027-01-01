// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/input_method/input_method_menu_item.h` and
//! `input_method_menu_item.cc`.

/// `ui::ime::InputMethodMenuItem`: one item of the input method menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputMethodMenuItem {
    /// A key which identifies the property. Non-empty for a constructed item,
    /// e.g. `"InputMode.HalfWidthKatakana"`.
    pub key: String,
    /// A description of the property. Non-empty text, e.g. `"Hiragana"`.
    pub label: String,
    /// True if the selection item is selected.
    pub is_selection_item_checked: bool,
}

/// `ui::ime::InputMethodMenuItemList`.
pub type InputMethodMenuItemList = Vec<InputMethodMenuItem>;

impl InputMethodMenuItem {
    /// `InputMethodMenuItem(key, label, is_selection_item_checked)`.
    ///
    /// # Panics
    ///
    /// Panics if `key` is empty, as the C++ `CHECK` does.
    pub fn new(key: &str, label: &str, is_selection_item_checked: bool) -> InputMethodMenuItem {
        assert!(!key.is_empty(), "InputMethodMenuItem: empty key");
        InputMethodMenuItem {
            key: key.to_string(),
            label: label.to_string(),
            is_selection_item_checked,
        }
    }

    /// `InputMethodMenuItem::ToString()`. The C++ streams the `bool` as `0` or
    /// `1`, which is kept here.
    pub fn to_string_debug(&self) -> String {
        format!(
            "key={}, label={}, is_selection_item_checked={}",
            self.key,
            self.label,
            u8::from(self.is_selection_item_checked)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_sets_fields() {
        let item = InputMethodMenuItem::new("InputMode.HalfWidthKatakana", "Hiragana", true);
        assert_eq!(item.key, "InputMode.HalfWidthKatakana");
        assert_eq!(item.label, "Hiragana");
        assert!(item.is_selection_item_checked);
    }

    #[test]
    fn default_is_unchecked_and_empty() {
        let item = InputMethodMenuItem::default();
        assert!(item.key.is_empty());
        assert!(item.label.is_empty());
        assert!(!item.is_selection_item_checked);
    }

    #[test]
    fn to_string_prints_bool_as_number() {
        let item = InputMethodMenuItem::new("k", "l", false);
        assert_eq!(
            item.to_string_debug(),
            "key=k, label=l, is_selection_item_checked=0"
        );
        let checked = InputMethodMenuItem::new("k", "l", true);
        assert_eq!(
            checked.to_string_debug(),
            "key=k, label=l, is_selection_item_checked=1"
        );
    }

    #[test]
    #[should_panic]
    fn empty_key_panics() {
        let _ = InputMethodMenuItem::new("", "label", false);
    }
}
