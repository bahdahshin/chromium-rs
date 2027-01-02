// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/assistive_window_properties.h`
//! and `.cc`.

use chromeos_ash_s41::assistive_suggestions::AssistiveWindowType;

/// The properties of an assistive window. The C++ `std::u16string` fields are
/// `Vec<u16>`, which hold UTF-16 code units as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssistiveWindowProperties {
    /// The type of the window. `AssistiveWindowType::None` by default.
    pub r#type: AssistiveWindowType,
    /// Whether the window is visible.
    pub visible: bool,
    /// The text that a screen reader announces.
    pub announce_string: Vec<u16>,
    /// The candidates that the window shows.
    pub candidates: Vec<Vec<u16>>,
    /// Whether the window shows the indices of the candidates.
    pub show_indices: bool,
    /// Whether the window shows the link to the settings.
    pub show_setting_link: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_member_initialisers() {
        let properties = AssistiveWindowProperties::default();
        assert_eq!(properties.r#type, AssistiveWindowType::None);
        assert!(!properties.visible);
        assert!(properties.announce_string.is_empty());
        assert!(properties.candidates.is_empty());
        assert!(!properties.show_indices);
        assert!(!properties.show_setting_link);
    }

    #[test]
    fn equality_compares_every_field() {
        let a = AssistiveWindowProperties {
            visible: true,
            candidates: vec![vec![0x61, 0x62]],
            ..Default::default()
        };
        let mut b = a.clone();
        assert_eq!(a, b);
        b.show_indices = true;
        assert_ne!(a, b);
    }
}
