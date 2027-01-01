// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/keycodes/dom_us_layout_data.h`.
//!
//! The header holds five constant tables. Their keys are `ui::DomCode` and
//! `ui::DomKey` values (dom/dom_code.h, dom/dom_key.h). No crate has these as
//! `ui` types (`remoting-host-s12` has its own DomCode type, which is not this
//! one). So each table is kept as the C++ names
//! and the values (same order, same entries), and the caller turns a name into
//! its own `DomCode` or `DomKey` with a lookup function. A name the lookup does
//! not know is an error, not a skipped entry.
//!
//! Both `BUILDFLAG(IS_POSIX)` and `BUILDFLAG(IS_CHROMEOS)` blocks of the tables
//! are included, which is the Linux and ChromeOS side. The C++ has no other
//! branches in this header.

use crate::keyboard_codes_posix::*;
use std::fmt;

/// A DOM code or key name in one of the tables that the lookup did not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownDomName(pub &'static str);

impl fmt::Display for UnknownDomName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown DOM name {}", self.0)
    }
}

/// `PrintableCodeEntry`: maps a DomCode to a printable character, normal and
/// shifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintableCodeEntry<C> {
    pub dom_code: C,
    /// normal, shifted
    pub character: [u16; 2],
}

/// `NonPrintableCodeEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonPrintableCodeEntry<C, K> {
    pub dom_code: C,
    pub dom_key: K,
}

/// `DomKeyToKeyboardCodeEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomKeyToKeyboardCodeEntry<K> {
    pub dom_key: K,
    pub key_code: KeyboardCode,
}

/// `DomCodeToKeyboardCodeEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomCodeToKeyboardCodeEntry<C> {
    pub dom_code: C,
    pub key_code: KeyboardCode,
}

// The C++ names, the values and the order of the tables, generated from the
// header. Characters are UTF-16 code units.
const PRINTABLE_CODE_MAP: &[(&str, [u16; 2])] = &[
    ("US_A", [0x0061, 0x0041]),
    ("US_B", [0x0062, 0x0042]),
    ("US_C", [0x0063, 0x0043]),
    ("US_D", [0x0064, 0x0044]),
    ("US_E", [0x0065, 0x0045]),
    ("US_F", [0x0066, 0x0046]),
    ("US_G", [0x0067, 0x0047]),
    ("US_H", [0x0068, 0x0048]),
    ("US_I", [0x0069, 0x0049]),
    ("US_J", [0x006A, 0x004A]),
    ("US_K", [0x006B, 0x004B]),
    ("US_L", [0x006C, 0x004C]),
    ("US_M", [0x006D, 0x004D]),
    ("US_N", [0x006E, 0x004E]),
    ("US_O", [0x006F, 0x004F]),
    ("US_P", [0x0070, 0x0050]),
    ("US_Q", [0x0071, 0x0051]),
    ("US_R", [0x0072, 0x0052]),
    ("US_S", [0x0073, 0x0053]),
    ("US_T", [0x0074, 0x0054]),
    ("US_U", [0x0075, 0x0055]),
    ("US_V", [0x0076, 0x0056]),
    ("US_W", [0x0077, 0x0057]),
    ("US_X", [0x0078, 0x0058]),
    ("US_Y", [0x0079, 0x0059]),
    ("US_Z", [0x007A, 0x005A]),
    ("DIGIT1", [0x0031, 0x0021]),
    ("DIGIT2", [0x0032, 0x0040]),
    ("DIGIT3", [0x0033, 0x0023]),
    ("DIGIT4", [0x0034, 0x0024]),
    ("DIGIT5", [0x0035, 0x0025]),
    ("DIGIT6", [0x0036, 0x005E]),
    ("DIGIT7", [0x0037, 0x0026]),
    ("DIGIT8", [0x0038, 0x002A]),
    ("DIGIT9", [0x0039, 0x0028]),
    ("DIGIT0", [0x0030, 0x0029]),
    ("SPACE", [0x0020, 0x0020]),
    ("MINUS", [0x002D, 0x005F]),
    ("EQUAL", [0x003D, 0x002B]),
    ("BRACKET_LEFT", [0x005B, 0x007B]),
    ("BRACKET_RIGHT", [0x005D, 0x007D]),
    ("BACKSLASH", [0x005C, 0x007C]),
    ("SEMICOLON", [0x003B, 0x003A]),
    ("QUOTE", [0x0027, 0x0022]),
    ("BACKQUOTE", [0x0060, 0x007E]),
    ("COMMA", [0x002C, 0x003C]),
    ("PERIOD", [0x002E, 0x003E]),
    ("SLASH", [0x002F, 0x003F]),
    ("INTL_BACKSLASH", [0x003C, 0x003E]),
    ("INTL_YEN", [0x00A5, 0x007C]),
    ("NUMPAD_DIVIDE", [0x002F, 0x002F]),
    ("NUMPAD_MULTIPLY", [0x002A, 0x002A]),
    ("NUMPAD_SUBTRACT", [0x002D, 0x002D]),
    ("NUMPAD_ADD", [0x002B, 0x002B]),
    ("NUMPAD1", [0x0031, 0x0031]),
    ("NUMPAD2", [0x0032, 0x0032]),
    ("NUMPAD3", [0x0033, 0x0033]),
    ("NUMPAD4", [0x0034, 0x0034]),
    ("NUMPAD5", [0x0035, 0x0035]),
    ("NUMPAD6", [0x0036, 0x0036]),
    ("NUMPAD7", [0x0037, 0x0037]),
    ("NUMPAD8", [0x0038, 0x0038]),
    ("NUMPAD9", [0x0039, 0x0039]),
    ("NUMPAD0", [0x0030, 0x0030]),
    ("NUMPAD_DECIMAL", [0x002E, 0x002E]),
    ("NUMPAD_EQUAL", [0x003D, 0x003D]),
    ("NUMPAD_COMMA", [0x002C, 0x002C]),
    ("NUMPAD_PAREN_LEFT", [0x0028, 0x0028]),
    ("NUMPAD_PAREN_RIGHT", [0x0029, 0x0029]),
    ("NUMPAD_SIGN_CHANGE", [0x00B1, 0x00B1]),
];

