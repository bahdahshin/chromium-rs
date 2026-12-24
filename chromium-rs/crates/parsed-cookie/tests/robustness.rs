// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Deterministic robustness test. Pseudo-random and truncated inputs go through
// every public entry point. The test checks that nothing panics and that the
// parser's invariants hold.

use parsed_cookie::{parse_cookie_expiration_time, ParsedCookie};

/// A xorshift64 generator with a fixed seed, so runs are repeatable.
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

    /// Returns a value in `0..n`. `n` must be non-zero.
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

/// Bytes that exercise the delimiters, terminators, control characters and
/// high bytes.
const ALPHABET: &[u8] = b"=; \t\r\n\0abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:,.-+/\"\\()<>?@[]{}|~_`!#$%&'*\x01\x1f\x7f\x80\xc3\xff";

/// Fragments of cookie lines and dates.
const FRAGMENTS: &[&[u8]] = &[
    b"expires=",
    b"path=",
    b"domain=",
    b"max-age=",
    b"secure",
    b"httponly",
    b"samesite=",
    b"priority=",
    b"partitioned",
    b"Sat, ",
    b"15-Apr-17",
    b" 21:01:22",
    b" GMT",
    b"Jan",
    b"Dec",
    b"99999",
    b"4294967295",
    b"2147483648",
    b"1969",
    b"12:34:56:",
    b"::",
    b"31 Apr",
    b"29 Feb 2011",
    b"0x1F",
    b"Lax",
    b"None",
    b"High",
    b"/",
    b".example.com",
];

/// Runs every public entry point on `line` and checks the invariants.
fn exercise(line: &[u8]) {
    let mut pc = ParsedCookie::new(line);

    // A cookie is valid exactly when its status includes it.
    assert_eq!(pc.is_valid(), pc.status().is_include());

    // Reads on a valid cookie must stay within the documented limits.
    if pc.is_valid() {
        assert!(
            pc.name().len() + pc.value().len() <= ParsedCookie::MAX_COOKIE_NAME_PLUS_VALUE_SIZE
        );
        pc.for_each_attribute(|_, value| {
            assert!(value.len() <= ParsedCookie::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE);
            true
        });
    }

    let _ = pc.token();
    let _ = pc.path();
    let _ = pc.domain();
    let _ = pc.expires();
    let _ = pc.max_age();
    let _ = pc.same_site();
    let _ = pc.priority();
    let _ = pc.number_of_attributes();
    let _ = pc.nameless_cookie_line_parse_type();
    let _ = pc.is_secure();
    let _ = pc.is_http_only();
    let _ = pc.is_partitioned();
    let _ = pc.to_cookie_line();

    // Setters take attacker-controlled bytes too.
    let _ = pc.set_name(line);
    let _ = pc.set_value(line);
    let _ = pc.set_path(line);
    let _ = pc.set_domain(line);
    let _ = pc.set_expires(line);
    let _ = pc.set_max_age(line);
    let _ = pc.set_same_site(line);
    let _ = pc.set_priority(line);
    let _ = pc.set_is_secure(line.len().is_multiple_of(2));
    let _ = pc.set_is_http_only(line.len().is_multiple_of(3));
    let _ = pc.set_is_partitioned(line.len().is_multiple_of(5));
    let _ = pc.to_cookie_line();

    let _ = ParsedCookie::find_first_terminator(line);
    let _ = ParsedCookie::parse_token_string(line);
    let _ = ParsedCookie::parse_value_string(line);
    let _ = ParsedCookie::value_matches_parsed_value(line);
    let _ = ParsedCookie::is_valid_cookie_name(line);
    let _ = ParsedCookie::is_valid_cookie_value(line);
    let _ = ParsedCookie::is_valid_cookie_name_value_pair(line, line);
    let _ = ParsedCookie::cookie_attribute_value_has_valid_size(line);

    let _ = parse_cookie_expiration_time(line);
}

#[test]
fn random_and_truncated_inputs_do_not_panic() {
    let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);
    let mut buf: Vec<u8> = Vec::new();

    for _ in 0..1_000 {
        buf.clear();
        let pieces = rng.below(14);
        for _ in 0..pieces {
            if rng.below(2) == 0 {
                buf.push(ALPHABET[rng.below(ALPHABET.len())]);
            } else {
                buf.extend_from_slice(FRAGMENTS[rng.below(FRAGMENTS.len())]);
            }
        }
        exercise(&buf);
        // Every prefix of the input is also a possible truncated input.
        for end in 0..buf.len() {
            exercise(&buf[..end]);
        }
    }
}

#[test]
fn long_inputs_are_handled_without_panic() {
    // Lines longer than every size limit, built from delimiters and fields.
    let long_semicolons = vec![b';'; 5_000];
    exercise(&long_semicolons);

    let mut long_pairs = b"a=b".to_vec();
    for _ in 0..1_000 {
        long_pairs.extend_from_slice(b"; x=y");
    }
    exercise(&long_pairs);

    let huge_value = vec![b'v'; 10_000];
    let mut line = b"n=".to_vec();
    line.extend_from_slice(&huge_value);
    exercise(&line);
    assert!(!ParsedCookie::new(&line).is_valid());

    let long_date = vec![b'1'; 10_000];
    assert_eq!(parse_cookie_expiration_time(&long_date), None);
}
