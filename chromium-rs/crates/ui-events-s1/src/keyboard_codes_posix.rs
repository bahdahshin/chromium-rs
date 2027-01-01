// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/keycodes/keyboard_codes_posix.h`.
//!
//! `ui::KeyboardCode` is an unscoped `uint16_t` enum whose entries can share
//! a value (VKEY_KANA and VKEY_HANGUL), so it is a type alias with one constant
//! per entry, all with the C++ names. Entries under `BUILDFLAG(IS_CHROMEOS)`
//! are defined here too, so that the ChromeOS side is present; this port does
//! not check which side the build is for.

/// `ui::KeyboardCode`.
pub type KeyboardCode = u16;

pub const VKEY_CANCEL: KeyboardCode = 0x03;
pub const VKEY_BACK: KeyboardCode = 0x08;
pub const VKEY_TAB: KeyboardCode = 0x09;
pub const VKEY_BACKTAB: KeyboardCode = 0x0A;
pub const VKEY_CLEAR: KeyboardCode = 0x0C;
pub const VKEY_RETURN: KeyboardCode = 0x0D;
pub const VKEY_SHIFT: KeyboardCode = 0x10;
pub const VKEY_CONTROL: KeyboardCode = 0x11;
pub const VKEY_MENU: KeyboardCode = 0x12;
pub const VKEY_PAUSE: KeyboardCode = 0x13;
pub const VKEY_CAPITAL: KeyboardCode = 0x14;
pub const VKEY_KANA: KeyboardCode = 0x15;
pub const VKEY_HANGUL: KeyboardCode = 0x15;
pub const VKEY_PASTE: KeyboardCode = 0x16;
pub const VKEY_JUNJA: KeyboardCode = 0x17;
pub const VKEY_FINAL: KeyboardCode = 0x18;
pub const VKEY_HANJA: KeyboardCode = 0x19;
pub const VKEY_KANJI: KeyboardCode = 0x19;
pub const VKEY_ESCAPE: KeyboardCode = 0x1B;
pub const VKEY_CONVERT: KeyboardCode = 0x1C;
pub const VKEY_NONCONVERT: KeyboardCode = 0x1D;
pub const VKEY_ACCEPT: KeyboardCode = 0x1E;
pub const VKEY_MODECHANGE: KeyboardCode = 0x1F;
pub const VKEY_SPACE: KeyboardCode = 0x20;
pub const VKEY_PRIOR: KeyboardCode = 0x21;
pub const VKEY_NEXT: KeyboardCode = 0x22;
pub const VKEY_END: KeyboardCode = 0x23;
pub const VKEY_HOME: KeyboardCode = 0x24;
pub const VKEY_LEFT: KeyboardCode = 0x25;
pub const VKEY_UP: KeyboardCode = 0x26;
pub const VKEY_RIGHT: KeyboardCode = 0x27;
pub const VKEY_DOWN: KeyboardCode = 0x28;
pub const VKEY_SELECT: KeyboardCode = 0x29;
pub const VKEY_PRINT: KeyboardCode = 0x2A;
pub const VKEY_EXECUTE: KeyboardCode = 0x2B;
pub const VKEY_SNAPSHOT: KeyboardCode = 0x2C; // Print Screen / SysRq
pub const VKEY_INSERT: KeyboardCode = 0x2D;
pub const VKEY_DELETE: KeyboardCode = 0x2E;
pub const VKEY_HELP: KeyboardCode = 0x2F;
pub const VKEY_0: KeyboardCode = 0x30;
pub const VKEY_1: KeyboardCode = 0x31;
pub const VKEY_2: KeyboardCode = 0x32;
pub const VKEY_3: KeyboardCode = 0x33;
pub const VKEY_4: KeyboardCode = 0x34;
pub const VKEY_5: KeyboardCode = 0x35;
pub const VKEY_6: KeyboardCode = 0x36;
pub const VKEY_7: KeyboardCode = 0x37;
pub const VKEY_8: KeyboardCode = 0x38;
pub const VKEY_9: KeyboardCode = 0x39;
pub const VKEY_A: KeyboardCode = 0x41;
pub const VKEY_B: KeyboardCode = 0x42;
pub const VKEY_C: KeyboardCode = 0x43;
pub const VKEY_D: KeyboardCode = 0x44;
pub const VKEY_E: KeyboardCode = 0x45;
pub const VKEY_F: KeyboardCode = 0x46;
pub const VKEY_G: KeyboardCode = 0x47;
pub const VKEY_H: KeyboardCode = 0x48;
pub const VKEY_I: KeyboardCode = 0x49;
pub const VKEY_J: KeyboardCode = 0x4A;
pub const VKEY_K: KeyboardCode = 0x4B;
pub const VKEY_L: KeyboardCode = 0x4C;
pub const VKEY_M: KeyboardCode = 0x4D;
pub const VKEY_N: KeyboardCode = 0x4E;
pub const VKEY_O: KeyboardCode = 0x4F;
pub const VKEY_P: KeyboardCode = 0x50;
pub const VKEY_Q: KeyboardCode = 0x51;
pub const VKEY_R: KeyboardCode = 0x52;
pub const VKEY_S: KeyboardCode = 0x53;
pub const VKEY_T: KeyboardCode = 0x54;
pub const VKEY_U: KeyboardCode = 0x55;
pub const VKEY_V: KeyboardCode = 0x56;
pub const VKEY_W: KeyboardCode = 0x57;
pub const VKEY_X: KeyboardCode = 0x58;
pub const VKEY_Y: KeyboardCode = 0x59;
pub const VKEY_Z: KeyboardCode = 0x5A;
pub const VKEY_LWIN: KeyboardCode = 0x5B;
pub const VKEY_COMMAND: KeyboardCode = VKEY_LWIN; // Provide the Mac name for convenience.
pub const VKEY_RWIN: KeyboardCode = 0x5C;
pub const VKEY_APPS: KeyboardCode = 0x5D;
pub const VKEY_RIGHT_COMMAND: KeyboardCode = VKEY_APPS;
pub const VKEY_SLEEP: KeyboardCode = 0x5F;
pub const VKEY_NUMPAD0: KeyboardCode = 0x60;
pub const VKEY_NUMPAD1: KeyboardCode = 0x61;
pub const VKEY_NUMPAD2: KeyboardCode = 0x62;
pub const VKEY_NUMPAD3: KeyboardCode = 0x63;
pub const VKEY_NUMPAD4: KeyboardCode = 0x64;
pub const VKEY_NUMPAD5: KeyboardCode = 0x65;
pub const VKEY_NUMPAD6: KeyboardCode = 0x66;
pub const VKEY_NUMPAD7: KeyboardCode = 0x67;
pub const VKEY_NUMPAD8: KeyboardCode = 0x68;
pub const VKEY_NUMPAD9: KeyboardCode = 0x69;
pub const VKEY_MULTIPLY: KeyboardCode = 0x6A;
pub const VKEY_ADD: KeyboardCode = 0x6B;
pub const VKEY_SEPARATOR: KeyboardCode = 0x6C;
pub const VKEY_SUBTRACT: KeyboardCode = 0x6D;
pub const VKEY_DECIMAL: KeyboardCode = 0x6E;
pub const VKEY_DIVIDE: KeyboardCode = 0x6F;
pub const VKEY_F1: KeyboardCode = 0x70;
pub const VKEY_F2: KeyboardCode = 0x71;
pub const VKEY_F3: KeyboardCode = 0x72;
pub const VKEY_F4: KeyboardCode = 0x73;
pub const VKEY_F5: KeyboardCode = 0x74;
pub const VKEY_F6: KeyboardCode = 0x75;
pub const VKEY_F7: KeyboardCode = 0x76;
pub const VKEY_F8: KeyboardCode = 0x77;
pub const VKEY_F9: KeyboardCode = 0x78;
pub const VKEY_F10: KeyboardCode = 0x79;
pub const VKEY_F11: KeyboardCode = 0x7A;
pub const VKEY_F12: KeyboardCode = 0x7B;
pub const VKEY_F13: KeyboardCode = 0x7C;
pub const VKEY_F14: KeyboardCode = 0x7D;
pub const VKEY_F15: KeyboardCode = 0x7E;
pub const VKEY_F16: KeyboardCode = 0x7F;
pub const VKEY_F17: KeyboardCode = 0x80;
pub const VKEY_F18: KeyboardCode = 0x81;
pub const VKEY_F19: KeyboardCode = 0x82;
pub const VKEY_F20: KeyboardCode = 0x83;
pub const VKEY_F21: KeyboardCode = 0x84;
pub const VKEY_F22: KeyboardCode = 0x85;
pub const VKEY_F23: KeyboardCode = 0x86;
pub const VKEY_F24: KeyboardCode = 0x87;
pub const VKEY_NUMLOCK: KeyboardCode = 0x90;
pub const VKEY_SCROLL: KeyboardCode = 0x91;
pub const VKEY_LSHIFT: KeyboardCode = 0xA0;
pub const VKEY_RSHIFT: KeyboardCode = 0xA1;
pub const VKEY_LCONTROL: KeyboardCode = 0xA2;
pub const VKEY_RCONTROL: KeyboardCode = 0xA3;
pub const VKEY_LMENU: KeyboardCode = 0xA4;
pub const VKEY_RMENU: KeyboardCode = 0xA5;
pub const VKEY_BROWSER_BACK: KeyboardCode = 0xA6;
pub const VKEY_BROWSER_FORWARD: KeyboardCode = 0xA7;
pub const VKEY_BROWSER_REFRESH: KeyboardCode = 0xA8;
pub const VKEY_BROWSER_STOP: KeyboardCode = 0xA9;
pub const VKEY_BROWSER_SEARCH: KeyboardCode = 0xAA;
pub const VKEY_BROWSER_FAVORITES: KeyboardCode = 0xAB;
pub const VKEY_BROWSER_HOME: KeyboardCode = 0xAC;
pub const VKEY_VOLUME_MUTE: KeyboardCode = 0xAD;
pub const VKEY_VOLUME_DOWN: KeyboardCode = 0xAE;
pub const VKEY_VOLUME_UP: KeyboardCode = 0xAF;
pub const VKEY_MEDIA_NEXT_TRACK: KeyboardCode = 0xB0;
pub const VKEY_MEDIA_PREV_TRACK: KeyboardCode = 0xB1;
pub const VKEY_MEDIA_STOP: KeyboardCode = 0xB2;
pub const VKEY_MEDIA_PLAY_PAUSE: KeyboardCode = 0xB3;
pub const VKEY_MEDIA_LAUNCH_MAIL: KeyboardCode = 0xB4;
pub const VKEY_MEDIA_LAUNCH_MEDIA_SELECT: KeyboardCode = 0xB5;
pub const VKEY_MEDIA_LAUNCH_APP1: KeyboardCode = 0xB6;
pub const VKEY_MEDIA_LAUNCH_APP2: KeyboardCode = 0xB7;
pub const VKEY_OEM_1: KeyboardCode = 0xBA;
pub const VKEY_OEM_PLUS: KeyboardCode = 0xBB;
pub const VKEY_OEM_COMMA: KeyboardCode = 0xBC;
pub const VKEY_OEM_MINUS: KeyboardCode = 0xBD;
pub const VKEY_OEM_PERIOD: KeyboardCode = 0xBE;
pub const VKEY_OEM_2: KeyboardCode = 0xBF;
pub const VKEY_OEM_3: KeyboardCode = 0xC0;
pub const VKEY_OEM_4: KeyboardCode = 0xDB;
pub const VKEY_OEM_5: KeyboardCode = 0xDC;
pub const VKEY_OEM_6: KeyboardCode = 0xDD;
pub const VKEY_OEM_7: KeyboardCode = 0xDE;
pub const VKEY_OEM_8: KeyboardCode = 0xDF;
pub const VKEY_OEM_102: KeyboardCode = 0xE2;
pub const VKEY_OEM_103: KeyboardCode = 0xE3; // GTV KEYCODE_MEDIA_REWIND
pub const VKEY_OEM_104: KeyboardCode = 0xE4; // GTV KEYCODE_MEDIA_FAST_FORWARD
pub const VKEY_PROCESSKEY: KeyboardCode = 0xE5;
pub const VKEY_PACKET: KeyboardCode = 0xE7;
pub const VKEY_OEM_ATTN: KeyboardCode = 0xF0; // JIS DomKey::ALPHANUMERIC
pub const VKEY_OEM_FINISH: KeyboardCode = 0xF1; // JIS DomKey::KATAKANA
pub const VKEY_OEM_COPY: KeyboardCode = 0xF2; // JIS DomKey::HIRAGANA
pub const VKEY_DBE_SBCSCHAR: KeyboardCode = 0xF3; // JIS DomKey::HANKAKU
pub const VKEY_DBE_DBCSCHAR: KeyboardCode = 0xF4; // JIS DomKey::ZENKAKU
pub const VKEY_OEM_BACKTAB: KeyboardCode = 0xF5; // JIS DomKey::ROMAJI
pub const VKEY_ATTN: KeyboardCode = 0xF6; // DomKey::ATTN or JIS DomKey::KANA_MODE
pub const VKEY_CRSEL: KeyboardCode = 0xF7;
pub const VKEY_EXSEL: KeyboardCode = 0xF8;
pub const VKEY_EREOF: KeyboardCode = 0xF9;
pub const VKEY_PLAY: KeyboardCode = 0xFA;
pub const VKEY_ZOOM: KeyboardCode = 0xFB;
pub const VKEY_NONAME: KeyboardCode = 0xFC;
pub const VKEY_PA1: KeyboardCode = 0xFD;
pub const VKEY_OEM_CLEAR: KeyboardCode = 0xFE;
pub const VKEY_UNKNOWN: KeyboardCode = 0;