const NON_PRINTABLE_CODE_MAP: &[(&str, &str)] = &[
    ("ABORT", "CANCEL"),
    ("AGAIN", "AGAIN"),
    ("ALT_LEFT", "ALT"),
    ("ALT_RIGHT", "ALT"),
    ("ARROW_DOWN", "ARROW_DOWN"),
    ("ARROW_LEFT", "ARROW_LEFT"),
    ("ARROW_RIGHT", "ARROW_RIGHT"),
    ("ARROW_UP", "ARROW_UP"),
    ("BACKSPACE", "BACKSPACE"),
    ("BASS_BOOST", "AUDIO_BASS_BOOST_TOGGLE"),
    ("BRIGHTNESS_DOWN", "BRIGHTNESS_DOWN"),
    ("BRIGHTNESS_UP", "BRIGHTNESS_UP"),
    ("BROWSER_BACK", "BROWSER_BACK"),
    ("BROWSER_FAVORITES", "BROWSER_FAVORITES"),
    ("BROWSER_FORWARD", "BROWSER_FORWARD"),
    ("BROWSER_HOME", "BROWSER_HOME"),
    ("BROWSER_REFRESH", "BROWSER_REFRESH"),
    ("BROWSER_SEARCH", "BROWSER_SEARCH"),
    ("BROWSER_STOP", "BROWSER_STOP"),
    ("CAPS_LOCK", "CAPS_LOCK"),
    ("CHANNEL_DOWN", "CHANNEL_DOWN"),
    ("CHANNEL_UP", "CHANNEL_UP"),
    ("CLOSE", "CLOSE"),
    ("CLOSED_CAPTION_TOGGLE", "CLOSED_CAPTION_TOGGLE"),
    ("CONTEXT_MENU", "CONTEXT_MENU"),
    ("CONTROL_LEFT", "CONTROL"),
    ("CONTROL_RIGHT", "CONTROL"),
    ("CONVERT", "CONVERT"),
    ("COPY", "COPY"),
    ("CUT", "CUT"),
    ("DEL", "DEL"),
    ("EJECT", "EJECT"),
    ("END", "END"),
    ("ENTER", "ENTER"),
    ("ESCAPE", "ESCAPE"),
    ("EXIT", "EXIT"),
    ("F1", "F1"),
    ("F2", "F2"),
    ("F3", "F3"),
    ("F4", "F4"),
    ("F5", "F5"),
    ("F6", "F6"),
    ("F7", "F7"),
    ("F8", "F8"),
    ("F9", "F9"),
    ("F10", "F10"),
    ("F11", "F11"),
    ("F12", "F12"),
    ("F13", "F13"),
    ("F14", "F14"),
    ("F15", "F15"),
    ("F16", "F16"),
    ("F17", "F17"),
    ("F18", "F18"),
    ("F19", "F19"),
    ("F20", "F20"),
    ("F21", "F21"),
    ("F22", "F22"),
    ("F23", "F23"),
    ("F24", "F24"),
    ("FIND", "FIND"),
    ("FN", "FN"),
    ("FN_LOCK", "FN_LOCK"),
    ("HELP", "HELP"),
    ("HOME", "HOME"),
    ("HYPER", "HYPER"),
    ("INFO", "INFO"),
    ("INSERT", "INSERT"),
    ("KANA_MODE", "KANA_MODE"),
    ("KEYBOARD_LAYOUT_SELECT", "MODE_CHANGE"),
    ("LANG1", "HANGUL_MODE"),
    ("LANG2", "HANJA_MODE"),
    ("LANG3", "KATAKANA"),
    ("LANG4", "HIRAGANA"),
    ("LANG5", "ZENKAKU_HANKAKU"),
    ("LAUNCH_APP1", "LAUNCH_MY_COMPUTER"),
    ("LAUNCH_APP2", "LAUNCH_CALCULATOR"),
    ("LAUNCH_ASSISTANT", "LAUNCH_ASSISTANT"),
    ("LAUNCH_AUDIO_BROWSER", "LAUNCH_MUSIC_PLAYER"),
    ("LAUNCH_CALENDAR", "LAUNCH_CALENDAR"),
    ("LAUNCH_CONTACTS", "LAUNCH_CONTACTS"),
    ("LAUNCH_CONTROL_PANEL", "SETTINGS"),
    ("LAUNCH_INTERNET_BROWSER", "LAUNCH_WEB_BROWSER"),
    ("LAUNCH_MAIL", "LAUNCH_MAIL"),
    ("LAUNCH_PHONE", "LAUNCH_PHONE"),
    ("LAUNCH_SCREEN_SAVER", "LAUNCH_SCREEN_SAVER"),
    ("LAUNCH_SPREADSHEET", "LAUNCH_SPREADSHEET"),
    ("LOCK_SCREEN", "LAUNCH_SCREEN_SAVER"),
    ("LOG_OFF", "LOG_OFF"),
    ("MAIL_FORWARD", "MAIL_FORWARD"),
    ("MAIL_REPLY", "MAIL_REPLY"),
    ("MAIL_SEND", "MAIL_SEND"),
    ("MEDIA_FAST_FORWARD", "MEDIA_FAST_FORWARD"),
    ("MEDIA_LAST", "MEDIA_LAST"),
    ("MEDIA_PAUSE", "MEDIA_PAUSE"),
    ("MEDIA_PLAY", "MEDIA_PLAY"),
    ("MEDIA_PLAY_PAUSE", "MEDIA_PLAY_PAUSE"),
    ("MEDIA_RECORD", "MEDIA_RECORD"),
    ("MEDIA_REWIND", "MEDIA_REWIND"),
    ("MEDIA_SELECT", "LAUNCH_MEDIA_PLAYER"),
    ("MEDIA_STOP", "MEDIA_STOP"),
    ("MEDIA_TRACK_NEXT", "MEDIA_TRACK_NEXT"),
    ("MEDIA_TRACK_PREVIOUS", "MEDIA_TRACK_PREVIOUS"),
    ("NEW", "NEW"),
    ("NON_CONVERT", "NON_CONVERT"),
    ("NUM_LOCK", "NUM_LOCK"),
    ("NUMPAD_BACKSPACE", "BACKSPACE"),
    ("NUMPAD_CLEAR", "CLEAR"),
    ("NUMPAD_ENTER", "ENTER"),
    ("OPEN", "OPEN"),
    ("META_LEFT", "META"),
    ("META_RIGHT", "META"),
    ("PAGE_DOWN", "PAGE_DOWN"),
    ("PAGE_UP", "PAGE_UP"),
    ("PASTE", "PASTE"),
    ("PAUSE", "PAUSE"),
    ("POWER", "POWER"),
    ("PRINT", "PRINT"),
    ("PRINT_SCREEN", "PRINT_SCREEN"),
    ("PROGRAM_GUIDE", "GUIDE"),
    ("PROPS", "PROPS"),
    ("REDO", "REDO"),
    ("SAVE", "SAVE"),
    ("SCROLL_LOCK", "SCROLL_LOCK"),
    ("SELECT", "SELECT"),
    ("SELECT_TASK", "APP_SWITCH"),
    ("SHIFT_LEFT", "SHIFT"),
    ("SHIFT_RIGHT", "SHIFT"),
    ("SPEECH_INPUT_TOGGLE", "SPEECH_INPUT_TOGGLE"),
    ("SPELL_CHECK", "SPELL_CHECK"),
    ("SUPER", "SUPER"),
    ("TAB", "TAB"),
    ("UNDO", "UNDO"),
    ("VOLUME_DOWN", "AUDIO_VOLUME_DOWN"),
    ("VOLUME_MUTE", "AUDIO_VOLUME_MUTE"),
    ("VOLUME_UP", "AUDIO_VOLUME_UP"),
    ("WAKE_UP", "WAKE_UP"),
    ("ZOOM_IN", "ZOOM_IN"),
    ("ZOOM_OUT", "ZOOM_OUT"),
    ("ZOOM_TOGGLE", "ZOOM_TOGGLE"),
];

