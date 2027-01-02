// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Shell window (container) ids of Ash, `ash/public/cpp/shell_window_ids.h`.
//! The C++ enums are unscoped and used as integers, so the ids are constants of type
//! `ShellWindowId`.

/// A shell window id.
pub type ShellWindowId = i32;

pub const SHELL_WINDOW_ID_INVALID: ShellWindowId = -1;
pub const SHELL_WINDOW_ID_SCREEN_ANIMATION_CONTAINER: ShellWindowId = 0;
pub const SHELL_WINDOW_ID_BOOTING_ANIMATION_CONTAINER: ShellWindowId = 1;
pub const SHELL_WINDOW_ID_MAGNIFIED_CONTAINER: ShellWindowId = 2;
pub const SHELL_WINDOW_ID_DOCKED_MAGNIFIER_CONTAINER: ShellWindowId = 3;
pub const SHELL_WINDOW_ID_NON_LOCK_SCREEN_CONTAINERS_CONTAINER: ShellWindowId = 4;
pub const SHELL_WINDOW_ID_LOCK_SCREEN_CONTAINERS_CONTAINER: ShellWindowId = 5;
pub const SHELL_WINDOW_ID_LOCK_SCREEN_RELATED_CONTAINERS_CONTAINER: ShellWindowId = 6;
pub const SHELL_WINDOW_ID_UNPARENTED_CONTAINER: ShellWindowId = 7;
pub const SHELL_WINDOW_ID_WALLPAPER_CONTAINER: ShellWindowId = 8;
pub const SHELL_WINDOW_ID_SHUTDOWN_SCREENSHOT_CONTAINER: ShellWindowId = 9;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_A: ShellWindowId = 10;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_B: ShellWindowId = 11;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_C: ShellWindowId = 12;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_D: ShellWindowId = 13;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_E: ShellWindowId = 14;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_F: ShellWindowId = 15;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_G: ShellWindowId = 16;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_H: ShellWindowId = 17;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_I: ShellWindowId = 18;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_J: ShellWindowId = 19;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_K: ShellWindowId = 20;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_L: ShellWindowId = 21;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_M: ShellWindowId = 22;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_N: ShellWindowId = 23;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_O: ShellWindowId = 24;
pub const SHELL_WINDOW_ID_DESK_CONTAINER_P: ShellWindowId = 25;
pub const SHELL_WINDOW_ID_ALWAYS_ON_TOP_CONTAINER: ShellWindowId = 26;
pub const SHELL_WINDOW_ID_FLOAT_CONTAINER: ShellWindowId = 27;
pub const SHELL_WINDOW_ID_APP_LIST_CONTAINER: ShellWindowId = 28;
pub const SHELL_WINDOW_ID_HOME_SCREEN_CONTAINER: ShellWindowId = 29;
pub const SHELL_WINDOW_ID_PIP_CONTAINER: ShellWindowId = 30;
pub const SHELL_WINDOW_ID_ARC_IME_WINDOW_PARENT_CONTAINER: ShellWindowId = 31;
pub const SHELL_WINDOW_ID_ARC_VIRTUAL_KEYBOARD_CONTAINER: ShellWindowId = 32;
pub const SHELL_WINDOW_ID_SHELF_CONTAINER: ShellWindowId = 33;
pub const SHELL_WINDOW_ID_SHELF_BUBBLE_CONTAINER: ShellWindowId = 34;
pub const SHELL_WINDOW_ID_SYSTEM_MODAL_CONTAINER: ShellWindowId = 35;
pub const SHELL_WINDOW_ID_LOCK_SCREEN_WALLPAPER_CONTAINER: ShellWindowId = 36;
pub const SHELL_WINDOW_ID_LOCK_SCREEN_CONTAINER: ShellWindowId = 37;
pub const SHELL_WINDOW_ID_LOCK_SYSTEM_MODAL_CONTAINER: ShellWindowId = 38;
pub const SHELL_WINDOW_ID_IME_WINDOW_PARENT_CONTAINER: ShellWindowId = 39;
pub const SHELL_WINDOW_ID_VIRTUAL_KEYBOARD_CONTAINER: ShellWindowId = 40;
pub const SHELL_WINDOW_ID_MENU_CONTAINER: ShellWindowId = 41;
pub const SHELL_WINDOW_ID_CAPTURE_MODE_SEARCH_RESULTS_PANEL: ShellWindowId = 42;
pub const SHELL_WINDOW_ID_DRAG_IMAGE_AND_TOOLTIP_CONTAINER: ShellWindowId = 43;
pub const SHELL_WINDOW_ID_POWER_MENU_CONTAINER: ShellWindowId = 44;
pub const SHELL_WINDOW_ID_SETTING_BUBBLE_CONTAINER: ShellWindowId = 45;
pub const SHELL_WINDOW_ID_LIVE_CAPTION_CONTAINER: ShellWindowId = 46;
pub const SHELL_WINDOW_ID_HELP_BUBBLE_CONTAINER: ShellWindowId = 47;
pub const SHELL_WINDOW_ID_ACCESSIBILITY_PANEL_CONTAINER: ShellWindowId = 48;
pub const SHELL_WINDOW_ID_ACCESSIBILITY_BUBBLE_CONTAINER: ShellWindowId = 49;
pub const SHELL_WINDOW_ID_OVERLAY_CONTAINER: ShellWindowId = 50;
pub const SHELL_WINDOW_ID_AMBIENT_MODE_CONTAINER: ShellWindowId = 51;
pub const SHELL_WINDOW_ID_MOUSE_CURSOR_CONTAINER: ShellWindowId = 52;
pub const SHELL_WINDOW_ID_ALWAYS_ON_TOP_WALLPAPER_CONTAINER: ShellWindowId = 53;
pub const SHELL_WINDOW_ID_POWER_BUTTON_ANIMATION_CONTAINER: ShellWindowId = 54;
pub const SHELL_WINDOW_ID_MIN_CONTAINER: ShellWindowId = 0;
pub const SHELL_WINDOW_ID_MAX_CONTAINER: ShellWindowId = 54;
pub const SHELL_WINDOW_ID_PHANTOM_WINDOW: ShellWindowId = 55;
pub const SHELL_WINDOW_ID_DISPLAY_IDENTIFICATION_HIGHLIGHT_WINDOW: ShellWindowId = 56;
pub const SHELL_WINDOW_ID_CAPTURE_MODE_FOLDER_SELECTION_DIALOG_OWNER: ShellWindowId = 57;
pub const SHELL_WINDOW_ID_ADMIN_WAS_PRESENT_NOTIFICATION_WINDOW: ShellWindowId = 58;