/// POSIX specific VKEYs. Note that as of Windows SDK 7.1, 0x97-9F, 0xD8-DA,
/// and 0xE8 are unassigned.
pub const VKEY_WLAN: KeyboardCode = 0x97;
pub const VKEY_POWER: KeyboardCode = 0x98;
pub const VKEY_ASSISTANT: KeyboardCode = 0x99;
pub const VKEY_SETTINGS: KeyboardCode = 0x9A;
pub const VKEY_PRIVACY_SCREEN_TOGGLE: KeyboardCode = 0x9B;
pub const VKEY_MICROPHONE_MUTE_TOGGLE: KeyboardCode = 0x9F;
pub const VKEY_BRIGHTNESS_DOWN: KeyboardCode = 0xD8;
pub const VKEY_BRIGHTNESS_UP: KeyboardCode = 0xD9;
pub const VKEY_KBD_BACKLIGHT_TOGGLE: KeyboardCode = 0xB8;
pub const VKEY_KBD_BRIGHTNESS_DOWN: KeyboardCode = 0xDA;
pub const VKEY_KBD_BRIGHTNESS_UP: KeyboardCode = 0xE8;

/// Windows does not have a specific key code for AltGr. We use the unused 0xE1
/// (VK_OEM_AX) code to represent AltGr, matching the behaviour of Firefox on
/// Linux.
pub const VKEY_ALTGR: KeyboardCode = 0xE1;
/// Windows does not have a specific key code for Compose. We use the unused
/// 0xE6 (VK_ICO_CLEAR) code to represent Compose.
pub const VKEY_COMPOSE: KeyboardCode = 0xE6;
/// Windows does not have specific key codes for Media Play and Media Pause. We
/// use the unused 0xE9 (VK_OEM_RESET) and 0xEA (VK_OEM_JUMP) codes to
/// represent them.
pub const VKEY_MEDIA_PLAY: KeyboardCode = 0xE9;
pub const VKEY_MEDIA_PAUSE: KeyboardCode = 0xEA;

