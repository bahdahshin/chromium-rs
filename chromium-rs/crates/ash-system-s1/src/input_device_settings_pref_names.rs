// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/input_device_settings/input_device_settings_pref_names.h`.
//! The `k` prefix of the C++ names is dropped, and the names are in upper case.

pub const KEYBOARD_OBSERVED_DEVICES_PREF: &str = "settings.keyboard.observed_devices";
pub const MOUSE_OBSERVED_DEVICES_PREF: &str = "settings.mouse.observed_devices";
pub const POINTING_STICK_OBSERVED_DEVICES_PREF: &str = "settings.pointing_stick.observed_devices";
pub const TOUCHPAD_OBSERVED_DEVICES_PREF: &str = "settings.touchpad.observed_devices";
pub const KEYBOARD_LOGIN_SCREEN_INTERNAL_SETTINGS_PREF: &str = "settings.keyboard.internal";
pub const MOUSE_LOGIN_SCREEN_INTERNAL_SETTINGS_PREF: &str = "settings.mouse.internal";
pub const POINTING_STICK_LOGIN_SCREEN_INTERNAL_SETTINGS_PREF: &str =
    "settings.pointing_stick.internal";
pub const TOUCHPAD_LOGIN_SCREEN_INTERNAL_SETTINGS_PREF: &str = "settings.touchpad.internal";
pub const PERIPHERAL_NOTIFICATION_MICE_SEEN: &str = "settings.mouse.peripheral_notification_seen";
pub const PERIPHERAL_NOTIFICATION_GRAPHICS_TABLETS_SEEN: &str =
    "settings.graphics_tablet.peripheral_notification_seen";
pub const WELCOME_EXPERIENCE_NOTIFICATION_SEEN: &str =
    "settings.device.welcome_experience_notification_seen";
pub const KEYBOARD_LOGIN_SCREEN_EXTERNAL_SETTINGS_PREF: &str = "settings.keyboard.external";
pub const MOUSE_LOGIN_SCREEN_EXTERNAL_SETTINGS_PREF: &str = "settings.mouse.external";
pub const POINTING_STICK_LOGIN_SCREEN_EXTERNAL_SETTINGS_PREF: &str =
    "settings.pointing_stick.external";
pub const TOUCHPAD_LOGIN_SCREEN_EXTERNAL_SETTINGS_PREF: &str = "settings.touchpad.external";
pub const GRAPHICS_TABLET_LOGIN_SCREEN_TABLET_BUTTON_REMAPPING_LIST_PREF: &str =
    "settings.graphics_tablet.tablet_button_remappings";
pub const GRAPHICS_TABLET_LOGIN_SCREEN_PEN_BUTTON_REMAPPING_LIST_PREF: &str =
    "settings.graphics_tablet.pen_button_remappings";
pub const MOUSE_LOGIN_SCREEN_BUTTON_REMAPPING_LIST_PREF: &str =
    "settings.mouse.external.button_remappings";
pub const KEYBOARD_DEVICE_SETTINGS_DICT_PREF: &str = "settings.keyboard.devices";
pub const MOUSE_DEVICE_SETTINGS_DICT_PREF: &str = "settings.mouse.devices";
pub const POINTING_STICK_DEVICE_SETTINGS_DICT_PREF: &str = "settings.pointing_stick.devices";
pub const TOUCHPAD_DEVICE_SETTINGS_DICT_PREF: &str = "settings.touchpad.devices";
pub const KEYBOARD_INTERNAL_SETTINGS: &str = "settings.keyboard.internal";
pub const KEYBOARD_DEVICE_IMPOSTERS_LIST_PREF: &str = "settings.keyboard.imposter_false_positives";
pub const MOUSE_DEVICE_IMPOSTERS_LIST_PREF: &str = "settings.mouse.imposter_false_positives";
pub const GRAPHICS_TABLET_TABLET_BUTTON_REMAPPINGS_DICT_PREF: &str =
    "settings.graphics_tablet.tablet_button_remappings";
pub const GRAPHICS_TABLET_PEN_BUTTON_REMAPPINGS_DICT_PREF: &str =
    "settings.graphics_tablet.pen_button_remappings";
pub const MOUSE_BUTTON_REMAPPINGS_DICT_PREF: &str = "settings.mouse.button_remappings";
pub const KEYBOARD_SETTING_AUTO_REPEAT_DELAY: &str = "auto_repeat_delay";
pub const KEYBOARD_SETTING_AUTO_REPEAT_ENABLED: &str = "auto_repeat_enabled";
pub const KEYBOARD_SETTING_AUTO_REPEAT_INTERVAL: &str = "auto_repeat_interval";
pub const KEYBOARD_SETTING_MODIFIER_REMAPPINGS: &str = "modifier_remappings";
pub const KEYBOARD_SETTING_SUPPRESS_META_FKEY_REWRITES: &str = "suppress_meta_fkey_rewrites";
pub const KEYBOARD_SETTING_TOP_ROW_ARE_FKEYS: &str = "top_row_are_fkeys";
pub const KEYBOARD_SETTING_SIX_PACK_KEY_REMAPPINGS: &str = "six_pack_key_remappings";
pub const SIX_PACK_KEY_PAGE_UP: &str = "page_up";
pub const SIX_PACK_KEY_PAGE_DOWN: &str = "page_down";
pub const SIX_PACK_KEY_HOME: &str = "home";
pub const SIX_PACK_KEY_END: &str = "end";
pub const SIX_PACK_KEY_DELETE: &str = "delete";
pub const SIX_PACK_KEY_INSERT: &str = "insert";
pub const KEYBOARD_SETTING_F11: &str = "f11";
pub const KEYBOARD_SETTING_F12: &str = "f12";
pub const KEYBOARD_UPDATE_SETTINGS_METRIC_INFO: &str = "settings.keyboard.update_settings_info";
pub const MOUSE_UPDATE_SETTINGS_METRIC_INFO: &str = "settings.mouse.update_settings_info";
pub const TOUCHPAD_UPDATE_SETTINGS_METRIC_INFO: &str = "settings.touchpad.update_settings_info";
pub const POINTING_STICK_UPDATE_SETTINGS_METRIC_INFO: &str =
    "settings.pointing_stick.update_settings_info";
