// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/keyboard_layout_monitor_utils.h` and `.cc`.
//!
//! The GDK and XKB types are not ported. A keysym is its `u32` value, and the
//! constants below are the X11 keysym values of `GDK_KEY_*`. The X11 header
//! `keysymdef.h` is not in the source tree, so these values were not compared
//! with it.

use chromium_proto::remoting::proto::layout_key_function::LayoutKeyFunction;

/// `GDK_KEY_*` values (X11 keysyms), as used by this file.
mod keysym {
    pub const BACKSPACE: u32 = 0xff08;
    pub const TAB: u32 = 0xff09;
    pub const CLEAR: u32 = 0xff0b;
    pub const RETURN: u32 = 0xff0d;
    pub const PAUSE: u32 = 0xff13;
    pub const SCROLL_LOCK: u32 = 0xff14;
    pub const SYS_REQ: u32 = 0xff15;
    pub const ESCAPE: u32 = 0xff1b;
    pub const HOME: u32 = 0xff50;
    pub const LEFT: u32 = 0xff51;
    pub const UP: u32 = 0xff52;
    pub const RIGHT: u32 = 0xff53;
    pub const DOWN: u32 = 0xff54;
    pub const PAGE_UP: u32 = 0xff55;
    pub const PAGE_DOWN: u32 = 0xff56;
    pub const END: u32 = 0xff57;
    pub const PRINT: u32 = 0xff61;
    pub const INSERT: u32 = 0xff63;
    pub const MENU: u32 = 0xff67;
    pub const MULTI_KEY: u32 = 0xff20;
    pub const KANJI: u32 = 0xff21;
    pub const MUHENKAN: u32 = 0xff22;
    pub const HENKAN: u32 = 0xff23;
    pub const ROMAJI: u32 = 0xff24;
    pub const HIRAGANA_KATAKANA: u32 = 0xff27;
    pub const ZENKAKU_HANKAKU: u32 = 0xff2a;
    pub const EISU_TOGGLE: u32 = 0xff30;
    pub const HANGUL: u32 = 0xff31;
    pub const HANGUL_HANJA: u32 = 0xff34;
    pub const KP_F1: u32 = 0xff91;
    pub const KP_F2: u32 = 0xff92;
    pub const KP_F3: u32 = 0xff93;
    pub const KP_F4: u32 = 0xff94;
    pub const KP_HOME: u32 = 0xff95;
    pub const KP_LEFT: u32 = 0xff96;
    pub const KP_UP: u32 = 0xff97;
    pub const KP_RIGHT: u32 = 0xff98;
    pub const KP_DOWN: u32 = 0xff99;
    pub const KP_PAGE_UP: u32 = 0xff9a;
    pub const KP_PAGE_DOWN: u32 = 0xff9b;
    pub const KP_END: u32 = 0xff9c;
    pub const KP_INSERT: u32 = 0xff9e;
    pub const KP_DELETE: u32 = 0xff9f;
    pub const KP_TAB: u32 = 0xff89;
    pub const KP_ENTER: u32 = 0xff8d;
    pub const F1: u32 = 0xffbe;
    pub const F24: u32 = 0xffd5;
    pub const SHIFT_L: u32 = 0xffe1;
    pub const SHIFT_R: u32 = 0xffe2;
    pub const CONTROL_L: u32 = 0xffe3;
    pub const CONTROL_R: u32 = 0xffe4;
    pub const CAPS_LOCK: u32 = 0xffe5;
    pub const ALT_L: u32 = 0xffe9;
    pub const ALT_R: u32 = 0xffea;
    pub const SUPER_L: u32 = 0xffeb;
    pub const SUPER_R: u32 = 0xffec;
    pub const NUM_LOCK: u32 = 0xff7f;
    pub const DELETE: u32 = 0xffff;
    pub const ISO_LEVEL3_SHIFT: u32 = 0xfe03;
    pub const ISO_LEVEL5_SHIFT: u32 = 0xfe11;
    pub const ISO_LEFT_TAB: u32 = 0xfe20;
    pub const DEAD_GRAVE: u32 = 0xfe50;
    pub const DEAD_ACUTE: u32 = 0xfe51;
    pub const DEAD_CIRCUMFLEX: u32 = 0xfe52;
    pub const DEAD_TILDE: u32 = 0xfe53;
    pub const DEAD_MACRON: u32 = 0xfe54;
    pub const DEAD_BREVE: u32 = 0xfe55;
    pub const DEAD_ABOVEDOT: u32 = 0xfe56;
    pub const DEAD_DIAERESIS: u32 = 0xfe57;
    pub const DEAD_ABOVERING: u32 = 0xfe58;
    pub const DEAD_DOUBLEACUTE: u32 = 0xfe59;
    pub const DEAD_CARON: u32 = 0xfe5a;
    pub const DEAD_CEDILLA: u32 = 0xfe5b;
    pub const DEAD_OGONEK: u32 = 0xfe5c;
    pub const DEAD_IOTA: u32 = 0xfe5d;
    pub const DEAD_VOICED_SOUND: u32 = 0xfe5e;
    pub const DEAD_SEMIVOICED_SOUND: u32 = 0xfe5f;
    pub const DEAD_BELOWDOT: u32 = 0xfe60;
    pub const DEAD_HOOK: u32 = 0xfe61;
    pub const DEAD_HORN: u32 = 0xfe62;
    pub const DEAD_STROKE: u32 = 0xfe63;
    pub const DEAD_ABOVECOMMA: u32 = 0xfe64;
    pub const DEAD_ABOVEREVERSEDCOMMA: u32 = 0xfe65;
    pub const DEAD_DOUBLEGRAVE: u32 = 0xfe66;
    pub const DEAD_BELOWRING: u32 = 0xfe67;
    pub const DEAD_BELOWMACRON: u32 = 0xfe68;
    pub const DEAD_BELOWCIRCUMFLEX: u32 = 0xfe69;
    pub const DEAD_BELOWTILDE: u32 = 0xfe6a;
    pub const DEAD_BELOWBREVE: u32 = 0xfe6b;
    pub const DEAD_BELOWDIAERESIS: u32 = 0xfe6c;
    pub const DEAD_INVERTEDBREVE: u32 = 0xfe6d;
    pub const DEAD_BELOWCOMMA: u32 = 0xfe6e;
    pub const DEAD_CURRENCY: u32 = 0xfe6f;
    pub const DEAD_GREEK: u32 = 0xfe8c;
}

