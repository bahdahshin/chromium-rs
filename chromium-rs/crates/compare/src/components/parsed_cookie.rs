// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use parsed_cookie::{
    parse_cookie_expiration_time, CookiePriority, CookieSameSite, CookieSameSiteString,
    ExclusionReason, NamelessCookieLineParseType, ParsedCookie, WarningReason,
};

use crate::input::{put_block, In, Rng};
use crate::output::Out;

const WORDS: &[&str] = &[
    "a",
    "name",
    "value",
    "=",
    "=",
    "=",
    ";",
    ";",
    "; ",
    " ",
    "\t",
    "\"",
    "Path=/",
    "path",
    "/foo",
    "Domain=example.com",
    "domain=",
    "Expires=Wed, 21 Oct 2015 07:28:00 GMT",
    "Max-Age=100",
    "max-age",
    "Secure",
    "secure",
    "HttpOnly",
    "httponly=x",
    "SameSite=Lax",
    "samesite=NONE",
    "SameSite=strict",
    "SameSite=Extended",
    "SameSite",
    "SameSite=foo",
    "Priority=High",
    "priority=low",
    "Priority=foo",
    "Partitioned",
    "\r",
    "\n",
    "\0",
    "\x7f",
    "\u{e9}",
    ",",
    "__Host-",
];
const ATTRIBUTES: &[&str] = &[
    "Path",
    "Domain",
    "Expires",
    "Max-Age",
    "Secure",
    "HttpOnly",
    "SameSite",
    "Priority",
    "Partitioned",
    "foo",
    "",
];
const DATES: &[&str] = &[
    "Wed", "Thursday", ",", " ", " ", " ", "-", ":", "Jan", "feb", "March", "APR", "may", "Dec",
    "Sept", "1", "01", "21", "31", "30", "29", "32", "69", "70", "99", "00", "1600", "1601",
    "1969", "1970", "2000", "2024", "2038", "9999", "30827", "99999", "07:28:00", "23:59:59",
    "24:00:00", "12:60:00", "1:2:3", "GMT", "PM", "+0100", "(x)", "7",
];

fn cookie_line(rng: &mut Rng) -> Vec<u8> {
    if rng.one_in(3) {
        return rng.text(WORDS, 10);
    }
    let mut out = Vec::new();
    match rng.range(0, 60) {
        // Lengths near the 4096-byte limit for name and value together.
        0..=2 => {
            let name = rng.range(0, 5);
            out.extend(vec![b'n'; name]);
            out.push(b'=');
            out.extend(vec![b'v'; rng.range(4090, 4100) - name]);
        }
        _ => {
            out.extend(rng.text(&["name", "a", " ", "\t"], 2));
            if !rng.one_in(6) {
                out.push(b'=');
            }
            out.extend(rng.text(&["value", "1", " ", "=", "\"x\"", ","], 3));
        }
    }
    for _ in 0..rng.range(0, 5) {
        out.extend_from_slice(rng.pick(&[";", "; ", " ; "]).as_bytes());
        let name = rng.pick(ATTRIBUTES).to_string();
        out.extend_from_slice(
            match rng.range(0, 3) {
                0 => name.to_lowercase().into_bytes(),
                1 => name.to_uppercase().into_bytes(),
                _ => name.into_bytes(),
            }
            .as_slice(),
        );
        if !rng.one_in(4) {
            out.push(b'=');
            if rng.one_in(60) {
                // Near the 1024-byte limit for attribute values.
                out.extend(vec![b'x'; rng.range(1020, 1028)]);
            } else {
                let words = [
                    "Lax", "None", "strict", "High", "low", "/a", "100", " ", "\"", ".b.c",
                ];
                out.extend(rng.text(&words, 2));
            }
        }
    }
    out
}

fn date(rng: &mut Rng) -> Vec<u8> {
    if rng.one_in(3) {
        return rng.text(DATES, 12);
    }
    let year = match rng.range(0, 5) {
        0 => rng.range(0, 120),
        1 => rng.range(1595, 1610),
        2 => rng.range(0, 99_999),
        _ => rng.range(1960, 2050),
    };
    let day = rng.range(0, 32);
    let month = rng.pick(&[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]);
    let (h, m, s) = (rng.range(0, 24), rng.range(0, 60), rng.range(0, 60));
    match rng.range(0, 3) {
        0 => format!("Wed, {day:02} {month} {year} {h:02}:{m:02}:{s:02} GMT"),
        1 => format!("Wednesday, {day}-{month}-{year:02} {h}:{m}:{s} GMT"),
        2 => format!("{month} {day} {h:02}:{m:02}:{s:02} {year}"),
        _ => format!("{year} {month} {day} {h:02}:{m:02}:{s:02}"),
    }
    .into_bytes()
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 1, 2, 2]);
    let mut out = vec![mode];
    match mode {
        0 => {
            let line = cookie_line(rng);
            put_block(&mut out, &line);
            if rng.one_in(2) {
                for _ in 0..rng.range(1, 6) {
                    out.push(rng.range(0, 10) as u8);
                    let text = if rng.one_in(3) {
                        Vec::new()
                    } else {
                        rng.text(WORDS, 2)
                    };
                    put_block(&mut out, &text);
                }
            }
        }
        1 => {
            for _ in 0..2 {
                let text = if rng.one_in(40) {
                    vec![b'x'; rng.range(1020, 4100)]
                } else {
                    rng.text(WORDS, 4)
                };
                put_block(&mut out, &text);
            }
        }
        _ => out.extend(date(rng)),
    }
    out
}

