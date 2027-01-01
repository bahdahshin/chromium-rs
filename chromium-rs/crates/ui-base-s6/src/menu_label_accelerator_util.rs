// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the mnemonic "&" of menu labels. Port of
//! `ui/base/accelerators/menu_label_accelerator_util.{h,cc}`.
//!
//! Labels are UTF-16, as `std::u16string` is, so they are `&[u16]`.

/// Returns the first UTF-16 unit of the lowercase form of `unit`, as
/// `base::i18n::ToLower(...)[0]` does. A lone surrogate is returned as it is.
fn lower_first_unit(unit: u16) -> u16 {
    let Some(c) = char::from_u32(u32::from(unit)) else {
        return unit;
    };
    let Some(lower) = c.to_lowercase().next() else {
        return unit;
    };
    let mut buffer = [0u16; 2];
    lower
        .encode_utf16(&mut buffer)
        .first()
        .copied()
        .unwrap_or(unit)
}

/// Returns the lowercased mnemonic of `label`: the unit after the first "&"
/// that is not part of an "&&" pair. Returns 0 if there is none.
pub fn get_mnemonic(label: &[u16]) -> u16 {
    const AMPERSAND: u16 = b'&' as u16;
    let mut index = 0;
    loop {
        let Some(found) = label
            .get(index..)
            .and_then(|rest| rest.iter().position(|&u| u == AMPERSAND))
        else {
            return 0;
        };
        index += found;
        if index + 1 != label.len() {
            match label.get(index + 1) {
                Some(&next) if next != AMPERSAND => {
                    // The C++ notes that the Turkish locale lowercases 'I' differently here
                    // (crbug.com/81719). This port lowercases without a locale.
                    return lower_first_unit(next);
                }
                _ => index += 1,
            }
        }
        index += 1;
    }
}

/// Returns `label` with every "&" doubled, so that it is shown as it is.
pub fn escape_menu_label_ampersands(label: &[u16]) -> Vec<u16> {
    const AMPERSAND: u16 = b'&' as u16;
    let mut out = Vec::with_capacity(label.len());
    for &unit in label {
        out.push(unit);
        if unit == AMPERSAND {
            out.push(AMPERSAND);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn get_mnemonic_cases() {
        let cases: [(&str, u16); 6] = [
            ("", 0),
            ("Exit", 0),
            ("E&xit", u16::from(b'x')),
            ("E&&xit", 0),
            ("E&xi&t", u16::from(b'x')),
            ("Exit&", 0),
        ];
        for (label, mnemonic) in cases {
            assert_eq!(get_mnemonic(&u16s(label)), mnemonic, "label {label:?}");
        }
    }

    #[test]
    fn escape_menu_label_ampersands_cases() {
        let cases: [(&str, &str); 12] = [
            ("nothing", "nothing"),
            ("foo &bar", "foo &&bar"),
            ("foo &&bar", "foo &&&&bar"),
            ("foo &&&bar", "foo &&&&&&bar"),
            ("&foo bar", "&&foo bar"),
            ("&&foo bar", "&&&&foo bar"),
            ("&&&foo bar", "&&&&&&foo bar"),
            ("&foo &bar", "&&foo &&bar"),
            ("&&foo &&bar", "&&&&foo &&&&bar"),
            ("f&o&o ba&r", "f&&o&&o ba&&r"),
            ("foo_&_bar", "foo_&&_bar"),
            ("&_foo_bar_&", "&&_foo_bar_&&"),
        ];
        for (input, output) in cases {
            assert_eq!(escape_menu_label_ampersands(&u16s(input)), u16s(output));
        }
    }
}