/// `xkb_keymap`, which is not ported. The owner of a keymap releases it in
/// `unref`, as `xkb_keymap_unref()` does.
pub trait XkbKeymap {
    /// Releases the keymap.
    fn unref(self);
}

/// `XkbKeyMapDeleter`: releases an xkb keymap.
#[derive(Clone, Copy, Debug, Default)]
pub struct XkbKeyMapDeleter;

impl XkbKeyMapDeleter {
    /// `operator()`: calls `xkb_keymap_unref()` on `xkb_keymap`.
    pub fn delete<K: XkbKeymap>(&self, xkb_keymap: K) {
        xkb_keymap.unref();
    }
}

/// `XkbKeyMapUniquePtr`: owns a keymap, and releases it with
/// [`XkbKeyMapDeleter`] when dropped, like `std::unique_ptr`.
#[derive(Debug)]
pub struct XkbKeyMapUniquePtr<K: XkbKeymap> {
    keymap: Option<K>,
}

impl<K: XkbKeymap> XkbKeyMapUniquePtr<K> {
    /// Takes ownership of `keymap`. `None` owns nothing.
    pub fn new(keymap: Option<K>) -> Self {
        Self { keymap }
    }

    /// Returns the keymap, if any, without releasing it.
    pub fn get(&self) -> Option<&K> {
        self.keymap.as_ref()
    }

