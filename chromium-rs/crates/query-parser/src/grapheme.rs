// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Approximation of extended grapheme cluster boundaries over UTF-8 bytes.
//!
//! This stands in for the ICU character break iterator that
//! `Snippet::ComputeSnippet` uses. A boundary is placed before every scalar
//! value, except before the characters listed in `is_extend` and between CR and
//! LF. The functions work on byte offsets and never panic. An invalid byte is
//! treated as a one-byte character that does not extend the previous one.
//! Offsets that fall inside a character move forward to the next boundary.

/// Returns the character that starts at byte `i`, and its width in bytes.
/// Invalid sequences and offsets at or past the end return `(None, 1)`.
pub(crate) fn decode_at(doc: &[u8], i: usize) -> (Option<char>, usize) {
    let Some(rest) = doc.get(i..) else {
        return (None, 1);
    };
    let window = rest.get(..rest.len().min(4)).unwrap_or(&[]);
    let valid = match std::str::from_utf8(window) {
        Ok(s) => s,
        Err(e) => window
            .get(..e.valid_up_to())
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or(""),
    };
    match valid.chars().next() {
        Some(c) => (Some(c), c.len_utf8()),
        None => (None, 1),
    }
}

fn is_continuation(b: u8) -> bool {
    b & 0xC0 == 0x80
}

/// Returns true for scalar values that attach to the character before them.
/// This covers combining marks, some Thai and Lao marks, ZWJ and variation
/// selectors. The ranges are a hand-picked subset, not the full Unicode tables.
fn is_extend(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0900..=0x0903
            | 0x093A..=0x094F
            | 0x0951..=0x0957
            | 0x0E31
            | 0x0E33
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x0EB1
            | 0x0EB3
            | 0x0EB4..=0x0EBC
            | 0x0EC8..=0x0ECD
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C
            | 0x200D
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

/// Returns the start of the character that ends just before byte `p`.
/// Returns `p - 1` when no valid character ends at `p`. Returns 0 for `p == 0`.
fn prev_char_start(doc: &[u8], p: usize) -> usize {
    for k in 1..=p.min(4) {
        let j = p.saturating_sub(k);
        if let Some(&b) = doc.get(j) {
            if !is_continuation(b) {
                return if decode_at(doc, j).1 == k {
                    j
                } else {
                    p.saturating_sub(1)
                };
            }
        }
    }
    p.saturating_sub(1)
}

/// Returns true if byte offset `i` is a grapheme boundary. Offsets 0 and past
/// the end are always boundaries. An offset inside a character is not.
fn is_boundary(doc: &[u8], i: usize) -> bool {
    if i == 0 || i >= doc.len() {
        return true;
    }
    match doc.get(i) {
        Some(&b) if is_continuation(b) => return false,
        None => return true,
        _ => {}
    }
    let (c, _) = decode_at(doc, i);
    let (prev, _) = decode_at(doc, prev_char_start(doc, i));
    if prev == Some('\r') && c == Some('\n') {
        return false;
    }
    !c.is_some_and(is_extend)
}

fn advance_char(doc: &[u8], i: usize) -> usize {
    i.saturating_add(decode_at(doc, i).1)
}

/// Returns the first boundary at or after `pos`, clamped to the document length.
fn first_boundary_at_or_after(doc: &[u8], pos: usize) -> usize {
    let len = doc.len();
    let mut p = pos;
    while p < len && !is_boundary(doc, p) {
        p = advance_char(doc, p);
    }
    p.min(len)
}

/// Returns the first boundary after `p`. `p` must be less than the length.
fn next_boundary(doc: &[u8], p: usize) -> usize {
    let len = doc.len();
    let mut q = advance_char(doc, p);
    while q < len && !is_boundary(doc, q) {
        q = advance_char(doc, q);
    }
    q.min(len)
}

/// Returns the last boundary before `p`. `p` must be greater than 0.
fn prev_boundary(doc: &[u8], p: usize) -> usize {
    let mut q = prev_char_start(doc, p);
    while q > 0 && !is_boundary(doc, q) {
        q = prev_char_start(doc, q);
    }
    q
}

/// Moves `count` boundaries forward from `pos`, starting at the first boundary
/// at or after `pos`. Returns the boundary reached, and true if the end of the
/// document was reached before `count` moves were made. Without that flag the
/// returned offset is the document length when the count is exhausted there.
pub(crate) fn move_forward(doc: &[u8], pos: usize, count: usize) -> (usize, bool) {
    let len = doc.len();
    let mut p = first_boundary_at_or_after(doc, pos);
    for _ in 0..count {
        if p >= len {
            return (len, true);
        }
        p = next_boundary(doc, p);
    }
    (p, false)
}

/// Moves `count` boundaries backward from `pos`, starting at the first boundary
/// at or after `pos`. Stops at offset 0 when the start is reached.
pub(crate) fn move_backward(doc: &[u8], pos: usize, count: usize) -> usize {
    let mut p = first_boundary_at_or_after(doc, pos);
    for _ in 0..count {
        if p == 0 {
            return 0;
        }
        p = prev_boundary(doc, p);
    }
    p
}
