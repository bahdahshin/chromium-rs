// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/context_menu_data/menu_item_info.h`.

use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;

/// `blink::AcceleratorContainer`: a key code and its modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AcceleratorContainer {
    pub key_code: i32,
    pub modifiers: i32,
}

/// `blink::MenuItemInfo`: one item of a context menu.
///
/// The C++ strings are `std::u16string`, which can hold unpaired surrogates,
/// so the text fields are UTF-16 code units, not `String`.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItemInfo {
    pub label: Vec<u16>,
    pub feature_name: Vec<u16>,
    pub accelerator: Option<AcceleratorContainer>,
    pub is_experimental_feature: bool,
    pub tool_tip: Vec<u16>,
    pub type_: MenuItemType,
    pub action: u32,
    pub text_direction: TextDirection,
    pub sub_menu_items: Vec<MenuItemInfo>,
    pub has_text_direction_override: bool,
    pub enabled: bool,
    pub checked: bool,
    /// The C++ member has no initializer, so its value is unset. Rust needs a
    /// value, so this starts as `false`.
    pub force_show_accelerator_for_item: bool,
}

/// `MenuItemInfo::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuItemType {
    #[default]
    Option,
    CheckableOption,
    Group,
    Separator,
    SubMenu,
}

impl Default for MenuItemInfo {
    /// `MenuItemInfo() = default`, with the member initializers of the header.
    fn default() -> Self {
        Self {
            label: Vec::new(),
            feature_name: Vec::new(),
            accelerator: None,
            is_experimental_feature: false,
            tool_tip: Vec::new(),
            type_: MenuItemType::Option,
            action: 0,
            text_direction: TextDirection::UNKNOWN_DIRECTION,
            sub_menu_items: Vec::new(),
            has_text_direction_override: false,
            enabled: false,
            checked: false,
            force_show_accelerator_for_item: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_header() {
        let info = MenuItemInfo::default();
        assert_eq!(MenuItemType::Option, info.type_);
        assert_eq!(0, info.action);
        assert_eq!(TextDirection::UNKNOWN_DIRECTION, info.text_direction);
        assert_eq!(None, info.accelerator);
        assert!(info.sub_menu_items.is_empty());
        assert!(!info.enabled);
        assert!(!info.checked);
        assert!(info.label.is_empty());
        assert!(info.feature_name.is_empty());
        assert!(info.tool_tip.is_empty());
        assert_eq!(
            AcceleratorContainer {
                key_code: 0,
                modifiers: 0
            },
            AcceleratorContainer::default()
        );
    }

    #[test]
    fn text_fields_keep_unpaired_surrogates() {
        // std::u16string holds any code units: a lone high surrogate must
        // survive unchanged, which a Rust String could not store.
        let lone_high_surrogate: u16 = 0xD800;
        let info = MenuItemInfo {
            label: vec![u16::from(b'A'), lone_high_surrogate],
            tool_tip: vec![lone_high_surrogate],
            ..MenuItemInfo::default()
        };
        assert_eq!(vec![u16::from(b'A'), 0xD800], info.label);
        assert_eq!(vec![0xD800], info.tool_tip);
        assert!(info.feature_name.is_empty());
    }
}
