// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/keycodes/keysym_to_unicode.h` and `.cc`: the lookup from
//! an X keysym to a Unicode character of the Basic Multilingual Plane.
//!
//! The keysym values are those of the `XK_` names in the X11 `keysymdef.h`
//! header, in the order of the C++ table.

use std::collections::HashMap;
use std::sync::OnceLock;

/// `KeysymToUnicode` in the C++ source: one row of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeysymToUnicodeEntry {
    pub keysym: u32,
    pub unicode: u16,
}

/// `g_keysym_to_unicode_table`.
const KEYSYM_TO_UNICODE_TABLE: [KeysymToUnicodeEntry; 733] = [
    KeysymToUnicodeEntry {
        keysym: 0x0000ff08,
        unicode: 0x0008,
    }, // XK_BackSpace
    KeysymToUnicodeEntry {
        keysym: 0x0000ff09,
        unicode: 0x0009,
    }, // XK_Tab
    KeysymToUnicodeEntry {
        keysym: 0x0000ff0a,
        unicode: 0x000a,
    }, // XK_Linefeed
    KeysymToUnicodeEntry {
        keysym: 0x0000ff0b,
        unicode: 0x000b,
    }, // XK_Clear
    KeysymToUnicodeEntry {
        keysym: 0x0000ff0d,
        unicode: 0x000d,
    }, // XK_Return
    KeysymToUnicodeEntry {
        keysym: 0x0000ff1b,
        unicode: 0x001b,
    }, // XK_Escape
    KeysymToUnicodeEntry {
        keysym: 0x0000ffff,
        unicode: 0x007f,
    }, // XK_Delete
    KeysymToUnicodeEntry {
        keysym: 0x0000ff80,
        unicode: 0x0020,
    }, // XK_KP_Space
    KeysymToUnicodeEntry {
        keysym: 0x0000ff89,
        unicode: 0x0009,
    }, // XK_KP_Tab
    KeysymToUnicodeEntry {
        keysym: 0x0000ff8d,
        unicode: 0x000d,
    }, // XK_KP_Enter
    KeysymToUnicodeEntry {
        keysym: 0x0000ffbd,
        unicode: 0x003d,
    }, // XK_KP_Equal
    KeysymToUnicodeEntry {
        keysym: 0x0000ffaa,
        unicode: 0x002a,
    }, // XK_KP_Multiply
    KeysymToUnicodeEntry {
        keysym: 0x0000ffab,
        unicode: 0x002b,
    }, // XK_KP_Add
    KeysymToUnicodeEntry {
        keysym: 0x0000ffac,
        unicode: 0x002c,
    }, // XK_KP_Separator
    KeysymToUnicodeEntry {
        keysym: 0x0000ffad,
        unicode: 0x002d,
    }, // XK_KP_Subtract
    KeysymToUnicodeEntry {
        keysym: 0x0000ffae,
        unicode: 0x002e,
    }, // XK_KP_Decimal
    KeysymToUnicodeEntry {
        keysym: 0x0000ffaf,
        unicode: 0x002f,
    }, // XK_KP_Divide
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb0,
        unicode: 0x0030,
    }, // XK_KP_0
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb1,
        unicode: 0x0031,
    }, // XK_KP_1
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb2,
        unicode: 0x0032,
    }, // XK_KP_2
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb3,
        unicode: 0x0033,
    }, // XK_KP_3
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb4,
        unicode: 0x0034,
    }, // XK_KP_4
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb5,
        unicode: 0x0035,
    }, // XK_KP_5
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb6,
        unicode: 0x0036,
    }, // XK_KP_6
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb7,
        unicode: 0x0037,
    }, // XK_KP_7
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb8,
        unicode: 0x0038,
    }, // XK_KP_8
    KeysymToUnicodeEntry {
        keysym: 0x0000ffb9,
        unicode: 0x0039,
    }, // XK_KP_9
    KeysymToUnicodeEntry {
        keysym: 0x000001a1,
        unicode: 0x0104,
    }, // XK_Aogonek
    KeysymToUnicodeEntry {
        keysym: 0x000001a2,
        unicode: 0x02d8,
    }, // XK_breve
    KeysymToUnicodeEntry {
        keysym: 0x000001a3,
        unicode: 0x0141,
    }, // XK_Lstroke
    KeysymToUnicodeEntry {
        keysym: 0x000001a5,
        unicode: 0x013d,
    }, // XK_Lcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001a6,
        unicode: 0x015a,
    }, // XK_Sacute
    KeysymToUnicodeEntry {
        keysym: 0x000001a9,
        unicode: 0x0160,
    }, // XK_Scaron
    KeysymToUnicodeEntry {
        keysym: 0x000001aa,
        unicode: 0x015e,
    }, // XK_Scedilla
    KeysymToUnicodeEntry {
        keysym: 0x000001ab,
        unicode: 0x0164,
    }, // XK_Tcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001ac,
        unicode: 0x0179,
    }, // XK_Zacute
    KeysymToUnicodeEntry {
        keysym: 0x000001ae,
        unicode: 0x017d,
    }, // XK_Zcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001af,
        unicode: 0x017b,
    }, // XK_Zabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000001b1,
        unicode: 0x0105,
    }, // XK_aogonek
    KeysymToUnicodeEntry {
        keysym: 0x000001b2,
        unicode: 0x02db,
    }, // XK_ogonek
    KeysymToUnicodeEntry {
        keysym: 0x000001b3,
        unicode: 0x0142,
    }, // XK_lstroke
    KeysymToUnicodeEntry {
        keysym: 0x000001b5,
        unicode: 0x013e,
    }, // XK_lcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001b6,
        unicode: 0x015b,
    }, // XK_sacute
    KeysymToUnicodeEntry {
        keysym: 0x000001b7,
        unicode: 0x02c7,
    }, // XK_caron
    KeysymToUnicodeEntry {
        keysym: 0x000001b9,
        unicode: 0x0161,
    }, // XK_scaron
    KeysymToUnicodeEntry {
        keysym: 0x000001ba,
        unicode: 0x015f,
    }, // XK_scedilla
    KeysymToUnicodeEntry {
        keysym: 0x000001bb,
        unicode: 0x0165,
    }, // XK_tcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001bc,
        unicode: 0x017a,
    }, // XK_zacute
    KeysymToUnicodeEntry {
        keysym: 0x000001bd,
        unicode: 0x02dd,
    }, // XK_doubleacute
    KeysymToUnicodeEntry {
        keysym: 0x000001be,
        unicode: 0x017e,
    }, // XK_zcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001bf,
        unicode: 0x017c,
    }, // XK_zabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000001c0,
        unicode: 0x0154,
    }, // XK_Racute
    KeysymToUnicodeEntry {
        keysym: 0x000001c3,
        unicode: 0x0102,
    }, // XK_Abreve
    KeysymToUnicodeEntry {
        keysym: 0x000001c5,
        unicode: 0x0139,
    }, // XK_Lacute
    KeysymToUnicodeEntry {
        keysym: 0x000001c6,
        unicode: 0x0106,
    }, // XK_Cacute
    KeysymToUnicodeEntry {
        keysym: 0x000001c8,
        unicode: 0x010c,
    }, // XK_Ccaron
    KeysymToUnicodeEntry {
        keysym: 0x000001ca,
        unicode: 0x0118,
    }, // XK_Eogonek
    KeysymToUnicodeEntry {
        keysym: 0x000001cc,
        unicode: 0x011a,
    }, // XK_Ecaron
    KeysymToUnicodeEntry {
        keysym: 0x000001cf,
        unicode: 0x010e,
    }, // XK_Dcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001d0,
        unicode: 0x0110,
    }, // XK_Dstroke
    KeysymToUnicodeEntry {
        keysym: 0x000001d1,
        unicode: 0x0143,
    }, // XK_Nacute
    KeysymToUnicodeEntry {
        keysym: 0x000001d2,
        unicode: 0x0147,
    }, // XK_Ncaron
    KeysymToUnicodeEntry {
        keysym: 0x000001d5,
        unicode: 0x0150,
    }, // XK_Odoubleacute
    KeysymToUnicodeEntry {
        keysym: 0x000001d8,
        unicode: 0x0158,
    }, // XK_Rcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001d9,
        unicode: 0x016e,
    }, // XK_Uring
    KeysymToUnicodeEntry {
        keysym: 0x000001db,
        unicode: 0x0170,
    }, // XK_Udoubleacute
    KeysymToUnicodeEntry {
        keysym: 0x000001de,
        unicode: 0x0162,
    }, // XK_Tcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000001e0,
        unicode: 0x0155,
    }, // XK_racute
    KeysymToUnicodeEntry {
        keysym: 0x000001e3,
        unicode: 0x0103,
    }, // XK_abreve
    KeysymToUnicodeEntry {
        keysym: 0x000001e5,
        unicode: 0x013a,
    }, // XK_lacute
    KeysymToUnicodeEntry {
        keysym: 0x000001e6,
        unicode: 0x0107,
    }, // XK_cacute
    KeysymToUnicodeEntry {
        keysym: 0x000001e8,
        unicode: 0x010d,
    }, // XK_ccaron
    KeysymToUnicodeEntry {
        keysym: 0x000001ea,
        unicode: 0x0119,
    }, // XK_eogonek
    KeysymToUnicodeEntry {
        keysym: 0x000001ec,
        unicode: 0x011b,
    }, // XK_ecaron
    KeysymToUnicodeEntry {
        keysym: 0x000001ef,
        unicode: 0x010f,
    }, // XK_dcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001f0,
        unicode: 0x0111,
    }, // XK_dstroke
    KeysymToUnicodeEntry {
        keysym: 0x000001f1,
        unicode: 0x0144,
    }, // XK_nacute
    KeysymToUnicodeEntry {
        keysym: 0x000001f2,
        unicode: 0x0148,
    }, // XK_ncaron
    KeysymToUnicodeEntry {
        keysym: 0x000001f5,
        unicode: 0x0151,
    }, // XK_odoubleacute
    KeysymToUnicodeEntry {
        keysym: 0x000001f8,
        unicode: 0x0159,
    }, // XK_rcaron
    KeysymToUnicodeEntry {
        keysym: 0x000001f9,
        unicode: 0x016f,
    }, // XK_uring
    KeysymToUnicodeEntry {
        keysym: 0x000001fb,
        unicode: 0x0171,
    }, // XK_udoubleacute
    KeysymToUnicodeEntry {
        keysym: 0x000001fe,
        unicode: 0x0163,
    }, // XK_tcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000001ff,
        unicode: 0x02d9,
    }, // XK_abovedot
    KeysymToUnicodeEntry {
        keysym: 0x000002a1,
        unicode: 0x0126,
    }, // XK_Hstroke
    KeysymToUnicodeEntry {
        keysym: 0x000002a6,
        unicode: 0x0124,
    }, // XK_Hcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002a9,
        unicode: 0x0130,
    }, // XK_Iabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000002ab,
        unicode: 0x011e,
    }, // XK_Gbreve
    KeysymToUnicodeEntry {
        keysym: 0x000002ac,
        unicode: 0x0134,
    }, // XK_Jcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002b1,
        unicode: 0x0127,
    }, // XK_hstroke
    KeysymToUnicodeEntry {
        keysym: 0x000002b6,
        unicode: 0x0125,
    }, // XK_hcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002b9,
        unicode: 0x0131,
    }, // XK_idotless
    KeysymToUnicodeEntry {
        keysym: 0x000002bb,
        unicode: 0x011f,
    }, // XK_gbreve
    KeysymToUnicodeEntry {
        keysym: 0x000002bc,
        unicode: 0x0135,
    }, // XK_jcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002c5,
        unicode: 0x010a,
    }, // XK_Cabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000002c6,
        unicode: 0x0108,
    }, // XK_Ccircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002d5,
        unicode: 0x0120,
    }, // XK_Gabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000002d8,
        unicode: 0x011c,
    }, // XK_Gcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002dd,
        unicode: 0x016c,
    }, // XK_Ubreve
    KeysymToUnicodeEntry {
        keysym: 0x000002de,
        unicode: 0x015c,
    }, // XK_Scircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002e5,
        unicode: 0x010b,
    }, // XK_cabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000002e6,
        unicode: 0x0109,
    }, // XK_ccircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002f5,
        unicode: 0x0121,
    }, // XK_gabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000002f8,
        unicode: 0x011d,
    }, // XK_gcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000002fd,
        unicode: 0x016d,
    }, // XK_ubreve
    KeysymToUnicodeEntry {
        keysym: 0x000002fe,
        unicode: 0x015d,
    }, // XK_scircumflex
    KeysymToUnicodeEntry {
        keysym: 0x000003a2,
        unicode: 0x0138,
    }, // XK_kra
    KeysymToUnicodeEntry {
        keysym: 0x000003a3,
        unicode: 0x0156,
    }, // XK_Rcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003a5,
        unicode: 0x0128,
    }, // XK_Itilde
    KeysymToUnicodeEntry {
        keysym: 0x000003a6,
        unicode: 0x013b,
    }, // XK_Lcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003aa,
        unicode: 0x0112,
    }, // XK_Emacron
    KeysymToUnicodeEntry {
        keysym: 0x000003ab,
        unicode: 0x0122,
    }, // XK_Gcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003ac,
        unicode: 0x0166,
    }, // XK_Tslash
    KeysymToUnicodeEntry {
        keysym: 0x000003b3,
        unicode: 0x0157,
    }, // XK_rcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003b5,
        unicode: 0x0129,
    }, // XK_itilde
    KeysymToUnicodeEntry {
        keysym: 0x000003b6,
        unicode: 0x013c,
    }, // XK_lcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003ba,
        unicode: 0x0113,
    }, // XK_emacron
    KeysymToUnicodeEntry {
        keysym: 0x000003bb,
        unicode: 0x0123,
    }, // XK_gcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003bc,
        unicode: 0x0167,
    }, // XK_tslash
    KeysymToUnicodeEntry {
        keysym: 0x000003bd,
        unicode: 0x014a,
    }, // XK_ENG
    KeysymToUnicodeEntry {
        keysym: 0x000003bf,
        unicode: 0x014b,
    }, // XK_eng
    KeysymToUnicodeEntry {
        keysym: 0x000003c0,
        unicode: 0x0100,
    }, // XK_Amacron
    KeysymToUnicodeEntry {
        keysym: 0x000003c7,
        unicode: 0x012e,
    }, // XK_Iogonek
    KeysymToUnicodeEntry {
        keysym: 0x000003cc,
        unicode: 0x0116,
    }, // XK_Eabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000003cf,
        unicode: 0x012a,
    }, // XK_Imacron
    KeysymToUnicodeEntry {
        keysym: 0x000003d1,
        unicode: 0x0145,
    }, // XK_Ncedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003d2,
        unicode: 0x014c,
    }, // XK_Omacron
    KeysymToUnicodeEntry {
        keysym: 0x000003d3,
        unicode: 0x0136,
    }, // XK_Kcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003d9,
        unicode: 0x0172,
    }, // XK_Uogonek
    KeysymToUnicodeEntry {
        keysym: 0x000003dd,
        unicode: 0x0168,
    }, // XK_Utilde
    KeysymToUnicodeEntry {
        keysym: 0x000003de,
        unicode: 0x016a,
    }, // XK_Umacron
    KeysymToUnicodeEntry {
        keysym: 0x000003e0,
        unicode: 0x0101,
    }, // XK_amacron
    KeysymToUnicodeEntry {
        keysym: 0x000003e7,
        unicode: 0x012f,
    }, // XK_iogonek
    KeysymToUnicodeEntry {
        keysym: 0x000003ec,
        unicode: 0x0117,
    }, // XK_eabovedot
    KeysymToUnicodeEntry {
        keysym: 0x000003ef,
        unicode: 0x012b,
    }, // XK_imacron
    KeysymToUnicodeEntry {
        keysym: 0x000003f1,
        unicode: 0x0146,
    }, // XK_ncedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003f2,
        unicode: 0x014d,
    }, // XK_omacron
    KeysymToUnicodeEntry {
        keysym: 0x000003f3,
        unicode: 0x0137,
    }, // XK_kcedilla
    KeysymToUnicodeEntry {
        keysym: 0x000003f9,
        unicode: 0x0173,
    }, // XK_uogonek
    KeysymToUnicodeEntry {
        keysym: 0x000003fd,
        unicode: 0x0169,
    }, // XK_utilde
    KeysymToUnicodeEntry {
        keysym: 0x000003fe,
        unicode: 0x016b,
    }, // XK_umacron
    KeysymToUnicodeEntry {
        keysym: 0x000013bc,
        unicode: 0x0152,
    }, // XK_OE
    KeysymToUnicodeEntry {
        keysym: 0x000013bd,
        unicode: 0x0153,
    }, // XK_oe
    KeysymToUnicodeEntry {
        keysym: 0x000013be,
        unicode: 0x0178,
    }, // XK_Ydiaeresis
    KeysymToUnicodeEntry {
        keysym: 0x0000047e,
        unicode: 0x203e,
    }, // XK_overline
    KeysymToUnicodeEntry {
        keysym: 0x000004a1,
        unicode: 0x3002,
    }, // XK_kana_fullstop
    KeysymToUnicodeEntry {
        keysym: 0x000004a2,
        unicode: 0x300c,
    }, // XK_kana_openingbracket
    KeysymToUnicodeEntry {
        keysym: 0x000004a3,
        unicode: 0x300d,
    }, // XK_kana_closingbracket
    KeysymToUnicodeEntry {
        keysym: 0x000004a4,
        unicode: 0x3001,
    }, // XK_kana_comma
    KeysymToUnicodeEntry {
        keysym: 0x000004a5,
        unicode: 0x30fb,
    }, // XK_kana_conjunctive
    KeysymToUnicodeEntry {
        keysym: 0x000004a6,
        unicode: 0x30f2,
    }, // XK_kana_WO
    KeysymToUnicodeEntry {
        keysym: 0x000004a7,
        unicode: 0x30a1,
    }, // XK_kana_a
    KeysymToUnicodeEntry {
        keysym: 0x000004a8,
        unicode: 0x30a3,
    }, // XK_kana_i
    KeysymToUnicodeEntry {
        keysym: 0x000004a9,
        unicode: 0x30a5,
    }, // XK_kana_u
    KeysymToUnicodeEntry {
        keysym: 0x000004aa,
        unicode: 0x30a7,
    }, // XK_kana_e
    KeysymToUnicodeEntry {
        keysym: 0x000004ab,
        unicode: 0x30a9,
    }, // XK_kana_o
    KeysymToUnicodeEntry {
        keysym: 0x000004ac,
        unicode: 0x30e3,
    }, // XK_kana_ya
    KeysymToUnicodeEntry {
        keysym: 0x000004ad,
        unicode: 0x30e5,
    }, // XK_kana_yu
    KeysymToUnicodeEntry {
        keysym: 0x000004ae,
        unicode: 0x30e7,
    }, // XK_kana_yo
    KeysymToUnicodeEntry {
        keysym: 0x000004af,
        unicode: 0x30c3,
    }, // XK_kana_tsu
    KeysymToUnicodeEntry {
        keysym: 0x000004b0,
        unicode: 0x30fc,
    }, // XK_prolongedsound
    KeysymToUnicodeEntry {
        keysym: 0x000004b1,
        unicode: 0x30a2,
    }, // XK_kana_A
    KeysymToUnicodeEntry {
        keysym: 0x000004b2,
        unicode: 0x30a4,
    }, // XK_kana_I
    KeysymToUnicodeEntry {
        keysym: 0x000004b3,
        unicode: 0x30a6,
    }, // XK_kana_U
    KeysymToUnicodeEntry {
        keysym: 0x000004b4,
        unicode: 0x30a8,
    }, // XK_kana_E
    KeysymToUnicodeEntry {
        keysym: 0x000004b5,
        unicode: 0x30aa,
    }, // XK_kana_O
    KeysymToUnicodeEntry {
        keysym: 0x000004b6,
        unicode: 0x30ab,
    }, // XK_kana_KA
    KeysymToUnicodeEntry {
        keysym: 0x000004b7,
        unicode: 0x30ad,
    }, // XK_kana_KI
    KeysymToUnicodeEntry {
        keysym: 0x000004b8,
        unicode: 0x30af,
    }, // XK_kana_KU
    KeysymToUnicodeEntry {
        keysym: 0x000004b9,
        unicode: 0x30b1,
    }, // XK_kana_KE
    KeysymToUnicodeEntry {
        keysym: 0x000004ba,
        unicode: 0x30b3,
    }, // XK_kana_KO
    KeysymToUnicodeEntry {
        keysym: 0x000004bb,
        unicode: 0x30b5,
    }, // XK_kana_SA
    KeysymToUnicodeEntry {
        keysym: 0x000004bc,
        unicode: 0x30b7,
    }, // XK_kana_SHI
    KeysymToUnicodeEntry {
        keysym: 0x000004bd,
        unicode: 0x30b9,
    }, // XK_kana_SU
    KeysymToUnicodeEntry {
        keysym: 0x000004be,
        unicode: 0x30bb,
    }, // XK_kana_SE
    KeysymToUnicodeEntry {
        keysym: 0x000004bf,
        unicode: 0x30bd,
    }, // XK_kana_SO
    KeysymToUnicodeEntry {
        keysym: 0x000004c0,
        unicode: 0x30bf,
    }, // XK_kana_TA
    KeysymToUnicodeEntry {
        keysym: 0x000004c1,
        unicode: 0x30c1,
    }, // XK_kana_CHI
    KeysymToUnicodeEntry {
        keysym: 0x000004c2,
        unicode: 0x30c4,
    }, // XK_kana_TSU
    KeysymToUnicodeEntry {
        keysym: 0x000004c3,
        unicode: 0x30c6,
    }, // XK_kana_TE
    KeysymToUnicodeEntry {
        keysym: 0x000004c4,
        unicode: 0x30c8,
    }, // XK_kana_TO
    KeysymToUnicodeEntry {
        keysym: 0x000004c5,
        unicode: 0x30ca,
    }, // XK_kana_NA
    KeysymToUnicodeEntry {
        keysym: 0x000004c6,
        unicode: 0x30cb,
    }, // XK_kana_NI
    KeysymToUnicodeEntry {
        keysym: 0x000004c7,
        unicode: 0x30cc,
    }, // XK_kana_NU
    KeysymToUnicodeEntry {
        keysym: 0x000004c8,
        unicode: 0x30cd,
    }, // XK_kana_NE
    KeysymToUnicodeEntry {
        keysym: 0x000004c9,
        unicode: 0x30ce,
    }, // XK_kana_NO
    KeysymToUnicodeEntry {
        keysym: 0x000004ca,
        unicode: 0x30cf,
    }, // XK_kana_HA
    KeysymToUnicodeEntry {
        keysym: 0x000004cb,
        unicode: 0x30d2,
    }, // XK_kana_HI
    KeysymToUnicodeEntry {
        keysym: 0x000004cc,
        unicode: 0x30d5,
    }, // XK_kana_FU
    KeysymToUnicodeEntry {
        keysym: 0x000004cd,
        unicode: 0x30d8,
    }, // XK_kana_HE
    KeysymToUnicodeEntry {
        keysym: 0x000004ce,
        unicode: 0x30db,
    }, // XK_kana_HO
    KeysymToUnicodeEntry {
        keysym: 0x000004cf,
        unicode: 0x30de,
    }, // XK_kana_MA
    KeysymToUnicodeEntry {
        keysym: 0x000004d0,
        unicode: 0x30df,
    }, // XK_kana_MI
    KeysymToUnicodeEntry {
        keysym: 0x000004d1,
        unicode: 0x30e0,
    }, // XK_kana_MU
    KeysymToUnicodeEntry {
        keysym: 0x000004d2,
        unicode: 0x30e1,
    }, // XK_kana_ME
    KeysymToUnicodeEntry {
        keysym: 0x000004d3,
        unicode: 0x30e2,
    }, // XK_kana_MO
    KeysymToUnicodeEntry {
        keysym: 0x000004d4,
        unicode: 0x30e4,
    }, // XK_kana_YA
    KeysymToUnicodeEntry {
        keysym: 0x000004d5,
        unicode: 0x30e6,
    }, // XK_kana_YU
    KeysymToUnicodeEntry {
        keysym: 0x000004d6,
        unicode: 0x30e8,
    }, // XK_kana_YO
    KeysymToUnicodeEntry {
        keysym: 0x000004d7,
        unicode: 0x30e9,
    }, // XK_kana_RA
    KeysymToUnicodeEntry {
        keysym: 0x000004d8,
        unicode: 0x30ea,
    }, // XK_kana_RI
    KeysymToUnicodeEntry {
        keysym: 0x000004d9,
        unicode: 0x30eb,
    }, // XK_kana_RU
    KeysymToUnicodeEntry {
        keysym: 0x000004da,
        unicode: 0x30ec,
    }, // XK_kana_RE
    KeysymToUnicodeEntry {
        keysym: 0x000004db,
        unicode: 0x30ed,
    }, // XK_kana_RO
    KeysymToUnicodeEntry {
        keysym: 0x000004dc,
        unicode: 0x30ef,
    }, // XK_kana_WA
    KeysymToUnicodeEntry {
        keysym: 0x000004dd,
        unicode: 0x30f3,
    }, // XK_kana_N
    KeysymToUnicodeEntry {
        keysym: 0x000004de,
        unicode: 0x309b,
    }, // XK_voicedsound
    KeysymToUnicodeEntry {
        keysym: 0x000004df,
        unicode: 0x309c,
    }, // XK_semivoicedsound
    KeysymToUnicodeEntry {
        keysym: 0x000005ac,
        unicode: 0x060c,
    }, // XK_Arabic_comma
    KeysymToUnicodeEntry {
        keysym: 0x000005bb,
        unicode: 0x061b,
    }, // XK_Arabic_semicolon
    KeysymToUnicodeEntry {
        keysym: 0x000005bf,
        unicode: 0x061f,
    }, // XK_Arabic_question_mark
    KeysymToUnicodeEntry {
        keysym: 0x000005c1,
        unicode: 0x0621,
    }, // XK_Arabic_hamza
    KeysymToUnicodeEntry {
        keysym: 0x000005c2,
        unicode: 0x0622,
    }, // XK_Arabic_maddaonalef
    KeysymToUnicodeEntry {
        keysym: 0x000005c3,
        unicode: 0x0623,
    }, // XK_Arabic_hamzaonalef
    KeysymToUnicodeEntry {
        keysym: 0x000005c4,
        unicode: 0x0624,
    }, // XK_Arabic_hamzaonwaw
    KeysymToUnicodeEntry {
        keysym: 0x000005c5,
        unicode: 0x0625,
    }, // XK_Arabic_hamzaunderalef
    KeysymToUnicodeEntry {
        keysym: 0x000005c6,
        unicode: 0x0626,
    }, // XK_Arabic_hamzaonyeh
    KeysymToUnicodeEntry {
        keysym: 0x000005c7,
        unicode: 0x0627,
    }, // XK_Arabic_alef
    KeysymToUnicodeEntry {
        keysym: 0x000005c8,
        unicode: 0x0628,
    }, // XK_Arabic_beh
    KeysymToUnicodeEntry {
        keysym: 0x000005c9,
        unicode: 0x0629,
    }, // XK_Arabic_tehmarbuta
    KeysymToUnicodeEntry {
        keysym: 0x000005ca,
        unicode: 0x062a,
    }, // XK_Arabic_teh
    KeysymToUnicodeEntry {
        keysym: 0x000005cb,
        unicode: 0x062b,
    }, // XK_Arabic_theh
    KeysymToUnicodeEntry {
        keysym: 0x000005cc,
        unicode: 0x062c,
    }, // XK_Arabic_jeem
    KeysymToUnicodeEntry {
        keysym: 0x000005cd,
        unicode: 0x062d,
    }, // XK_Arabic_hah
    KeysymToUnicodeEntry {
        keysym: 0x000005ce,
        unicode: 0x062e,
    }, // XK_Arabic_khah
    KeysymToUnicodeEntry {
        keysym: 0x000005cf,
        unicode: 0x062f,
    }, // XK_Arabic_dal
    KeysymToUnicodeEntry {
        keysym: 0x000005d0,
        unicode: 0x0630,
    }, // XK_Arabic_thal
    KeysymToUnicodeEntry {
        keysym: 0x000005d1,
        unicode: 0x0631,
    }, // XK_Arabic_ra
    KeysymToUnicodeEntry {
        keysym: 0x000005d2,
        unicode: 0x0632,
    }, // XK_Arabic_zain
    KeysymToUnicodeEntry {
        keysym: 0x000005d3,
        unicode: 0x0633,
    }, // XK_Arabic_seen
    KeysymToUnicodeEntry {
        keysym: 0x000005d4,
        unicode: 0x0634,
    }, // XK_Arabic_sheen
    KeysymToUnicodeEntry {
        keysym: 0x000005d5,
        unicode: 0x0635,
    }, // XK_Arabic_sad
    KeysymToUnicodeEntry {
        keysym: 0x000005d6,
        unicode: 0x0636,
    }, // XK_Arabic_dad
    KeysymToUnicodeEntry {
        keysym: 0x000005d7,
        unicode: 0x0637,
    }, // XK_Arabic_tah
    KeysymToUnicodeEntry {
        keysym: 0x000005d8,
        unicode: 0x0638,
    }, // XK_Arabic_zah
    KeysymToUnicodeEntry {
        keysym: 0x000005d9,
        unicode: 0x0639,
    }, // XK_Arabic_ain
    KeysymToUnicodeEntry {
        keysym: 0x000005da,
        unicode: 0x063a,
    }, // XK_Arabic_ghain
    KeysymToUnicodeEntry {
        keysym: 0x000005e0,
        unicode: 0x0640,
    }, // XK_Arabic_tatweel
    KeysymToUnicodeEntry {
        keysym: 0x000005e1,
        unicode: 0x0641,
    }, // XK_Arabic_feh
    KeysymToUnicodeEntry {
        keysym: 0x000005e2,
        unicode: 0x0642,
    }, // XK_Arabic_qaf
    KeysymToUnicodeEntry {
        keysym: 0x000005e3,
        unicode: 0x0643,
    }, // XK_Arabic_kaf
    KeysymToUnicodeEntry {
        keysym: 0x000005e4,
        unicode: 0x0644,
    }, // XK_Arabic_lam
    KeysymToUnicodeEntry {
        keysym: 0x000005e5,
        unicode: 0x0645,
    }, // XK_Arabic_meem
    KeysymToUnicodeEntry {
        keysym: 0x000005e6,
        unicode: 0x0646,
    }, // XK_Arabic_noon
    KeysymToUnicodeEntry {
        keysym: 0x000005e7,
        unicode: 0x0647,
    }, // XK_Arabic_ha
    KeysymToUnicodeEntry {
        keysym: 0x000005e8,
        unicode: 0x0648,
    }, // XK_Arabic_waw
    KeysymToUnicodeEntry {
        keysym: 0x000005e9,
        unicode: 0x0649,
    }, // XK_Arabic_alefmaksura
    KeysymToUnicodeEntry {
        keysym: 0x000005ea,
        unicode: 0x064a,
    }, // XK_Arabic_yeh
    KeysymToUnicodeEntry {
        keysym: 0x000005eb,
        unicode: 0x064b,
    }, // XK_Arabic_fathatan
    KeysymToUnicodeEntry {
        keysym: 0x000005ec,
        unicode: 0x064c,
    }, // XK_Arabic_dammatan
    KeysymToUnicodeEntry {
        keysym: 0x000005ed,
        unicode: 0x064d,
    }, // XK_Arabic_kasratan
    KeysymToUnicodeEntry {
        keysym: 0x000005ee,
        unicode: 0x064e,
    }, // XK_Arabic_fatha
    KeysymToUnicodeEntry {
        keysym: 0x000005ef,
        unicode: 0x064f,
    }, // XK_Arabic_damma
    KeysymToUnicodeEntry {
        keysym: 0x000005f0,
        unicode: 0x0650,
    }, // XK_Arabic_kasra
    KeysymToUnicodeEntry {
        keysym: 0x000005f1,
        unicode: 0x0651,
    }, // XK_Arabic_shadda
    KeysymToUnicodeEntry {
        keysym: 0x000005f2,
        unicode: 0x0652,
    }, // XK_Arabic_sukun
    KeysymToUnicodeEntry {
        keysym: 0x000006a1,
        unicode: 0x0452,
    }, // XK_Serbian_dje
    KeysymToUnicodeEntry {
        keysym: 0x000006a2,
        unicode: 0x0453,
    }, // XK_Macedonia_gje
    KeysymToUnicodeEntry {
        keysym: 0x000006a3,
        unicode: 0x0451,
    }, // XK_Cyrillic_io
    KeysymToUnicodeEntry {
        keysym: 0x000006a4,
        unicode: 0x0454,
    }, // XK_Ukrainian_ie
    KeysymToUnicodeEntry {
        keysym: 0x000006a5,
        unicode: 0x0455,
    }, // XK_Macedonia_dse
    KeysymToUnicodeEntry {
        keysym: 0x000006a6,
        unicode: 0x0456,
    }, // XK_Ukrainian_i
    KeysymToUnicodeEntry {
        keysym: 0x000006a7,
        unicode: 0x0457,
    }, // XK_Ukrainian_yi
    KeysymToUnicodeEntry {
        keysym: 0x000006a8,
        unicode: 0x0458,
    }, // XK_Cyrillic_je
    KeysymToUnicodeEntry {
        keysym: 0x000006a9,
        unicode: 0x0459,
    }, // XK_Cyrillic_lje
    KeysymToUnicodeEntry {
        keysym: 0x000006aa,
        unicode: 0x045a,
    }, // XK_Cyrillic_nje
    KeysymToUnicodeEntry {
        keysym: 0x000006ab,
        unicode: 0x045b,
    }, // XK_Serbian_tshe
    KeysymToUnicodeEntry {
        keysym: 0x000006ac,
        unicode: 0x045c,
    }, // XK_Macedonia_kje
    KeysymToUnicodeEntry {
        keysym: 0x000006ad,
        unicode: 0x0491,
    }, // XK_Ukrainian_ghe_with_upturn
    KeysymToUnicodeEntry {
        keysym: 0x000006ae,
        unicode: 0x045e,
    }, // XK_Byelorussian_shortu
    KeysymToUnicodeEntry {
        keysym: 0x000006af,
        unicode: 0x045f,
    }, // XK_Cyrillic_dzhe
    KeysymToUnicodeEntry {
        keysym: 0x000006b0,
        unicode: 0x2116,
    }, // XK_numerosign
    KeysymToUnicodeEntry {
        keysym: 0x000006b1,
        unicode: 0x0402,
    }, // XK_Serbian_DJE
    KeysymToUnicodeEntry {
        keysym: 0x000006b2,
        unicode: 0x0403,
    }, // XK_Macedonia_GJE
    KeysymToUnicodeEntry {
        keysym: 0x000006b3,
        unicode: 0x0401,
    }, // XK_Cyrillic_IO
    KeysymToUnicodeEntry {
        keysym: 0x000006b4,
        unicode: 0x0404,
    }, // XK_Ukrainian_IE
    KeysymToUnicodeEntry {
        keysym: 0x000006b5,
        unicode: 0x0405,
    }, // XK_Macedonia_DSE
    KeysymToUnicodeEntry {
        keysym: 0x000006b6,
        unicode: 0x0406,
    }, // XK_Ukrainian_I
    KeysymToUnicodeEntry {
        keysym: 0x000006b7,
        unicode: 0x0407,
    }, // XK_Ukrainian_YI
    KeysymToUnicodeEntry {
        keysym: 0x000006b8,
        unicode: 0x0408,
    }, // XK_Cyrillic_JE
    KeysymToUnicodeEntry {
        keysym: 0x000006b9,
        unicode: 0x0409,
    }, // XK_Cyrillic_LJE
    KeysymToUnicodeEntry {
        keysym: 0x000006ba,
        unicode: 0x040a,
    }, // XK_Cyrillic_NJE
    KeysymToUnicodeEntry {
        keysym: 0x000006bb,
        unicode: 0x040b,
    }, // XK_Serbian_TSHE
    KeysymToUnicodeEntry {
        keysym: 0x000006bc,
        unicode: 0x040c,
    }, // XK_Macedonia_KJE
    KeysymToUnicodeEntry {
        keysym: 0x000006bd,
        unicode: 0x0490,
    }, // XK_Ukrainian_GHE_WITH_UPTURN
    KeysymToUnicodeEntry {
        keysym: 0x000006be,
        unicode: 0x040e,
    }, // XK_Byelorussian_SHORTU
    KeysymToUnicodeEntry {
        keysym: 0x000006bf,
        unicode: 0x040f,
    }, // XK_Cyrillic_DZHE
    KeysymToUnicodeEntry {
        keysym: 0x000006c0,
        unicode: 0x044e,
    }, // XK_Cyrillic_yu
    KeysymToUnicodeEntry {
        keysym: 0x000006c1,
        unicode: 0x0430,
    }, // XK_Cyrillic_a
    KeysymToUnicodeEntry {
        keysym: 0x000006c2,
        unicode: 0x0431,
    }, // XK_Cyrillic_be
    KeysymToUnicodeEntry {
        keysym: 0x000006c3,
        unicode: 0x0446,
    }, // XK_Cyrillic_tse
    KeysymToUnicodeEntry {
        keysym: 0x000006c4,
        unicode: 0x0434,
    }, // XK_Cyrillic_de
    KeysymToUnicodeEntry {
        keysym: 0x000006c5,
        unicode: 0x0435,
    }, // XK_Cyrillic_ie
    KeysymToUnicodeEntry {
        keysym: 0x000006c6,
        unicode: 0x0444,
    }, // XK_Cyrillic_ef
    KeysymToUnicodeEntry {
        keysym: 0x000006c7,
        unicode: 0x0433,
    }, // XK_Cyrillic_ghe
    KeysymToUnicodeEntry {
        keysym: 0x000006c8,
        unicode: 0x0445,
    }, // XK_Cyrillic_ha
    KeysymToUnicodeEntry {
        keysym: 0x000006c9,
        unicode: 0x0438,
    }, // XK_Cyrillic_i
    KeysymToUnicodeEntry {
        keysym: 0x000006ca,
        unicode: 0x0439,
    }, // XK_Cyrillic_shorti
    KeysymToUnicodeEntry {
        keysym: 0x000006cb,
        unicode: 0x043a,
    }, // XK_Cyrillic_ka
    KeysymToUnicodeEntry {
        keysym: 0x000006cc,
        unicode: 0x043b,
    }, // XK_Cyrillic_el
    KeysymToUnicodeEntry {
        keysym: 0x000006cd,
        unicode: 0x043c,
    }, // XK_Cyrillic_em
    KeysymToUnicodeEntry {
        keysym: 0x000006ce,
        unicode: 0x043d,
    }, // XK_Cyrillic_en
    KeysymToUnicodeEntry {
        keysym: 0x000006cf,
        unicode: 0x043e,
    }, // XK_Cyrillic_o
    KeysymToUnicodeEntry {
        keysym: 0x000006d0,
        unicode: 0x043f,
    }, // XK_Cyrillic_pe
    KeysymToUnicodeEntry {
        keysym: 0x000006d1,
        unicode: 0x044f,
    }, // XK_Cyrillic_ya
    KeysymToUnicodeEntry {
        keysym: 0x000006d2,
        unicode: 0x0440,
    }, // XK_Cyrillic_er
    KeysymToUnicodeEntry {
        keysym: 0x000006d3,
        unicode: 0x0441,
    }, // XK_Cyrillic_es
    KeysymToUnicodeEntry {
        keysym: 0x000006d4,
        unicode: 0x0442,
    }, // XK_Cyrillic_te
    KeysymToUnicodeEntry {
        keysym: 0x000006d5,
        unicode: 0x0443,
    }, // XK_Cyrillic_u
    KeysymToUnicodeEntry {
        keysym: 0x000006d6,
        unicode: 0x0436,
    }, // XK_Cyrillic_zhe
    KeysymToUnicodeEntry {
        keysym: 0x000006d7,
        unicode: 0x0432,
    }, // XK_Cyrillic_ve
    KeysymToUnicodeEntry {
        keysym: 0x000006d8,
        unicode: 0x044c,
    }, // XK_Cyrillic_softsign
    KeysymToUnicodeEntry {
        keysym: 0x000006d9,
        unicode: 0x044b,
    }, // XK_Cyrillic_yeru
    KeysymToUnicodeEntry {
        keysym: 0x000006da,
        unicode: 0x0437,
    }, // XK_Cyrillic_ze
    KeysymToUnicodeEntry {
        keysym: 0x000006db,
        unicode: 0x0448,
    }, // XK_Cyrillic_sha
    KeysymToUnicodeEntry {
        keysym: 0x000006dc,
        unicode: 0x044d,
    }, // XK_Cyrillic_e
    KeysymToUnicodeEntry {
        keysym: 0x000006dd,
        unicode: 0x0449,
    }, // XK_Cyrillic_shcha
    KeysymToUnicodeEntry {
        keysym: 0x000006de,
        unicode: 0x0447,
    }, // XK_Cyrillic_che
    KeysymToUnicodeEntry {
        keysym: 0x000006df,
        unicode: 0x044a,
    }, // XK_Cyrillic_hardsign
    KeysymToUnicodeEntry {
        keysym: 0x000006e0,
        unicode: 0x042e,
    }, // XK_Cyrillic_YU
    KeysymToUnicodeEntry {
        keysym: 0x000006e1,
        unicode: 0x0410,
    }, // XK_Cyrillic_A
    KeysymToUnicodeEntry {
        keysym: 0x000006e2,
        unicode: 0x0411,
    }, // XK_Cyrillic_BE
    KeysymToUnicodeEntry {
        keysym: 0x000006e3,
        unicode: 0x0426,
    }, // XK_Cyrillic_TSE
    KeysymToUnicodeEntry {
        keysym: 0x000006e4,
        unicode: 0x0414,
    }, // XK_Cyrillic_DE
    KeysymToUnicodeEntry {
        keysym: 0x000006e5,
        unicode: 0x0415,
    }, // XK_Cyrillic_IE
    KeysymToUnicodeEntry {
        keysym: 0x000006e6,
        unicode: 0x0424,
    }, // XK_Cyrillic_EF
    KeysymToUnicodeEntry {
        keysym: 0x000006e7,
        unicode: 0x0413,
    }, // XK_Cyrillic_GHE
    KeysymToUnicodeEntry {
        keysym: 0x000006e8,
        unicode: 0x0425,
    }, // XK_Cyrillic_HA
    KeysymToUnicodeEntry {
        keysym: 0x000006e9,
        unicode: 0x0418,
    }, // XK_Cyrillic_I
    KeysymToUnicodeEntry {
        keysym: 0x000006ea,
        unicode: 0x0419,
    }, // XK_Cyrillic_SHORTI
    KeysymToUnicodeEntry {
        keysym: 0x000006eb,
        unicode: 0x041a,
    }, // XK_Cyrillic_KA
    KeysymToUnicodeEntry {
        keysym: 0x000006ec,
        unicode: 0x041b,
    }, // XK_Cyrillic_EL
    KeysymToUnicodeEntry {
        keysym: 0x000006ed,
        unicode: 0x041c,
    }, // XK_Cyrillic_EM
    KeysymToUnicodeEntry {
        keysym: 0x000006ee,
        unicode: 0x041d,
    }, // XK_Cyrillic_EN
    KeysymToUnicodeEntry {
        keysym: 0x000006ef,
        unicode: 0x041e,
    }, // XK_Cyrillic_O
    KeysymToUnicodeEntry {
        keysym: 0x000006f0,
        unicode: 0x041f,
    }, // XK_Cyrillic_PE
    KeysymToUnicodeEntry {
        keysym: 0x000006f1,
        unicode: 0x042f,
    }, // XK_Cyrillic_YA
    KeysymToUnicodeEntry {
        keysym: 0x000006f2,
        unicode: 0x0420,
    }, // XK_Cyrillic_ER
    KeysymToUnicodeEntry {
        keysym: 0x000006f3,
        unicode: 0x0421,
    }, // XK_Cyrillic_ES
    KeysymToUnicodeEntry {
        keysym: 0x000006f4,
        unicode: 0x0422,
    }, // XK_Cyrillic_TE
    KeysymToUnicodeEntry {
        keysym: 0x000006f5,
        unicode: 0x0423,
    }, // XK_Cyrillic_U
    KeysymToUnicodeEntry {
        keysym: 0x000006f6,
        unicode: 0x0416,
    }, // XK_Cyrillic_ZHE
    KeysymToUnicodeEntry {
        keysym: 0x000006f7,
        unicode: 0x0412,
    }, // XK_Cyrillic_VE
    KeysymToUnicodeEntry {
        keysym: 0x000006f8,
        unicode: 0x042c,
    }, // XK_Cyrillic_SOFTSIGN
    KeysymToUnicodeEntry {
        keysym: 0x000006f9,
        unicode: 0x042b,
    }, // XK_Cyrillic_YERU
    KeysymToUnicodeEntry {
        keysym: 0x000006fa,
        unicode: 0x0417,
    }, // XK_Cyrillic_ZE
    KeysymToUnicodeEntry {
        keysym: 0x000006fb,
        unicode: 0x0428,
    }, // XK_Cyrillic_SHA
    KeysymToUnicodeEntry {
        keysym: 0x000006fc,
        unicode: 0x042d,
    }, // XK_Cyrillic_E
    KeysymToUnicodeEntry {
        keysym: 0x000006fd,
        unicode: 0x0429,
    }, // XK_Cyrillic_SHCHA
    KeysymToUnicodeEntry {
        keysym: 0x000006fe,
        unicode: 0x0427,
    }, // XK_Cyrillic_CHE
    KeysymToUnicodeEntry {
        keysym: 0x000006ff,
        unicode: 0x042a,
    }, // XK_Cyrillic_HARDSIGN
    KeysymToUnicodeEntry {
        keysym: 0x000007a1,
        unicode: 0x0386,
    }, // XK_Greek_ALPHAaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007a2,
        unicode: 0x0388,
    }, // XK_Greek_EPSILONaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007a3,
        unicode: 0x0389,
    }, // XK_Greek_ETAaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007a4,
        unicode: 0x038a,
    }, // XK_Greek_IOTAaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007a5,
        unicode: 0x03aa,
    }, // XK_Greek_IOTAdieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007a7,
        unicode: 0x038c,
    }, // XK_Greek_OMICRONaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007a8,
        unicode: 0x038e,
    }, // XK_Greek_UPSILONaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007a9,
        unicode: 0x03ab,
    }, // XK_Greek_UPSILONdieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007ab,
        unicode: 0x038f,
    }, // XK_Greek_OMEGAaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007ae,
        unicode: 0x0385,
    }, // XK_Greek_accentdieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007af,
        unicode: 0x2015,
    }, // XK_Greek_horizbar
    KeysymToUnicodeEntry {
        keysym: 0x000007b1,
        unicode: 0x03ac,
    }, // XK_Greek_alphaaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007b2,
        unicode: 0x03ad,
    }, // XK_Greek_epsilonaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007b3,
        unicode: 0x03ae,
    }, // XK_Greek_etaaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007b4,
        unicode: 0x03af,
    }, // XK_Greek_iotaaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007b5,
        unicode: 0x03ca,
    }, // XK_Greek_iotadieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007b6,
        unicode: 0x0390,
    }, // XK_Greek_iotaaccentdieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007b7,
        unicode: 0x03cc,
    }, // XK_Greek_omicronaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007b8,
        unicode: 0x03cd,
    }, // XK_Greek_upsilonaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007b9,
        unicode: 0x03cb,
    }, // XK_Greek_upsilondieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007ba,
        unicode: 0x03b0,
    }, // XK_Greek_upsilonaccentdieresis
    KeysymToUnicodeEntry {
        keysym: 0x000007bb,
        unicode: 0x03ce,
    }, // XK_Greek_omegaaccent
    KeysymToUnicodeEntry {
        keysym: 0x000007c1,
        unicode: 0x0391,
    }, // XK_Greek_ALPHA
    KeysymToUnicodeEntry {
        keysym: 0x000007c2,
        unicode: 0x0392,
    }, // XK_Greek_BETA
    KeysymToUnicodeEntry {
        keysym: 0x000007c3,
        unicode: 0x0393,
    }, // XK_Greek_GAMMA
    KeysymToUnicodeEntry {
        keysym: 0x000007c4,
        unicode: 0x0394,
    }, // XK_Greek_DELTA
    KeysymToUnicodeEntry {
        keysym: 0x000007c5,
        unicode: 0x0395,
    }, // XK_Greek_EPSILON
    KeysymToUnicodeEntry {
        keysym: 0x000007c6,
        unicode: 0x0396,
    }, // XK_Greek_ZETA
    KeysymToUnicodeEntry {
        keysym: 0x000007c7,
        unicode: 0x0397,
    }, // XK_Greek_ETA
    KeysymToUnicodeEntry {
        keysym: 0x000007c8,
        unicode: 0x0398,
    }, // XK_Greek_THETA
    KeysymToUnicodeEntry {
        keysym: 0x000007c9,
        unicode: 0x0399,
    }, // XK_Greek_IOTA
    KeysymToUnicodeEntry {
        keysym: 0x000007ca,
        unicode: 0x039a,
    }, // XK_Greek_KAPPA
    KeysymToUnicodeEntry {
        keysym: 0x000007cb,
        unicode: 0x039b,
    }, // XK_Greek_LAMDA
    KeysymToUnicodeEntry {
        keysym: 0x000007cb,
        unicode: 0x039b,
    }, // XK_Greek_LAMBDA
    KeysymToUnicodeEntry {
        keysym: 0x000007cc,
        unicode: 0x039c,
    }, // XK_Greek_MU
    KeysymToUnicodeEntry {
        keysym: 0x000007cd,
        unicode: 0x039d,
    }, // XK_Greek_NU
    KeysymToUnicodeEntry {
        keysym: 0x000007ce,
        unicode: 0x039e,
    }, // XK_Greek_XI
    KeysymToUnicodeEntry {
        keysym: 0x000007cf,
        unicode: 0x039f,
    }, // XK_Greek_OMICRON
    KeysymToUnicodeEntry {
        keysym: 0x000007d0,
        unicode: 0x03a0,
    }, // XK_Greek_PI
    KeysymToUnicodeEntry {
        keysym: 0x000007d1,
        unicode: 0x03a1,
    }, // XK_Greek_RHO
    KeysymToUnicodeEntry {
        keysym: 0x000007d2,
        unicode: 0x03a3,
    }, // XK_Greek_SIGMA
    KeysymToUnicodeEntry {
        keysym: 0x000007d4,
        unicode: 0x03a4,
    }, // XK_Greek_TAU
    KeysymToUnicodeEntry {
        keysym: 0x000007d5,
        unicode: 0x03a5,
    }, // XK_Greek_UPSILON
    KeysymToUnicodeEntry {
        keysym: 0x000007d6,
        unicode: 0x03a6,
    }, // XK_Greek_PHI
    KeysymToUnicodeEntry {
        keysym: 0x000007d7,
        unicode: 0x03a7,
    }, // XK_Greek_CHI
    KeysymToUnicodeEntry {
        keysym: 0x000007d8,
        unicode: 0x03a8,
    }, // XK_Greek_PSI
    KeysymToUnicodeEntry {
        keysym: 0x000007d9,
        unicode: 0x03a9,
    }, // XK_Greek_OMEGA
    KeysymToUnicodeEntry {
        keysym: 0x000007e1,
        unicode: 0x03b1,
    }, // XK_Greek_alpha
    KeysymToUnicodeEntry {
        keysym: 0x000007e2,
        unicode: 0x03b2,
    }, // XK_Greek_beta
    KeysymToUnicodeEntry {
        keysym: 0x000007e3,
        unicode: 0x03b3,
    }, // XK_Greek_gamma
    KeysymToUnicodeEntry {
        keysym: 0x000007e4,
        unicode: 0x03b4,
    }, // XK_Greek_delta
    KeysymToUnicodeEntry {
        keysym: 0x000007e5,
        unicode: 0x03b5,
    }, // XK_Greek_epsilon
    KeysymToUnicodeEntry {
        keysym: 0x000007e6,
        unicode: 0x03b6,
    }, // XK_Greek_zeta
    KeysymToUnicodeEntry {
        keysym: 0x000007e7,
        unicode: 0x03b7,
    }, // XK_Greek_eta
    KeysymToUnicodeEntry {
        keysym: 0x000007e8,
        unicode: 0x03b8,
    }, // XK_Greek_theta
    KeysymToUnicodeEntry {
        keysym: 0x000007e9,
        unicode: 0x03b9,
    }, // XK_Greek_iota
    KeysymToUnicodeEntry {
        keysym: 0x000007ea,
        unicode: 0x03ba,
    }, // XK_Greek_kappa
    KeysymToUnicodeEntry {
        keysym: 0x000007eb,
        unicode: 0x03bb,
    }, // XK_Greek_lamda
    KeysymToUnicodeEntry {
        keysym: 0x000007eb,
        unicode: 0x03bb,
    }, // XK_Greek_lambda
    KeysymToUnicodeEntry {
        keysym: 0x000007ec,
        unicode: 0x03bc,
    }, // XK_Greek_mu
    KeysymToUnicodeEntry {
        keysym: 0x000007ed,
        unicode: 0x03bd,
    }, // XK_Greek_nu
    KeysymToUnicodeEntry {
        keysym: 0x000007ee,
        unicode: 0x03be,
    }, // XK_Greek_xi
    KeysymToUnicodeEntry {
        keysym: 0x000007ef,
        unicode: 0x03bf,
    }, // XK_Greek_omicron
    KeysymToUnicodeEntry {
        keysym: 0x000007f0,
        unicode: 0x03c0,
    }, // XK_Greek_pi
    KeysymToUnicodeEntry {
        keysym: 0x000007f1,
        unicode: 0x03c1,
    }, // XK_Greek_rho
    KeysymToUnicodeEntry {
        keysym: 0x000007f2,
        unicode: 0x03c3,
    }, // XK_Greek_sigma
    KeysymToUnicodeEntry {
        keysym: 0x000007f3,
        unicode: 0x03c2,
    }, // XK_Greek_finalsmallsigma
    KeysymToUnicodeEntry {
        keysym: 0x000007f4,
        unicode: 0x03c4,
    }, // XK_Greek_tau
    KeysymToUnicodeEntry {
        keysym: 0x000007f5,
        unicode: 0x03c5,
    }, // XK_Greek_upsilon
    KeysymToUnicodeEntry {
        keysym: 0x000007f6,
        unicode: 0x03c6,
    }, // XK_Greek_phi
    KeysymToUnicodeEntry {
        keysym: 0x000007f7,
        unicode: 0x03c7,
    }, // XK_Greek_chi
    KeysymToUnicodeEntry {
        keysym: 0x000007f8,
        unicode: 0x03c8,
    }, // XK_Greek_psi
    KeysymToUnicodeEntry {
        keysym: 0x000007f9,
        unicode: 0x03c9,
    }, // XK_Greek_omega
    KeysymToUnicodeEntry {
        keysym: 0x000008a1,
        unicode: 0x23b7,
    }, // XK_leftradical
    KeysymToUnicodeEntry {
        keysym: 0x000008a2,
        unicode: 0x250c,
    }, // XK_topleftradical
    KeysymToUnicodeEntry {
        keysym: 0x000008a3,
        unicode: 0x2500,
    }, // XK_horizconnector
    KeysymToUnicodeEntry {
        keysym: 0x000008a4,
        unicode: 0x2320,
    }, // XK_topintegral
    KeysymToUnicodeEntry {
        keysym: 0x000008a5,
        unicode: 0x2321,
    }, // XK_botintegral
    KeysymToUnicodeEntry {
        keysym: 0x000008a6,
        unicode: 0x2502,
    }, // XK_vertconnector
    KeysymToUnicodeEntry {
        keysym: 0x000008a7,
        unicode: 0x23a1,
    }, // XK_topleftsqbracket
    KeysymToUnicodeEntry {
        keysym: 0x000008a8,
        unicode: 0x23a3,
    }, // XK_botleftsqbracket
    KeysymToUnicodeEntry {
        keysym: 0x000008a9,
        unicode: 0x23a4,
    }, // XK_toprightsqbracket
    KeysymToUnicodeEntry {
        keysym: 0x000008aa,
        unicode: 0x23a6,
    }, // XK_botrightsqbracket
    KeysymToUnicodeEntry {
        keysym: 0x000008ab,
        unicode: 0x239b,
    }, // XK_topleftparens
    KeysymToUnicodeEntry {
        keysym: 0x000008ac,
        unicode: 0x239d,
    }, // XK_botleftparens
    KeysymToUnicodeEntry {
        keysym: 0x000008ad,
        unicode: 0x239e,
    }, // XK_toprightparens
    KeysymToUnicodeEntry {
        keysym: 0x000008ae,
        unicode: 0x23a0,
    }, // XK_botrightparens
    KeysymToUnicodeEntry {
        keysym: 0x000008af,
        unicode: 0x23a8,
    }, // XK_leftmiddlecurlybrace
    KeysymToUnicodeEntry {
        keysym: 0x000008b0,
        unicode: 0x23ac,
    }, // XK_rightmiddlecurlybrace
    KeysymToUnicodeEntry {
        keysym: 0x000008bc,
        unicode: 0x2264,
    }, // XK_lessthanequal
    KeysymToUnicodeEntry {
        keysym: 0x000008bd,
        unicode: 0x2260,
    }, // XK_notequal
    KeysymToUnicodeEntry {
        keysym: 0x000008be,
        unicode: 0x2265,
    }, // XK_greaterthanequal
    KeysymToUnicodeEntry {
        keysym: 0x000008bf,
        unicode: 0x222b,
    }, // XK_integral
    KeysymToUnicodeEntry {
        keysym: 0x000008c0,
        unicode: 0x2234,
    }, // XK_therefore
    KeysymToUnicodeEntry {
        keysym: 0x000008c1,
        unicode: 0x221d,
    }, // XK_variation
    KeysymToUnicodeEntry {
        keysym: 0x000008c2,
        unicode: 0x221e,
    }, // XK_infinity
    KeysymToUnicodeEntry {
        keysym: 0x000008c5,
        unicode: 0x2207,
    }, // XK_nabla
    KeysymToUnicodeEntry {
        keysym: 0x000008c8,
        unicode: 0x223c,
    }, // XK_approximate
    KeysymToUnicodeEntry {
        keysym: 0x000008c9,
        unicode: 0x2243,
    }, // XK_similarequal
    KeysymToUnicodeEntry {
        keysym: 0x000008cd,
        unicode: 0x21d4,
    }, // XK_ifonlyif
    KeysymToUnicodeEntry {
        keysym: 0x000008ce,
        unicode: 0x21d2,
    }, // XK_implies
    KeysymToUnicodeEntry {
        keysym: 0x000008cf,
        unicode: 0x2261,
    }, // XK_identical
    KeysymToUnicodeEntry {
        keysym: 0x000008d6,
        unicode: 0x221a,
    }, // XK_radical
    KeysymToUnicodeEntry {
        keysym: 0x000008da,
        unicode: 0x2282,
    }, // XK_includedin
    KeysymToUnicodeEntry {
        keysym: 0x000008db,
        unicode: 0x2283,
    }, // XK_includes
    KeysymToUnicodeEntry {
        keysym: 0x000008dc,
        unicode: 0x2229,
    }, // XK_intersection
    KeysymToUnicodeEntry {
        keysym: 0x000008dd,
        unicode: 0x222a,
    }, // XK_union
    KeysymToUnicodeEntry {
        keysym: 0x000008de,
        unicode: 0x2227,
    }, // XK_logicaland
    KeysymToUnicodeEntry {
        keysym: 0x000008df,
        unicode: 0x2228,
    }, // XK_logicalor
    KeysymToUnicodeEntry {
        keysym: 0x000008ef,
        unicode: 0x2202,
    }, // XK_partialderivative
    KeysymToUnicodeEntry {
        keysym: 0x000008f6,
        unicode: 0x0192,
    }, // XK_function
    KeysymToUnicodeEntry {
        keysym: 0x000008fb,
        unicode: 0x2190,
    }, // XK_leftarrow
    KeysymToUnicodeEntry {
        keysym: 0x000008fc,
        unicode: 0x2191,
    }, // XK_uparrow
    KeysymToUnicodeEntry {
        keysym: 0x000008fd,
        unicode: 0x2192,
    }, // XK_rightarrow
    KeysymToUnicodeEntry {
        keysym: 0x000008fe,
        unicode: 0x2193,
    }, // XK_downarrow
    KeysymToUnicodeEntry {
        keysym: 0x000009e0,
        unicode: 0x25c6,
    }, // XK_soliddiamond
    KeysymToUnicodeEntry {
        keysym: 0x000009e1,
        unicode: 0x2592,
    }, // XK_checkerboard
    KeysymToUnicodeEntry {
        keysym: 0x000009e2,
        unicode: 0x2409,
    }, // XK_ht
    KeysymToUnicodeEntry {
        keysym: 0x000009e3,
        unicode: 0x240c,
    }, // XK_ff
    KeysymToUnicodeEntry {
        keysym: 0x000009e4,
        unicode: 0x240d,
    }, // XK_cr
    KeysymToUnicodeEntry {
        keysym: 0x000009e5,
        unicode: 0x240a,
    }, // XK_lf
    KeysymToUnicodeEntry {
        keysym: 0x000009e8,
        unicode: 0x2424,
    }, // XK_nl
    KeysymToUnicodeEntry {
        keysym: 0x000009e9,
        unicode: 0x240b,
    }, // XK_vt
    KeysymToUnicodeEntry {
        keysym: 0x000009ea,
        unicode: 0x2518,
    }, // XK_lowrightcorner
    KeysymToUnicodeEntry {
        keysym: 0x000009eb,
        unicode: 0x2510,
    }, // XK_uprightcorner
    KeysymToUnicodeEntry {
        keysym: 0x000009ec,
        unicode: 0x250c,
    }, // XK_upleftcorner
    KeysymToUnicodeEntry {
        keysym: 0x000009ed,
        unicode: 0x2514,
    }, // XK_lowleftcorner
    KeysymToUnicodeEntry {
        keysym: 0x000009ee,
        unicode: 0x253c,
    }, // XK_crossinglines
    KeysymToUnicodeEntry {
        keysym: 0x000009ef,
        unicode: 0x23ba,
    }, // XK_horizlinescan1
    KeysymToUnicodeEntry {
        keysym: 0x000009f0,
        unicode: 0x23bb,
    }, // XK_horizlinescan3
    KeysymToUnicodeEntry {
        keysym: 0x000009f1,
        unicode: 0x2500,
    }, // XK_horizlinescan5
    KeysymToUnicodeEntry {
        keysym: 0x000009f2,
        unicode: 0x23bc,
    }, // XK_horizlinescan7
    KeysymToUnicodeEntry {
        keysym: 0x000009f3,
        unicode: 0x23bd,
    }, // XK_horizlinescan9
    KeysymToUnicodeEntry {
        keysym: 0x000009f4,
        unicode: 0x251c,
    }, // XK_leftt
    KeysymToUnicodeEntry {
        keysym: 0x000009f5,
        unicode: 0x2524,
    }, // XK_rightt
    KeysymToUnicodeEntry {
        keysym: 0x000009f6,
        unicode: 0x2534,
    }, // XK_bott
    KeysymToUnicodeEntry {
        keysym: 0x000009f7,
        unicode: 0x252c,
    }, // XK_topt
    KeysymToUnicodeEntry {
        keysym: 0x000009f8,
        unicode: 0x2502,
    }, // XK_vertbar
    KeysymToUnicodeEntry {
        keysym: 0x00000aa1,
        unicode: 0x2003,
    }, // XK_emspace
    KeysymToUnicodeEntry {
        keysym: 0x00000aa2,
        unicode: 0x2002,
    }, // XK_enspace
    KeysymToUnicodeEntry {
        keysym: 0x00000aa3,
        unicode: 0x2004,
    }, // XK_em3space
    KeysymToUnicodeEntry {
        keysym: 0x00000aa4,
        unicode: 0x2005,
    }, // XK_em4space
    KeysymToUnicodeEntry {
        keysym: 0x00000aa5,
        unicode: 0x2007,
    }, // XK_digitspace
    KeysymToUnicodeEntry {
        keysym: 0x00000aa6,
        unicode: 0x2008,
    }, // XK_punctspace
    KeysymToUnicodeEntry {
        keysym: 0x00000aa7,
        unicode: 0x2009,
    }, // XK_thinspace
    KeysymToUnicodeEntry {
        keysym: 0x00000aa8,
        unicode: 0x200a,
    }, // XK_hairspace
    KeysymToUnicodeEntry {
        keysym: 0x00000aa9,
        unicode: 0x2014,
    }, // XK_emdash
    KeysymToUnicodeEntry {
        keysym: 0x00000aaa,
        unicode: 0x2013,
    }, // XK_endash
    KeysymToUnicodeEntry {
        keysym: 0x00000aac,
        unicode: 0x2423,
    }, // XK_signifblank
    KeysymToUnicodeEntry {
        keysym: 0x00000aae,
        unicode: 0x2026,
    }, // XK_ellipsis
    KeysymToUnicodeEntry {
        keysym: 0x00000aaf,
        unicode: 0x2025,
    }, // XK_doubbaselinedot
    KeysymToUnicodeEntry {
        keysym: 0x00000ab0,
        unicode: 0x2153,
    }, // XK_onethird
    KeysymToUnicodeEntry {
        keysym: 0x00000ab1,
        unicode: 0x2154,
    }, // XK_twothirds
    KeysymToUnicodeEntry {
        keysym: 0x00000ab2,
        unicode: 0x2155,
    }, // XK_onefifth
    KeysymToUnicodeEntry {
        keysym: 0x00000ab3,
        unicode: 0x2156,
    }, // XK_twofifths
    KeysymToUnicodeEntry {
        keysym: 0x00000ab4,
        unicode: 0x2157,
    }, // XK_threefifths
    KeysymToUnicodeEntry {
        keysym: 0x00000ab5,
        unicode: 0x2158,
    }, // XK_fourfifths
    KeysymToUnicodeEntry {
        keysym: 0x00000ab6,
        unicode: 0x2159,
    }, // XK_onesixth
    KeysymToUnicodeEntry {
        keysym: 0x00000ab7,
        unicode: 0x215a,
    }, // XK_fivesixths
    KeysymToUnicodeEntry {
        keysym: 0x00000ab8,
        unicode: 0x2105,
    }, // XK_careof
    KeysymToUnicodeEntry {
        keysym: 0x00000abb,
        unicode: 0x2012,
    }, // XK_figdash
    KeysymToUnicodeEntry {
        keysym: 0x00000abc,
        unicode: 0x27e8,
    }, // XK_leftanglebracket
    KeysymToUnicodeEntry {
        keysym: 0x00000abd,
        unicode: 0x002e,
    }, // XK_decimalpoint
    KeysymToUnicodeEntry {
        keysym: 0x00000abe,
        unicode: 0x27e9,
    }, // XK_rightanglebracket
    KeysymToUnicodeEntry {
        keysym: 0x00000ac3,
        unicode: 0x215b,
    }, // XK_oneeighth
    KeysymToUnicodeEntry {
        keysym: 0x00000ac4,
        unicode: 0x215c,
    }, // XK_threeeighths
    KeysymToUnicodeEntry {
        keysym: 0x00000ac5,
        unicode: 0x215d,
    }, // XK_fiveeighths
    KeysymToUnicodeEntry {
        keysym: 0x00000ac6,
        unicode: 0x215e,
    }, // XK_seveneighths
    KeysymToUnicodeEntry {
        keysym: 0x00000ac9,
        unicode: 0x2122,
    }, // XK_trademark
    KeysymToUnicodeEntry {
        keysym: 0x00000aca,
        unicode: 0x2613,
    }, // XK_signaturemark
    KeysymToUnicodeEntry {
        keysym: 0x00000acc,
        unicode: 0x25c1,
    }, // XK_leftopentriangle
    KeysymToUnicodeEntry {
        keysym: 0x00000acd,
        unicode: 0x25b7,
    }, // XK_rightopentriangle
    KeysymToUnicodeEntry {
        keysym: 0x00000ace,
        unicode: 0x25cb,
    }, // XK_emopencircle
    KeysymToUnicodeEntry {
        keysym: 0x00000acf,
        unicode: 0x25af,
    }, // XK_emopenrectangle
    KeysymToUnicodeEntry {
        keysym: 0x00000ad0,
        unicode: 0x2018,
    }, // XK_leftsinglequotemark
    KeysymToUnicodeEntry {
        keysym: 0x00000ad1,
        unicode: 0x2019,
    }, // XK_rightsinglequotemark
    KeysymToUnicodeEntry {
        keysym: 0x00000ad2,
        unicode: 0x201c,
    }, // XK_leftdoublequotemark
    KeysymToUnicodeEntry {
        keysym: 0x00000ad3,
        unicode: 0x201d,
    }, // XK_rightdoublequotemark
    KeysymToUnicodeEntry {
        keysym: 0x00000ad4,
        unicode: 0x211e,
    }, // XK_prescription
    KeysymToUnicodeEntry {
        keysym: 0x00000ad6,
        unicode: 0x2032,
    }, // XK_minutes
    KeysymToUnicodeEntry {
        keysym: 0x00000ad7,
        unicode: 0x2033,
    }, // XK_seconds
    KeysymToUnicodeEntry {
        keysym: 0x00000ad9,
        unicode: 0x271d,
    }, // XK_latincross
    KeysymToUnicodeEntry {
        keysym: 0x00000adb,
        unicode: 0x25ac,
    }, // XK_filledrectbullet
    KeysymToUnicodeEntry {
        keysym: 0x00000adc,
        unicode: 0x25c0,
    }, // XK_filledlefttribullet
    KeysymToUnicodeEntry {
        keysym: 0x00000add,
        unicode: 0x25b6,
    }, // XK_filledrighttribullet
    KeysymToUnicodeEntry {
        keysym: 0x00000ade,
        unicode: 0x25cf,
    }, // XK_emfilledcircle
    KeysymToUnicodeEntry {
        keysym: 0x00000adf,
        unicode: 0x25ae,
    }, // XK_emfilledrect
    KeysymToUnicodeEntry {
        keysym: 0x00000ae0,
        unicode: 0x25e6,
    }, // XK_enopencircbullet
    KeysymToUnicodeEntry {
        keysym: 0x00000ae1,
        unicode: 0x25ab,
    }, // XK_enopensquarebullet
    KeysymToUnicodeEntry {
        keysym: 0x00000ae2,
        unicode: 0x25ad,
    }, // XK_openrectbullet
    KeysymToUnicodeEntry {
        keysym: 0x00000ae3,
        unicode: 0x25b3,
    }, // XK_opentribulletup
    KeysymToUnicodeEntry {
        keysym: 0x00000ae4,
        unicode: 0x25bd,
    }, // XK_opentribulletdown
    KeysymToUnicodeEntry {
        keysym: 0x00000ae5,
        unicode: 0x2606,
    }, // XK_openstar
    KeysymToUnicodeEntry {
        keysym: 0x00000ae6,
        unicode: 0x2022,
    }, // XK_enfilledcircbullet
    KeysymToUnicodeEntry {
        keysym: 0x00000ae7,
        unicode: 0x25aa,
    }, // XK_enfilledsqbullet
    KeysymToUnicodeEntry {
        keysym: 0x00000ae8,
        unicode: 0x25b2,
    }, // XK_filledtribulletup
    KeysymToUnicodeEntry {
        keysym: 0x00000ae9,
        unicode: 0x25bc,
    }, // XK_filledtribulletdown
    KeysymToUnicodeEntry {
        keysym: 0x00000aea,
        unicode: 0x261c,
    }, // XK_leftpointer
    KeysymToUnicodeEntry {
        keysym: 0x00000aeb,
        unicode: 0x261e,
    }, // XK_rightpointer
    KeysymToUnicodeEntry {
        keysym: 0x00000aec,
        unicode: 0x2663,
    }, // XK_club
    KeysymToUnicodeEntry {
        keysym: 0x00000aed,
        unicode: 0x2666,
    }, // XK_diamond
    KeysymToUnicodeEntry {
        keysym: 0x00000aee,
        unicode: 0x2665,
    }, // XK_heart
    KeysymToUnicodeEntry {
        keysym: 0x00000af0,
        unicode: 0x2720,
    }, // XK_maltesecross
    KeysymToUnicodeEntry {
        keysym: 0x00000af1,
        unicode: 0x2020,
    }, // XK_dagger
    KeysymToUnicodeEntry {
        keysym: 0x00000af2,
        unicode: 0x2021,
    }, // XK_doubledagger
    KeysymToUnicodeEntry {
        keysym: 0x00000af3,
        unicode: 0x2713,
    }, // XK_checkmark
    KeysymToUnicodeEntry {
        keysym: 0x00000af4,
        unicode: 0x2717,
    }, // XK_ballotcross
    KeysymToUnicodeEntry {
        keysym: 0x00000af5,
        unicode: 0x266f,
    }, // XK_musicalsharp
    KeysymToUnicodeEntry {
        keysym: 0x00000af6,
        unicode: 0x266d,
    }, // XK_musicalflat
    KeysymToUnicodeEntry {
        keysym: 0x00000af7,
        unicode: 0x2642,
    }, // XK_malesymbol
    KeysymToUnicodeEntry {
        keysym: 0x00000af8,
        unicode: 0x2640,
    }, // XK_femalesymbol
    KeysymToUnicodeEntry {
        keysym: 0x00000af9,
        unicode: 0x260e,
    }, // XK_telephone
    KeysymToUnicodeEntry {
        keysym: 0x00000afa,
        unicode: 0x2315,
    }, // XK_telephonerecorder
    KeysymToUnicodeEntry {
        keysym: 0x00000afb,
        unicode: 0x2117,
    }, // XK_phonographcopyright
    KeysymToUnicodeEntry {
        keysym: 0x00000afc,
        unicode: 0x2038,
    }, // XK_caret
    KeysymToUnicodeEntry {
        keysym: 0x00000afd,
        unicode: 0x201a,
    }, // XK_singlelowquotemark
    KeysymToUnicodeEntry {
        keysym: 0x00000afe,
        unicode: 0x201e,
    }, // XK_doublelowquotemark
    KeysymToUnicodeEntry {
        keysym: 0x00000ba3,
        unicode: 0x003c,
    }, // XK_leftcaret
    KeysymToUnicodeEntry {
        keysym: 0x00000ba6,
        unicode: 0x003e,
    }, // XK_rightcaret
    KeysymToUnicodeEntry {
        keysym: 0x00000ba8,
        unicode: 0x2228,
    }, // XK_downcaret
    KeysymToUnicodeEntry {
        keysym: 0x00000ba9,
        unicode: 0x2227,
    }, // XK_upcaret
    KeysymToUnicodeEntry {
        keysym: 0x00000bc0,
        unicode: 0x00af,
    }, // XK_overbar
    KeysymToUnicodeEntry {
        keysym: 0x00000bc2,
        unicode: 0x22a4,
    }, // XK_downtack
    KeysymToUnicodeEntry {
        keysym: 0x00000bc3,
        unicode: 0x2229,
    }, // XK_upshoe
    KeysymToUnicodeEntry {
        keysym: 0x00000bc4,
        unicode: 0x230a,
    }, // XK_downstile
    KeysymToUnicodeEntry {
        keysym: 0x00000bc6,
        unicode: 0x005f,
    }, // XK_underbar
    KeysymToUnicodeEntry {
        keysym: 0x00000bca,
        unicode: 0x2218,
    }, // XK_jot
    KeysymToUnicodeEntry {
        keysym: 0x00000bcc,
        unicode: 0x2395,
    }, // XK_quad
    KeysymToUnicodeEntry {
        keysym: 0x00000bce,
        unicode: 0x22a5,
    }, // XK_uptack
    KeysymToUnicodeEntry {
        keysym: 0x00000bcf,
        unicode: 0x25cb,
    }, // XK_circle
    KeysymToUnicodeEntry {
        keysym: 0x00000bd3,
        unicode: 0x2308,
    }, // XK_upstile
    KeysymToUnicodeEntry {
        keysym: 0x00000bd6,
        unicode: 0x222a,
    }, // XK_downshoe
    KeysymToUnicodeEntry {
        keysym: 0x00000bd8,
        unicode: 0x2283,
    }, // XK_rightshoe
    KeysymToUnicodeEntry {
        keysym: 0x00000bda,
        unicode: 0x2282,
    }, // XK_leftshoe
    KeysymToUnicodeEntry {
        keysym: 0x00000bdc,
        unicode: 0x22a3,
    }, // XK_lefttack
    KeysymToUnicodeEntry {
        keysym: 0x00000bfc,
        unicode: 0x22a2,
    }, // XK_righttack
    KeysymToUnicodeEntry {
        keysym: 0x00000cdf,
        unicode: 0x2017,
    }, // XK_hebrew_doublelowline
    KeysymToUnicodeEntry {
        keysym: 0x00000ce0,
        unicode: 0x05d0,
    }, // XK_hebrew_aleph
    KeysymToUnicodeEntry {
        keysym: 0x00000ce1,
        unicode: 0x05d1,
    }, // XK_hebrew_bet
    KeysymToUnicodeEntry {
        keysym: 0x00000ce2,
        unicode: 0x05d2,
    }, // XK_hebrew_gimel
    KeysymToUnicodeEntry {
        keysym: 0x00000ce3,
        unicode: 0x05d3,
    }, // XK_hebrew_dalet
    KeysymToUnicodeEntry {
        keysym: 0x00000ce4,
        unicode: 0x05d4,
    }, // XK_hebrew_he
    KeysymToUnicodeEntry {
        keysym: 0x00000ce5,
        unicode: 0x05d5,
    }, // XK_hebrew_waw
    KeysymToUnicodeEntry {
        keysym: 0x00000ce6,
        unicode: 0x05d6,
    }, // XK_hebrew_zain
    KeysymToUnicodeEntry {
        keysym: 0x00000ce7,
        unicode: 0x05d7,
    }, // XK_hebrew_chet
    KeysymToUnicodeEntry {
        keysym: 0x00000ce8,
        unicode: 0x05d8,
    }, // XK_hebrew_tet
    KeysymToUnicodeEntry {
        keysym: 0x00000ce9,
        unicode: 0x05d9,
    }, // XK_hebrew_yod
    KeysymToUnicodeEntry {
        keysym: 0x00000cea,
        unicode: 0x05da,
    }, // XK_hebrew_finalkaph
    KeysymToUnicodeEntry {
        keysym: 0x00000ceb,
        unicode: 0x05db,
    }, // XK_hebrew_kaph
    KeysymToUnicodeEntry {
        keysym: 0x00000cec,
        unicode: 0x05dc,
    }, // XK_hebrew_lamed
    KeysymToUnicodeEntry {
        keysym: 0x00000ced,
        unicode: 0x05dd,
    }, // XK_hebrew_finalmem
    KeysymToUnicodeEntry {
        keysym: 0x00000cee,
        unicode: 0x05de,
    }, // XK_hebrew_mem
    KeysymToUnicodeEntry {
        keysym: 0x00000cef,
        unicode: 0x05df,
    }, // XK_hebrew_finalnun
    KeysymToUnicodeEntry {
        keysym: 0x00000cf0,
        unicode: 0x05e0,
    }, // XK_hebrew_nun
    KeysymToUnicodeEntry {
        keysym: 0x00000cf1,
        unicode: 0x05e1,
    }, // XK_hebrew_samech
    KeysymToUnicodeEntry {
        keysym: 0x00000cf2,
        unicode: 0x05e2,
    }, // XK_hebrew_ayin
    KeysymToUnicodeEntry {
        keysym: 0x00000cf3,
        unicode: 0x05e3,
    }, // XK_hebrew_finalpe
    KeysymToUnicodeEntry {
        keysym: 0x00000cf4,
        unicode: 0x05e4,
    }, // XK_hebrew_pe
    KeysymToUnicodeEntry {
        keysym: 0x00000cf5,
        unicode: 0x05e5,
    }, // XK_hebrew_finalzade
    KeysymToUnicodeEntry {
        keysym: 0x00000cf6,
        unicode: 0x05e6,
    }, // XK_hebrew_zade
    KeysymToUnicodeEntry {
        keysym: 0x00000cf7,
        unicode: 0x05e7,
    }, // XK_hebrew_qoph
    KeysymToUnicodeEntry {
        keysym: 0x00000cf8,
        unicode: 0x05e8,
    }, // XK_hebrew_resh
    KeysymToUnicodeEntry {
        keysym: 0x00000cf9,
        unicode: 0x05e9,
    }, // XK_hebrew_shin
    KeysymToUnicodeEntry {
        keysym: 0x00000cfa,
        unicode: 0x05ea,
    }, // XK_hebrew_taw
    KeysymToUnicodeEntry {
        keysym: 0x00000da1,
        unicode: 0x0e01,
    }, // XK_Thai_kokai
    KeysymToUnicodeEntry {
        keysym: 0x00000da2,
        unicode: 0x0e02,
    }, // XK_Thai_khokhai
    KeysymToUnicodeEntry {
        keysym: 0x00000da3,
        unicode: 0x0e03,
    }, // XK_Thai_khokhuat
    KeysymToUnicodeEntry {
        keysym: 0x00000da4,
        unicode: 0x0e04,
    }, // XK_Thai_khokhwai
    KeysymToUnicodeEntry {
        keysym: 0x00000da5,
        unicode: 0x0e05,
    }, // XK_Thai_khokhon
    KeysymToUnicodeEntry {
        keysym: 0x00000da6,
        unicode: 0x0e06,
    }, // XK_Thai_khorakhang
    KeysymToUnicodeEntry {
        keysym: 0x00000da7,
        unicode: 0x0e07,
    }, // XK_Thai_ngongu
    KeysymToUnicodeEntry {
        keysym: 0x00000da8,
        unicode: 0x0e08,
    }, // XK_Thai_chochan
    KeysymToUnicodeEntry {
        keysym: 0x00000da9,
        unicode: 0x0e09,
    }, // XK_Thai_choching
    KeysymToUnicodeEntry {
        keysym: 0x00000daa,
        unicode: 0x0e0a,
    }, // XK_Thai_chochang
    KeysymToUnicodeEntry {
        keysym: 0x00000dab,
        unicode: 0x0e0b,
    }, // XK_Thai_soso
    KeysymToUnicodeEntry {
        keysym: 0x00000dac,
        unicode: 0x0e0c,
    }, // XK_Thai_chochoe
    KeysymToUnicodeEntry {
        keysym: 0x00000dad,
        unicode: 0x0e0d,
    }, // XK_Thai_yoying
    KeysymToUnicodeEntry {
        keysym: 0x00000dae,
        unicode: 0x0e0e,
    }, // XK_Thai_dochada
    KeysymToUnicodeEntry {
        keysym: 0x00000daf,
        unicode: 0x0e0f,
    }, // XK_Thai_topatak
    KeysymToUnicodeEntry {
        keysym: 0x00000db0,
        unicode: 0x0e10,
    }, // XK_Thai_thothan
    KeysymToUnicodeEntry {
        keysym: 0x00000db1,
        unicode: 0x0e11,
    }, // XK_Thai_thonangmontho
    KeysymToUnicodeEntry {
        keysym: 0x00000db2,
        unicode: 0x0e12,
    }, // XK_Thai_thophuthao
    KeysymToUnicodeEntry {
        keysym: 0x00000db3,
        unicode: 0x0e13,
    }, // XK_Thai_nonen
    KeysymToUnicodeEntry {
        keysym: 0x00000db4,
        unicode: 0x0e14,
    }, // XK_Thai_dodek
    KeysymToUnicodeEntry {
        keysym: 0x00000db5,
        unicode: 0x0e15,
    }, // XK_Thai_totao
    KeysymToUnicodeEntry {
        keysym: 0x00000db6,
        unicode: 0x0e16,
    }, // XK_Thai_thothung
    KeysymToUnicodeEntry {
        keysym: 0x00000db7,
        unicode: 0x0e17,
    }, // XK_Thai_thothahan
    KeysymToUnicodeEntry {
        keysym: 0x00000db8,
        unicode: 0x0e18,
    }, // XK_Thai_thothong
    KeysymToUnicodeEntry {
        keysym: 0x00000db9,
        unicode: 0x0e19,
    }, // XK_Thai_nonu
    KeysymToUnicodeEntry {
        keysym: 0x00000dba,
        unicode: 0x0e1a,
    }, // XK_Thai_bobaimai
    KeysymToUnicodeEntry {
        keysym: 0x00000dbb,
        unicode: 0x0e1b,
    }, // XK_Thai_popla
    KeysymToUnicodeEntry {
        keysym: 0x00000dbc,
        unicode: 0x0e1c,
    }, // XK_Thai_phophung
    KeysymToUnicodeEntry {
        keysym: 0x00000dbd,
        unicode: 0x0e1d,
    }, // XK_Thai_fofa
    KeysymToUnicodeEntry {
        keysym: 0x00000dbe,
        unicode: 0x0e1e,
    }, // XK_Thai_phophan
    KeysymToUnicodeEntry {
        keysym: 0x00000dbf,
        unicode: 0x0e1f,
    }, // XK_Thai_fofan
    KeysymToUnicodeEntry {
        keysym: 0x00000dc0,
        unicode: 0x0e20,
    }, // XK_Thai_phosamphao
    KeysymToUnicodeEntry {
        keysym: 0x00000dc1,
        unicode: 0x0e21,
    }, // XK_Thai_moma
    KeysymToUnicodeEntry {
        keysym: 0x00000dc2,
        unicode: 0x0e22,
    }, // XK_Thai_yoyak
    KeysymToUnicodeEntry {
        keysym: 0x00000dc3,
        unicode: 0x0e23,
    }, // XK_Thai_rorua
    KeysymToUnicodeEntry {
        keysym: 0x00000dc4,
        unicode: 0x0e24,
    }, // XK_Thai_ru
    KeysymToUnicodeEntry {
        keysym: 0x00000dc5,
        unicode: 0x0e25,
    }, // XK_Thai_loling
    KeysymToUnicodeEntry {
        keysym: 0x00000dc6,
        unicode: 0x0e26,
    }, // XK_Thai_lu
    KeysymToUnicodeEntry {
        keysym: 0x00000dc7,
        unicode: 0x0e27,
    }, // XK_Thai_wowaen
    KeysymToUnicodeEntry {
        keysym: 0x00000dc8,
        unicode: 0x0e28,
    }, // XK_Thai_sosala
    KeysymToUnicodeEntry {
        keysym: 0x00000dc9,
        unicode: 0x0e29,
    }, // XK_Thai_sorusi
    KeysymToUnicodeEntry {
        keysym: 0x00000dca,
        unicode: 0x0e2a,
    }, // XK_Thai_sosua
    KeysymToUnicodeEntry {
        keysym: 0x00000dcb,
        unicode: 0x0e2b,
    }, // XK_Thai_hohip
    KeysymToUnicodeEntry {
        keysym: 0x00000dcc,
        unicode: 0x0e2c,
    }, // XK_Thai_lochula
    KeysymToUnicodeEntry {
        keysym: 0x00000dcd,
        unicode: 0x0e2d,
    }, // XK_Thai_oang
    KeysymToUnicodeEntry {
        keysym: 0x00000dce,
        unicode: 0x0e2e,
    }, // XK_Thai_honokhuk
    KeysymToUnicodeEntry {
        keysym: 0x00000dcf,
        unicode: 0x0e2f,
    }, // XK_Thai_paiyannoi
    KeysymToUnicodeEntry {
        keysym: 0x00000dd0,
        unicode: 0x0e30,
    }, // XK_Thai_saraa
    KeysymToUnicodeEntry {
        keysym: 0x00000dd1,
        unicode: 0x0e31,
    }, // XK_Thai_maihanakat
    KeysymToUnicodeEntry {
        keysym: 0x00000dd2,
        unicode: 0x0e32,
    }, // XK_Thai_saraaa
    KeysymToUnicodeEntry {
        keysym: 0x00000dd3,
        unicode: 0x0e33,
    }, // XK_Thai_saraam
    KeysymToUnicodeEntry {
        keysym: 0x00000dd4,
        unicode: 0x0e34,
    }, // XK_Thai_sarai
    KeysymToUnicodeEntry {
        keysym: 0x00000dd5,
        unicode: 0x0e35,
    }, // XK_Thai_saraii
    KeysymToUnicodeEntry {
        keysym: 0x00000dd6,
        unicode: 0x0e36,
    }, // XK_Thai_saraue
    KeysymToUnicodeEntry {
        keysym: 0x00000dd7,
        unicode: 0x0e37,
    }, // XK_Thai_sarauee
    KeysymToUnicodeEntry {
        keysym: 0x00000dd8,
        unicode: 0x0e38,
    }, // XK_Thai_sarau
    KeysymToUnicodeEntry {
        keysym: 0x00000dd9,
        unicode: 0x0e39,
    }, // XK_Thai_sarauu
    KeysymToUnicodeEntry {
        keysym: 0x00000dda,
        unicode: 0x0e3a,
    }, // XK_Thai_phinthu
    KeysymToUnicodeEntry {
        keysym: 0x00000ddf,
        unicode: 0x0e3f,
    }, // XK_Thai_baht
    KeysymToUnicodeEntry {
        keysym: 0x00000de0,
        unicode: 0x0e40,
    }, // XK_Thai_sarae
    KeysymToUnicodeEntry {
        keysym: 0x00000de1,
        unicode: 0x0e41,
    }, // XK_Thai_saraae
    KeysymToUnicodeEntry {
        keysym: 0x00000de2,
        unicode: 0x0e42,
    }, // XK_Thai_sarao
    KeysymToUnicodeEntry {
        keysym: 0x00000de3,
        unicode: 0x0e43,
    }, // XK_Thai_saraaimaimuan
    KeysymToUnicodeEntry {
        keysym: 0x00000de4,
        unicode: 0x0e44,
    }, // XK_Thai_saraaimaimalai
    KeysymToUnicodeEntry {
        keysym: 0x00000de5,
        unicode: 0x0e45,
    }, // XK_Thai_lakkhangyao
    KeysymToUnicodeEntry {
        keysym: 0x00000de6,
        unicode: 0x0e46,
    }, // XK_Thai_maiyamok
    KeysymToUnicodeEntry {
        keysym: 0x00000de7,
        unicode: 0x0e47,
    }, // XK_Thai_maitaikhu
    KeysymToUnicodeEntry {
        keysym: 0x00000de8,
        unicode: 0x0e48,
    }, // XK_Thai_maiek
    KeysymToUnicodeEntry {
        keysym: 0x00000de9,
        unicode: 0x0e49,
    }, // XK_Thai_maitho
    KeysymToUnicodeEntry {
        keysym: 0x00000dea,
        unicode: 0x0e4a,
    }, // XK_Thai_maitri
    KeysymToUnicodeEntry {
        keysym: 0x00000deb,
        unicode: 0x0e4b,
    }, // XK_Thai_maichattawa
    KeysymToUnicodeEntry {
        keysym: 0x00000dec,
        unicode: 0x0e4c,
    }, // XK_Thai_thanthakhat
    KeysymToUnicodeEntry {
        keysym: 0x00000ded,
        unicode: 0x0e4d,
    }, // XK_Thai_nikhahit
    KeysymToUnicodeEntry {
        keysym: 0x00000df0,
        unicode: 0x0e50,
    }, // XK_Thai_leksun
    KeysymToUnicodeEntry {
        keysym: 0x00000df1,
        unicode: 0x0e51,
    }, // XK_Thai_leknung
    KeysymToUnicodeEntry {
        keysym: 0x00000df2,
        unicode: 0x0e52,
    }, // XK_Thai_leksong
    KeysymToUnicodeEntry {
        keysym: 0x00000df3,
        unicode: 0x0e53,
    }, // XK_Thai_leksam
    KeysymToUnicodeEntry {
        keysym: 0x00000df4,
        unicode: 0x0e54,
    }, // XK_Thai_leksi
    KeysymToUnicodeEntry {
        keysym: 0x00000df5,
        unicode: 0x0e55,
    }, // XK_Thai_lekha
    KeysymToUnicodeEntry {
        keysym: 0x00000df6,
        unicode: 0x0e56,
    }, // XK_Thai_lekhok
    KeysymToUnicodeEntry {
        keysym: 0x00000df7,
        unicode: 0x0e57,
    }, // XK_Thai_lekchet
    KeysymToUnicodeEntry {
        keysym: 0x00000df8,
        unicode: 0x0e58,
    }, // XK_Thai_lekpaet
    KeysymToUnicodeEntry {
        keysym: 0x00000df9,
        unicode: 0x0e59,
    }, // XK_Thai_lekkao
    KeysymToUnicodeEntry {
        keysym: 0x00000eff,
        unicode: 0x20a9,
    }, // XK_Korean_Won
    KeysymToUnicodeEntry {
        keysym: 0x000020ac,
        unicode: 0x20ac,
    }, // XK_EuroSign
    KeysymToUnicodeEntry {
        keysym: 0x0000fe50,
        unicode: 0x0300,
    }, // XK_dead_grave
    KeysymToUnicodeEntry {
        keysym: 0x0000fe51,
        unicode: 0x0301,
    }, // XK_dead_acute
    KeysymToUnicodeEntry {
        keysym: 0x0000fe52,
        unicode: 0x0302,
    }, // XK_dead_circumflex
    KeysymToUnicodeEntry {
        keysym: 0x0000fe53,
        unicode: 0x0303,
    }, // XK_dead_tilde
    KeysymToUnicodeEntry {
        keysym: 0x0000fe54,
        unicode: 0x0304,
    }, // XK_dead_macron
    KeysymToUnicodeEntry {
        keysym: 0x0000fe55,
        unicode: 0x0306,
    }, // XK_dead_breve
    KeysymToUnicodeEntry {
        keysym: 0x0000fe56,
        unicode: 0x0307,
    }, // XK_dead_abovedot
    KeysymToUnicodeEntry {
        keysym: 0x0000fe57,
        unicode: 0x0308,
    }, // XK_dead_diaeresis
    KeysymToUnicodeEntry {
        keysym: 0x0000fe58,
        unicode: 0x030a,
    }, // XK_dead_abovering
    KeysymToUnicodeEntry {
        keysym: 0x0000fe59,
        unicode: 0x030b,
    }, // XK_dead_doubleacute
    KeysymToUnicodeEntry {
        keysym: 0x0000fe5a,
        unicode: 0x030c,
    }, // XK_dead_caron
    KeysymToUnicodeEntry {
        keysym: 0x0000fe5b,
        unicode: 0x0327,
    }, // XK_dead_cedilla
    KeysymToUnicodeEntry {
        keysym: 0x0000fe5c,
        unicode: 0x0328,
    }, // XK_dead_ogonek
    KeysymToUnicodeEntry {
        keysym: 0x0000fe5d,
        unicode: 0x0345,
    }, // XK_dead_iota
    KeysymToUnicodeEntry {
        keysym: 0x0000fe5e,
        unicode: 0x3099,
    }, // XK_dead_voiced_sound
    KeysymToUnicodeEntry {
        keysym: 0x0000fe5f,
        unicode: 0x309a,
    }, // XK_dead_semivoiced_sound
    KeysymToUnicodeEntry {
        keysym: 0x0000fe60,
        unicode: 0x0323,
    }, // XK_dead_belowdot
    KeysymToUnicodeEntry {
        keysym: 0x0000fe61,
        unicode: 0x0309,
    }, // XK_dead_hook
    KeysymToUnicodeEntry {
        keysym: 0x0000fe62,
        unicode: 0x031b,
    }, // XK_dead_horn
    KeysymToUnicodeEntry {
        keysym: 0x0000fe63,
        unicode: 0x0338,
    }, // XK_dead_stroke
    KeysymToUnicodeEntry {
        keysym: 0x0000fe64,
        unicode: 0x0313,
    }, // XK_dead_abovecomma
    KeysymToUnicodeEntry {
        keysym: 0x0000fe65,
        unicode: 0x0314,
    }, // XK_dead_abovereversedcomma
    KeysymToUnicodeEntry {
        keysym: 0x0000fe66,
        unicode: 0x030f,
    }, // XK_dead_doublegrave
    KeysymToUnicodeEntry {
        keysym: 0x0000fe67,
        unicode: 0x0325,
    }, // XK_dead_belowring
    KeysymToUnicodeEntry {
        keysym: 0x0000fe68,
        unicode: 0x0331,
    }, // XK_dead_belowmacron
    KeysymToUnicodeEntry {
        keysym: 0x0000fe69,
        unicode: 0x032d,
    }, // XK_dead_belowcircumflex
    KeysymToUnicodeEntry {
        keysym: 0x0000fe6a,
        unicode: 0x0330,
    }, // XK_dead_belowtilde
    KeysymToUnicodeEntry {
        keysym: 0x0000fe6b,
        unicode: 0x032e,
    }, // XK_dead_belowbreve
    KeysymToUnicodeEntry {
        keysym: 0x0000fe6c,
        unicode: 0x0324,
    }, // XK_dead_belowdiaeresis
    KeysymToUnicodeEntry {
        keysym: 0x0000fe6d,
        unicode: 0x0311,
    }, // XK_dead_invertedbreve
    KeysymToUnicodeEntry {
        keysym: 0x0000fe6e,
        unicode: 0x0326,
    }, // XK_dead_belowcomma
    KeysymToUnicodeEntry {
        keysym: 0x0000fe6f,
        unicode: 0x00a4,
    }, // XK_dead_currency
    KeysymToUnicodeEntry {
        keysym: 0x0000fe8c,
        unicode: 0x037e,
    }, // XK_dead_greek
];

