// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/editor_menu/public/cpp/editor_helpers.h`
//! and `editor_helpers.cc`.

use ui_gfx_s1::range::Range;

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
/// `selection_range` is in UTF-16 units. A selection that is empty, or that
/// ends after the text, has length 0.
pub fn non_whitespace_and_symbols_length(text: &[u16], selection_range: Range) -> usize {
    let mut start = selection_range.start();
    let mut end = selection_range.end();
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

    fn range(start: usize, end: usize) -> Range {
        Range::try_new(start, end).unwrap_or_default()
    }

    #[test]
    fn strip_whitespace_tests() {
        // (text, selection range, stripped length)
        let cases: [(&str, Range, usize); 13] = [
            ("", range(0, 0), 0),
            (" ", range(0, 1), 0),
            ("a", range(0, 1), 1),
            ("    abc abc abc ", range(0, 4), 0),
            ("    abc abc abc    ", range(15, 19), 0),
            ("    abc abc abc ", range(0, 5), 1),
            ("    abc abc abc    ", range(14, 19), 1),
            ("    abc abc abc ", range(1, 13), 9),
            ("    abc abc abc   ", range(9, 16), 6),
            ("    abc abc abc ", range(15, 16), 0),
            ("    abc abc abc   ", range(14, 16), 1),
            ("    abc abc abc   ", range(14, 18), 1),
            ("    abc abc abc   ", range(0, 18), 11),
        ];
        for (text, selection, expected) in cases {
            assert_eq!(
                non_whitespace_and_symbols_length(&utf16(text), selection),
                expected,
                "text {text:?} range {selection:?}"
            );
        }
    }

    #[test]
    fn range_past_the_end_has_length_zero() {
        assert_eq!(
            non_whitespace_and_symbols_length(&utf16("abc"), range(0, 4)),
            0
        );
    }

    #[test]
    fn punctuation_at_the_ends_is_not_counted() {
        assert_eq!(
            non_whitespace_and_symbols_length(&utf16(".,a.b,"), range(0, 6)),
            3
        );
    }
}
