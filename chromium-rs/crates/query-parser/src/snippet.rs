// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/query_parser/snippet.{h,cc}`.
//!
//! Match positions are `(start, end)` pairs. Positions from
//! `Snippet::extract_match_positions` are byte offsets into the document, and
//! positions in `Snippet::matches` are UTF-16 offsets into the snippet text.

use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Unbounded};

use crate::grapheme::{move_backward, move_forward};

/// A half-open `(start, end)` range.
pub type MatchPosition = (usize, usize);

/// Merges `end` into the pair that starts at `start`, then absorbs the pairs
/// after it that begin at or before its end. This is `CoalescePositionsFrom`.
fn coalesce_from(matches: &mut BTreeMap<usize, usize>, start: usize) {
    let Some(mut end) = matches.get(&start).copied() else {
        return;
    };
    while let Some((next_start, next_end)) = matches
        .range((Excluded(start), Unbounded))
        .next()
        .map(|(&s, &e)| (s, e))
    {
        if end < next_start {
            break;
        }
        end = end.max(next_end);
        matches.remove(&next_start);
    }
    matches.insert(start, end);
}

/// Adds `(start, end)` to `matches`, which maps each start to its end. This is
/// the C++ `AddMatch`, including its quirks. When a new range starts before the
/// next pair and ends inside it, C++ sets the next pair to `(start, end)`
/// instead of extending it to the larger end. That part of the next pair is
/// dropped. The port keeps this so that the results match C++.
fn add_match(matches: &mut BTreeMap<usize, usize>, start: usize, end: usize) {
    if matches.is_empty() {
        matches.insert(start, end);
        return;
    }
    // The first pair that starts at or after `start`, like `std::lower_bound`.
    let next = matches.range(start..).next().map(|(&s, &e)| (s, e));
    if let Some((next_start, next_end)) = next {
        if next_start == start {
            if end > next_end {
                matches.insert(start, end);
                coalesce_from(matches, start);
            }
            return;
        }
    }
    let Some((prev_start, prev_end)) = matches.range(..start).next_back().map(|(&s, &e)| (s, e))
    else {
        // Nothing starts before `start`, so the new pair goes first.
        matches.insert(start, end);
        coalesce_from(matches, start);
        return;
    };
    if start <= prev_end && end > prev_end {
        matches.insert(prev_start, end);
        coalesce_from(matches, prev_start);
    } else if end > prev_end {
        match next {
            Some((next_start, _)) if end >= next_start => {
                matches.remove(&next_start);
                matches.insert(start, end);
                coalesce_from(matches, start);
            }
            _ => {
                matches.insert(start, end);
            }
        }
    }
}

/// The snippet window size, in grapheme approximations (see `grapheme`).
const SNIPPET_CONTEXT: usize = 50;
/// The snippet stops growing once it reaches this many UTF-16 units.
const SNIPPET_MAX_LENGTH: usize = 200;
const ELLIPSIS: &str = " ... ";

/// Returned by `Snippet::compute` when a match is invalid. The C++ code
/// hits a CHECK failure in this case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnippetError {
    /// A match is empty or reversed, or it extends past the document. Also
    /// returned when a match overlaps or precedes the match before it.
    InvalidMatches,
}

impl std::fmt::Display for SnippetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnippetError::InvalidMatches => f.write_str("invalid snippet match positions"),
        }
    }
}

impl std::error::Error for SnippetError {}

/// A snippet of a document, and the positions of the matches within it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snippet {
    text: Vec<u16>,
    matches: Vec<MatchPosition>,
}

/// Converts bytes to UTF-16. Invalid UTF-8 becomes U+FFFD.
fn utf8_to_utf16(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes).encode_utf16().collect()
}

/// Returns true if the next match starts within the snippet window after
/// `prev_end`. The window is `SNIPPET_CONTEXT` graphemes.
fn is_next_match_within_window(document: &[u8], prev_end: usize, next_start: usize) -> bool {
    if next_start < prev_end.saturating_add(SNIPPET_CONTEXT) {
        return true;
    }
    let (current, ran_off_end) = move_forward(document, prev_end, SNIPPET_CONTEXT);
    ran_off_end || next_start < current
}

/// Returns true if `c` is whitespace in the C `isspace` sense, as used by
/// `base::SplitString` with `TRIM_WHITESPACE`.
fn is_c_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