/// `KeySymToUnicode`: the lookup, built once from the table above.
#[derive(Debug)]
pub struct KeySymToUnicode {
    keysym_to_unicode_map: HashMap<u32, u16>,
}

impl KeySymToUnicode {
    pub fn new() -> Self {
        let mut keysym_to_unicode_map = HashMap::with_capacity(KEYSYM_TO_UNICODE_TABLE.len());
        for entry in KEYSYM_TO_UNICODE_TABLE.iter() {
            // A later row replaces an earlier one with the same keysym, as
            // the assignment to the C++ map does.
            keysym_to_unicode_map.insert(entry.keysym, entry.unicode);
        }
        Self {
            keysym_to_unicode_map,
        }
    }

    /// `KeySymToUnicode::UnicodeFromKeySym`. Returns zero when the keysym
    /// does not stand for a character of the Basic Multilingual Plane.
    pub fn unicode_from_key_sym(&self, keysym: u32) -> u16 {
        // Latin-1 characters have the same representation.
        if (0x0020..=0x007e).contains(&keysym) || (0x00a0..=0x00ff).contains(&keysym) {
            return u16::try_from(keysym).unwrap_or(0);
        }

        // Unicode-style keysyms.
        if keysym & 0xffe0_0000 == 0x0100_0000 {
            let unicode = keysym & 0x001f_ffff;
            if unicode & !0xffff != 0 {
                // Characters outside the Basic Plane are not supported.
                return 0;
            }
            return u16::try_from(unicode).unwrap_or(0);
        }

        // Other keysyms, which are not Unicode-style.
        self.keysym_to_unicode_map
            .get(&keysym)
            .copied()
            .unwrap_or(0)
    }
}

