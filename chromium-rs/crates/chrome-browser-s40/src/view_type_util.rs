// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/view_type_util.{h,cc}`.
//!
//! The C++ includes the generated `extensions/common/mojom/view_type.mojom.h`.
//! No crate has that enum, so it is ported here with all of its values, from
//! the `.mojom` file in the source tree.

/// `extensions::mojom::ViewType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewType {
    Invalid = 0,
    AppWindow = 1,
    BackgroundContents = 2,
    /// For custom parts of Chrome if no other type applies.
    Component = 3,
    ExtensionBackgroundPage = 4,
    ExtensionGuest = 6,
    ExtensionPopup = 7,
    TabContents = 9,
    OffscreenDocument = 10,
    ExtensionSidePanel = 11,
    DeveloperTools = 12,
}

/// Matches `view_type` to the corresponding [`ViewType`]. Returns `None` if no
/// entry matches. The comparison is exact and case-sensitive, as in the C++.
///
/// The map has no entry for `BackgroundContents`, `Component` or
/// `ExtensionGuest`, as in the C++.
pub fn get_view_type_from_string(view_type: &str) -> Option<ViewType> {
    const TYPE_MAP: [(ViewType, &str); 6] = [
        (ViewType::AppWindow, "APP_WINDOW"),
        (ViewType::ExtensionBackgroundPage, "BACKGROUND"),
        (ViewType::ExtensionPopup, "POPUP"),
        (ViewType::TabContents, "TAB"),
        (ViewType::ExtensionSidePanel, "SIDE_PANEL"),
        (ViewType::DeveloperTools, "DEVELOPER_TOOLS"),
    ];
    TYPE_MAP
        .iter()
        .find(|(_, name)| *name == view_type)
        .map(|(view, _)| *view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names_map_to_view_types() {
        assert_eq!(
            Some(ViewType::AppWindow),
            get_view_type_from_string("APP_WINDOW")
        );
        assert_eq!(
            Some(ViewType::ExtensionBackgroundPage),
            get_view_type_from_string("BACKGROUND")
        );
        assert_eq!(
            Some(ViewType::ExtensionPopup),
            get_view_type_from_string("POPUP")
        );
        assert_eq!(
            Some(ViewType::TabContents),
            get_view_type_from_string("TAB")
        );
        assert_eq!(
            Some(ViewType::ExtensionSidePanel),
            get_view_type_from_string("SIDE_PANEL")
        );
        assert_eq!(
            Some(ViewType::DeveloperTools),
            get_view_type_from_string("DEVELOPER_TOOLS")
        );
    }

    #[test]
    fn unknown_names_and_types_without_entry_are_rejected() {
        assert_eq!(None, get_view_type_from_string(""));
        assert_eq!(None, get_view_type_from_string("tab"));
        assert_eq!(None, get_view_type_from_string("BACKGROUND_CONTENTS"));
        assert_eq!(None, get_view_type_from_string("COMPONENT"));
        assert_eq!(None, get_view_type_from_string("EXTENSION_GUEST"));
    }

    #[test]
    fn enum_values_match_the_mojom_file() {
        assert_eq!(0, ViewType::Invalid as i32);
        assert_eq!(3, ViewType::Component as i32);
        assert_eq!(6, ViewType::ExtensionGuest as i32);
        assert_eq!(10, ViewType::OffscreenDocument as i32);
        assert_eq!(12, ViewType::DeveloperTools as i32);
    }
}