const DOM_KEY_TO_KEYBOARD_CODE_MAP: &[(&str, KeyboardCode)] = &[
    ("NONE", VKEY_UNKNOWN),
    ("UNIDENTIFIED", VKEY_UNKNOWN),
    ("ALT", VKEY_MENU),
    ("ALT_GRAPH", VKEY_ALTGR),
    ("CAPS_LOCK", VKEY_CAPITAL),
    ("CONTROL", VKEY_CONTROL),
    ("NUM_LOCK", VKEY_NUMLOCK),
    ("META", VKEY_LWIN),
    ("SCROLL_LOCK", VKEY_SCROLL),
    ("SHIFT", VKEY_SHIFT),
    ("ENTER", VKEY_RETURN),
    ("TAB", VKEY_TAB),
    ("ARROW_DOWN", VKEY_DOWN),
    ("ARROW_LEFT", VKEY_LEFT),
    ("ARROW_RIGHT", VKEY_RIGHT),
    ("ARROW_UP", VKEY_UP),
    ("END", VKEY_END),
    ("HOME", VKEY_HOME),
    ("PAGE_DOWN", VKEY_NEXT),
    ("PAGE_UP", VKEY_PRIOR),
    ("BACKSPACE", VKEY_BACK),
    ("CLEAR", VKEY_CLEAR),
    ("CR_SEL", VKEY_CRSEL),
    ("DEL", VKEY_DELETE),
    ("ERASE_EOF", VKEY_EREOF),
    ("EX_SEL", VKEY_EXSEL),
    ("INSERT", VKEY_INSERT),
    ("ACCEPT", VKEY_ACCEPT),
    ("ATTN", VKEY_ATTN),
    ("CONTEXT_MENU", VKEY_APPS),
    ("ESCAPE", VKEY_ESCAPE),
    ("EXECUTE", VKEY_EXECUTE),
    ("HELP", VKEY_HELP),
    ("PAUSE", VKEY_PAUSE),
    ("PLAY", VKEY_PLAY),
    ("SELECT", VKEY_SELECT),
    ("LAUNCH_ASSISTANT", VKEY_ASSISTANT),
    ("BRIGHTNESS_DOWN", VKEY_BRIGHTNESS_DOWN),
    ("BRIGHTNESS_UP", VKEY_BRIGHTNESS_UP),
    ("POWER", VKEY_POWER),
    ("SETTINGS", VKEY_SETTINGS),
    ("PRINT_SCREEN", VKEY_SNAPSHOT),
    ("COMPOSE", VKEY_COMPOSE),
    ("CONVERT", VKEY_CONVERT),
    ("FINAL_MODE", VKEY_FINAL),
    ("MODE_CHANGE", VKEY_MODECHANGE),
    ("NON_CONVERT", VKEY_NONCONVERT),
    ("PROCESS", VKEY_PROCESSKEY),
    ("HANGUL_MODE", VKEY_HANGUL),
    ("HANJA_MODE", VKEY_HANJA),
    ("JUNJA_MODE", VKEY_JUNJA),
    ("HANKAKU", VKEY_DBE_SBCSCHAR),
    ("KANA_MODE", VKEY_KANA),
    ("KANJI_MODE", VKEY_KANJI),
    ("ZENKAKU", VKEY_DBE_DBCSCHAR),
    ("ZENKAKU_HANKAKU", VKEY_DBE_DBCSCHAR),
    ("F1", VKEY_F1),
    ("F2", VKEY_F2),
    ("F3", VKEY_F3),
    ("F4", VKEY_F4),
    ("F5", VKEY_F5),
    ("F6", VKEY_F6),
    ("F7", VKEY_F7),
    ("F8", VKEY_F8),
    ("F9", VKEY_F9),
    ("F10", VKEY_F10),
    ("F11", VKEY_F11),
    ("F12", VKEY_F12),
    ("F13", VKEY_F13),
    ("F14", VKEY_F14),
    ("F15", VKEY_F15),
    ("F16", VKEY_F16),
    ("F17", VKEY_F17),
    ("F18", VKEY_F18),
    ("F19", VKEY_F19),
    ("F20", VKEY_F20),
    ("F21", VKEY_F21),
    ("F22", VKEY_F22),
    ("F23", VKEY_F23),
    ("F24", VKEY_F24),
    ("FN", VKEY_FUNCTION),
    ("MEDIA_PLAY_PAUSE", VKEY_MEDIA_PLAY_PAUSE),
    ("MEDIA_STOP", VKEY_MEDIA_STOP),
    ("MEDIA_TRACK_NEXT", VKEY_MEDIA_NEXT_TRACK),
    ("MEDIA_TRACK_PREVIOUS", VKEY_MEDIA_PREV_TRACK),
    ("PRINT", VKEY_PRINT),
    ("AUDIO_VOLUME_DOWN", VKEY_VOLUME_DOWN),
    ("AUDIO_VOLUME_MUTE", VKEY_VOLUME_MUTE),
    ("AUDIO_VOLUME_UP", VKEY_VOLUME_UP),
    ("LAUNCH_CALCULATOR", VKEY_MEDIA_LAUNCH_APP2),
    ("LAUNCH_MAIL", VKEY_MEDIA_LAUNCH_MAIL),
    ("LAUNCH_MEDIA_PLAYER", VKEY_MEDIA_LAUNCH_MEDIA_SELECT),
    ("LAUNCH_MY_COMPUTER", VKEY_MEDIA_LAUNCH_APP1),
    ("BROWSER_BACK", VKEY_BROWSER_BACK),
    ("BROWSER_FAVORITES", VKEY_BROWSER_FAVORITES),
    ("BROWSER_FORWARD", VKEY_BROWSER_FORWARD),
    ("BROWSER_HOME", VKEY_BROWSER_HOME),
    ("BROWSER_REFRESH", VKEY_BROWSER_REFRESH),
    ("BROWSER_SEARCH", VKEY_BROWSER_SEARCH),
    ("BROWSER_STOP", VKEY_BROWSER_STOP),
    ("MEDIA_FAST_FORWARD", VKEY_OEM_104),
    ("MEDIA_PAUSE", VKEY_MEDIA_PAUSE),
    ("MEDIA_PLAY", VKEY_MEDIA_PLAY),
    ("MEDIA_REWIND", VKEY_OEM_103),
    ("ZOOM_TOGGLE", VKEY_ZOOM),
];

