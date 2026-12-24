// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random and truncated inputs
//! through every public entry point. The check is that nothing panics and that
//! the results keep their basic invariants. It also compares
//! `Snippet::extract_match_positions` with a literal translation of the C++
//! `AddMatch`, which works on a sorted `Vec`.

#![allow(clippy::indexing_slicing)]

use query_parser::{
    does_query_match_text, does_query_match_words, extract_query_words, parse_query,
    parse_query_nodes, parse_query_words, sort_and_coalesce_match_positions, MatchingAlgorithm,
    Snippet,
};

/// A xorshift64 generator with a fixed seed, so runs are reproducible.
struct XorShift64(u64);

impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Returns a value in `0..n`, or 0 when `n` is 0.
    fn below(&mut self, n: usize) -> usize {
        match u64::try_from(n) {
            Ok(n) if n > 0 => usize::try_from(self.next_u64() % n).unwrap_or(0),
            _ => 0,
        }
    }
}

// Code units that exercise the parser: quotes, punctuation that can join words,
// digits, whitespace, Hangul, Thai marks, a combining mark, lone and paired
// surrogates, and case-changing letters.
const UNIT_POOL: &[u16] = &[
    0x22, 0xAB, 0xBB, 0x201C, 0x201D, 0x201E, 0x61, 0x62, 0x41, 0x42, 0x30, 0x31, 0x2E, 0x27, 0x3A,
    0x2C, 0x3B, 0x20, 0x09, 0x0A, 0x0D, 0x2A, 0x21, 0x2019, 0xAC00, 0xD7A3, 0x0130, 0x03A3, 0x0301,
    0x0E33, 0x0E31, 0x200D, 0xD800, 0xDC00, 0xD83D, 0xDE00, 0xFFFD, 0x4E00, 0x3042, 0x00B7, 0x5F,
    0x203F, 0x30A2, 0xFF66,
];

// Bytes for snippet documents. Includes invalid UTF-8 and partial sequences.
const BYTE_POOL: &[u8] = &[
    b'a', b'b', b'Z', b'0', b' ', b'\r', b'\n', 0x80, 0xBF, 0xC3, 0xA9, 0xE0, 0xB8, 0x83, 0xF0,
    0x9F, 0x98, 0x80, 0xFF, 0xED, 0xA0, 0x80, 0x81,
];

// Characters for offsets strings.
const OFFSET_POOL: &[char] = &[
    '0', '1', '2', '3', '9', ' ', '-', '+', '\t', 'x', '7', '\u{0B}',
];

fn random_units(rng: &mut XorShift64, max_len: usize) -> Vec<u16> {
    let len = rng.below(max_len + 1);
    (0..len)
        .map(|_| {
            UNIT_POOL
                .get(rng.below(UNIT_POOL.len()))
                .copied()
                .unwrap_or(0x61)
        })
        .collect()
}

fn random_bytes(rng: &mut XorShift64, max_len: usize) -> Vec<u8> {
    let len = rng.below(max_len + 1);
    (0..len)
        .map(|_| {
            BYTE_POOL
                .get(rng.below(BYTE_POOL.len()))
                .copied()
                .unwrap_or(b'a')
        })
        .collect()
}

/// Returns sorted, non-overlapping `(start, end)` pairs within `0..=len`.
fn random_valid_matches(rng: &mut XorShift64, len: usize) -> Vec<(usize, usize)> {
    let mut points: Vec<usize> = (0..rng.below(12)).map(|_| rng.below(len + 1)).collect();
    points.sort_unstable();
    points
        .chunks_exact(2)
        .filter_map(|pair| match pair {
            &[a, b] if a < b => Some((a, b)),
            _ => None,
        })
        .collect()
}

fn check_parse(rng: &mut XorShift64, query: &[u16]) {
    let algorithms = [
        MatchingAlgorithm::Default,
        MatchingAlgorithm::AlwaysPrefixSearch,
    ];
    for algorithm in algorithms {
        let (sqlite, count) = parse_query(query, algorithm);
        let words = parse_query_words(query, algorithm);
        // The SQLite word count and the word list must agree.
        assert_eq!(count, words.len());
        assert!(sqlite.len() >= words.iter().map(Vec::len).sum::<usize>());

        let nodes = parse_query_nodes(query, algorithm);
        let text = random_units(rng, 40);
        if let Some(positions) = does_query_match_text(&text, &nodes) {
            for &(start, end) in &positions {
                assert!(start <= end && end <= text.len());
            }
            for pair in positions.windows(2) {
                if let &[prev, next] = pair {
                    assert!(next.0 > prev.1, "positions must be merged and sorted");
                }
            }
        }
        let query_words = extract_query_words(&text);
        let _ = does_query_match_words(&query_words, &nodes, false);
        let _ = does_query_match_words(&query_words, &nodes, true);
    }
}