    /// Releases the keymap now, and leaves this pointer empty.
    pub fn reset(&mut self) {
        if let Some(keymap) = self.keymap.take() {
            XkbKeyMapDeleter.delete(keymap);
        }
    }
}

impl<K: XkbKeymap> Drop for XkbKeyMapUniquePtr<K> {
    fn drop(&mut self) {
        self.reset();
    }
}

/// Returns the UTF-8 text of a dead key, in the form space + combining
/// character, or `None` if `keyval` is not a dead key that is handled here.
///
/// Some of these have spacing forms and some don't. For consistency, these are
/// all of the form space+combining character. The `Compose.pre` file of libX11
/// shows what the dead keys are for.
pub fn dead_key_to_utf8_string(keyval: u32) -> Option<&'static str> {
    use keysym::*;
    Some(match keyval {
        DEAD_GRAVE => " \u{0300}",
        DEAD_ACUTE => " \u{0301}",
        DEAD_CIRCUMFLEX => " \u{0302}",
        DEAD_TILDE => " \u{0303}",
        DEAD_MACRON => " \u{0304}",
        DEAD_BREVE => " \u{0306}",
        DEAD_ABOVEDOT => " \u{0307}",
        DEAD_DIAERESIS => " \u{0308}",
        DEAD_ABOVERING => " \u{030A}",
        DEAD_DOUBLEACUTE => " \u{030B}",
        DEAD_CARON => " \u{030C}",
        DEAD_CEDILLA => " \u{0327}",
        DEAD_OGONEK => " \u{0328}",
        DEAD_IOTA => " \u{0345}",
        DEAD_VOICED_SOUND => " \u{3099}",
        DEAD_SEMIVOICED_SOUND => " \u{309A}",
        DEAD_BELOWDOT => " \u{0323}",
        DEAD_HOOK => " \u{0309}",
        DEAD_HORN => " \u{031B}",
        DEAD_STROKE => " \u{0337}",
        DEAD_ABOVECOMMA => " \u{0313}",
        DEAD_ABOVEREVERSEDCOMMA => " \u{0314}",
        DEAD_DOUBLEGRAVE => " \u{030F}",
        DEAD_BELOWRING => " \u{0325}",
        DEAD_BELOWMACRON => " \u{0331}",
        DEAD_BELOWCIRCUMFLEX => " \u{032D}",
        DEAD_BELOWTILDE => " \u{0330}",
        DEAD_BELOWBREVE => " \u{032E}",
        DEAD_BELOWDIAERESIS => " \u{0324}",
        DEAD_INVERTEDBREVE => " \u{0311}",
        DEAD_BELOWCOMMA => " \u{0326}",
        // This one is a bit different: instead of adding a diacritic to a
        // character, it allows entering of various currency symbols. E.g.,
        // dead_currency+e generates the euro sign. Combining this dead key
        // with space generates the general currency symbol.
        DEAD_CURRENCY => "\u{00A4}",
        // Like dead_currency above, this key is used to generate different
        // symbols entirely (greek letters, in this case).
        DEAD_GREEK => "\u{03BC}",
        _ => return None,
    })
}