const DOM_CODE_TO_KEYBOARD_CODE_MAP: &[(&str, KeyboardCode)] = &[
    ("SLEEP", VKEY_SLEEP),
    ("FN", VKEY_FUNCTION),
    ("DO_NOT_DISTURB", VKEY_DO_NOT_DISTURB),
    ("MICROPHONE_MUTE_TOGGLE", VKEY_MICROPHONE_MUTE_TOGGLE),
    ("ACCESSIBILITY", VKEY_ACCESSIBILITY),
    ("US_A", VKEY_A),
    ("US_B", VKEY_B),
    ("US_C", VKEY_C),
    ("US_D", VKEY_D),
    ("US_E", VKEY_E),
    ("US_F", VKEY_F),
    ("US_G", VKEY_G),
    ("US_H", VKEY_H),
    ("US_I", VKEY_I),
    ("US_J", VKEY_J),
    ("US_K", VKEY_K),
    ("US_L", VKEY_L),
    ("US_M", VKEY_M),
    ("US_N", VKEY_N),
    ("US_O", VKEY_O),
    ("US_P", VKEY_P),
    ("US_Q", VKEY_Q),
    ("US_R", VKEY_R),
    ("US_S", VKEY_S),
    ("US_T", VKEY_T),
    ("US_U", VKEY_U),
    ("US_V", VKEY_V),
    ("US_W", VKEY_W),
    ("US_X", VKEY_X),
    ("US_Y", VKEY_Y),
    ("US_Z", VKEY_Z),
    ("DIGIT1", VKEY_1),
    ("DIGIT2", VKEY_2),
    ("DIGIT3", VKEY_3),
    ("DIGIT4", VKEY_4),
    ("DIGIT5", VKEY_5),
    ("DIGIT6", VKEY_6),
    ("DIGIT7", VKEY_7),
    ("DIGIT8", VKEY_8),
    ("DIGIT9", VKEY_9),
    ("DIGIT0", VKEY_0),
    ("ENTER", VKEY_RETURN),
    ("ESCAPE", VKEY_ESCAPE),
    ("BACKSPACE", VKEY_BACK),
    ("TAB", VKEY_TAB),
    ("SPACE", VKEY_SPACE),
    ("MINUS", VKEY_OEM_MINUS),
    ("EQUAL", VKEY_OEM_PLUS),
    ("BRACKET_LEFT", VKEY_OEM_4),
    ("BRACKET_RIGHT", VKEY_OEM_6),
    ("BACKSLASH", VKEY_OEM_5),
    ("SEMICOLON", VKEY_OEM_1),
    ("QUOTE", VKEY_OEM_7),
    ("BACKQUOTE", VKEY_OEM_3),
    ("COMMA", VKEY_OEM_COMMA),
    ("PERIOD", VKEY_OEM_PERIOD),
    ("SLASH", VKEY_OEM_2),
    ("CAPS_LOCK", VKEY_CAPITAL),
    ("F1", VKEY_F1),
    ("F2", VKEY_F2),
    ("F3", VKEY_F3),
    ("F4", VKEY_F4),
    ("F5", VKEY_F5),
    ("F6", VKEY_F6),
    ("F7", VKEY_F7),
    ("F8", VKEY_F8),
    ("F9", VKEY_F9),
    ("F10", VKEY_F10),
    ("F11", VKEY_F11),
    ("F12", VKEY_F12),
    ("PRINT_SCREEN", VKEY_SNAPSHOT),
    ("SCROLL_LOCK", VKEY_SCROLL),
    ("PAUSE", VKEY_PAUSE),
    ("INSERT", VKEY_INSERT),
    ("HOME", VKEY_HOME),
    ("PAGE_UP", VKEY_PRIOR),
    ("DEL", VKEY_DELETE),
    ("END", VKEY_END),
    ("PAGE_DOWN", VKEY_NEXT),
    ("ARROW_RIGHT", VKEY_RIGHT),
    ("ARROW_LEFT", VKEY_LEFT),
    ("ARROW_DOWN", VKEY_DOWN),
    ("ARROW_UP", VKEY_UP),
    ("NUM_LOCK", VKEY_NUMLOCK),
    ("NUMPAD_DIVIDE", VKEY_DIVIDE),
    ("NUMPAD_MULTIPLY", VKEY_MULTIPLY),
    ("NUMPAD_SUBTRACT", VKEY_SUBTRACT),
    ("NUMPAD_ADD", VKEY_ADD),
    ("NUMPAD_ENTER", VKEY_RETURN),
    ("NUMPAD1", VKEY_NUMPAD1),
    ("NUMPAD2", VKEY_NUMPAD2),
    ("NUMPAD3", VKEY_NUMPAD3),
    ("NUMPAD4", VKEY_NUMPAD4),
    ("NUMPAD5", VKEY_NUMPAD5),
    ("NUMPAD6", VKEY_NUMPAD6),
    ("NUMPAD7", VKEY_NUMPAD7),
    ("NUMPAD8", VKEY_NUMPAD8),
    ("NUMPAD9", VKEY_NUMPAD9),
    ("NUMPAD0", VKEY_NUMPAD0),
    ("NUMPAD_DECIMAL", VKEY_DECIMAL),
    ("INTL_BACKSLASH", VKEY_OEM_102),
    ("CONTEXT_MENU", VKEY_APPS),
    ("POWER", VKEY_POWER),
    ("F13", VKEY_F13),
    ("F14", VKEY_F14),
    ("F15", VKEY_F15),
    ("F16", VKEY_F16),
    ("F17", VKEY_F17),
    ("F18", VKEY_F18),
    ("F19", VKEY_F19),
    ("F20", VKEY_F20),
    ("F21", VKEY_F21),
    ("F22", VKEY_F22),
    ("F23", VKEY_F23),
    ("F24", VKEY_F24),
    ("OPEN", VKEY_EXECUTE),
    ("HELP", VKEY_HELP),
    ("SELECT", VKEY_SELECT),
    ("VOLUME_MUTE", VKEY_VOLUME_MUTE),
    ("VOLUME_UP", VKEY_VOLUME_UP),
    ("VOLUME_DOWN", VKEY_VOLUME_DOWN),
    ("NUMPAD_COMMA", VKEY_OEM_COMMA),
    ("INTL_RO", VKEY_OEM_102),
    ("KANA_MODE", VKEY_KANA),
    ("INTL_YEN", VKEY_OEM_5),
    ("CONVERT", VKEY_CONVERT),
    ("NON_CONVERT", VKEY_NONCONVERT),
    ("LANG1", VKEY_KANA),
    ("LANG2", VKEY_KANJI),
    ("ABORT", VKEY_CANCEL),
    ("NUMPAD_BACKSPACE", VKEY_BACK),
    ("NUMPAD_CLEAR", VKEY_CLEAR),
    ("NUMPAD_CLEAR_ENTRY", VKEY_CLEAR),
    ("CONTROL_LEFT", VKEY_LCONTROL),
    ("SHIFT_LEFT", VKEY_LSHIFT),
    ("ALT_LEFT", VKEY_LMENU),
    ("META_LEFT", VKEY_LWIN),
    ("CONTROL_RIGHT", VKEY_RCONTROL),
    ("SHIFT_RIGHT", VKEY_RSHIFT),
    ("ALT_RIGHT", VKEY_RMENU),
    ("META_RIGHT", VKEY_RWIN),
    ("BRIGHTNESS_UP", VKEY_BRIGHTNESS_UP),
    ("BRIGHTNESS_DOWN", VKEY_BRIGHTNESS_DOWN),
    ("CAMERA_ACCESS_TOGGLE", VKEY_CAMERA_ACCESS_TOGGLE),
    ("KBD_ILLUM_UP", VKEY_KBD_BRIGHTNESS_UP),
    ("KBD_ILLUM_DOWN", VKEY_KBD_BRIGHTNESS_DOWN),
    ("KEYBOARD_BACKLIGHT_TOGGLE", VKEY_KBD_BACKLIGHT_TOGGLE),
    ("MEDIA_TRACK_NEXT", VKEY_MEDIA_NEXT_TRACK),
    ("MEDIA_TRACK_PREVIOUS", VKEY_MEDIA_PREV_TRACK),
    ("MEDIA_STOP", VKEY_MEDIA_STOP),
    ("MEDIA_PLAY_PAUSE", VKEY_MEDIA_PLAY_PAUSE),
    ("DICTATE", VKEY_DICTATE),
    ("EMOJI_PICKER", VKEY_EMOJI_PICKER),
    ("MEDIA_SELECT", VKEY_MEDIA_LAUNCH_MEDIA_SELECT),
    ("LAUNCH_MAIL", VKEY_MEDIA_LAUNCH_MAIL),
    ("LAUNCH_APP2", VKEY_MEDIA_LAUNCH_APP2),
    ("LAUNCH_APP1", VKEY_MEDIA_LAUNCH_APP1),
    ("LAUNCH_CONTROL_PANEL", VKEY_SETTINGS),
    ("LAUNCH_ASSISTANT", VKEY_ASSISTANT),
    ("NEW", VKEY_NEW),
    ("CLOSE", VKEY_CLOSE),
    ("BROWSER_SEARCH", VKEY_BROWSER_SEARCH),
    ("BROWSER_HOME", VKEY_BROWSER_HOME),
    ("BROWSER_BACK", VKEY_BROWSER_BACK),
    ("BROWSER_FORWARD", VKEY_BROWSER_FORWARD),
    ("BROWSER_STOP", VKEY_BROWSER_STOP),
    ("BROWSER_REFRESH", VKEY_BROWSER_REFRESH),
    ("BROWSER_FAVORITES", VKEY_BROWSER_FAVORITES),
    ("ZOOM_TOGGLE", VKEY_ZOOM),
    ("ALL_APPLICATIONS", VKEY_ALL_APPLICATIONS),
    ("PRIVACY_SCREEN_TOGGLE", VKEY_PRIVACY_SCREEN_TOGGLE),
];

