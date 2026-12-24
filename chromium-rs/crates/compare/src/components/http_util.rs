// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use ::http_util::*;

use crate::input::{put_block, In, Rng};
use crate::output::Out;

const NAMES: &[&str] = &[
    "GET",
    "HEAD",
    "PUT",
    "POST",
    "DELETE",
    "get",
    "Set-Cookie",
    "date",
    "expires",
    "last-modified",
    "location",
    "retry-after",
    "WWW-Authenticate",
    "proxy-",
    "sec-",
    "Sec-Fetch",
    "content-length",
    "user-agent",
    "accept-charset",
    "x-http-method",
    "X-HTTP-Method-Override",
    "cookie",
    "TRACE",
    "OPTIONS",
    "strict-transport-security",
    " ",
    "\t",
    "\r\n",
    "'",
    "*",
    "%",
    ", ",
    "te",
    "via",
    "upgrade",
    "referer",
    "host",
    "access-control-request-method",
];
const QUOTED: &[&str] = &["\"", "\"", "'", "\\", "\\\"", "a", "b c", "\\\\", "\0", "x"];
const HEADERS: &[&str] = &[
    "HTTP/1.1 200 OK",
    "http/",
    "HTTP",
    "\r\n",
    "\r\n",
    "\r\n",
    "\n",
    "\n",
    "\r",
    "Foo: bar",
    "a:b",
    "Set-Cookie: x",
    " ",
    "\t",
    "\0",
    ": ",
    ":",
    " continued",
    "\n\n",
    "\r\n\r\n",
];
const RANGES: &[&str] = &[
    "bytes",
    "bytes=",
    "bytes=",
    "bytes=",
    "Bytes",
    "bytes ",
    "=",
    "-",
    "-",
    "-",
    ",",
    " ",
    "\t",
    "0",
    "1",
    "10",
    "99",
    "100",
    "/",
    "*",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551616",
    "00",
    "+1",
    "bytes 0-50/51",
    "0-99",
    "50-",
    "-50",
    ", ",
];
const ENCODINGS: &[&str] = &[
    "gzip",
    "br",
    "deflate",
    "x-gzip",
    "compress",
    "x-compress",
    "identity",
    "*",
    ",",
    ", ",
    ";",
    "q=",
    "q=0",
    "q=1",
    "q=1.000",
    "q=0.5",
    "q=0.000",
    "q=1.001",
    "GZIP",
    " ",
    "zstd",
    "\"",
    "Q=0",
    "q=0.0001",
    "; q=0",
];
const HSTS: &[&str] = &[
    "max-age=",
    "Max-Age",
    "max-age=1",
    "max-age=\"10\"",
    "31536000",
    "31536001",
    "4294967296",
    ";",
    "; ",
    ";",
    "includeSubDomains",
    "INCLUDESUBDOMAINS",
    "=",
    "\"",
    " ",
    "\t",
    "foo",
    "bar=\"x;y\"",
    "0",
    "-1",
    "max-age=0",
    "+5",
    "preload",
];
const PAIRS: &[&str] = &[
    "a",
    "alpha",
    "beta",
    "=",
    "=",
    "=",
    ";",
    "; ",
    ",",
    ",",
    "\"",
    "\"",
    "'",
    "\\",
    " ",
    "\t",
    "'x'",
    "\"q\\\"r\"",
    "b=2",
    "\n",
    ":",
    ": ",
    "name: value",
];
const LANGUAGES: &[&str] = &[
    "en-US", "en", "en-GB", "fr", "fr-CA", "zh-TW", "de-de", ",", ",", ",", ",", " ", "q=0.5",
    "es-419", "a-b-c", "-", "en-",
];

/// Text in the shape of each header, or free text when `one_in(4)`.
fn encoding_list(rng: &mut Rng) -> Vec<u8> {
    let mut out = String::new();
    for index in 0..rng.range(0, 5) {
        if index > 0 {
            out.push_str(rng.pick(&[",", ", ", " ,"]));
        }
        out.push_str(rng.pick(&[
            "gzip", "br", "x-gzip", "compress", "*", "identity", "DEFLATE",
        ]));
        if rng.one_in(2) {
            out.push_str(rng.pick(&[";q=", "; q=", ";q =", ";Q="]));
            out.push_str(rng.pick(&[
                "0", "1", "0.5", "0.123", "1.0", "0.", "1.1", "0.1234", "2", ".5", "",
            ]));
        }
    }
    out.into_bytes()
}

fn hsts(rng: &mut Rng) -> Vec<u8> {
    let mut parts = vec![format!("max-age={}", rng.edge())];
    for _ in 0..rng.range(0, 3) {
        parts.push((*rng.pick(&["includeSubDomains", "foo", "a=b", "c=\"d e\"", "", " "])).into());
    }
    if rng.one_in(2) {
        parts.reverse();
    }
    parts.join(rng.pick(&[";", "; ", " ; "])).into_bytes()
}