/// Returns the function of a key with the given keysym.
pub fn keyval_to_function(keyval: u32) -> LayoutKeyFunction {
    use keysym::*;
    match keyval {
        CONTROL_L | CONTROL_R => LayoutKeyFunction::CONTROL,
        ALT_L | ALT_R => LayoutKeyFunction::ALT,
        SHIFT_L | SHIFT_R => LayoutKeyFunction::SHIFT,
        SUPER_L | SUPER_R => LayoutKeyFunction::META,
        ISO_LEVEL3_SHIFT => LayoutKeyFunction::ALT_GR,
        ISO_LEVEL5_SHIFT => LayoutKeyFunction::MOD5,
        MULTI_KEY => LayoutKeyFunction::COMPOSE,
        NUM_LOCK => LayoutKeyFunction::NUM_LOCK,
        CAPS_LOCK => LayoutKeyFunction::CAPS_LOCK,
        SCROLL_LOCK => LayoutKeyFunction::SCROLL_LOCK,
        BACKSPACE => LayoutKeyFunction::BACKSPACE,
        RETURN | KP_ENTER => LayoutKeyFunction::ENTER,
        // Unshifted, shifted and keypad Tab.
        TAB | ISO_LEFT_TAB | KP_TAB => LayoutKeyFunction::TAB,
        INSERT | KP_INSERT => LayoutKeyFunction::INSERT,
        DELETE | KP_DELETE => LayoutKeyFunction::DELETE_,
        HOME | KP_HOME => LayoutKeyFunction::HOME,
        END | KP_END => LayoutKeyFunction::END,
        PAGE_UP | KP_PAGE_UP => LayoutKeyFunction::PAGE_UP,
        PAGE_DOWN | KP_PAGE_DOWN => LayoutKeyFunction::PAGE_DOWN,
        CLEAR => LayoutKeyFunction::CLEAR,
        UP | KP_UP => LayoutKeyFunction::ARROW_UP,
        DOWN | KP_DOWN => LayoutKeyFunction::ARROW_DOWN,
        LEFT | KP_LEFT => LayoutKeyFunction::ARROW_LEFT,
        RIGHT | KP_RIGHT => LayoutKeyFunction::ARROW_RIGHT,
        KP_F1 | KP_F2 | KP_F3 | KP_F4 => function_key(keyval - KP_F1),
        F1..=F24 => function_key(keyval - F1),
        ESCAPE => LayoutKeyFunction::ESCAPE,
        MENU => LayoutKeyFunction::CONTEXT_MENU,
        PAUSE => LayoutKeyFunction::PAUSE,
        // Unshifted Print and shifted Sys_Req.
        PRINT | SYS_REQ => LayoutKeyFunction::PRINT_SCREEN,
        // Unshifted Zenkaku_Hankaku and shifted Kanji.
        ZENKAKU_HANKAKU | KANJI => LayoutKeyFunction::HANKAKU_ZENKAKU_KANJI,
        HENKAN => LayoutKeyFunction::HENKAN,
        MUHENKAN => LayoutKeyFunction::MUHENKAN,
        // Unshifted Hiragana_Katakana and shifted Romaji.
        HIRAGANA_KATAKANA | ROMAJI => LayoutKeyFunction::KATAKANA_HIRAGANA_ROMAJI,
        EISU_TOGGLE => LayoutKeyFunction::EISU,
        HANGUL => LayoutKeyFunction::HAN_YEONG,
        HANGUL_HANJA => LayoutKeyFunction::HANJA,
        _ => LayoutKeyFunction::UNKNOWN,
    }
}

/// The function keys F1 to F24, in order.
const FUNCTION_KEYS: [LayoutKeyFunction; 24] = [
    LayoutKeyFunction::F1,
    LayoutKeyFunction::F2,
    LayoutKeyFunction::F3,
    LayoutKeyFunction::F4,
    LayoutKeyFunction::F5,
    LayoutKeyFunction::F6,
    LayoutKeyFunction::F7,
    LayoutKeyFunction::F8,
    LayoutKeyFunction::F9,
    LayoutKeyFunction::F10,
    LayoutKeyFunction::F11,
    LayoutKeyFunction::F12,
    LayoutKeyFunction::F13,
    LayoutKeyFunction::F14,
    LayoutKeyFunction::F15,
    LayoutKeyFunction::F16,
    LayoutKeyFunction::F17,
    LayoutKeyFunction::F18,
    LayoutKeyFunction::F19,
    LayoutKeyFunction::F20,
    LayoutKeyFunction::F21,
    LayoutKeyFunction::F22,
    LayoutKeyFunction::F23,
    LayoutKeyFunction::F24,
];

/// Returns the function of the function key at `offset` from F1.
fn function_key(offset: u32) -> LayoutKeyFunction {
    FUNCTION_KEYS
        .get(offset as usize)
        .copied()
        .unwrap_or(LayoutKeyFunction::UNKNOWN)
}
