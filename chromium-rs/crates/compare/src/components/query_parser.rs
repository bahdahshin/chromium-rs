// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use ::query_parser::*;

use crate::input::{put_block, In, Rng};
use crate::output::Out;

const ASCII: &[&str] = &[
    "foo",
    "Bar",
    "a",
    "ab",
    "hello",
    "World",
    "x1",
    "42",
    "3.14",
    "1,000",
    "can't",
    "e.g.",
    "foo_bar",
    "http://a.com/b?c=d",
    "\"",
    "\"",
    "\"",
    " ",
    " ",
    " ",
    " ",
    "\t",
    "\n",
    "-",
    "'",
    ".",
    ",",
    ":",
    "_",
    "a:b",
    "AND",
    "*",
    "foobar",
];

/// Latin, Greek and Cyrillic, with common punctuation.
const EUROPEAN: &[&str] = &[
    "caf\u{e9}",
    "\u{c9}cole",
    "stra\u{df}e",
    "\u{130}stanbul",
    "na\u{ef}ve",
    "\u{39f}\u{394}\u{39f}\u{3a3}",
    "\u{3bb}\u{3cc}\u{3b3}\u{3bf}\u{3c2}",
    "\u{41c}\u{43e}\u{441}\u{43a}\u{432}\u{430}",
    "\u{43c}\u{438}\u{440}",
    "l\u{2019}\u{e9}t\u{e9}",
    "\u{201c}",
    "\u{201d}",
    "\u{2014}",
    "\u{2026}",
    "\u{a0}",
    "\u{b7}",
    "\u{20ac}",
    "\u{fb01}n",
    "\u{141}\u{f3}d\u{17a}",
    " ",
    " ",
    " ",
    " ",
    "\"",
    "\"",
    "foo",
    "42",
    "a",
    "-",
];

/// Scripts and characters that depend on the Unicode tables or dictionaries.
const OTHER: &[&str] = &[
    "\u{65e5}\u{672c}\u{8a9e}",
    "\u{3072}\u{3089}\u{304c}\u{306a}",
    "\u{30ab}\u{30bf}\u{30ab}\u{30ca}",
    "\u{ff71}\u{ff72}",
    "\u{d55c}\u{ad6d}\u{c5b4}",
    "\u{e44}\u{e17}\u{e22}",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627}",
    "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}",
    "e\u{301}",
    "\u{1f600}",
    "\u{1f468}\u{200d}\u{1f469}",
    "\u{1f1eb}\u{1f1f7}",
    "\u{ad}",
    "\u{200d}",
    "\u{b2}",
    "\u{4e2d}\u{6587}",
    " ",
    " ",
    " ",
    "\"",
    "foo",
    "42",
    "\u{10437}",
];

fn put_text(rng: &mut Rng, out: &mut Vec<u8>, words: &[&str], max: usize) {
    let text = rng.text(words, max);
    let mut units: Vec<u16> = String::from_utf8_lossy(&text).encode_utf16().collect();
    if words != ASCII && rng.one_in(30) && !units.is_empty() {
        let at = rng.range(0, units.len() - 1);
        units[at] = *rng.pick(&[0xd800, 0xdc00, 0xfffe]);
    }
    if words == ASCII {
        units.iter_mut().for_each(|u| *u &= 0x7f);
    }
    let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    put_block(out, &bytes);
}

