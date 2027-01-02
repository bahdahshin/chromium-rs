// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/defaults.{h,cc}`.
//!
//! The C++ sets these constants per platform. Here the two platforms that are
//! ported, ChromeOS and Linux, are two constant values, `CHROMEOS` and `LINUX`.
//! The C++ condition `IS_CHROMEOS || IS_MAC` is true for ChromeOS here; the Mac
//! and Windows branches are not ported.

use std::cell::Cell;

/// The `browser_defaults` constants that depend on the platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserDefaults {
    pub browser_alive_with_no_windows: bool,
    pub show_exit_menu_item: bool,
    pub show_upgrade_menu_item: bool,
    pub show_help_menu_item_icon: bool,
    pub show_import_on_bookmark_bar: bool,
    pub always_open_incognito_browser_if_started_with_incognito_switch: bool,
    pub always_create_tabbed_browser_on_session_restore: bool,
    pub scroll_event_changes_tab: bool,
}

/// The values for ChromeOS (`BUILDFLAG(IS_CHROMEOS)`).
pub const CHROMEOS: BrowserDefaults = BrowserDefaults {
    browser_alive_with_no_windows: true,
    show_exit_menu_item: false,
    show_upgrade_menu_item: false,
    show_help_menu_item_icon: true,
    show_import_on_bookmark_bar: false,
    always_open_incognito_browser_if_started_with_incognito_switch: true,
    always_create_tabbed_browser_on_session_restore: false,
    // `IS_LINUX` is false on ChromeOS, so this is `false`.
    scroll_event_changes_tab: false,
};

/// The values for Linux (`BUILDFLAG(IS_LINUX)` and not ChromeOS).
pub const LINUX: BrowserDefaults = BrowserDefaults {
    browser_alive_with_no_windows: false,
    show_exit_menu_item: true,
    show_upgrade_menu_item: true,
    show_help_menu_item_icon: false,
    show_import_on_bookmark_bar: true,
    always_open_incognito_browser_if_started_with_incognito_switch: false,
    always_create_tabbed_browser_on_session_restore: true,
    scroll_event_changes_tab: true,
};

thread_local! {
    // `bool bookmarks_enabled = true;` is a global that can be changed at run time.
    static BOOKMARKS_ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// `browser_defaults::bookmarks_enabled` as read by the current thread.
pub fn bookmarks_enabled() -> bool {
    BOOKMARKS_ENABLED.with(Cell::get)
}

/// Sets `browser_defaults::bookmarks_enabled` for the current thread.
pub fn set_bookmarks_enabled(enabled: bool) {
    BOOKMARKS_ENABLED.with(|cell| cell.set(enabled));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromeos_values() {
        assert_eq!(
            CHROMEOS,
            BrowserDefaults {
                browser_alive_with_no_windows: true,
                show_exit_menu_item: false,
                show_upgrade_menu_item: false,
                show_help_menu_item_icon: true,
                show_import_on_bookmark_bar: false,
                always_open_incognito_browser_if_started_with_incognito_switch: true,
                always_create_tabbed_browser_on_session_restore: false,
                scroll_event_changes_tab: false,
            }
        );
    }

    #[test]
    fn linux_values() {
        assert_eq!(
            LINUX,
            BrowserDefaults {
                browser_alive_with_no_windows: false,
                show_exit_menu_item: true,
                show_upgrade_menu_item: true,
                show_help_menu_item_icon: false,
                show_import_on_bookmark_bar: true,
                always_open_incognito_browser_if_started_with_incognito_switch: false,
                always_create_tabbed_browser_on_session_restore: true,
                scroll_event_changes_tab: true,
            }
        );
    }

    #[test]
    fn bookmarks_enabled_defaults_to_true_and_can_change() {
        assert!(bookmarks_enabled());
        set_bookmarks_enabled(false);
        assert!(!bookmarks_enabled());
        set_bookmarks_enabled(true);
        assert!(bookmarks_enabled());
    }
}
