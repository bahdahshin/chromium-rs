// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use substring_set_matcher::{MatcherStringPattern, SubstringSetMatcher};

use crate::input::{put_block, In, Rng};
use crate::output::Out;

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    // A small alphabet makes patterns overlap and share suffixes.
    let letters = *rng.pick(&[1, 2, 3, 26, 256]);
    let word = |rng: &mut Rng, max: usize| -> Vec<u8> {
        let len = rng.range(0, max);
        (0..len)
            .map(|_| (rng.range(0, letters - 1) as u8).wrapping_add(b'a'))
            .collect()
    };
    let mut out = Vec::new();
    let count = if rng.one_in(10) {
        rng.range(0, 255)
    } else {
        rng.range(0, 12)
    };
    out.push(count as u8);
    let mut patterns: Vec<Vec<u8>> = Vec::new();
    for id in 0..count {
        let pattern = word(rng, 8);
        // Duplicate patterns are outside the C++ contract. See COMPARISON.md.
        let pattern = if patterns.contains(&pattern) {
            let mut unique = pattern;
            unique.extend_from_slice(format!("#{id}").as_bytes());
            unique
        } else {
            pattern
        };
        put_block(&mut out, &pattern);
        let id = if rng.one_in(2000) {
            (1 << 23) - 2 + rng.range(0, 2)
        } else {
            id
        };
        out.extend_from_slice(&(id as u32).to_le_bytes());
        patterns.push(pattern);
    }
    for _ in 0..rng.range(1, 4) {
        let mut text = word(rng, 40);
        if !patterns.is_empty() && rng.one_in(2) {
            text.extend_from_slice(rng.pick(&patterns));
            text.extend(word(rng, 5));
        }
        put_block(&mut out, &text);
    }
    out
}

pub fn run(input: &mut In, out: &mut Out) {
    let count = input.u8();
    let patterns: Vec<MatcherStringPattern> = (0..count)
        .map(|_| {
            let text = input.block();
            MatcherStringPattern::new(text, input.u32() as usize)
        })
        .collect();
    let matcher = SubstringSetMatcher::build(&patterns);
    out.f("built", matcher.is_ok());
    let Ok(matcher) = matcher else { return };
    out.f("empty", matcher.is_empty());
    while !input.is_empty() {
        let text = input.block();
        let matches = matcher.find_matches(text);
        if !matches.is_empty() {
            out.accept();
        }
        out.f("match", !matches.is_empty());
        out.f("ids", matches);
        out.f("any", matcher.any_match(text));
    }
}
