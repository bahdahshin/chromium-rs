// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the C++ `std::u16string`, `base::` and `std::` calls that the
//! ports use. They are not counted in PORTED.tsv.

use ui_gfx_s1::range::Range;

/// `std::u16string::npos`.
pub(crate) const NPOS: usize = usize::MAX;

/// Makes a range. C++ CHECKs that the bounds fit in 32 bits. Such text cannot
/// occur here, so the invalid range is returned instead of aborting.
pub(crate) fn range(start: usize, end: usize) -> Range {
    Range::try_new(start, end).unwrap_or_else(Range::invalid_range)
}

/// `std::u16string::find(needle, pos)`, which returns `NPOS` when not found.
pub(crate) fn find_from(hay: &[u16], needle: &[u16], pos: usize) -> usize {
    if pos > hay.len() {
        return NPOS;
    }
    if needle.is_empty() {
        return pos;
    }
    let Some(tail) = hay.get(pos..) else {
        return NPOS;
    };
    tail.windows(needle.len())
        .position(|window| window == needle)
        .map_or(NPOS, |offset| pos + offset)
}

/// `std::u16string::find(needle)` from the start.
pub(crate) fn find(hay: &[u16], needle: &[u16]) -> usize {
    find_from(hay, needle, 0)
}

/// `base::EqualsCaseInsensitiveASCII` for two equal-length spans. Only ASCII
/// letters are folded.
pub(crate) fn equals_case_insensitive_ascii(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(&x, &y)| fold_ascii(x) == fold_ascii(y))
}

fn fold_ascii(c: u16) -> u16 {
    if (0x41..=0x5A).contains(&c) {
        c + 0x20
    } else {
        c
    }
}

/// `base::JoinString(parts, separator)`.
pub(crate) fn join(parts: &[Vec<u16>], separator: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(separator);
        }
        out.extend_from_slice(part);
    }
    out
}

/// `base::ContainsOnlyChars(word, base::kWhitespaceUTF16)`.
pub(crate) fn is_whitespace_unit(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D
            | 0x20
            | 0x85
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

pub(crate) fn contains_only_whitespace(text: &[u16]) -> bool {
    text.iter().all(|&c| is_whitespace_unit(c))
}

/// `std::max(a, b)` for doubles: `a < b ? b : a`.
pub(crate) fn cpp_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min(a, b)` for doubles: `b < a ? b : a`.
pub(crate) fn cpp_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max_element`: index of the first largest value, using `<`.
pub(crate) fn max_element_index(values: &[f64]) -> usize {
    let mut largest = 0;
    for (i, value) in values.iter().enumerate() {
        if values.get(largest).is_some_and(|best| *best < *value) {
            largest = i;
        }
    }
    largest
}

/// `std::max({...})` over a list of doubles.
pub(crate) fn cpp_max_of(values: &[f64]) -> f64 {
    values
        .get(max_element_index(values))
        .copied()
        .unwrap_or(0.0)
}