const FALLBACK_KEYBOARD_CODE_TO_DOM_CODE_MAP: &[(&str, KeyboardCode)] = &[
    ("ALT_LEFT", VKEY_MENU),
    ("ALT_RIGHT", VKEY_ALTGR),
    ("CONTEXT_MENU", VKEY_COMPOSE),
    ("CONTROL_LEFT", VKEY_CONTROL),
    ("LANG1", VKEY_HANGUL),
    ("LANG2", VKEY_HANJA),
    ("LANG5", VKEY_DBE_DBCSCHAR),
    ("NUMPAD_CLEAR", VKEY_OEM_CLEAR),
    ("NUMPAD_DECIMAL", VKEY_SEPARATOR),
    ("PROPS", VKEY_CRSEL),
    ("SHIFT_LEFT", VKEY_SHIFT),
    ("SUPER", VKEY_OEM_8),
];

fn resolve<T>(
    lookup: &impl Fn(&str) -> Option<T>,
    name: &'static str,
) -> Result<T, UnknownDomName> {
    lookup(name).ok_or(UnknownDomName(name))
}

/// `kPrintableCodeMap`, with each DomCode name resolved by `dom_code`.
pub fn printable_code_map<C>(
    dom_code: impl Fn(&str) -> Option<C>,
) -> Result<Vec<PrintableCodeEntry<C>>, UnknownDomName> {
    PRINTABLE_CODE_MAP
        .iter()
        .map(|&(name, character)| {
            Ok(PrintableCodeEntry {
                dom_code: resolve(&dom_code, name)?,
                character,
            })
        })
        .collect()
}