impl Default for KeySymToUnicode {
    fn default() -> Self {
        Self::new()
    }
}

/// `GetKeySymToUnicode`: the process-wide lookup, built on first use.
pub fn get_key_sym_to_unicode() -> &'static KeySymToUnicode {
    static KEYSYM_TO_UNICODE: OnceLock<KeySymToUnicode> = OnceLock::new();
    KEYSYM_TO_UNICODE.get_or_init(KeySymToUnicode::new)
}

/// `GetUnicodeCharacterFromXKeySym`. The keysym is truncated to 32 bits, as
/// the C++ `static_cast<uint32_t>` does.
pub fn get_unicode_character_from_x_keysym(keysym: u64) -> u16 {
    get_key_sym_to_unicode().unicode_from_key_sym(keysym as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_the_rows_of_the_cc_file_in_order() {
        assert_eq!(KEYSYM_TO_UNICODE_TABLE.len(), 733);
        assert_eq!(
            KEYSYM_TO_UNICODE_TABLE[0],
            KeysymToUnicodeEntry {
                keysym: 0xff08,
                unicode: 0x0008
            }
        );
        assert_eq!(
            KEYSYM_TO_UNICODE_TABLE[1],
            KeysymToUnicodeEntry {
                keysym: 0xff09,
                unicode: 0x0009
            }
        );
        assert_eq!(
            KEYSYM_TO_UNICODE_TABLE[27],
            KeysymToUnicodeEntry {
                keysym: 0x01a1,
                unicode: 0x0104
            }
        );
        assert_eq!(
            KEYSYM_TO_UNICODE_TABLE[288],
            KeysymToUnicodeEntry {
                keysym: 0x06c1,
                unicode: 0x0430
            }
        );
        assert_eq!(
            KEYSYM_TO_UNICODE_TABLE[732],
            KeysymToUnicodeEntry {
                keysym: 0xfe8c,
                unicode: 0x037e
            }
        );
    }

    #[test]
    fn control_characters() {
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0xff08), 0x0008); // XK_BackSpace
        assert_eq!(table.unicode_from_key_sym(0xff0d), 0x000d); // XK_Return
        assert_eq!(table.unicode_from_key_sym(0xff1b), 0x001b); // XK_Escape
        assert_eq!(table.unicode_from_key_sym(0xffff), 0x007f); // XK_Delete
    }

    #[test]
    fn keypad_keys_map_to_their_characters() {
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0xff89), 0x0009); // XK_KP_Tab
        assert_eq!(table.unicode_from_key_sym(0xffbd), 0x003d); // XK_KP_Equal
        assert_eq!(table.unicode_from_key_sym(0xffb0), 0x0030); // XK_KP_0
        assert_eq!(table.unicode_from_key_sym(0xffb9), 0x0039); // XK_KP_9
    }

    #[test]
    fn latin_1_keysyms_map_to_themselves() {
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0x0020), 0x0020);
        assert_eq!(table.unicode_from_key_sym(0x0041), 0x0041);
        assert_eq!(table.unicode_from_key_sym(0x007e), 0x007e);
        assert_eq!(table.unicode_from_key_sym(0x00a0), 0x00a0);
        assert_eq!(table.unicode_from_key_sym(0x00ff), 0x00ff);
        // Outside the Latin-1 rule, and not in the table.
        assert_eq!(table.unicode_from_key_sym(0x001f), 0);
        assert_eq!(table.unicode_from_key_sym(0x007f), 0);
    }

    #[test]
    fn other_keysyms_come_from_the_table() {
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0x01a1), 0x0104); // XK_Aogonek
        assert_eq!(table.unicode_from_key_sym(0x06c1), 0x0430); // XK_Cyrillic_a
        assert_eq!(table.unicode_from_key_sym(0x0ce0), 0x05d0); // XK_hebrew_aleph
        assert_eq!(table.unicode_from_key_sym(0xfe8c), 0x037e); // XK_dead_greek
    }

    #[test]
    fn duplicate_keysyms_give_the_same_character() {
        // XK_Greek_LAMDA and XK_Greek_LAMBDA both have keysym 0x07cb.
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0x07cb), 0x039b);
        assert_eq!(table.unicode_from_key_sym(0x07eb), 0x03bb);
    }

    #[test]
    fn unicode_style_keysyms_use_their_low_bits() {
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0x0100_00e9), 0x00e9);
        assert_eq!(table.unicode_from_key_sym(0x0100_20ac), 0x20ac);
        // Outside the Basic Multilingual Plane.
        assert_eq!(table.unicode_from_key_sym(0x0101_0000), 0);
        assert_eq!(table.unicode_from_key_sym(0x011f_ffff), 0);
    }

    #[test]
    fn unknown_keysyms_give_zero() {
        let table = KeySymToUnicode::new();
        assert_eq!(table.unicode_from_key_sym(0), 0);
        assert_eq!(table.unicode_from_key_sym(0xfe00_0000), 0);
    }

    #[test]
    fn keysym_is_truncated_to_32_bits() {
        assert_eq!(
            get_unicode_character_from_x_keysym(0x0000_0001_0000_00e9),
            0x00e9
        );
        assert_eq!(get_unicode_character_from_x_keysym(0xff0d), 0x000d);
        assert_eq!(get_unicode_character_from_x_keysym(0x1_0000_0000), 0);
    }

    #[test]
    fn global_lookup_is_shared() {
        assert!(std::ptr::eq(
            get_key_sym_to_unicode(),
            get_key_sym_to_unicode()
        ));
        assert_eq!(
            get_key_sym_to_unicode().unicode_from_key_sym(0xff0d),
            0x000d
        );
    }
}