pub const TOP_ROW_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.top_row_key_remapping_nudge_shown_count";
pub const PAGE_UP_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.page_up_key_remapping_nudge_shown_count";
pub const PAGE_DOWN_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.page_down_key_remapping_nudge_shown_count";
pub const HOME_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.home_key_remapping_nudge_shown_count";
pub const END_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.end_key_remapping_nudge_shown_count";
pub const DELETE_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.delete_key_remapping_nudge_shown_count";
pub const INSERT_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.insert_key_remapping_nudge_shown_count";
pub const CAPS_LOCK_REMAPPING_NUDGE_SHOWN_COUNT: &str =
    "settings.keyboard.caps_lock_remapping_nudge_shown_count";
pub const TOP_ROW_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.top_row_key_remapping_nudge_last_shown";
pub const PAGE_UP_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.page_up_key_remapping_nudge_last_shown";
pub const PAGE_DOWN_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.page_down_key_remapping_nudge_last_shown";
pub const HOME_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.home_key_remapping_nudge_last_shown";
pub const END_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.end_key_remapping_nudge_last_shown";
pub const DELETE_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.delete_key_remapping_nudge_last_shown";
pub const INSERT_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.insert_key_remapping_nudge_last_shown";
pub const CAPS_LOCK_REMAPPING_NUDGE_LAST_SHOWN: &str =
    "settings.keyboard.caps_lock_remapping_nudge_last_shown";
pub const MOUSE_SETTING_SWAP_RIGHT: &str = "swap_right";
pub const MOUSE_SETTING_SENSITIVITY: &str = "sensitivity";
pub const MOUSE_SETTING_REVERSE_SCROLLING: &str = "reverse_scrolling";
pub const MOUSE_SETTING_ACCELERATION_ENABLED: &str = "acceleration_enabled";
pub const MOUSE_SETTING_SCROLL_SENSITIVITY: &str = "scroll_sensitivity";
pub const MOUSE_SETTING_SCROLL_ACCELERATION: &str = "scroll_acceleration";
pub const TOUCHPAD_SETTING_SENSITIVITY: &str = "sensitivity";
pub const TOUCHPAD_SETTING_REVERSE_SCROLLING: &str = "reverse_scrolling";
pub const TOUCHPAD_SETTING_ACCELERATION_ENABLED: &str = "acceleration_enabled";
pub const TOUCHPAD_SETTING_SCROLL_SENSITIVITY: &str = "scroll_sensitivity";
pub const TOUCHPAD_SETTING_SCROLL_ACCELERATION: &str = "scroll_acceleration";
pub const TOUCHPAD_SETTING_TAP_TO_CLICK_ENABLED: &str = "tap_to_click_enabled";
pub const TOUCHPAD_SETTING_THREE_FINGER_CLICK_ENABLED: &str = "three_finger_click_enabled";
pub const TOUCHPAD_SETTING_TAP_DRAGGING_ENABLED: &str = "tap_dragging_enabled";
pub const TOUCHPAD_SETTING_HAPTIC_SENSITIVITY: &str = "haptic_sensitivity";
pub const TOUCHPAD_SETTING_HAPTIC_ENABLED: &str = "haptic_enabled";
pub const TOUCHPAD_SETTING_SIMULATE_RIGHT_CLICK: &str = "simulate_right_click";
pub const POINTING_STICK_SETTING_SENSITIVITY: &str = "sensitivity";
pub const POINTING_STICK_SETTING_SWAP_RIGHT: &str = "swap_right";
pub const POINTING_STICK_SETTING_ACCELERATION: &str = "acceleration";
pub const BUTTON_REMAPPINGS: &str = "button_remappings";
pub const BUTTON_REMAPPING_NAME: &str = "name";
pub const BUTTON_REMAPPING_CUSTOMIZABLE_BUTTON: &str = "customizable_button";
pub const BUTTON_REMAPPING_KEYBOARD_CODE: &str = "vkey";
pub const BUTTON_REMAPPING_ACCELERATOR_ACTION: &str = "accelerator_action";
pub const BUTTON_REMAPPING_KEY_EVENT: &str = "key_event";
pub const BUTTON_REMAPPING_DOM_CODE: &str = "dom_code";
pub const BUTTON_REMAPPING_DOM_KEY: &str = "dom_key";
pub const BUTTON_REMAPPING_MODIFIERS: &str = "modifiers";
pub const BUTTON_REMAPPING_STATIC_SHORTCUT_ACTION: &str = "static_shortcut_action";
pub const LAST_UPDATED_KEY: &str = "last_updated";
pub const DEVICE_IMAGES_DICT_PREF: &str = "settings.devices.images";
