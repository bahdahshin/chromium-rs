// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/keyboard_codes.h`.
//!
//! The `VKEY_` values are the Windows virtual-key codes. The C++ takes them from
//! `windows_keyboard_codes.h`, where each `VK_` name is a `#define` with a number.
//! Those numbers were copied from that header, and a test checks some of them. The
//! `VKEY_` names that are plain character codes (`VKEY_0` to `VKEY_Z`) take the
//! ASCII values of the character.

/// Virtual-key codes, as `i32`, the type of the C++ unnamed enum.
pub const VKEY_BACK: i32 = 0x08;
pub const VKEY_TAB: i32 = 0x09;
pub const VKEY_CLEAR: i32 = 0x0c;
pub const VKEY_RETURN: i32 = 0x0d;
pub const VKEY_SHIFT: i32 = 0x10;
pub const VKEY_CONTROL: i32 = 0x11;
pub const VKEY_MENU: i32 = 0x12;
pub const VKEY_PAUSE: i32 = 0x13;
pub const VKEY_CAPITAL: i32 = 0x14;
pub const VKEY_KANA: i32 = 0x15;
pub const VKEY_HANGUL: i32 = 0x15;
pub const VKEY_JUNJA: i32 = 0x17;
pub const VKEY_FINAL: i32 = 0x18;
pub const VKEY_HANJA: i32 = 0x19;
pub const VKEY_KANJI: i32 = 0x19;
pub const VKEY_ESCAPE: i32 = 0x1b;
pub const VKEY_CONVERT: i32 = 0x1c;
pub const VKEY_NONCONVERT: i32 = 0x1d;
pub const VKEY_ACCEPT: i32 = 0x1e;
pub const VKEY_MODECHANGE: i32 = 0x1f;
pub const VKEY_SPACE: i32 = 0x20;
pub const VKEY_PRIOR: i32 = 0x21;
pub const VKEY_NEXT: i32 = 0x22;
pub const VKEY_END: i32 = 0x23;
pub const VKEY_HOME: i32 = 0x24;
pub const VKEY_LEFT: i32 = 0x25;
pub const VKEY_UP: i32 = 0x26;
pub const VKEY_RIGHT: i32 = 0x27;
pub const VKEY_DOWN: i32 = 0x28;
pub const VKEY_SELECT: i32 = 0x29;
pub const VKEY_PRINT: i32 = 0x2a;
pub const VKEY_EXECUTE: i32 = 0x2b;
pub const VKEY_SNAPSHOT: i32 = 0x2c;
pub const VKEY_INSERT: i32 = 0x2d;
pub const VKEY_DELETE: i32 = 0x2e;
pub const VKEY_HELP: i32 = 0x2f;
pub const VKEY_0: i32 = 0x30;
pub const VKEY_1: i32 = 0x31;
pub const VKEY_2: i32 = 0x32;
pub const VKEY_3: i32 = 0x33;
pub const VKEY_4: i32 = 0x34;
pub const VKEY_5: i32 = 0x35;
pub const VKEY_6: i32 = 0x36;
pub const VKEY_7: i32 = 0x37;
pub const VKEY_8: i32 = 0x38;
pub const VKEY_9: i32 = 0x39;
pub const VKEY_A: i32 = 0x41;
pub const VKEY_B: i32 = 0x42;
pub const VKEY_C: i32 = 0x43;
pub const VKEY_D: i32 = 0x44;
pub const VKEY_E: i32 = 0x45;
pub const VKEY_F: i32 = 0x46;
pub const VKEY_G: i32 = 0x47;
pub const VKEY_H: i32 = 0x48;
pub const VKEY_I: i32 = 0x49;
pub const VKEY_J: i32 = 0x4a;
pub const VKEY_K: i32 = 0x4b;
pub const VKEY_L: i32 = 0x4c;
pub const VKEY_M: i32 = 0x4d;
pub const VKEY_N: i32 = 0x4e;
pub const VKEY_O: i32 = 0x4f;
pub const VKEY_P: i32 = 0x50;
pub const VKEY_Q: i32 = 0x51;
pub const VKEY_R: i32 = 0x52;
pub const VKEY_S: i32 = 0x53;
pub const VKEY_T: i32 = 0x54;
pub const VKEY_U: i32 = 0x55;
pub const VKEY_V: i32 = 0x56;
pub const VKEY_W: i32 = 0x57;
pub const VKEY_X: i32 = 0x58;
pub const VKEY_Y: i32 = 0x59;
pub const VKEY_Z: i32 = 0x5a;
pub const VKEY_LWIN: i32 = 0x5b;
pub const VKEY_RWIN: i32 = 0x5c;
pub const VKEY_APPS: i32 = 0x5d;
pub const VKEY_SLEEP: i32 = 0x5f;
pub const VKEY_NUMPAD0: i32 = 0x60;
pub const VKEY_NUMPAD1: i32 = 0x61;
pub const VKEY_NUMPAD2: i32 = 0x62;
pub const VKEY_NUMPAD3: i32 = 0x63;
pub const VKEY_NUMPAD4: i32 = 0x64;
pub const VKEY_NUMPAD5: i32 = 0x65;
pub const VKEY_NUMPAD6: i32 = 0x66;
pub const VKEY_NUMPAD7: i32 = 0x67;
pub const VKEY_NUMPAD8: i32 = 0x68;
pub const VKEY_NUMPAD9: i32 = 0x69;
pub const VKEY_MULTIPLY: i32 = 0x6a;
pub const VKEY_ADD: i32 = 0x6b;
pub const VKEY_SEPARATOR: i32 = 0x6c;
pub const VKEY_SUBTRACT: i32 = 0x6d;
pub const VKEY_DECIMAL: i32 = 0x6e;
pub const VKEY_DIVIDE: i32 = 0x6f;
pub const VKEY_F1: i32 = 0x70;
pub const VKEY_F2: i32 = 0x71;
pub const VKEY_F3: i32 = 0x72;
pub const VKEY_F4: i32 = 0x73;
pub const VKEY_F5: i32 = 0x74;
pub const VKEY_F6: i32 = 0x75;
pub const VKEY_F7: i32 = 0x76;
pub const VKEY_F8: i32 = 0x77;
pub const VKEY_F9: i32 = 0x78;
pub const VKEY_F10: i32 = 0x79;
pub const VKEY_F11: i32 = 0x7a;
pub const VKEY_F12: i32 = 0x7b;
pub const VKEY_F13: i32 = 0x7c;
pub const VKEY_F14: i32 = 0x7d;
pub const VKEY_F15: i32 = 0x7e;
pub const VKEY_F16: i32 = 0x7f;
pub const VKEY_F17: i32 = 0x80;
pub const VKEY_F18: i32 = 0x81;
pub const VKEY_F19: i32 = 0x82;
pub const VKEY_F20: i32 = 0x83;
pub const VKEY_F21: i32 = 0x84;
pub const VKEY_F22: i32 = 0x85;
pub const VKEY_F23: i32 = 0x86;
pub const VKEY_F24: i32 = 0x87;
pub const VKEY_NUMLOCK: i32 = 0x90;
pub const VKEY_SCROLL: i32 = 0x91;
pub const VKEY_LSHIFT: i32 = 0xa0;
pub const VKEY_RSHIFT: i32 = 0xa1;
pub const VKEY_LCONTROL: i32 = 0xa2;
pub const VKEY_RCONTROL: i32 = 0xa3;
pub const VKEY_LMENU: i32 = 0xa4;
pub const VKEY_RMENU: i32 = 0xa5;
pub const VKEY_BROWSER_BACK: i32 = 0xa6;
pub const VKEY_BROWSER_FORWARD: i32 = 0xa7;
pub const VKEY_BROWSER_REFRESH: i32 = 0xa8;
pub const VKEY_BROWSER_STOP: i32 = 0xa9;
pub const VKEY_BROWSER_SEARCH: i32 = 0xaa;
pub const VKEY_BROWSER_FAVORITES: i32 = 0xab;
pub const VKEY_BROWSER_HOME: i32 = 0xac;
pub const VKEY_VOLUME_MUTE: i32 = 0xad;
pub const VKEY_VOLUME_DOWN: i32 = 0xae;
pub const VKEY_VOLUME_UP: i32 = 0xaf;
pub const VKEY_MEDIA_NEXT_TRACK: i32 = 0xb0;
pub const VKEY_MEDIA_PREV_TRACK: i32 = 0xb1;
pub const VKEY_MEDIA_STOP: i32 = 0xb2;
pub const VKEY_MEDIA_PLAY_PAUSE: i32 = 0xb3;
pub const VKEY_MEDIA_LAUNCH_MAIL: i32 = 0xb4;
pub const VKEY_MEDIA_LAUNCH_MEDIA_SELECT: i32 = 0xb5;
pub const VKEY_MEDIA_LAUNCH_APP1: i32 = 0xb6;
pub const VKEY_MEDIA_LAUNCH_APP2: i32 = 0xb7;
pub const VKEY_OEM_1: i32 = 0xba;
pub const VKEY_OEM_PLUS: i32 = 0xbb;
pub const VKEY_OEM_COMMA: i32 = 0xbc;
pub const VKEY_OEM_MINUS: i32 = 0xbd;
pub const VKEY_OEM_PERIOD: i32 = 0xbe;
pub const VKEY_OEM_2: i32 = 0xbf;
pub const VKEY_OEM_3: i32 = 0xc0;
pub const VKEY_OEM_4: i32 = 0xdb;
pub const VKEY_OEM_5: i32 = 0xdc;
pub const VKEY_OEM_6: i32 = 0xdd;
pub const VKEY_OEM_7: i32 = 0xde;
pub const VKEY_OEM_8: i32 = 0xdf;
pub const VKEY_OEM_102: i32 = 0xe2;
pub const VKEY_OEM_103: i32 = 0xe3;
pub const VKEY_OEM_104: i32 = 0xe4;
pub const VKEY_PROCESSKEY: i32 = 0xe5;
pub const VKEY_PACKET: i32 = 0xe7;
pub const VKEY_ATTN: i32 = 0xf6;
pub const VKEY_CRSEL: i32 = 0xf7;
pub const VKEY_EXSEL: i32 = 0xf8;
pub const VKEY_EREOF: i32 = 0xf9;
pub const VKEY_PLAY: i32 = 0xfa;
pub const VKEY_ZOOM: i32 = 0xfb;
pub const VKEY_NONAME: i32 = 0xfc;
pub const VKEY_PA1: i32 = 0xfd;
pub const VKEY_OEM_CLEAR: i32 = 0xfe;
pub const VKEY_UNKNOWN: i32 = 0x00;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_digits_are_their_ascii_codes() {
        assert_eq!(VKEY_0, i32::from(b'0'));
        assert_eq!(VKEY_9, i32::from(b'9'));
        assert_eq!(VKEY_A, i32::from(b'A'));
        assert_eq!(VKEY_Z, i32::from(b'Z'));
    }

    #[test]
    fn some_windows_codes_match_the_header() {
        assert_eq!(VKEY_BACK, 0x08);
        assert_eq!(VKEY_TAB, 0x09);
        assert_eq!(VKEY_RETURN, 0x0D);
        assert_eq!(VKEY_ESCAPE, 0x1B);
        assert_eq!(VKEY_SPACE, 0x20);
        assert_eq!(VKEY_LEFT, 0x25);
        assert_eq!(VKEY_F1, 0x70);
        assert_eq!(VKEY_OEM_8, 0xDF);
        assert_eq!(VKEY_OEM_102, 0xE2);
        assert_eq!(VKEY_MEDIA_LAUNCH_MAIL, 0xB4);
        assert_eq!(VKEY_OEM_103, 0xE3);
        assert_eq!(VKEY_UNKNOWN, 0);
    }

    #[test]
    fn aliases_share_a_value_only_where_the_cpp_does() {
        const ALL: &[i32] = &[
            VKEY_BACK,
            VKEY_TAB,
            VKEY_CLEAR,
            VKEY_RETURN,
            VKEY_SHIFT,
            VKEY_CONTROL,
            VKEY_MENU,
            VKEY_PAUSE,
            VKEY_CAPITAL,
            VKEY_KANA,
            VKEY_HANGUL,
            VKEY_JUNJA,
            VKEY_FINAL,
            VKEY_HANJA,
            VKEY_KANJI,
            VKEY_ESCAPE,
            VKEY_CONVERT,
            VKEY_NONCONVERT,
            VKEY_ACCEPT,
            VKEY_MODECHANGE,
            VKEY_SPACE,
            VKEY_PRIOR,
            VKEY_NEXT,
            VKEY_END,
            VKEY_HOME,
            VKEY_LEFT,
            VKEY_UP,
            VKEY_RIGHT,
            VKEY_DOWN,
            VKEY_SELECT,
            VKEY_PRINT,
            VKEY_EXECUTE,
            VKEY_SNAPSHOT,
            VKEY_INSERT,
            VKEY_DELETE,
            VKEY_HELP,
            VKEY_0,
            VKEY_1,
            VKEY_2,
            VKEY_3,
            VKEY_4,
            VKEY_5,
            VKEY_6,
            VKEY_7,
            VKEY_8,
            VKEY_9,
            VKEY_A,
            VKEY_B,
            VKEY_C,
            VKEY_D,
            VKEY_E,
            VKEY_F,
            VKEY_G,
            VKEY_H,
            VKEY_I,
            VKEY_J,
            VKEY_K,
            VKEY_L,
            VKEY_M,
            VKEY_N,
            VKEY_O,
            VKEY_P,
            VKEY_Q,
            VKEY_R,
            VKEY_S,
            VKEY_T,
            VKEY_U,
            VKEY_V,
            VKEY_W,
            VKEY_X,
            VKEY_Y,
            VKEY_Z,
            VKEY_LWIN,
            VKEY_RWIN,
            VKEY_APPS,
            VKEY_SLEEP,
            VKEY_NUMPAD0,
            VKEY_NUMPAD1,
            VKEY_NUMPAD2,
            VKEY_NUMPAD3,
            VKEY_NUMPAD4,
            VKEY_NUMPAD5,
            VKEY_NUMPAD6,
            VKEY_NUMPAD7,
            VKEY_NUMPAD8,
            VKEY_NUMPAD9,
            VKEY_MULTIPLY,
            VKEY_ADD,
            VKEY_SEPARATOR,
            VKEY_SUBTRACT,
            VKEY_DECIMAL,
            VKEY_DIVIDE,
            VKEY_F1,
            VKEY_F2,
            VKEY_F3,
            VKEY_F4,
            VKEY_F5,
            VKEY_F6,
            VKEY_F7,
            VKEY_F8,
            VKEY_F9,
            VKEY_F10,
            VKEY_F11,
            VKEY_F12,
            VKEY_F13,
            VKEY_F14,
            VKEY_F15,
            VKEY_F16,
            VKEY_F17,
            VKEY_F18,
            VKEY_F19,
            VKEY_F20,
            VKEY_F21,
            VKEY_F22,
            VKEY_F23,
            VKEY_F24,
            VKEY_NUMLOCK,
            VKEY_SCROLL,
            VKEY_LSHIFT,
            VKEY_RSHIFT,
            VKEY_LCONTROL,
            VKEY_RCONTROL,
            VKEY_LMENU,
            VKEY_RMENU,
            VKEY_BROWSER_BACK,
            VKEY_BROWSER_FORWARD,
            VKEY_BROWSER_REFRESH,
            VKEY_BROWSER_STOP,
            VKEY_BROWSER_SEARCH,
            VKEY_BROWSER_FAVORITES,
            VKEY_BROWSER_HOME,
            VKEY_VOLUME_MUTE,
            VKEY_VOLUME_DOWN,
            VKEY_VOLUME_UP,
            VKEY_MEDIA_NEXT_TRACK,
            VKEY_MEDIA_PREV_TRACK,
            VKEY_MEDIA_STOP,
            VKEY_MEDIA_PLAY_PAUSE,
            VKEY_MEDIA_LAUNCH_MAIL,
            VKEY_MEDIA_LAUNCH_MEDIA_SELECT,
            VKEY_MEDIA_LAUNCH_APP1,
            VKEY_MEDIA_LAUNCH_APP2,
            VKEY_OEM_1,
            VKEY_OEM_PLUS,
            VKEY_OEM_COMMA,
            VKEY_OEM_MINUS,
            VKEY_OEM_PERIOD,
            VKEY_OEM_2,
            VKEY_OEM_3,
            VKEY_OEM_4,
            VKEY_OEM_5,
            VKEY_OEM_6,
            VKEY_OEM_7,
            VKEY_OEM_8,
            VKEY_OEM_102,
            VKEY_OEM_103,
            VKEY_OEM_104,
            VKEY_PROCESSKEY,
            VKEY_PACKET,
            VKEY_ATTN,
            VKEY_CRSEL,
            VKEY_EXSEL,
            VKEY_EREOF,
            VKEY_PLAY,
            VKEY_ZOOM,
            VKEY_NONAME,
            VKEY_PA1,
            VKEY_OEM_CLEAR,
            VKEY_UNKNOWN,
        ];
        // KANA and HANGUL are both 0x15, and HANJA and KANJI are both 0x19, as in the header.
        let mut sorted = ALL.to_vec();
        sorted.sort_unstable();
        let before = sorted.len();
        sorted.dedup();
        assert_eq!(before - sorted.len(), 2);
        assert_eq!(VKEY_KANA, VKEY_HANGUL);
        assert_eq!(VKEY_HANJA, VKEY_KANJI);
    }
}