/// Application keys.
pub const VKEY_NEW: KeyboardCode = 0xEB;
pub const VKEY_CLOSE: KeyboardCode = 0xEC;

/// Emoji Picker.
pub const VKEY_EMOJI_PICKER: KeyboardCode = 0xED;
/// Start dictation.
pub const VKEY_DICTATE: KeyboardCode = 0xEE;
/// All applications - this also triggers the launcher in Chrome OS.
pub const VKEY_ALL_APPLICATIONS: KeyboardCode = 0xEF;

// ChromeOS only in C++ (BUILDFLAG(IS_CHROMEOS)).
pub const VKEY_FUNCTION: KeyboardCode = 0xFF;
pub const VKEY_QUICK_INSERT: KeyboardCode = 0x100;

/// System Accessibility Binding.
pub const VKEY_ACCESSIBILITY: KeyboardCode = 0x101;

/// System Do Not Disturb Toggle.
pub const VKEY_DO_NOT_DISTURB: KeyboardCode = 0x102;

/// System Camera Access Toggle.
pub const VKEY_CAMERA_ACCESS_TOGGLE: KeyboardCode = 0x103;

/// The following values are used to be able to recognize button events within
/// ChromeOS. They have no functionality by default.
pub const VKEY_BUTTON_0: KeyboardCode = 0xFF00;
pub const VKEY_BUTTON_1: KeyboardCode = 0xFF01;
pub const VKEY_BUTTON_2: KeyboardCode = 0xFF02;
pub const VKEY_BUTTON_3: KeyboardCode = 0xFF03;
pub const VKEY_BUTTON_4: KeyboardCode = 0xFF04;
pub const VKEY_BUTTON_5: KeyboardCode = 0xFF05;
pub const VKEY_BUTTON_6: KeyboardCode = 0xFF06;
pub const VKEY_BUTTON_7: KeyboardCode = 0xFF07;
pub const VKEY_BUTTON_8: KeyboardCode = 0xFF08;
pub const VKEY_BUTTON_9: KeyboardCode = 0xFF09;
pub const VKEY_BUTTON_A: KeyboardCode = 0xFF0A;
pub const VKEY_BUTTON_B: KeyboardCode = 0xFF0B;
pub const VKEY_BUTTON_C: KeyboardCode = 0xFF0C;
pub const VKEY_BUTTON_X: KeyboardCode = 0xFF0D;
pub const VKEY_BUTTON_Y: KeyboardCode = 0xFF0E;
pub const VKEY_BUTTON_Z: KeyboardCode = 0xFF0F;
