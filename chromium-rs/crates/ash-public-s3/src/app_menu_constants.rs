// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/app_menu_constants.h`.

/// `ash::CommandId`: the command ids of the Shelf and AppList app context
/// menus. The values are used in histograms, so they must not be renumbered.
/// The C++ enum has several names with the same value, so the names are
/// constants and not enum variants.
pub type CommandId = i32;

// Used by ShelfContextMenu.
// Superseded by LAUNCH_NEW.
pub const DEPRECATED_MENU_OPEN_NEW: CommandId = 0;
pub const MENU_CLOSE: CommandId = 1;
// Superseded by TOGGLE_PIN.
pub const DEPRECATED_MENU_PIN: CommandId = 2;
// Superseded by USE_LAUNCH_TYPE_PINNED.
pub const DEPRECATED_LAUNCH_TYPE_PINNED_TAB: CommandId = 3;
// Superseded by USE_LAUNCH_TYPE_REGULAR.
pub const DEPRECATED_LAUNCH_TYPE_REGULAR_TAB: CommandId = 4;
// Superseded by USE_LAUNCH_TYPE_FULLSCREEN.
pub const DEPRECATED_LAUNCH_TYPE_FULLSCREEN: CommandId = 5;
// Superseded by USE_LAUNCH_TYPE_WINDOW.
pub const DEPRECATED_LAUNCH_TYPE_WINDOW: CommandId = 6;
// Superseded by APP_CONTEXT_MENU_NEW_WINDOW.
pub const DEPRECATED_MENU_NEW_WINDOW: CommandId = 7;
// Superseded by APP_CONTEXT_MENU_NEW_INCOGNITO_WINDOW.
pub const DEPRECATED_MENU_NEW_INCOGNITO_WINDOW: CommandId = 8;
// No longer used; NotificationsInContextMenu was removed.
pub const DEPRECATED_NOTIFICATION_CONTAINER: CommandId = 9;
// Used by CrostiniShelfContextMenu.
pub const CROSTINI_USE_LOW_DENSITY: CommandId = 10;
pub const CROSTINI_USE_HIGH_DENSITY: CommandId = 11;
// Allow reordering of shelf items with the keyboard. Only used for shelf.
pub const SWAP_WITH_NEXT: CommandId = 12;
pub const SWAP_WITH_PREVIOUS: CommandId = 13;
// Used by ShelfContextMenu.
// Superseded by USE_LAUNCH_TYPE_TABBED_WINDOW.
pub const DEPRECATED_LAUNCH_TYPE_TABBED_WINDOW: CommandId = 20;
// Used by AppContextMenu and/or ShelfContextMenu.
pub const LAUNCH_NEW: CommandId = 100;
pub const TOGGLE_PIN: CommandId = 101;
pub const SHOW_APP_INFO: CommandId = 102;
pub const OPTIONS: CommandId = 103;
pub const UNINSTALL: CommandId = 104;
pub const REMOVE_FROM_FOLDER: CommandId = 105;
pub const APP_CONTEXT_MENU_NEW_WINDOW: CommandId = 106;
pub const APP_CONTEXT_MENU_NEW_INCOGNITO_WINDOW: CommandId = 107;
pub const INSTALL: CommandId = 108;
pub const SETTINGS: CommandId = 109;
pub const USE_LAUNCH_TYPE_COMMAND_START: CommandId = 200;
// No longer supported launch type for hosted apps.
pub const DEPRECATED_USE_LAUNCH_TYPE_PINNED: CommandId = USE_LAUNCH_TYPE_COMMAND_START;
pub const USE_LAUNCH_TYPE_REGULAR: CommandId = 201;
// No longer supported launch type for hosted apps.
pub const DEPRECATED_USE_LAUNCH_TYPE_FULLSCREEN: CommandId = 202;
pub const USE_LAUNCH_TYPE_WINDOW: CommandId = 203;
pub const USE_LAUNCH_TYPE_TABBED_WINDOW: CommandId = 204;
pub const USE_LAUNCH_TYPE_COMMAND_END: CommandId = 205;
// The reorder options used by AppsGridContextMenu, ShelfContextMenuModel and
// AppServiceContextMenu.
pub const REORDER_SUBMENU: CommandId = 300;
pub const REORDER_BY_NAME_ALPHABETICAL: CommandId = 301;
pub const REORDER_BY_NAME_REVERSE_ALPHABETICAL: CommandId = 302;
pub const REORDER_BY_COLOR: CommandId = 303;
// Range of command ids reserved for launching app shortcuts from context
// menu for Android app. Used by AppContextMenu and ShelfContextMenu.
pub const LAUNCH_APP_SHORTCUT_FIRST: CommandId = 1000;
pub const LAUNCH_APP_SHORTCUT_LAST: CommandId = 1999;
// Command for shutting down a VM associated with an App. Used by
// AppContextMenu and ShelfContextMenu.
pub const SHUTDOWN_GUEST_OS: CommandId = 2000;
pub const SHUTDOWN_BRUSCHETTA_OS: CommandId = 2001;
// Range of command IDs reserved for shelf app menu items when there are
// multiple instances of the same app.
pub const APP_MENU_ITEM_ID_FIRST: CommandId = 3000;
pub const APP_MENU_ITEM_ID_LAST: CommandId = 3999;
// Reserved range for extension/app custom menus as defined by
// IDC_EXTENSIONS_CONTEXT_CUSTOM_FIRST and IDC_EXTENSIONS_CONTEXT_CUSTOM_LAST
// in chrome/app/chrome_command_ids.h and used in ContextMenuMatcher.
pub const EXTENSIONS_CONTEXT_CUSTOM_FIRST: CommandId = 49000;
pub const EXTENSIONS_CONTEXT_CUSTOM_LAST: CommandId = 50000;
pub const COMMAND_ID_COUNT: CommandId = 50001;

/// The size of app context menu items' icons.
pub const APP_CONTEXT_MENU_ICON_SIZE: i32 = 20;
