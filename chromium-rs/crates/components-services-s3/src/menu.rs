// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/menu.h` and `menu.cc`.

use ui_gfx_s1::image_skia::ImageSkia;

/// Which component requests a context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MenuType {
    /// The app list.
    AppList = 0,
    /// The shelf.
    Shelf = 1,
}

/// The types of menu items shown in the app list or shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MenuItemType {
    /// Performs an action when selected.
    Command,
    /// Can be selected among a group of choices.
    Radio,
    /// Shows a horizontal line separator.
    Separator,
    /// Presents a submenu within another menu.
    Submenu,
    /// Performs an app publisher shortcut action when selected.
    PublisherCommand,
}

/// `MenuItem`. Fields that a type does not use keep their defaults.
///
/// Uses: `Command` has `command_id` and `string_id`, `Radio` adds
/// `radio_group_id`, `Separator` has `command_id`, `Submenu` has
/// `command_id`, `string_id` and `submenu`, and `PublisherCommand` has
/// `command_id`, `shortcut_id`, `label` and `image`.
pub struct MenuItem {
    /// The type of the menu item (`type` in C++).
    pub item_type: MenuItemType,
    /// Identifies the command when the item is executed.
    pub command_id: i32,
    /// The grit id of the label, for `Command`, `Radio` and `Submenu`.
    /// The C++ constructor leaves it unset; here it is 0 until it is set.
    pub string_id: i32,
    /// The nested submenu items.
    pub submenu: Vec<Box<MenuItem>>,
    /// The radio group. All `Radio` items with the same id are grouped. The
    /// C++ constructor leaves it unset; here it is 0 until it is set.
    pub radio_group_id: i32,
    /// Publisher-specific shortcut id. May be empty.
    pub shortcut_id: String,
    /// The label of a `PublisherCommand`.
    pub label: String,
    /// The icon of the item. May be null.
    pub image: ImageSkia,
}

/// `MenuItemPtr`.
pub type MenuItemPtr = Box<MenuItem>;

impl MenuItem {
    /// `MenuItem(MenuItemType type, int32_t command_id)`.
    pub fn new(item_type: MenuItemType, command_id: i32) -> Self {
        Self {
            item_type,
            command_id,
            string_id: 0,
            submenu: Vec::new(),
            radio_group_id: 0,
            shortcut_id: String::new(),
            label: String::new(),
            image: ImageSkia::default(),
        }
    }
}

/// `MenuItems`: the items of one menu.
#[derive(Default)]
pub struct MenuItems {
    pub items: Vec<MenuItemPtr>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_item_sets_type_and_command() {
        let item = MenuItem::new(MenuItemType::Radio, 7);
        assert_eq!(item.item_type, MenuItemType::Radio);
        assert_eq!(item.command_id, 7);
        assert!(item.submenu.is_empty());
        assert!(item.label.is_empty());
    }

    #[test]
    fn menu_items_default_is_empty() {
        let mut items = MenuItems::default();
        assert!(items.items.is_empty());
        items
            .items
            .push(Box::new(MenuItem::new(MenuItemType::Separator, 1)));
        assert_eq!(items.items.len(), 1);
    }
}
