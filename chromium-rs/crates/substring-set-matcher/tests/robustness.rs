// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic randomized test. It builds matchers from pseudo-random and
//! truncated inputs, checks them against a brute-force search, and checks that
//! nothing panics.

use std::collections::BTreeSet;

use substring_set_matcher::{MatcherStringPattern, SubstringSetMatcher};

/// xorshift64 generator with a fixed seed, so the test is deterministic.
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
        if n == 0 {
            return 0;
        }
        (self.next_u64() % n as u64) as usize
    }
}

const ALPHABET: &[u8] = &[0x00, 0x01, b'a', b'b', b'c', 0xff];

fn random_bytes(rng: &mut XorShift64, max_len: usize) -> Vec<u8> {
    let len = rng.below(max_len + 1);
    (0..len)
        .map(|_| ALPHABET[rng.below(ALPHABET.len())])
        .collect()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
}

/// Brute-force reference. The first pattern with a given byte string is the
/// only one considered, matching the deduplication in `build`.
fn naive_matches(patterns: &[MatcherStringPattern], text: &[u8]) -> BTreeSet<usize> {
    let mut seen: Vec<&[u8]> = Vec::new();
    let mut out = BTreeSet::new();
    for pattern in patterns {
        if seen.contains(&pattern.pattern()) {
            continue;
        }
        seen.push(pattern.pattern());
        if contains(text, pattern.pattern()) {
            out.insert(pattern.id());
        }
    }
    out
}

/// Parses `data` as a list of patterns: each pattern is a length byte
/// (reduced to 0..=5) followed by that many bytes. A truncated pattern keeps
/// whatever bytes remain. The ID is the pattern's index.
fn parse_patterns(data: &[u8]) -> Vec<MatcherStringPattern> {
    let mut patterns = Vec::new();
    let mut pos = 0usize;
    while let Some(&len_byte) = data.get(pos) {
        pos += 1;
        let len = usize::from(len_byte % 6);
        let end = pos.saturating_add(len).min(data.len());
        let bytes = data.get(pos..end).unwrap_or(&[]).to_vec();
        pattern_push(&mut patterns, bytes);
        pos = end;
    }
    patterns
}

fn pattern_push(patterns: &mut Vec<MatcherStringPattern>, bytes: Vec<u8>) {
    let id = patterns.len();
    patterns.push(MatcherStringPattern::new(bytes, id));
}

#[test]
fn random_sets_agree_with_naive_search() {
    let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);
    for _ in 0..3000 {
        let count = rng.below(12);
        let mut patterns = Vec::new();
        for _ in 0..count {
            let bytes = random_bytes(&mut rng, 5);
            // IDs come from a small range, so duplicate IDs also occur.
            let id = rng.below(8);
            patterns.push(MatcherStringPattern::new(bytes, id));
        }

        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        assert_eq!(patterns.is_empty(), matcher.is_empty());

        for _ in 0..4 {
            let text = random_bytes(&mut rng, 14);
            let expected = naive_matches(&patterns, &text);
            let matches = matcher.find_matches(&text);
            assert_eq!(expected, matches, "text {text:?}, patterns {patterns:?}");
            assert_eq!(!expected.is_empty(), matcher.any_match(&text));
        }
    }
}

#[test]
fn truncated_and_random_inputs_do_not_panic() {
    let mut rng = XorShift64(0x0123_4567_89ab_cdef);

    // Random blob of pattern data. Every prefix is parsed and matched,
    // which covers truncated patterns and truncated length bytes.
    let blob: Vec<u8> = (0..160).map(|_| rng.next_u64() as u8).collect();
    for end in 0..=blob.len() {
        let data = blob.get(..end).unwrap_or(&[]);
        let patterns = parse_patterns(data);
        if let Ok(matcher) = SubstringSetMatcher::build(&patterns) {
            let text = random_bytes(&mut rng, 20);
            let expected = naive_matches(&patterns, &text);
            assert_eq!(expected, matcher.find_matches(&text));
        }
    }

    // Arbitrary bytes as text against a fixed matcher.
    let fixed = SubstringSetMatcher::build(&[
        MatcherStringPattern::new(b"\x00\xff".to_vec(), 1),
        MatcherStringPattern::new(b"ab".to_vec(), 2),
    ])
    .expect("build");
    for _ in 0..2000 {
        let text: Vec<u8> = (0..(rng.below(64))).map(|_| rng.next_u64() as u8).collect();
        let expected = naive_matches(
            &[
                MatcherStringPattern::new(b"\x00\xff".to_vec(), 1),
                MatcherStringPattern::new(b"ab".to_vec(), 2),
            ],
            &text,
        );
        assert_eq!(expected, fixed.find_matches(&text));
    }
}