fn generate(rng: &mut Rng, words: &[&str]) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 0, 1, 1, 2, 3]);
    let mut out = vec![mode];
    match mode {
        0 => {
            out.push(rng.u8());
            put_text(rng, &mut out, words, 7);
            put_text(rng, &mut out, words, 16);
        }
        1 => {
            let count = rng.range(0, 7);
            out.push(count as u8);
            let gap = *rng.pick(&[10, 100, 255]);
            for _ in 0..count {
                out.push(rng.range(0, gap) as u8);
                out.push(rng.u8());
            }
            let mut text = rng.text(words, 150);
            if words == ASCII {
                text.iter_mut().for_each(|b| *b &= 0x7f);
            }
            out.extend(text);
        }
        2 => {
            // As from the SQLite function offsets(): groups of four integers.
            // The C++ has undefined behavior for anything shorter.
            put_block(&mut out, rng.pick(&["0", "1", "10"]).as_bytes());
            let mut text = String::new();
            for _ in 0..rng.range(1, 9) {
                let numbers = [0, 2, 40, 12].map(|max| rng.range(0, max));
                let column = rng.pick(&["0", "0", "1", "10"]);
                text += &format!(" {column} {} {} {}", numbers[1], numbers[2], numbers[3]);
            }
            let text = text.trim_start().as_bytes().to_vec();
            put_block(&mut out, &text);
        }
        _ => {
            let len = 2 * rng.range(0, 12);
            out.extend(rng.bytes(len));
        }
    }
    out
}

pub fn generate_ascii(rng: &mut Rng) -> Vec<u8> {
    generate(rng, ASCII)
}

pub fn generate_european(rng: &mut Rng) -> Vec<u8> {
    generate(rng, EUROPEAN)
}

pub fn generate_other(rng: &mut Rng) -> Vec<u8> {
    generate(rng, OTHER)
}

fn text(input: &mut In) -> Vec<u16> {
    input
        .block()
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

fn dump(matches: &[MatchPosition], out: &mut Out) {
    for (start, end) in matches {
        out.f("start", *start);
        out.f("end", *end);
    }
}

fn query(input: &mut In, out: &mut Out) {
    let algorithm = if input.u8().is_multiple_of(2) {
        MatchingAlgorithm::Default
    } else {
        MatchingAlgorithm::AlwaysPrefixSearch
    };
    let query = text(input);
    let text = text(input);
    out.f(
        "long_enough",
        is_word_long_enough_for_prefix_search(&query, algorithm),
    );
    let (sqlite, count) = parse_query(&query, algorithm);
    out.f("count", count);
    out.f("sqlite", sqlite.as_slice());
    for word in parse_query_words(&query, algorithm) {
        out.f("word", word.as_slice());
    }
    let nodes = parse_query_nodes(&query, algorithm);
    for node in &nodes {
        out.f("is_word", node.is_word());
    }
    let matches = does_query_match_text(&text, &nodes);
    out.f("match", matches.is_some());
    if let Some(matches) = matches {
        out.accept();
        dump(&matches, out);
    }
    let words = extract_query_words(&text);
    for word in &words {
        out.f("position", word.position);
        out.f("text_word", word.word.as_slice());
    }
    out.f("match_words", does_query_match_words(&words, &nodes, false));
    out.f("match_exact", does_query_match_words(&words, &nodes, true));
}

fn snippets(input: &mut In, out: &mut Out) {
    let mut matches = Vec::new();
    let mut end = 0;
    for _ in 0..input.u8() % 8 {
        let start = end + usize::from(input.u8());
        end = start + usize::from(input.u8() % 32) + 1;
        matches.push((start, end));
    }
    let document = input.rest();
    matches.retain(|m| m.1 <= document.len());
    match Snippet::compute(&matches, document) {
        Ok(snippet) => {
            out.accept();
            out.f("text", snippet.text());
            dump(snippet.matches(), out);
        }
        Err(error) => out.line(&error.to_string()),
    }
}

fn offsets(input: &mut In, out: &mut Out) {
    let column = String::from_utf8_lossy(input.block()).into_owned();
    let offsets = String::from_utf8_lossy(input.block()).into_owned();
    let matches = Snippet::extract_match_positions(&offsets, &column);
    if !matches.is_empty() {
        out.accept();
    }
    dump(&matches, out);
}

fn coalesce(input: &mut In, out: &mut Out) {
    let mut matches = Vec::new();
    while !input.is_empty() {
        let start = usize::from(input.u8());
        matches.push((start, start + usize::from(input.u8() % 32)));
    }
    sort_and_coalesce_match_positions(&mut matches);
    out.accept();
    dump(&matches, out);
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 4 {
        0 => query(input, out),
        1 => snippets(input, out),
        2 => offsets(input, out),
        _ => coalesce(input, out),
    }
}
