// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Windows virtual-key codes (`VK_*`) of
//! `third_party/blink/renderer/platform/windows_keyboard_codes.h`.
//!
//! Generated from the `#define VK_...` lines of the header: each name keeps
//! its C++ name, and each value is the value written in the header. The C++
//! `#ifndef` guards are dropped, since no other definition of these names exists.

/// `VK_UNKNOWN` of the header.
pub const VK_UNKNOWN: i32 = 0;
/// `VK_BACK` of the header.
pub const VK_BACK: i32 = 0x08;
/// `VK_TAB` of the header.
pub const VK_TAB: i32 = 0x09;
/// `VK_CLEAR` of the header.
pub const VK_CLEAR: i32 = 0x0C;
/// `VK_RETURN` of the header.
pub const VK_RETURN: i32 = 0x0D;
/// `VK_SHIFT` of the header.
pub const VK_SHIFT: i32 = 0x10;
/// `VK_CONTROL` of the header.
pub const VK_CONTROL: i32 = 0x11;
/// `VK_MENU` of the header.
pub const VK_MENU: i32 = 0x12;
/// `VK_PAUSE` of the header.
pub const VK_PAUSE: i32 = 0x13;
/// `VK_CAPITAL` of the header.
pub const VK_CAPITAL: i32 = 0x14;
/// `VK_KANA` of the header.
pub const VK_KANA: i32 = 0x15;
/// `VK_HANGUL` of the header.
pub const VK_HANGUL: i32 = 0x15;
/// `VK_JUNJA` of the header.
pub const VK_JUNJA: i32 = 0x17;
/// `VK_FINAL` of the header.
pub const VK_FINAL: i32 = 0x18;
/// `VK_HANJA` of the header.
pub const VK_HANJA: i32 = 0x19;
/// `VK_KANJI` of the header.
pub const VK_KANJI: i32 = 0x19;
/// `VK_ESCAPE` of the header.
pub const VK_ESCAPE: i32 = 0x1B;
/// `VK_CONVERT` of the header.
pub const VK_CONVERT: i32 = 0x1C;
/// `VK_NONCONVERT` of the header.
pub const VK_NONCONVERT: i32 = 0x1D;
/// `VK_ACCEPT` of the header.
pub const VK_ACCEPT: i32 = 0x1E;
/// `VK_MODECHANGE` of the header.
pub const VK_MODECHANGE: i32 = 0x1F;
/// `VK_SPACE` of the header.
pub const VK_SPACE: i32 = 0x20;
/// `VK_PRIOR` of the header.
pub const VK_PRIOR: i32 = 0x21;
/// `VK_NEXT` of the header.
pub const VK_NEXT: i32 = 0x22;
/// `VK_END` of the header.
pub const VK_END: i32 = 0x23;
/// `VK_HOME` of the header.
pub const VK_HOME: i32 = 0x24;
/// `VK_LEFT` of the header.
pub const VK_LEFT: i32 = 0x25;
/// `VK_UP` of the header.
pub const VK_UP: i32 = 0x26;
/// `VK_RIGHT` of the header.
pub const VK_RIGHT: i32 = 0x27;
/// `VK_DOWN` of the header.
pub const VK_DOWN: i32 = 0x28;
/// `VK_SELECT` of the header.
pub const VK_SELECT: i32 = 0x29;
/// `VK_PRINT` of the header.
pub const VK_PRINT: i32 = 0x2A;
/// `VK_EXECUTE` of the header.
pub const VK_EXECUTE: i32 = 0x2B;
/// `VK_SNAPSHOT` of the header.
pub const VK_SNAPSHOT: i32 = 0x2C;
/// `VK_INSERT` of the header.
pub const VK_INSERT: i32 = 0x2D;
/// `VK_DELETE` of the header.
pub const VK_DELETE: i32 = 0x2E;
/// `VK_HELP` of the header.
pub const VK_HELP: i32 = 0x2F;
/// `VK_0` of the header.
pub const VK_0: i32 = 0x30;
/// `VK_1` of the header.
pub const VK_1: i32 = 0x31;
/// `VK_2` of the header.
pub const VK_2: i32 = 0x32;
/// `VK_3` of the header.
pub const VK_3: i32 = 0x33;
/// `VK_4` of the header.
pub const VK_4: i32 = 0x34;
/// `VK_5` of the header.
pub const VK_5: i32 = 0x35;
/// `VK_6` of the header.
pub const VK_6: i32 = 0x36;
/// `VK_7` of the header.
pub const VK_7: i32 = 0x37;
/// `VK_8` of the header.
pub const VK_8: i32 = 0x38;
/// `VK_9` of the header.
pub const VK_9: i32 = 0x39;
/// `VK_A` of the header.
pub const VK_A: i32 = 0x41;
/// `VK_B` of the header.
pub const VK_B: i32 = 0x42;
/// `VK_C` of the header.
pub const VK_C: i32 = 0x43;
/// `VK_D` of the header.
pub const VK_D: i32 = 0x44;
/// `VK_E` of the header.
pub const VK_E: i32 = 0x45;
/// `VK_F` of the header.
pub const VK_F: i32 = 0x46;
/// `VK_G` of the header.
pub const VK_G: i32 = 0x47;
/// `VK_H` of the header.
pub const VK_H: i32 = 0x48;
/// `VK_I` of the header.
pub const VK_I: i32 = 0x49;
/// `VK_J` of the header.
pub const VK_J: i32 = 0x4A;
/// `VK_K` of the header.
pub const VK_K: i32 = 0x4B;
/// `VK_L` of the header.
pub const VK_L: i32 = 0x4C;
/// `VK_M` of the header.
pub const VK_M: i32 = 0x4D;
/// `VK_N` of the header.
pub const VK_N: i32 = 0x4E;
/// `VK_O` of the header.
pub const VK_O: i32 = 0x4F;
/// `VK_P` of the header.
pub const VK_P: i32 = 0x50;
/// `VK_Q` of the header.
pub const VK_Q: i32 = 0x51;
/// `VK_R` of the header.
pub const VK_R: i32 = 0x52;
/// `VK_S` of the header.
pub const VK_S: i32 = 0x53;
/// `VK_T` of the header.
pub const VK_T: i32 = 0x54;
/// `VK_U` of the header.
pub const VK_U: i32 = 0x55;
/// `VK_V` of the header.
pub const VK_V: i32 = 0x56;
/// `VK_W` of the header.
pub const VK_W: i32 = 0x57;
/// `VK_X` of the header.
pub const VK_X: i32 = 0x58;
/// `VK_Y` of the header.
pub const VK_Y: i32 = 0x59;
/// `VK_Z` of the header.
pub const VK_Z: i32 = 0x5A;
/// `VK_LWIN` of the header.
pub const VK_LWIN: i32 = 0x5B;
/// `VK_RWIN` of the header.
pub const VK_RWIN: i32 = 0x5C;
/// `VK_APPS` of the header.
pub const VK_APPS: i32 = 0x5D;
/// `VK_SLEEP` of the header.
pub const VK_SLEEP: i32 = 0x5F;
/// `VK_NUMPAD0` of the header.
pub const VK_NUMPAD0: i32 = 0x60;
/// `VK_NUMPAD1` of the header.
pub const VK_NUMPAD1: i32 = 0x61;
/// `VK_NUMPAD2` of the header.
pub const VK_NUMPAD2: i32 = 0x62;
/// `VK_NUMPAD3` of the header.
pub const VK_NUMPAD3: i32 = 0x63;
/// `VK_NUMPAD4` of the header.
pub const VK_NUMPAD4: i32 = 0x64;
/// `VK_NUMPAD5` of the header.
pub const VK_NUMPAD5: i32 = 0x65;
/// `VK_NUMPAD6` of the header.
pub const VK_NUMPAD6: i32 = 0x66;
/// `VK_NUMPAD7` of the header.
pub const VK_NUMPAD7: i32 = 0x67;
/// `VK_NUMPAD8` of the header.
pub const VK_NUMPAD8: i32 = 0x68;
/// `VK_NUMPAD9` of the header.
pub const VK_NUMPAD9: i32 = 0x69;
/// `VK_MULTIPLY` of the header.
pub const VK_MULTIPLY: i32 = 0x6A;
/// `VK_ADD` of the header.
pub const VK_ADD: i32 = 0x6B;
/// `VK_SEPARATOR` of the header.
pub const VK_SEPARATOR: i32 = 0x6C;
/// `VK_SUBTRACT` of the header.
pub const VK_SUBTRACT: i32 = 0x6D;
/// `VK_DECIMAL` of the header.
pub const VK_DECIMAL: i32 = 0x6E;
/// `VK_DIVIDE` of the header.
pub const VK_DIVIDE: i32 = 0x6F;
/// `VK_F1` of the header.
pub const VK_F1: i32 = 0x70;
/// `VK_F2` of the header.
pub const VK_F2: i32 = 0x71;
/// `VK_F3` of the header.
pub const VK_F3: i32 = 0x72;
/// `VK_F4` of the header.
pub const VK_F4: i32 = 0x73;
/// `VK_F5` of the header.
pub const VK_F5: i32 = 0x74;
/// `VK_F6` of the header.
pub const VK_F6: i32 = 0x75;
/// `VK_F7` of the header.
pub const VK_F7: i32 = 0x76;
/// `VK_F8` of the header.
pub const VK_F8: i32 = 0x77;
/// `VK_F9` of the header.
pub const VK_F9: i32 = 0x78;
/// `VK_F10` of the header.
pub const VK_F10: i32 = 0x79;
/// `VK_F11` of the header.
pub const VK_F11: i32 = 0x7A;
/// `VK_F12` of the header.
pub const VK_F12: i32 = 0x7B;
/// `VK_F13` of the header.
pub const VK_F13: i32 = 0x7C;
/// `VK_F14` of the header.
pub const VK_F14: i32 = 0x7D;
/// `VK_F15` of the header.
pub const VK_F15: i32 = 0x7E;
/// `VK_F16` of the header.
pub const VK_F16: i32 = 0x7F;
/// `VK_F17` of the header.
pub const VK_F17: i32 = 0x80;
/// `VK_F18` of the header.
pub const VK_F18: i32 = 0x81;
/// `VK_F19` of the header.
pub const VK_F19: i32 = 0x82;
/// `VK_F20` of the header.
pub const VK_F20: i32 = 0x83;
/// `VK_F21` of the header.
pub const VK_F21: i32 = 0x84;
/// `VK_F22` of the header.
pub const VK_F22: i32 = 0x85;
/// `VK_F23` of the header.
pub const VK_F23: i32 = 0x86;
/// `VK_F24` of the header.
pub const VK_F24: i32 = 0x87;
/// `VK_NUMLOCK` of the header.
pub const VK_NUMLOCK: i32 = 0x90;
/// `VK_SCROLL` of the header.
pub const VK_SCROLL: i32 = 0x91;
/// `VK_LSHIFT` of the header.
pub const VK_LSHIFT: i32 = 0xA0;
/// `VK_RSHIFT` of the header.
pub const VK_RSHIFT: i32 = 0xA1;
/// `VK_LCONTROL` of the header.
pub const VK_LCONTROL: i32 = 0xA2;
/// `VK_RCONTROL` of the header.
pub const VK_RCONTROL: i32 = 0xA3;
/// `VK_LMENU` of the header.
pub const VK_LMENU: i32 = 0xA4;
/// `VK_RMENU` of the header.
pub const VK_RMENU: i32 = 0xA5;
/// `VK_BROWSER_BACK` of the header.
pub const VK_BROWSER_BACK: i32 = 0xA6;
/// `VK_BROWSER_FORWARD` of the header.
pub const VK_BROWSER_FORWARD: i32 = 0xA7;
/// `VK_BROWSER_REFRESH` of the header.
pub const VK_BROWSER_REFRESH: i32 = 0xA8;
/// `VK_BROWSER_STOP` of the header.
pub const VK_BROWSER_STOP: i32 = 0xA9;
/// `VK_BROWSER_SEARCH` of the header.
pub const VK_BROWSER_SEARCH: i32 = 0xAA;
/// `VK_BROWSER_FAVORITES` of the header.
pub const VK_BROWSER_FAVORITES: i32 = 0xAB;
/// `VK_BROWSER_HOME` of the header.
pub const VK_BROWSER_HOME: i32 = 0xAC;
/// `VK_VOLUME_MUTE` of the header.
pub const VK_VOLUME_MUTE: i32 = 0xAD;
/// `VK_VOLUME_DOWN` of the header.
pub const VK_VOLUME_DOWN: i32 = 0xAE;
/// `VK_VOLUME_UP` of the header.
pub const VK_VOLUME_UP: i32 = 0xAF;
/// `VK_MEDIA_NEXT_TRACK` of the header.
pub const VK_MEDIA_NEXT_TRACK: i32 = 0xB0;
/// `VK_MEDIA_PREV_TRACK` of the header.
pub const VK_MEDIA_PREV_TRACK: i32 = 0xB1;
/// `VK_MEDIA_STOP` of the header.
pub const VK_MEDIA_STOP: i32 = 0xB2;
/// `VK_MEDIA_PLAY_PAUSE` of the header.
pub const VK_MEDIA_PLAY_PAUSE: i32 = 0xB3;
/// `VK_MEDIA_LAUNCH_MAIL` of the header.
pub const VK_MEDIA_LAUNCH_MAIL: i32 = 0xB4;
/// `VK_MEDIA_LAUNCH_MEDIA_SELECT` of the header.
pub const VK_MEDIA_LAUNCH_MEDIA_SELECT: i32 = 0xB5;
/// `VK_MEDIA_LAUNCH_APP1` of the header.
pub const VK_MEDIA_LAUNCH_APP1: i32 = 0xB6;
/// `VK_MEDIA_LAUNCH_APP2` of the header.
pub const VK_MEDIA_LAUNCH_APP2: i32 = 0xB7;
/// `VK_OEM_1` of the header.
pub const VK_OEM_1: i32 = 0xBA;
/// `VK_OEM_PLUS` of the header.
pub const VK_OEM_PLUS: i32 = 0xBB;
/// `VK_OEM_COMMA` of the header.
pub const VK_OEM_COMMA: i32 = 0xBC;
/// `VK_OEM_MINUS` of the header.
pub const VK_OEM_MINUS: i32 = 0xBD;
/// `VK_OEM_PERIOD` of the header.
pub const VK_OEM_PERIOD: i32 = 0xBE;
/// `VK_OEM_2` of the header.
pub const VK_OEM_2: i32 = 0xBF;
/// `VK_OEM_3` of the header.
pub const VK_OEM_3: i32 = 0xC0;
/// `VK_OEM_4` of the header.
pub const VK_OEM_4: i32 = 0xDB;
/// `VK_OEM_5` of the header.
pub const VK_OEM_5: i32 = 0xDC;
/// `VK_OEM_6` of the header.
pub const VK_OEM_6: i32 = 0xDD;
/// `VK_OEM_7` of the header.
pub const VK_OEM_7: i32 = 0xDE;
/// `VK_OEM_8` of the header.
pub const VK_OEM_8: i32 = 0xDF;
/// `VK_OEM_102` of the header.
pub const VK_OEM_102: i32 = 0xE2;
/// `VK_PROCESSKEY` of the header.
pub const VK_PROCESSKEY: i32 = 0xE5;
/// `VK_PACKET` of the header.
pub const VK_PACKET: i32 = 0xE7;
/// `VK_ATTN` of the header.
pub const VK_ATTN: i32 = 0xF6;
/// `VK_CRSEL` of the header.
pub const VK_CRSEL: i32 = 0xF7;
/// `VK_EXSEL` of the header.
pub const VK_EXSEL: i32 = 0xF8;
/// `VK_EREOF` of the header.
pub const VK_EREOF: i32 = 0xF9;
/// `VK_PLAY` of the header.
pub const VK_PLAY: i32 = 0xFA;
/// `VK_ZOOM` of the header.
pub const VK_ZOOM: i32 = 0xFB;
/// `VK_NONAME` of the header.
pub const VK_NONAME: i32 = 0xFC;
/// `VK_PA1` of the header.
pub const VK_PA1: i32 = 0xFD;
/// `VK_OEM_CLEAR` of the header.
pub const VK_OEM_CLEAR: i32 = 0xFE;