/// `kNonPrintableCodeMap`, with the DomCode and DomKey names resolved by the
/// two lookups.
pub fn non_printable_code_map<C, K>(
    dom_code: impl Fn(&str) -> Option<C>,
    dom_key: impl Fn(&str) -> Option<K>,
) -> Result<Vec<NonPrintableCodeEntry<C, K>>, UnknownDomName> {
    NON_PRINTABLE_CODE_MAP
        .iter()
        .map(|&(code, key)| {
            Ok(NonPrintableCodeEntry {
                dom_code: resolve(&dom_code, code)?,
                dom_key: resolve(&dom_key, key)?,
            })
        })
        .collect()
}

/// `kDomKeyToKeyboardCodeMap`, with each DomKey name resolved by `dom_key`.
pub fn dom_key_to_keyboard_code_map<K>(
    dom_key: impl Fn(&str) -> Option<K>,
) -> Result<Vec<DomKeyToKeyboardCodeEntry<K>>, UnknownDomName> {
    DOM_KEY_TO_KEYBOARD_CODE_MAP
        .iter()
        .map(|&(name, key_code)| {
            Ok(DomKeyToKeyboardCodeEntry {
                dom_key: resolve(&dom_key, name)?,
                key_code,
            })
        })
        .collect()
}

/// `kDomCodeToKeyboardCodeMap`, with each DomCode name resolved by `dom_code`.
pub fn dom_code_to_keyboard_code_map<C>(
    dom_code: impl Fn(&str) -> Option<C>,
) -> Result<Vec<DomCodeToKeyboardCodeEntry<C>>, UnknownDomName> {
    DOM_CODE_TO_KEYBOARD_CODE_MAP
        .iter()
        .map(|&(name, key_code)| {
            Ok(DomCodeToKeyboardCodeEntry {
                dom_code: resolve(&dom_code, name)?,
                key_code,
            })
        })
        .collect()
}