fn ranges(rng: &mut Rng) -> Vec<u8> {
    let number = |rng: &mut Rng| match rng.range(0, 6) {
        0 => rng.edge(),
        _ => rng.range(0, 200) as u64,
    };
    let (a, b, c) = (number(rng), number(rng), number(rng));
    match rng.range(0, 4) {
        0 => format!("bytes={a}-{b}"),
        1 => format!("bytes={a}-, -{b},{c}-{}", c.saturating_add(9)),
        2 => format!("bytes {a}-{b}/{c}"),
        3 => format!(
            "bytes {a}-{}/{}",
            a.saturating_add(b),
            a.saturating_add(b).saturating_add(c)
        ),
        _ => format!("bytes = \t{a} - {b}"),
    }
    .into_bytes()
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6, 7]);
    let mut out = vec![mode];
    let shaped = !rng.one_in(3);
    match mode {
        0 => {
            for max in [2, 3] {
                let text = rng.text(NAMES, max);
                put_block(&mut out, &text);
            }
        }
        1 => {
            let mut text = rng.text(QUOTED, 8);
            if shaped {
                text.insert(0, b'"');
                text.push(b'"');
            }
            out.extend(text);
        }
        2 => {
            out.push(if rng.one_in(3) {
                rng.range(0, 30) as u8
            } else {
                0
            });
            if shaped {
                out.extend_from_slice(&b"xxxxxHTTP/1.0 200 OK\r\n"[rng.range(0, 5)..]);
            }
            out.extend(rng.text(HEADERS, 14));
        }
        3 => {
            let size = if rng.one_in(3) {
                rng.edge()
            } else {
                rng.range(0, 200) as u64
            };
            out.extend_from_slice(&size.to_le_bytes());
            let text = if shaped {
                ranges(rng)
            } else {
                rng.text(RANGES, 9)
            };
            out.extend(text);
        }
        4 => {
            out.push(rng.u8());
            for _ in 0..3 {
                let value = match rng.range(0, 3) {
                    0 => rng.edge(),
                    1 => rng.edge().wrapping_neg(),
                    _ => rng.range(0, 100) as u64,
                };
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        5 => {
            let text = match rng.range(0, 3) {
                0 => encoding_list(rng),
                1 => hsts(rng),
                2 => rng.text(ENCODINGS, 8),
                _ => rng.text(HSTS, 8),
            };
            out.extend(text);
        }
        6 => {
            out.push(rng.u8());
            put_block(
                &mut out,
                rng.pick(&["\n", "\r\n", ",", ";", ";", ",", "\0", "&"])
                    .as_bytes(),
            );
            out.extend(rng.text(PAIRS, 14));
        }
        _ => {
            let code = if rng.one_in(4) {
                rng.edge() as u32
            } else {
                rng.range(90, 610) as u32
            };
            out.extend_from_slice(&code.to_le_bytes());
            out.extend(rng.text(LANGUAGES, 12));
        }
    }
    out
}

fn dump(mut range: HttpByteRange, size: i64, out: &mut Out) {
    out.f("first", range.first_byte_position());
    out.f("last", range.last_byte_position());
    out.f("suffix", range.suffix_length());
    out.f("is_suffix", range.is_suffix_byte_range());
    out.f("has_first", range.has_first_byte_position());
    out.f("has_last", range.has_last_byte_position());
    out.f("valid", range.is_valid());
    if let Some(header) = range.header_value() {
        out.accept();
        out.hex("header", header.as_bytes());
    }
    let ok = range.compute_bounds(size);
    out.f("bounds", ok);
    out.f("again", range.compute_bounds(size));
    if ok {
        out.f("first", range.first_byte_position());
        out.f("last", range.last_byte_position());
    }
}

fn characters(s: &[u8], t: &[u8], out: &mut Out) {
    for &c in s {
        out.f("lws", is_lws(c));
        out.f("token", is_token_char(c));
        out.f("control", is_control_char(c));
    }
    if is_token(s) {
        out.accept();
    }
    out.f("is_token", is_token(s));
    out.f("is_parm_name", is_parm_name(s));
    out.f("is_valid_name", is_valid_header_name(s));
    out.f("is_valid_value", is_valid_header_value(s));
    out.f("is_non_coalescing", is_non_coalescing_header(s));
    out.f("is_safe", is_safe_header(s, t));
    out.f("is_method_safe", is_method_safe(s));
    out.f("is_method_idempotent", is_method_idempotent(s));
    out.hex("trim", trim_lws(s));
    let (begin, end) = trim_lws_range(s, 0, s.len());
    out.f("begin", begin);
    out.f("end", end);
}

fn quotes(s: &[u8], out: &mut Out) {
    out.hex("unquote", unquote(s));
    let strict = strict_unquote(s);
    out.f("strict", strict.is_some());
    if let Some(text) = strict {
        out.accept();
        out.hex("strict_unquote", &text);
    }
    out.hex("quote", quote(s));
}

fn raw_headers(s: &[u8], start: usize, out: &mut Out) {
    let mut offset = |name: &str, value: Option<usize>| {
        out.f(name, value.map_or(-1, |v| v as i64));
    };
    offset("status_line", locate_start_of_status_line(s));
    offset("end", locate_end_of_headers(s, start));
    offset("end_additional", locate_end_of_additional_headers(s, start));
    if locate_end_of_headers(s, start).is_some() {
        out.accept();
    }
    let raw = assemble_raw_headers(s);
    out.hex("raw", &raw);
    out.hex("back", convert_headers_back_to_http_response(&raw));
}

fn parse_ranges(s: &[u8], size: i64, out: &mut Out) {
    let ranges = parse_range_header(s);
    out.f("ranges", ranges.is_some());
    for range in ranges.unwrap_or_default() {
        dump(range, size, out);
    }
    for allow in [false, true] {
        let range = parse_fetch_single_range(s, allow);
        out.f("fetch", range.is_some());
        if let Some(range) = range {
            dump(range, size, out);
        }
    }
    let range = parse_content_range_header_for_206(s);
    out.f("content_range", range.is_some());
    if let Some(range) = range {
        out.accept();
        out.f("first", range.first_byte_position);
        out.f("last", range.last_byte_position);
        out.f("length", range.instance_length);
    }
}

fn byte_range(input: &mut In, out: &mut Out) {
    let number = |input: &mut In| input.u64() as i64;
    let range = match input.u8() % 4 {
        0 => HttpByteRange::new(),
        1 => {
            let first = number(input);
            HttpByteRange::bounded(first, number(input))
        }
        2 => HttpByteRange::right_unbounded(number(input)),
        _ => HttpByteRange::suffix(number(input)),
    };
    dump(range, number(input), out);
}

fn encodings(s: &[u8], out: &mut Out) {
    for encodings in [parse_accept_encoding(s), parse_content_encoding(s)] {
        out.f("encodings", encodings.is_some());
        for encoding in encodings.unwrap_or_default() {
            out.accept();
            out.hex("encoding", &encoding);
        }
    }
    let hsts = parse_hsts_header(s);
    out.f("hsts", hsts.is_some());
    if let Some(hsts) = hsts {
        out.accept();
        out.f("max_age", hsts.max_age.as_secs());
        out.f("include_subdomains", hsts.include_subdomains);
    }
}

fn iterators(s: &[u8], delimiters: &[u8], options: u8, out: &mut Out) {
    let mut headers = HeadersIterator::new(s, delimiters);
    while headers.get_next() {
        out.f("name_begin", headers.name_begin());
        out.f("name_end", headers.name_end());
        out.f("values_begin", headers.values_begin());
        out.f("values_end", headers.values_end());
        out.hex("name", headers.name());
        out.hex("values", headers.values());
    }
    let delimiter = delimiters.first().copied().unwrap_or(b',');
    let mut values = ValuesIterator::new(s, delimiter, options & 1 != 0);
    while let Some(value) = values.next() {
        out.f("value_begin", values.value_begin());
        out.f("value_end", values.value_end());
        out.hex("value", value);
    }
    let required = if options & 2 != 0 {
        Values::Required
    } else {
        Values::NotRequired
    };
    let strict = if options & 4 != 0 {
        Quotes::Strict
    } else {
        Quotes::NotStrict
    };
    let mut pairs = NameValuePairsIterator::with_options(s, delimiter, required, strict);
    while pairs.get_next() {
        out.accept();
        out.hex("name", pairs.name());
        out.hex("value", pairs.value());
        out.hex("raw", pairs.raw_value());
        out.f("quoted", pairs.value_is_quoted());
    }
    out.f("valid", pairs.valid());
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 8 {
        0 => {
            let first = input.block();
            characters(first, input.block(), out);
        }
        1 => quotes(input.rest(), out),
        2 => {
            let start = input.u8();
            let text = input.rest();
            raw_headers(text, usize::from(start).min(text.len()), out);
        }
        3 => {
            let size = input.u64() as i64;
            parse_ranges(input.rest(), size, out);
        }
        4 => byte_range(input, out),
        5 => encodings(input.rest(), out),
        6 => {
            let options = input.u8();
            let delimiters = input.block();
            iterators(input.rest(), delimiters, options, out);
        }
        _ => {
            let code = input.u32() as i32;
            out.f("code", map_status_code_for_histogram(code));
            out.f("count", status_codes_for_histogram().len());
            let text = input.rest();
            let expanded = expand_language_list(text);
            if !expanded.is_empty() {
                out.accept();
            }
            out.hex("expand", &expanded);
            out.hex("accept", generate_accept_language_header(text));
        }
    }
}