fn dump_status(exclusion: Option<ExclusionReason>, long_attribute: bool, out: &mut Out) {
    let is = |reason| exclusion == Some(reason);
    out.f("include", exclusion.is_none());
    out.f("no_content", is(ExclusionReason::NoCookieContent));
    out.f("too_long", is(ExclusionReason::NameValuePairExceedsMaxSize));
    out.f("bad_character", is(ExclusionReason::DisallowedCharacter));
    out.f("long_attribute", long_attribute);
}

fn dump(cookie: &ParsedCookie, out: &mut Out) {
    out.f("valid", cookie.is_valid());
    let kind = cookie
        .nameless_cookie_line_parse_type()
        .map_or(-1, |t| match t {
            NamelessCookieLineParseType::BareToken => 0,
            NamelessCookieLineParseType::BareTokenMatchingAttributeName => 1,
            NamelessCookieLineParseType::EqualsPrecedingToken => 2,
            NamelessCookieLineParseType::NamelessWithAmbiguousValue => 3,
        });
    out.f("type", kind);
    if !cookie.is_valid() {
        return;
    }
    out.accept();
    out.hex("name", cookie.name());
    out.hex("value", cookie.value());
    let attributes = [
        ("path", cookie.path()),
        ("domain", cookie.domain()),
        ("expires", cookie.expires()),
        ("max_age", cookie.max_age()),
    ];
    for (name, value) in attributes {
        if let Some(value) = value {
            out.hex(name, value);
        }
    }
    out.f("secure", cookie.is_secure());
    out.f("http_only", cookie.is_http_only());
    out.f("partitioned", cookie.is_partitioned());
    let (same_site, string) = cookie.same_site();
    let same_site = match same_site {
        CookieSameSite::Unspecified => -1,
        CookieSameSite::NoRestriction => 0,
        CookieSameSite::Lax => 1,
        CookieSameSite::Strict => 2,
    };
    out.f("same_site", same_site);
    let string = match string {
        CookieSameSiteString::Unspecified => 0,
        CookieSameSiteString::EmptyString => 1,
        CookieSameSiteString::Unrecognized => 2,
        CookieSameSiteString::Lax => 3,
        CookieSameSiteString::Strict => 4,
        CookieSameSiteString::None => 5,
        CookieSameSiteString::Extended => 6,
    };
    out.f("same_site_string", string);
    let priority = match cookie.priority() {
        CookiePriority::Low => 0,
        CookiePriority::Medium => 1,
        CookiePriority::High => 2,
    };
    out.f("priority", priority);
    out.f("attributes", cookie.number_of_attributes());
    cookie.for_each_attribute(|name, value| {
        out.hex("attribute", name);
        out.hex("value", value);
        true
    });
    out.hex("line", cookie.to_cookie_line());
}

fn set(cookie: &mut ParsedCookie, op: u8, text: &[u8]) -> bool {
    let flag = !text.is_empty();
    match op % 11 {
        0 => cookie.set_name(text),
        1 => cookie.set_value(text),
        2 => cookie.set_path(text),
        3 => cookie.set_domain(text),
        4 => cookie.set_expires(text),
        5 => cookie.set_max_age(text),
        6 => cookie.set_is_secure(flag),
        7 => cookie.set_is_http_only(flag),
        8 => cookie.set_same_site(text),
        9 => cookie.set_priority(text),
        _ => cookie.set_is_partitioned(flag),
    }
}

fn lines(input: &mut In, out: &mut Out) {
    let mut cookie = ParsedCookie::new(input.block());
    let status = cookie.status();
    let long = status.has_warning(WarningReason::AttributeValueExceedsMaxSize);
    dump_status(status.exclusion_reason(), long, out);
    dump(&cookie, out);
    while !input.is_empty() {
        let op = input.u8();
        out.f("set", set(&mut cookie, op, input.block()));
        dump(&cookie, out);
    }
}

fn pieces(input: &mut In, out: &mut Out) {
    let name = input.block();
    let value = input.block();
    out.f("terminator", ParsedCookie::find_first_terminator(name));
    out.hex("token", ParsedCookie::parse_token_string(name));
    out.hex("value", ParsedCookie::parse_value_string(value));
    out.f("matches", ParsedCookie::value_matches_parsed_value(value));
    out.f("valid_name", ParsedCookie::is_valid_cookie_name(name));
    out.f("valid_value", ParsedCookie::is_valid_cookie_value(value));
    out.f(
        "char_set",
        ParsedCookie::cookie_attribute_value_has_valid_char_set(value),
    );
    out.f(
        "size",
        ParsedCookie::cookie_attribute_value_has_valid_size(value),
    );
    let pair = ParsedCookie::is_valid_cookie_name_value_pair(name, value);
    if pair.is_ok() {
        out.accept();
    }
    out.f("valid_pair", pair.is_ok());
    dump_status(pair.err(), false, out);
}

fn dates(input: &mut In, out: &mut Out) {
    let time = parse_cookie_expiration_time(input.rest());
    out.f("ok", time.is_some());
    if let Some(time) = time {
        out.accept();
        out.f("time", time);
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 3 {
        0 => lines(input, out),
        1 => pieces(input, out),
        _ => dates(input, out),
    }
}