fn check_snippet(rng: &mut XorShift64) {
    let document = random_bytes(rng, 200);
    let len = document.len();

    // Valid, sorted, non-overlapping matches must always produce a snippet.
    let valid = random_valid_matches(rng, len);
    let snippet = Snippet::compute(&valid, &document).expect("valid matches are accepted");
    let text_len = snippet.text().len();
    for &(start, end) in snippet.matches() {
        assert!(start <= end && end <= text_len);
    }

    // Arbitrary matches may be rejected, but must never panic.
    let arbitrary: Vec<(usize, usize)> = (0..rng.below(6))
        .map(|_| (rng.below(len + 3), rng.below(len + 3)))
        .collect();
    let _ = Snippet::compute(&arbitrary, &document);
}

/// The C++ `CoalescePositionsFrom`. The pair at `index` absorbs the pairs after
/// it that begin at or before its end.
fn reference_coalesce_from(matches: &mut Vec<(usize, usize)>, index: usize) {
    let i = index + 1;
    while i < matches.len() && matches[index].1 >= matches[i].0 {
        matches[index].1 = matches[index].1.max(matches[i].1);
        matches.remove(i);
    }
}

/// A literal translation of the C++ `AddMatch` over a sorted `Vec`. It is the
/// reference for the `BTreeMap` version in `src/snippet.rs`.
fn reference_add_match(matches: &mut Vec<(usize, usize)>, start: usize, end: usize) {
    if matches.is_empty() {
        matches.push((start, end));
        return;
    }
    // Like `std::lower_bound` on the first element.
    let i = matches.partition_point(|m| m.0 < start);
    if i < matches.len() && matches[i].0 == start {
        if end > matches[i].1 {
            matches[i].1 = end;
            reference_coalesce_from(matches, i);
        }
    } else if i == 0 {
        matches.insert(0, (start, end));
        reference_coalesce_from(matches, 0);
    } else {
        let p = i - 1;
        if start <= matches[p].1 && end > matches[p].1 {
            matches[p].1 = end;
            reference_coalesce_from(matches, p);
        } else if end > matches[p].1 {
            if i == matches.len() || end < matches[i].0 {
                matches.insert(i, (start, end));
            } else {
                // The C++ code assigns `end` here, not the larger of the two.
                matches[i].0 = start;
                matches[i].1 = end;
                reference_coalesce_from(matches, i);
            }
        }
    }
}

/// Checks `extract_match_positions` against the reference on random groups.
fn check_extract_matches_reference(rng: &mut XorShift64) {
    let count = rng.below(12);
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut offsets = String::new();
    for _ in 0..count {
        let start = rng.below(30);
        let len = rng.below(12);
        pairs.push((start, start + len));
        offsets.push_str(&format!("0 0 {start} {len} "));
    }
    let mut reference = Vec::new();
    for &(start, end) in &pairs {
        reference_add_match(&mut reference, start, end);
    }
    assert_eq!(reference, Snippet::extract_match_positions(&offsets, "0"));
}

fn check_offsets(rng: &mut XorShift64) {
    let len = rng.below(60);
    let offsets: String = (0..len)
        .map(|_| {
            OFFSET_POOL
                .get(rng.below(OFFSET_POOL.len()))
                .copied()
                .unwrap_or('0')
        })
        .collect();
    let matches = Snippet::extract_match_positions(&offsets, "0");
    for pair in matches.windows(2) {
        if let &[prev, next] = pair {
            assert!(next.0 > prev.1);
        }
    }
    let mut raw: Vec<(usize, usize)> = (0..rng.below(10))
        .map(|_| (rng.below(20), rng.below(20)))
        .collect();
    sort_and_coalesce_match_positions(&mut raw);
    for pair in raw.windows(2) {
        if let &[prev, next] = pair {
            assert!(next.0 > prev.1);
        }
    }
}

#[test]
fn random_and_truncated_inputs_do_not_panic() {
    let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);
    for _ in 0..600 {
        let query = random_units(&mut rng, 40);
        // Every prefix of the query is also checked, to cover truncated input.
        for end in 0..=query.len() {
            if let Some(prefix) = query.get(..end) {
                check_parse(&mut rng, prefix);
            }
        }
        check_snippet(&mut rng);
        check_offsets(&mut rng);
        check_extract_matches_reference(&mut rng);
    }
}
