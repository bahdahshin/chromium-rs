// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/utf16_indexing.h` and `.cc`: indexes into UTF-16 text that never
//! point into the middle of a surrogate pair.
//!
//! An index `i` points between code units. Where it points into a surrogate
//! pair, the index counts the lead unit, not the trail unit. The index at the
//! end of the text is valid.

/// `CBU16_IS_LEAD`: a high surrogate.
fn is_lead(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

/// `CBU16_IS_TRAIL`: a low surrogate.
fn is_trail(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

/// `IsValidCodePointIndex`: whether `index` does not point into the middle of a
/// surrogate pair. An index at or past the end is valid.
pub fn is_valid_code_point_index(s: &[u16], index: usize) -> bool {
    if index == 0 || index >= s.len() {
        return true;
    }
    match (s.get(index - 1), s.get(index)) {
        (Some(&previous), Some(&current)) => !(is_trail(current) && is_lead(previous)),
        _ => true,
    }
}

/// `UTF16IndexToOffset`: the number of code points from `base` to `pos`. It is
/// negative when `pos` is before `base`.
pub fn utf16_index_to_offset(s: &[u16], base: usize, pos: usize) -> isize {
    debug_assert!(base <= s.len());
    debug_assert!(pos <= s.len());
    let mut base = base;
    let mut pos = pos;
    let mut delta: isize = 0;
    while base < pos {
        delta += isize::from(is_valid_code_point_index(s, base));
        base += 1;
    }
    while pos < base {
        delta -= isize::from(is_valid_code_point_index(s, pos));
        pos += 1;
    }
    delta
}

/// `UTF16OffsetToIndex`: the index that is `offset` code points from `base`.
pub fn utf16_offset_to_index(s: &[u16], base: usize, offset: isize) -> usize {
    debug_assert!(base <= s.len());
    let mut offset = offset;
    let mut pos = base;
    // As in `utf16_index_to_offset`, the lead unit of a pair is counted. Moving
    // forward checks the unit at `pos`, then moves on. Moving backward moves
    // first, then checks the unit at `pos`.
    while offset > 0 && pos < s.len() {
        offset -= isize::from(is_valid_code_point_index(s, pos));
        pos += 1;
    }
    while offset < 0 && pos > 0 {
        pos -= 1;
        offset += isize::from(is_valid_code_point_index(s, pos));
    }
    debug_assert_eq!(offset, 0);
    // The second half of a surrogate pair has zero length, so the result is
    // ambiguous there. Pick the valid index after it.
    if !is_valid_code_point_index(s, pos) {
        pos += 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_offset_conversions() {
        // A valid surrogate pair surrounded by unpaired surrogates.
        let foo: [u16; 6] = [0xDC00, 0xD800, 0xD800, 0xDFFF, 0xDFFF, 0xDBFF];
        let s = foo.as_slice();
        let the_invalid_index = 3;
        for i in 0..=s.len() {
            assert_eq!(
                i != the_invalid_index,
                is_valid_code_point_index(s, i),
                "index {i}"
            );
        }
        for i in 0..=s.len() {
            for j in i..=s.len() {
                let mut offset = (j - i) as isize;
                if i <= the_invalid_index && j > the_invalid_index {
                    offset -= 1;
                }
                assert_eq!(offset, utf16_index_to_offset(s, i, j), "{i} {j}");
                assert_eq!(-offset, utf16_index_to_offset(s, j, i), "{j} {i}");

                let adjusted_j = if j == the_invalid_index { j + 1 } else { j };
                assert_eq!(
                    adjusted_j,
                    utf16_offset_to_index(s, i, offset),
                    "{i} {offset}"
                );
                let adjusted_i = if i == the_invalid_index { i + 1 } else { i };
                assert_eq!(
                    adjusted_i,
                    utf16_offset_to_index(s, j, -offset),
                    "{j} {offset}"
                );
            }
        }
    }

    #[test]
    fn empty_text() {
        assert!(is_valid_code_point_index(&[], 0));
        assert_eq!(0, utf16_index_to_offset(&[], 0, 0));
        assert_eq!(0, utf16_offset_to_index(&[], 0, 0));
    }
}