/// The containers of the shelf and the desks, in the order that
/// `get_activatable_shell_window_ids` lists them before the desk containers.
const PRE_DESKS_ACTIVATABLE_CONTAINERS_IDS: [ShellWindowId; 13] = [
    SHELL_WINDOW_ID_OVERLAY_CONTAINER,
    SHELL_WINDOW_ID_CAPTURE_MODE_SEARCH_RESULTS_PANEL,
    SHELL_WINDOW_ID_LOCK_SYSTEM_MODAL_CONTAINER,
    SHELL_WINDOW_ID_ACCESSIBILITY_BUBBLE_CONTAINER,
    SHELL_WINDOW_ID_ACCESSIBILITY_PANEL_CONTAINER,
    SHELL_WINDOW_ID_SETTING_BUBBLE_CONTAINER,
    SHELL_WINDOW_ID_LIVE_CAPTION_CONTAINER,
    SHELL_WINDOW_ID_POWER_MENU_CONTAINER,
    SHELL_WINDOW_ID_LOCK_SCREEN_CONTAINER,
    SHELL_WINDOW_ID_SYSTEM_MODAL_CONTAINER,
    SHELL_WINDOW_ID_ALWAYS_ON_TOP_CONTAINER,
    SHELL_WINDOW_ID_APP_LIST_CONTAINER,
    SHELL_WINDOW_ID_HELP_BUBBLE_CONTAINER,
];

/// The containers of the shelf and the floating windows, listed after the desk
/// containers.
const POST_DESKS_ACTIVATABLE_CONTAINERS_IDS: [ShellWindowId; 5] = [
    SHELL_WINDOW_ID_HOME_SCREEN_CONTAINER,
    // Launcher and status are intentionally checked after other containers
    // even though these layers are higher. The user expects their windows
    // to be focused before these elements.
    SHELL_WINDOW_ID_FLOAT_CONTAINER,
    SHELL_WINDOW_ID_PIP_CONTAINER,
    SHELL_WINDOW_ID_SHELF_CONTAINER,
    SHELL_WINDOW_ID_SHELF_BUBBLE_CONTAINER,
];