/// `kFallbackKeyboardCodeToDomCodeMap`, with each DomCode name resolved by
/// `dom_code`.
pub fn fallback_keyboard_code_to_dom_code_map<C>(
    dom_code: impl Fn(&str) -> Option<C>,
) -> Result<Vec<DomCodeToKeyboardCodeEntry<C>>, UnknownDomName> {
    FALLBACK_KEYBOARD_CODE_TO_DOM_CODE_MAP
        .iter()
        .map(|&(name, key_code)| {
            Ok(DomCodeToKeyboardCodeEntry {
                dom_code: resolve(&dom_code, name)?,
                key_code,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The names themselves stand for the DomCode and DomKey values.
    fn name(n: &str) -> Option<&'static str> {
        // Leak-free: the tables hold 'static names, so look them up there.
        PRINTABLE_CODE_MAP
            .iter()
            .map(|e| e.0)
            .chain(NON_PRINTABLE_CODE_MAP.iter().flat_map(|e| [e.0, e.1]))
            .chain(DOM_KEY_TO_KEYBOARD_CODE_MAP.iter().map(|e| e.0))
            .chain(DOM_CODE_TO_KEYBOARD_CODE_MAP.iter().map(|e| e.0))
            .chain(FALLBACK_KEYBOARD_CODE_TO_DOM_CODE_MAP.iter().map(|e| e.0))
            .find(|s| *s == n)
    }

    #[test]
    fn printable_table_has_all_entries_in_order() {
        let table = printable_code_map(name).unwrap();
        assert_eq!(table.len(), 70);
        assert_eq!(table[0].dom_code, "US_A");
        assert_eq!(table[0].character, [u16::from(b'a'), u16::from(b'A')]);
        assert_eq!(table[25].dom_code, "US_Z");
        assert_eq!(table[26].dom_code, "DIGIT1");
        assert_eq!(table[26].character, [u16::from(b'1'), u16::from(b'!')]);
        let yen = table.iter().find(|e| e.dom_code == "INTL_YEN").unwrap();
        assert_eq!(yen.character, [0x00A5, u16::from(b'|')]);
        let sign = table.last().unwrap();
        assert_eq!(sign.dom_code, "NUMPAD_SIGN_CHANGE");
        assert_eq!(sign.character, [0x00B1, 0x00B1]);
    }

    #[test]
    fn printable_table_escapes() {
        let table = printable_code_map(name).unwrap();
        let backslash = table.iter().find(|e| e.dom_code == "BACKSLASH").unwrap();
        assert_eq!(backslash.character, [u16::from(b'\\'), u16::from(b'|')]);
        let quote = table.iter().find(|e| e.dom_code == "QUOTE").unwrap();
        assert_eq!(quote.character, [u16::from(b'\''), u16::from(b'"')]);
    }

    #[test]
    fn non_printable_table_has_all_entries() {
        let table = non_printable_code_map(name, name).unwrap();
        assert_eq!(table.len(), 140);
        assert_eq!(table[0].dom_code, "ABORT");
        assert_eq!(table[0].dom_key, "CANCEL");
        let alt = table.iter().find(|e| e.dom_code == "ALT_LEFT").unwrap();
        assert_eq!(alt.dom_key, "ALT");
    }

    #[test]
    fn keyboard_code_tables_have_all_entries() {
        let key = dom_key_to_keyboard_code_map(name).unwrap();
        assert_eq!(key.len(), 105);
        assert_eq!(key[0].dom_key, "NONE");
        assert_eq!(key[0].key_code, VKEY_UNKNOWN);

        let code = dom_code_to_keyboard_code_map(name).unwrap();
        assert_eq!(code.len(), 171);

        let fallback = fallback_keyboard_code_to_dom_code_map(name).unwrap();
        assert_eq!(fallback.len(), 12);
        assert_eq!(fallback[0].dom_code, "ALT_LEFT");
        assert_eq!(fallback[0].key_code, VKEY_MENU);
    }

    #[test]
    fn unknown_names_are_errors() {
        let err = printable_code_map(|_| None::<u8>).unwrap_err();
        assert_eq!(err, UnknownDomName("US_A"));
        assert!(non_printable_code_map(name, |_: &str| None::<u8>).is_err());
    }
}
