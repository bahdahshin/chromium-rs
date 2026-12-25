// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/diacritic_utils.{h,cc}`.

// Only Latin letters with accents are covered. Each maps one to one, so
// "æ", "œ" and similar ligatures are not changed.
const CONVERSION_MAP: &[(char, char)] = &[
    ('á', 'a'),
    ('à', 'a'),
    ('â', 'a'),
    ('ä', 'a'),
    ('ā', 'a'),
    ('å', 'a'),
    ('Á', 'A'),
    ('À', 'A'),
    ('Â', 'A'),
    ('Ä', 'A'),
    ('Ā', 'A'),
    ('Å', 'A'),
    ('é', 'e'),
    ('è', 'e'),
    ('ê', 'e'),
    ('ë', 'e'),
    ('ē', 'e'),
    ('É', 'E'),
    ('È', 'E'),
    ('Ê', 'E'),
    ('Ë', 'E'),
    ('Ē', 'E'),
    ('í', 'i'),
    ('ì', 'i'),
    ('î', 'i'),
    ('ï', 'i'),
    ('ī', 'i'),
    ('Í', 'I'),
    ('Ì', 'I'),
    ('Î', 'I'),
    ('Ï', 'I'),
    ('Ī', 'I'),
    ('ó', 'o'),
    ('ò', 'o'),
    ('ô', 'o'),
    ('ö', 'o'),
    ('ō', 'o'),
    ('ø', 'o'),
    ('Ó', 'O'),
    ('Ò', 'O'),
    ('Ô', 'O'),
    ('Ö', 'O'),
    ('Ō', 'O'),
    ('Ø', 'O'),
    ('ú', 'u'),
    ('ù', 'u'),
    ('û', 'u'),
    ('ü', 'u'),
    ('ū', 'u'),
    ('Ú', 'U'),
    ('Ù', 'U'),
    ('Û', 'U'),
    ('Ü', 'U'),
    ('Ū', 'U'),
    ('ý', 'y'),
    ('ỳ', 'y'),
    ('ŷ', 'y'),
    ('ÿ', 'y'),
    ('ȳ', 'y'),
    ('Ý', 'Y'),
    ('Ỳ', 'Y'),
    ('Ŷ', 'Y'),
    ('Ÿ', 'Y'),
    ('Ȳ', 'Y'),
    ('ç', 'c'),
    ('Ç', 'C'),
    ('ñ', 'n'),
    ('Ñ', 'N'),
];

/// Removes diacritics from `text`. For example, "hölzle" becomes "holzle".
pub fn remove_diacritics(text: &[u16]) -> Vec<u16> {
    text.iter()
        .map(|&unit| {
            let mapped = char::from_u32(u32::from(unit)).and_then(|letter| {
                CONVERSION_MAP
                    .iter()
                    .find(|(from, _)| *from == letter)
                    .map(|(_, to)| *to)
            });
            mapped.map_or(unit, |to| to as u16)
        })
        .collect()
}
