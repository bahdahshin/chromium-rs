// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/editor_menu/public/cpp/editor_helpers.h`
//! and `editor_helpers.cc`.

/// The characters that are not counted at the ends of a selection: space, tab,
/// newline, full stop and comma. `kStripedSymbols` of the C++ file.
const STRIPED_SYMBOLS: [u16; 5] = [
    b' ' as u16,
    b'\t' as u16,
    b'\n' as u16,
    b'.' as u16,
    b',' as u16,
];

/// `NonWhitespaceAndSymbolsLength`: the length of the selection after the
/// whitespace and the symbols at both of its ends are removed.
///
/// `selection_start` and `selection_end` are the bounds of the selection in
/// UTF-16 units, as `gfx::Range::start()` and `end()`. A selection that is
/// empty, or that ends after the text, has length 0.
pub fn non_whitespace_and_symbols_length(
    text: &[u16],
    selection_start: usize,
    selection_end: usize,
) -> usize {
    let mut start = selection_start;
    let mut end = selection_end;
    if start >= end || end > text.len() {
        return 0;
    }
    while start < end
        && (STRIPED_SYMBOLS.contains(&text[start]) || STRIPED_SYMBOLS.contains(&text[end - 1]))
    {
        if STRIPED_SYMBOLS.contains(&text[start]) {
            start += 1;
        } else {
            end -= 1;
        }
    }
    end - start
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn strip_whitespace_tests() {
        // (text, selection start, selection end, stripped length)
        let cases: [(&str, usize, usize, usize); 13] = [
            ("", 0, 0, 0),
            (" ", 0, 1, 0),
            ("a", 0, 1, 1),
            ("    abc abc abc ", 0, 4, 0),
            ("    abc abc abc    ", 15, 19, 0),
            ("    abc abc abc ", 0, 5, 1),
            ("    abc abc abc    ", 14, 19, 1),
            ("    abc abc abc ", 1, 13, 9),
            ("    abc abc abc   ", 9, 16, 6),
            ("    abc abc abc ", 15, 16, 0),
            ("    abc abc abc   ", 14, 16, 1),
            ("    abc abc abc   ", 14, 18, 1),
            ("    abc abc abc   ", 0, 18, 11),
        ];
        for (text, start, end, expected) in cases {
            assert_eq!(
                non_whitespace_and_symbols_length(&utf16(text), start, end),
                expected,
                "text {text:?} range {start}..{end}"
            );
        }
    }

    #[test]
    fn range_past_the_end_has_length_zero() {
        assert_eq!(non_whitespace_and_symbols_length(&utf16("abc"), 0, 4), 0);
    }

    #[test]
    fn punctuation_at_the_ends_is_not_counted() {
        assert_eq!(non_whitespace_and_symbols_length(&utf16(".,a.b,"), 0, 6), 3);
    }
}