/// Parses a decimal integer like C `atoi`. Leading whitespace, an optional
/// sign and digits are read, and parsing stops at the first other byte. Values
/// outside the `i32` range saturate. C leaves that case undefined.
fn c_atoi(s: &str) -> i32 {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while matches!(
        bytes.get(i),
        Some(b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
    ) {
        i += 1;
    }
    let mut negative = false;
    match bytes.get(i) {
        Some(b'-') => {
            negative = true;
            i += 1;
        }
        Some(b'+') => i += 1,
        _ => {}
    }
    let limit = i64::from(i32::MAX) + 1;
    let mut value: i64 = 0;
    while let Some(&d) = bytes.get(i) {
        if !d.is_ascii_digit() {
            break;
        }
        value = (value * 10 + i64::from(d - b'0')).min(limit);
        i += 1;
    }
    let signed = if negative { -value } else { value };
    signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Snippet {
    /// Parses an offsets string from a SQLite full-text index, for example
    /// `"0 0 1 2 0 0 4 1"`. Each match is four integers: column, query term,
    /// byte offset and length. Returns the `(start, end)` pairs for matches in
    /// the column named by `column_num`. The pairs are built with the C++
    /// `AddMatch` rules, so they are sorted by start (see `add_match` for one
    /// quirk).
    ///
    /// A group that would give `end < start` is skipped. The C++ code hits a
    /// CHECK failure there. A trailing group of fewer than four integers is
    /// ignored.
    pub fn extract_match_positions(offsets: &str, column_num: &str) -> Vec<MatchPosition> {
        if offsets.is_empty() {
            return Vec::new();
        }
        let tokens: Vec<&str> = offsets
            .split(' ')
            .map(|t| t.trim_matches(is_c_whitespace))
            .collect();
        let mut matches: BTreeMap<usize, usize> = BTreeMap::new();
        for group in tokens.chunks_exact(4) {
            let &[column, _term, offset, length] = group else {
                continue;
            };
            if column != column_num {
                continue;
            }
            // Mirror the C `size_t` conversions, which wrap for negative values.
            let start = c_atoi(offset) as isize as usize;
            let end = start.wrapping_add(c_atoi(length) as isize as usize);
            if end < start {
                continue;
            }
            add_match(&mut matches, start, end);
        }
        matches.into_iter().collect()
    }

    /// Computes the snippet of `document` around `matches`.
    ///
    /// `matches` are byte ranges into `document`, in ascending order, and they
    /// must not overlap. The document is treated as UTF-8 but may contain
    /// invalid bytes. Each match is copied into the text and marked in
    /// `matches`. Text up to `SNIPPET_CONTEXT` graphemes before and after each
    /// match is included, with " ... " between separate parts. Once the text
    /// reaches `SNIPPET_MAX_LENGTH` UTF-16 units, no more matches are added.
    pub fn compute(matches: &[MatchPosition], document: &[u8]) -> Result<Self, SnippetError> {
        let len = document.len();
        let mut text: Vec<u16> = Vec::new();
        let mut out_matches = Vec::with_capacity(matches.len());
        let mut start = 0usize;

        for (i, &(match_start, match_end)) in matches.iter().enumerate() {
            if match_end <= match_start || match_end > len {
                return Err(SnippetError::InvalidMatches);
            }

            // Context before the match.
            let context_start = move_backward(document, match_start, SNIPPET_CONTEXT);
            start = start.max(context_start);
            if start < match_start {
                if start > 0 {
                    text.extend(ELLIPSIS.encode_utf16());
                }
                text.extend(utf8_to_utf16(
                    document.get(start..match_start).unwrap_or(&[]),
                ));
            }

            // The match itself.
            let first = text.len();
            text.extend(utf8_to_utf16(
                document.get(match_start..match_end).unwrap_or(&[]),
            ));
            out_matches.push((first, text.len()));

            // Context after the match, up to the next match or the window end.
            let end = match matches.get(i + 1) {
                Some(&(next_start, _))
                    if is_next_match_within_window(document, match_end, next_start) =>
                {
                    if next_start < match_end || next_start > len {
                        return Err(SnippetError::InvalidMatches);
                    }
                    text.extend(utf8_to_utf16(
                        document.get(match_end..next_start).unwrap_or(&[]),
                    ));
                    next_start
                }
                _ => {
                    let (end, _) = move_forward(document, match_end, SNIPPET_CONTEXT);
                    if end < match_end || end > len {
                        return Err(SnippetError::InvalidMatches);
                    }
                    text.extend(utf8_to_utf16(document.get(match_end..end).unwrap_or(&[])));
                    if end < len {
                        text.extend(ELLIPSIS.encode_utf16());
                    }
                    end
                }
            };
            start = end;

            if text.len() >= SNIPPET_MAX_LENGTH {
                break;
            }
        }

        Ok(Snippet {
            text,
            matches: out_matches,
        })
    }

    /// The snippet text as UTF-16.
    pub fn text(&self) -> &[u16] {
        &self.text
    }

    /// The matches within `text()`, as UTF-16 `(start, end)` pairs.
    pub fn matches(&self) -> &[MatchPosition] {
        &self.matches
    }
}
