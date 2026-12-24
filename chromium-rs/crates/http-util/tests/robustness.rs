// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deterministic robustness test. It feeds pseudo-random and truncated byte
//! strings to the public parsers. The only checks are that nothing panics and
//! that results documented as valid really are. The generator is a fixed-seed
//! xorshift, so failures can be reproduced.

use http_util::{
    assemble_raw_headers, convert_headers_back_to_http_response, expand_language_list,
    generate_accept_language_header, is_method_idempotent, is_method_safe, is_parm_name,
    is_safe_header, is_token, locate_end_of_additional_headers, locate_end_of_headers,
    locate_start_of_status_line, parse_accept_encoding, parse_content_encoding,
    parse_content_range_header_for_206, parse_fetch_single_range, parse_hsts_header,
    parse_range_header, quote, strict_unquote, trim_lws_range, unquote, HeadersIterator,
    HttpByteRange, NameValuePairsIterator, Quotes, Values, ValuesIterator,
};

struct XorShift(u64);

impl XorShift {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        let n = u64::try_from(n).unwrap_or(u64::MAX).max(1);
        usize::try_from(self.next_u64() % n).unwrap_or(0)
    }
}

/// Bytes that are interesting to the parsers, mixed with random ones.
const INTERESTING: &[u8] = b" \t\r\n\x0B\x0C\0\"\\=;,:-+/*'%()<>@?[]{}0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.!#$&_~|";

fn random_input(rng: &mut XorShift) -> Vec<u8> {
    let len = rng.below(48);
    (0..len)
        .map(|_| {
            if rng.below(4) == 0 {
                u8::try_from(rng.next_u64() & 0xFF).unwrap_or(0)
            } else {
                INTERESTING
                    .get(rng.below(INTERESTING.len()))
                    .copied()
                    .unwrap_or(b'x')
            }
        })
        .collect()
}

/// Runs every parser on `input` and checks the invariants the API documents.
fn exercise(input: &[u8], rng: &mut XorShift) {
    let _ = parse_hsts_header(input);
    let _ = unquote(input);
    let _ = strict_unquote(input);
    let _ = quote(input);
    let _ = locate_start_of_status_line(input);
    let _ = locate_end_of_headers(input, rng.below(input.len() + 2));
    let _ = locate_end_of_additional_headers(input, rng.below(input.len() + 2));
    let _ = convert_headers_back_to_http_response(input);
    let _ = expand_language_list(input);
    let _ = generate_accept_language_header(input);
    let _ = parse_accept_encoding(input);
    let _ = parse_content_encoding(input);
    let _ = is_safe_header(input, input);
    let _ = is_token(input);
    let _ = is_parm_name(input);
    let _ = is_method_safe(input);
    let _ = is_method_idempotent(input);

    let raw = assemble_raw_headers(input);
    // Assembled headers never contain CR, LF or the NUL line separator
    // inside a line, and the result always ends with a NUL pair.
    assert!(!raw.contains(&b'\n'));
    assert!(!raw.contains(&b'\r'));
    assert!(raw.ends_with(&[0, 0]));

    for value in ValuesIterator::new(input, b',', true) {
        assert!(!value.is_empty());
    }
    for _ in ValuesIterator::new(input, b',', false) {}

    let mut headers = HeadersIterator::new(input, b"\r\n");
    while headers.get_next() {
        let name = headers.name();
        assert!(is_token(name));
        let _ = headers.values();
    }

    for options in [Quotes::Strict, Quotes::NotStrict] {
        for values in [Values::Required, Values::NotRequired] {
            let mut pairs = NameValuePairsIterator::with_options(input, b';', values, options);
            let mut steps = 0usize;
            while pairs.get_next() {
                let _ = pairs.name();
                let _ = pairs.value();
                steps += 1;
                // Every step consumes at least one byte of input.
                assert!(steps <= input.len() + 1);
            }
        }
    }

    let _ = trim_lws_range(
        input,
        rng.below(input.len() + 3),
        rng.below(input.len() + 3),
    );

    if let Some(ranges) = parse_range_header(input) {
        assert!(!ranges.is_empty());
    }
    let _ = parse_content_range_header_for_206(input);

    if let Some(range) = parse_fetch_single_range(input, true) {
        let _ = range.is_valid();
    }
    let _ = parse_fetch_single_range(input, false);

    // A range that parses with valid bounds must produce a header value and
    // bounds that fit the object.
    let size = i64::try_from(rng.below(1 << 20)).unwrap_or(0);
    if let Some(mut range) = parse_fetch_single_range(input, true) {
        if range.is_valid() && range.compute_bounds(size) {
            assert!(range.first_byte_position() >= 0);
            assert!(range.last_byte_position() < size.max(1));
            assert!(range.header_value().is_some());
        }
    }
    let _ = HttpByteRange::suffix(i64::try_from(rng.next_u64() >> 1).unwrap_or(i64::MAX))
        .compute_bounds(size);
}

#[test]
fn random_and_truncated_inputs_do_not_panic() {
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
    for i in 0..4000 {
        let input = random_input(&mut rng);
        exercise(&input, &mut rng);

        // Also feed every prefix of some inputs, since truncation is a common
        // failure mode for parsers.
        if i % 8 == 0 {
            for end in 0..=input.len() {
                let prefix = input.get(..end).unwrap_or(&[]);
                exercise(prefix, &mut rng);
            }
        }
    }
}

#[test]
fn extreme_numbers_do_not_panic() {
    let big = b"999999999999999999999999999999999999999999999999999999999999";
    let mut inputs: Vec<Vec<u8>> = vec![
        b"bytes=-".to_vec(),
        b"bytes=0-0".to_vec(),
        b"max-age=99999999999999999999999999".to_vec(),
        b"bytes 0-9223372036854775807/9223372036854775807".to_vec(),
        b"bytes 9223372036854775807-9223372036854775807/9223372036854775807".to_vec(),
    ];
    inputs.push([b"bytes=".as_slice(), big.as_slice(), b"-".as_slice()].concat());
    inputs.push([b"bytes=-".as_slice(), big.as_slice()].concat());
    let mut rng = XorShift(7);
    for input in &inputs {
        exercise(input, &mut rng);
    }
    for size in [0, 1, i64::MAX] {
        let mut range = HttpByteRange::suffix(i64::MAX);
        let _ = range.compute_bounds(size);
        let mut range = HttpByteRange::bounded(i64::MAX, i64::MAX);
        let _ = range.compute_bounds(size);
    }
}
