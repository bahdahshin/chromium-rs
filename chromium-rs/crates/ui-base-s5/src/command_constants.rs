// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/base/accelerators/command_constants.h`: names of keys and platforms in
//! keyboard shortcut definitions.

pub const KEYBINDING_PLATFORM_CHROME_OS: &str = "chromeos";
pub const KEYBINDING_PLATFORM_DEFAULT: &str = "default";
pub const KEYBINDING_PLATFORM_LINUX: &str = "linux";
pub const KEYBINDING_PLATFORM_MAC: &str = "mac";
pub const KEYBINDING_PLATFORM_WIN: &str = "windows";
pub const KEY_ALT: &str = "Alt";
pub const KEY_COMMA: &str = "Comma";
pub const KEY_COMMAND: &str = "Command";
pub const KEY_CTRL: &str = "Ctrl";
pub const KEY_DEL: &str = "Delete";
pub const KEY_DOWN: &str = "Down";
pub const KEY_END: &str = "End";
pub const KEY_HOME: &str = "Home";
pub const KEY_INS: &str = "Insert";
pub const KEY_LEFT: &str = "Left";
pub const KEY_MAC_CTRL: &str = "MacCtrl";
pub const KEY_OPTION: &str = "Option";
pub const KEY_MEDIA_NEXT_TRACK: &str = "MediaNextTrack";
pub const KEY_MEDIA_PLAY_PAUSE: &str = "MediaPlayPause";
pub const KEY_MEDIA_PREV_TRACK: &str = "MediaPrevTrack";
pub const KEY_MEDIA_STOP: &str = "MediaStop";
pub const KEY_PG_DWN: &str = "PageDown";
pub const KEY_PG_UP: &str = "PageUp";
pub const KEY_PERIOD: &str = "Period";
pub const KEY_RIGHT: &str = "Right";
pub const KEY_SEARCH: &str = "Search";
pub const KEY_SEPARATOR: &str = "+";
pub const KEY_SHIFT: &str = "Shift";
pub const KEY_SPACE: &str = "Space";
pub const KEY_TAB: &str = "Tab";
pub const KEY_UP: &str = "Up";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_cpp() {
        assert_eq!(KEYBINDING_PLATFORM_WIN, "windows");
        assert_eq!(KEY_SEPARATOR, "+");
        assert_eq!(KEY_PG_DWN, "PageDown");
        assert_eq!(KEY_UP, "Up");
    }
}