const DESK_CONTAINER_IDS: [ShellWindowId; 16] = [
    SHELL_WINDOW_ID_DESK_CONTAINER_A,
    SHELL_WINDOW_ID_DESK_CONTAINER_B,
    SHELL_WINDOW_ID_DESK_CONTAINER_C,
    SHELL_WINDOW_ID_DESK_CONTAINER_D,
    SHELL_WINDOW_ID_DESK_CONTAINER_E,
    SHELL_WINDOW_ID_DESK_CONTAINER_F,
    SHELL_WINDOW_ID_DESK_CONTAINER_G,
    SHELL_WINDOW_ID_DESK_CONTAINER_H,
    SHELL_WINDOW_ID_DESK_CONTAINER_I,
    SHELL_WINDOW_ID_DESK_CONTAINER_J,
    SHELL_WINDOW_ID_DESK_CONTAINER_K,
    SHELL_WINDOW_ID_DESK_CONTAINER_L,
    SHELL_WINDOW_ID_DESK_CONTAINER_M,
    SHELL_WINDOW_ID_DESK_CONTAINER_N,
    SHELL_WINDOW_ID_DESK_CONTAINER_O,
    SHELL_WINDOW_ID_DESK_CONTAINER_P,
];

/// The containers that hold the system modal windows.
pub const SYSTEM_MODAL_CONTAINER_IDS: [ShellWindowId; 3] = [
    SHELL_WINDOW_ID_LOCK_SYSTEM_MODAL_CONTAINER,
    SHELL_WINDOW_ID_HELP_BUBBLE_CONTAINER,
    SHELL_WINDOW_ID_SYSTEM_MODAL_CONTAINER,
];

/// Returns the ids of the containers that can be activated, in order.
pub fn get_activatable_shell_window_ids() -> Vec<ShellWindowId> {
    let mut ids: Vec<ShellWindowId> = PRE_DESKS_ACTIVATABLE_CONTAINERS_IDS.to_vec();
    ids.extend_from_slice(&DESK_CONTAINER_IDS);
    ids.extend_from_slice(&POST_DESKS_ACTIVATABLE_CONTAINERS_IDS);
    ids
}

/// Returns true if `id` is the id of a container that can be activated.
pub fn is_activatable_shell_window_id(id: i32) -> bool {
    get_activatable_shell_window_ids().contains(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_and_ranges() {
        assert_eq!(SHELL_WINDOW_ID_INVALID, -1);
        assert_eq!(
            SHELL_WINDOW_ID_MIN_CONTAINER,
            SHELL_WINDOW_ID_SCREEN_ANIMATION_CONTAINER
        );
        assert_eq!(
            SHELL_WINDOW_ID_MAX_CONTAINER,
            SHELL_WINDOW_ID_POWER_BUTTON_ANIMATION_CONTAINER
        );
        assert_eq!(
            SHELL_WINDOW_ID_PHANTOM_WINDOW,
            SHELL_WINDOW_ID_MAX_CONTAINER + 1
        );
        assert_eq!(
            SHELL_WINDOW_ID_ADMIN_WAS_PRESENT_NOTIFICATION_WINDOW,
            SHELL_WINDOW_ID_PHANTOM_WINDOW + 3
        );
        assert_eq!(
            SHELL_WINDOW_ID_DESK_CONTAINER_B,
            SHELL_WINDOW_ID_DESK_CONTAINER_A + 1
        );
    }

    #[test]
    fn activatable_ids_are_in_order() {
        let ids = get_activatable_shell_window_ids();
        assert_eq!(ids.len(), 13 + 16 + 5);
        assert_eq!(ids[0], SHELL_WINDOW_ID_OVERLAY_CONTAINER);
        assert_eq!(ids[13], SHELL_WINDOW_ID_DESK_CONTAINER_A);
        assert_eq!(ids[28], SHELL_WINDOW_ID_DESK_CONTAINER_P);
        assert_eq!(ids[29], SHELL_WINDOW_ID_HOME_SCREEN_CONTAINER);
        assert_eq!(ids[33], SHELL_WINDOW_ID_SHELF_BUBBLE_CONTAINER);
        assert!(is_activatable_shell_window_id(
            SHELL_WINDOW_ID_FLOAT_CONTAINER
        ));
        assert!(!is_activatable_shell_window_id(
            SHELL_WINDOW_ID_WALLPAPER_CONTAINER
        ));
    }
}
