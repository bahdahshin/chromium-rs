// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_response_headers_unittest.cc`.

use super::*;
use chromium_base::time::TimeDelta;

/// Parses `Tue, 07 Aug 2007 23:10:55 GMT`, the only form in the tests. The time
/// zone is ignored, as these tests use GMT.
fn parse_time(text: &[u8]) -> Option<Time> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts: Vec<&str> = std::str::from_utf8(text).ok()?.split_whitespace().collect();
    let [_, day, month, year, clock, ..] = parts[..] else {
        return None;
    };
    let day: i64 = day.parse().ok()?;
    let month = MONTHS.iter().position(|m| *m == month)? as i64;
    let year: i64 = year.parse().ok()?;
    let clock: Vec<i64> = clock
        .split(':')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let [hour, minute, second] = clock[..] else {
        return None;
    };
    // Days since 1970, with the year starting in March.
    let (y, m) = if month < 2 {
        (year - 1, month + 10)
    } else {
        (year, month - 2)
    };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719_468;
    Some(Time::from_time_t(
        days * 86400 + hour * 3600 + minute * 60 + second,
    ))
}

/// Implements `ResponseHeadersDeps` for a type, with a simple date parser and
/// no MIME parser.
macro_rules! test_deps {
    ($name:ident, $immutable:expr) => {
        struct $name;

        impl ResponseHeadersDeps for $name {
            fn time_from_utc_string(&self, text: &[u8]) -> Option<Time> {
                parse_time(text)
            }
            fn time_from_string(&self, text: &[u8]) -> Option<Time> {
                parse_time(text)
            }
            fn parse_content_type(
                &self,
                _value: &[u8],
                _mime_type: &mut Vec<u8>,
                _charset: &mut Vec<u8>,
                _had_charset: &mut bool,
            ) {
            }
            fn cache_control_immutable_enabled(&self) -> bool {
                $immutable
            }
            fn record_enumeration(
                &self,
                _histogram: &str,
                _sample: HttpStatusCode,
                _boundary: HttpStatusCode,
            ) {
            }
        }
    };
}

test_deps!(TestDeps, false);
test_deps!(ImmutableDeps, true);

/// Same as `HeadersToRaw()`: each `\n` becomes NUL, and a trailing NUL is
/// added when there is any text.
fn headers_to_raw(text: &str) -> Vec<u8> {
    let mut raw: Vec<u8> = text
        .bytes()
        .map(|b| if b == b'\n' { 0 } else { b })
        .collect();
    if !raw.is_empty() {
        raw.push(0);
    }
    raw
}

fn parse(text: &str) -> HttpResponseHeaders {
    HttpResponseHeaders::new(&TestDeps, &headers_to_raw(text))
}

/// Same as `test::HttpResponseHeadersToSimpleString()`: the status line, then
/// one `name: value` line per header, each ending with `\n`.
fn to_simple_string(headers: &HttpResponseHeaders) -> String {
    let mut out = String::from_utf8_lossy(&headers.get_status_line()).into_owned();
    out.push('\n');
    let mut iter = 0usize;
    while let Some((name, value)) = headers.enumerate_header_lines(&mut iter) {
        out.push_str(&String::from_utf8_lossy(&name));
        out.push_str(": ");
        out.push_str(&String::from_utf8_lossy(&value));
        out.push('\n');
    }
    out
}

/// Same as `EscapeForPrinting()`, used to compare the strings in the test.
fn escape_for_printing(text: &str) -> String {
    text.replace(' ', "_").replace('\n', "\\")
}

struct CommonCase {
    raw: &'static str,
    expected: &'static str,
    version: (u32, u32),
    code: i32,
    status_text: &'static str,
}

const COMMON_CASES: &[CommonCase] = &[
    CommonCase {
        raw: "HTTP/1.1    202   Accepted  \nContent-TYPE  : text/html; charset=utf-8  \nSet-Cookie: a \nSet-Cookie:   b \n",
        expected: "HTTP/1.1 202 Accepted\nContent-TYPE: text/html; charset=utf-8\nSet-Cookie: a\nSet-Cookie: b\n",
        version: (1, 1), code: 202, status_text: "Accepted",
    },
    CommonCase {
        raw: "HTTP/1.1    202   Accepted  \n  Content-TYPE  : text/html; charset=utf-8  \nSet-Cookie: a \nSet-Cookie:   b \n",
        expected: "HTTP/1.1 202 Accepted\nSet-Cookie: a\nSet-Cookie: b\n",
        version: (1, 1), code: 202, status_text: "Accepted",
    },
    CommonCase {
        raw: "HTTP/1.0 404 Not   found  \n",
        expected: "HTTP/1.0 404 Not   found\n",
        version: (1, 0), code: 404, status_text: "Not   found",
    },
    CommonCase {
        raw: "HTTP/1.1 200 OK\nHeader1 :          \nHeader2: \nHeader3:\nHeader4\nHeader5    :\n",
        expected: "HTTP/1.1 200 OK\nHeader1: \nHeader2: \nHeader3: \nHeader5: \n",
        version: (1, 1), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "hTtP/0.9 201\nContent-TYPE: text/html; charset=utf-8\n",
        expected: "HTTP/1.0 201\nContent-TYPE: text/html; charset=utf-8\n",
        version: (1, 0), code: 201, status_text: "",
    },
    CommonCase {
        raw: "hTtP/0.9 200 OK\n",
        expected: "HTTP/0.9 200 OK\n",
        version: (0, 9), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "HTTP/1.1 201\nContent-TYPE: text/html; charset=utf-8\n",
        expected: "HTTP/1.1 201\nContent-TYPE: text/html; charset=utf-8\n",
        version: (1, 1), code: 201, status_text: "",
    },
    CommonCase {
        raw: "SCREWED_UP_STATUS_LINE\nContent-TYPE: text/html; charset=utf-8\n",
        expected: "HTTP/1.0 200 OK\nContent-TYPE: text/html; charset=utf-8\n",
        version: (1, 0), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "Foo bar.",
        expected: "HTTP/1.0 200\n",
        version: (1, 0), code: 200, status_text: "",
    },
    CommonCase {
        raw: "HTTP/1.1 -1  Unknown\n",
        expected: "HTTP/1.1 200\n",
        version: (1, 1), code: 200, status_text: "",
    },
    CommonCase {
        raw: "",
        expected: "HTTP/1.0 200 OK\n",
        version: (1, 0), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "HTTP/1.1    202   Accepted  \nfoo: bar\n: a \n : b\nbaz: blat \n",
        expected: "HTTP/1.1 202 Accepted\nfoo: bar\nbaz: blat\n",
        version: (1, 1), code: 202, status_text: "Accepted",
    },
    CommonCase {
        raw: "HTTP/1.1    202   Accepted  \nfoo:   \nbar:\nbaz: blat \nzip:\n",
        expected: "HTTP/1.1 202 Accepted\nfoo: \nbar: \nbaz: blat\nzip: \n",
        version: (1, 1), code: 202, status_text: "Accepted",
    },
    CommonCase {
        raw: "\n   \n",
        expected: "HTTP/1.0 200 OK\n",
        version: (1, 0), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "HTTP/1.1 200 OK\nSet-Cookie: x=1\nSet-Cookie: y=2\n",
        expected: "HTTP/1.1 200 OK\nSet-Cookie: x=1\nSet-Cookie: y=2\n",
        version: (1, 1), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "HTTP/1.1 200 OK\nCache-control: private\ncache-Control: no-store\n",
        expected: "HTTP/1.1 200 OK\nCache-control: private\ncache-Control: no-store\n",
        version: (1, 1), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "HTTP/1.1 200 OK\nCache-Control: private, no-store\n",
        expected: "HTTP/1.1 200 OK\nCache-Control: private, no-store\n",
        version: (1, 1), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: " 200 Yes\n",
        expected: "HTTP/1.0 200 Yes\n",
        version: (1, 0), code: 200, status_text: "Yes",
    },
    CommonCase {
        raw: "HTTP\n",
        expected: "HTTP/1.0 200 OK\n",
        version: (1, 0), code: 200, status_text: "OK",
    },
    CommonCase {
        raw: "HTTP 404 No\n",
        expected: "HTTP/1.0 404 No\n",
        version: (1, 0), code: 404, status_text: "No",
    },
    CommonCase {
        raw: "HTTP/1 304 Not Friday\n",
        expected: "HTTP/1.0 304 Not Friday\n",
        version: (1, 0), code: 304, status_text: "Not Friday",
    },
    CommonCase {
        raw: "HTTP/234.01 204 Nothing here\n",
        expected: "HTTP/2.0 204 Nothing here\n",
        version: (2, 0), code: 204, status_text: "Nothing here",
    },
    CommonCase {
        raw: "HTTP/1 302.1 Bad parse\n",
        expected: "HTTP/1.1 302 .1 Bad parse\n",
        version: (1, 1), code: 302, status_text: ".1 Bad parse",
    },
    CommonCase {
        raw: "HTTP/1 410 Gone in 0.1 seconds\n",
        expected: "HTTP/1.1 410 Gone in 0.1 seconds\n",
        version: (1, 1), code: 410, status_text: "Gone in 0.1 seconds",
    },
    CommonCase {
        raw: "HTTP/1.1 426Smush\n",
        expected: "HTTP/1.1 426 Smush\n",
        version: (1, 1), code: 426, status_text: "Smush",
    },
    CommonCase {
        raw: "HTTP/1.1\t500 204 Bad\n",
        expected: "HTTP/1.1 204 Bad\n",
        version: (1, 1), code: 204, status_text: "Bad",
    },
    CommonCase {
        raw: "HTTP/1.1ignored 201 Not ignored\n",
        expected: "HTTP/1.1 201 Not ignored\n",
        version: (1, 1), code: 201, status_text: "Not ignored",
    },
    CommonCase {
        raw: "HTTP/1.1 501\tStatus\t\n",
        expected: "HTTP/1.1 501 \tStatus\t\n",
        version: (1, 1), code: 501, status_text: "\tStatus\t",
    },
    CommonCase {
        raw: "HTTP/1.1 0 Zero\n",
        expected: "HTTP/1.1 0 Zero\n",
        version: (1, 1), code: 0, status_text: "Zero",
    },
    CommonCase {
        raw: "HTTP/1.1 20230904 Monday\n",
        expected: "HTTP/1.1 20230904 Monday\n",
        version: (1, 1), code: 20230904, status_text: "Monday",
    },
    CommonCase {
        raw: "HTTP/1.1 9123456789 Overflow\n",
        expected: "HTTP/1.1 9123456789 Overflow\n",
        version: (1, 1), code: 2147483647, status_text: "Overflow",
    },
];

#[test]
fn common_response_headers_table() {
    for case in COMMON_CASES {
        let parsed = parse(case.raw);
        let simple = escape_for_printing(&to_simple_string(&parsed));
        let expected = escape_for_printing(case.expected);
        assert_eq!(expected, simple, "raw: {:?}", case.raw);
        assert_eq!(
            parsed.get_http_version(),
            HttpVersion::new(case.version.0 as u16, case.version.1 as u16),
            "raw: {:?}",
            case.raw
        );
        assert_eq!(case.code, parsed.response_code(), "raw: {:?}", case.raw);
        assert_eq!(
            case.status_text.as_bytes(),
            parsed.get_status_text().as_slice(),
            "raw: {:?}",
            case.raw
        );
    }
}

struct PersistCase {
    options: PersistOptions,
    raw: &'static str,
    expected: &'static str,
}

const PERSIST_CASES: &[PersistCase] = &[
    PersistCase {
        options: PERSIST_ALL,
        raw: "HTTP/1.1 200 OK\nCache-control:private\ncache-Control:no-store\n",
        expected: "HTTP/1.1 200 OK\nCache-control: private\ncache-Control: no-store\n",
    },
    PersistCase {
        options: PERSIST_SANS_HOP_BY_HOP,
        raw: "HTTP/1.1 200 OK\nconnection: keep-alive\nserver: blah\n",
        expected: "HTTP/1.1 200 OK\nserver: blah\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE | PERSIST_SANS_HOP_BY_HOP,
        raw: "HTTP/1.1 200 OK\nfOo: 1\nFoo: 2\nTransfer-Encoding: chunked\nCoNnection: keep-alive\ncache-control: private, no-cache=\"foo\"\n",
        expected: "HTTP/1.1 200 OK\ncache-control: private, no-cache=\"foo\"\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private,no-cache=\"foo, bar\"\nbar",
        expected: "HTTP/1.1 200 OK\nCache-Control: private,no-cache=\"foo, bar\"\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private,no-cache=foo\n",
        expected: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private,no-cache=foo\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\n",
        expected: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\"\"\n",
        expected: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\"\"\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache='foo'\n",
        expected: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache='foo'\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\"foo\n",
        expected: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\"foo\n",
    },
    PersistCase {
        options: PERSIST_SANS_NON_CACHEABLE,
        raw: "HTTP/1.1 200 OK\nFoo: 2\nCache-Control: private, no-cache=\" foo\t, bar\"\n",
        expected: "HTTP/1.1 200 OK\nCache-Control: private, no-cache=\" foo\t, bar\"\n",
    },
    PersistCase {
        options: PERSIST_ALL,
        raw: "HTTP/1.1 200 OK\nFoo: 1\nBar: 2\nFoo: 3\n",
        expected: "HTTP/1.1 200 OK\nFoo: 1\nBar: 2\nFoo: 3\n",
    },
    PersistCase {
        options: PERSIST_ALL,
        raw: "HTTP/1.1 200 OK\nFoo: 1, 3\nBar: 2\nFoo: 4\n",
        expected: "HTTP/1.1 200 OK\nFoo: 1, 3\nBar: 2\nFoo: 4\n",
    },
    PersistCase {
        options: PERSIST_SANS_COOKIES,
        raw: "HTTP/1.1 200 OK\nSet-Cookie: foo=bar; httponly\nSet-Cookie: bar=foo\nBar: 1\nSet-Cookie2: bar2=foo2\n",
        expected: "HTTP/1.1 200 OK\nBar: 1\n",
    },
    PersistCase {
        options: PERSIST_SANS_COOKIES,
        raw: "HTTP/1.1 200 OK\nSet-Cookie: foo=bar\nFoo: 2\nClear-Site-Data: \"cookies\"\nBar: 3\n",
        expected: "HTTP/1.1 200 OK\nFoo: 2\nBar: 3\n",
    },
    PersistCase {
        options: PERSIST_ALL,
        raw: "HTTP/1.1 200 OK\nContent-Length: 450   \nContent-Encoding: gzip\n",
        expected: "HTTP/1.1 200 OK\nContent-Length: 450\nContent-Encoding: gzip\n",
    },
    PersistCase {
        options: PERSIST_RAW,
        raw: "HTTP/1.1 200 OK\nContent-Length: 450   \nContent-Encoding: gzip\n",
        expected: "HTTP/1.1 200 OK\nContent-Length: 450\nContent-Encoding: gzip\n",
    },
    PersistCase {
        options: PERSIST_SANS_SECURITY_STATE,
        raw: "HTTP/1.1 200 OK\nStrict-Transport-Security: max-age=1576800\nBar: 1\n",
        expected: "HTTP/1.1 200 OK\nBar: 1\n",
    },
];

#[test]
fn persistence_table() {
    for case in PERSIST_CASES {
        let parsed1 = parse(case.raw);
        let mut pickle = Pickle::new();
        parsed1.persist(&mut pickle, case.options);
        let mut iter = pickle.iter();
        let parsed2 = HttpResponseHeaders::from_pickle_iterator(&mut iter);
        assert_eq!(
            case.expected,
            to_simple_string(&parsed2),
            "raw: {:?}",
            case.raw
        );
    }
}

#[test]
fn enumerate_header_coalesced() {
    let parsed = parse(
        "HTTP/1.1 200 OK\nCache-control:,,private , no-cache=\"set-cookie,server\",\ncache-Control: no-store\ncache-Control:\n",
    );
    let mut iter = 0usize;
    let expect = |iter: &mut usize, want: Option<&str>| {
        let got = parsed.enumerate_header(Some(iter), b"cache-control");
        assert_eq!(want.map(|s| s.as_bytes()), got);
    };
    expect(&mut iter, Some(""));
    expect(&mut iter, Some(""));
    expect(&mut iter, Some("private"));
    expect(&mut iter, Some("no-cache=\"set-cookie,server\""));
    expect(&mut iter, Some(""));
    expect(&mut iter, Some("no-store"));
    expect(&mut iter, Some(""));
    expect(&mut iter, None);

    let mut iter = 0usize;
    let mut value = Vec::new();
    let want = [
        "",
        "",
        "private",
        "no-cache=\"set-cookie,server\"",
        "",
        "no-store",
        "",
    ];
    for w in want {
        assert!(parsed.enumerate_header_value(Some(&mut iter), b"cache-control", &mut value));
        assert_eq!(w.as_bytes(), value.as_slice());
    }
    assert!(!parsed.enumerate_header_value(Some(&mut iter), b"cache-control", &mut value));
}

#[test]
fn enumerate_header_challenge() {
    let parsed = parse(
        "HTTP/1.1 401 OK\nWWW-Authenticate:Digest realm=foobar, nonce=x, domain=y\nWWW-Authenticate:Basic realm=quatar\n",
    );
    let mut iter = 0usize;
    assert_eq!(
        Some(&b"Digest realm=foobar, nonce=x, domain=y"[..]),
        parsed.enumerate_header(Some(&mut iter), b"WWW-Authenticate")
    );
    assert_eq!(
        Some(&b"Basic realm=quatar"[..]),
        parsed.enumerate_header(Some(&mut iter), b"WWW-Authenticate")
    );
    assert_eq!(
        None,
        parsed.enumerate_header(Some(&mut iter), b"WWW-Authenticate")
    );
}

#[test]
fn age_values() {
    // Same as the GetAgeValue* tests: only a valid, non-negative integer is an
    // age, and a leading plus sign or junk is not.
    let check = |raw: &str, want: Option<i64>| {
        let parsed = parse(raw);
        assert_eq!(
            want,
            parsed.get_age_value().map(TimeDelta::in_secs),
            "raw: {raw:?}"
        );
    };
    check("HTTP/1.1 200 OK\nAge: 10\n", Some(10));
    check("HTTP/1.1 200 OK\nAge: 0\n", Some(0));
    check("HTTP/1.1 200 OK\nAge: bogus\n", None);
    check("HTTP/1.1 200 OK\nAge: -1\n", None);
    check("HTTP/1.1 200 OK\nAge: +1\n", None);
}

#[test]
fn max_age_values() {
    let check = |cache_control: &str, want: Option<i64>| {
        let parsed = parse(&format!(
            "HTTP/1.1 200 OK\nCache-Control: {cache_control}\n"
        ));
        assert_eq!(
            want,
            parsed.get_max_age_value().map(TimeDelta::in_secs),
            "cc: {cache_control:?}"
        );
    };
    check("max-age=10", Some(10));
    check("max-age", None);
    check("max-age = 10", None);
    check("max-age=-10", None);
    check("MAX-AGE=10", Some(10));
    check("max-age=10, max-age=20", Some(10));
}

#[test]
fn strictly_equals_and_builder_round_trip() {
    let a = parse("HTTP/1.1 200 OK\nFoo: bar\n");
    let b = parse("HTTP/1.1 200 OK\nFoo: bar\n");
    assert!(a.strictly_equals(&b));
    let c = parse("HTTP/1.0 200 OK\nFoo: bar\n");
    assert!(!a.strictly_equals(&c));
}

#[test]
fn try_to_create_rejects_embedded_nul() {
    assert!(
        HttpResponseHeaders::try_to_create(&TestDeps, b"HTTP/1.1 200 OK\0\nFoo: bar\0").is_none()
    );
}

// The tables of the C++ file.

mod cases;

use chromium_base::value::Value as JsonValue;

fn parse_bytes(text: &[u8]) -> HttpResponseHeaders {
    let mut raw: Vec<u8> = text
        .iter()
        .map(|&b| if b == b'\n' { 0 } else { b })
        .collect();
    if !raw.is_empty() {
        raw.push(0);
    }
    HttpResponseHeaders::new(&TestDeps, &raw)
}

fn simple(headers: &HttpResponseHeaders) -> Vec<u8> {
    to_simple_string(headers).into_bytes()
}

fn time(text: &str) -> Time {
    parse_time(text.as_bytes()).expect("the time is valid")
}

fn time_bytes(text: &[u8]) -> Time {
    parse_time(text).expect("the time is valid")
}

fn with_cache_control(value: &[u8]) -> HttpResponseHeaders {
    let mut text = b"HTTP/1.1 200 OK\nCache-Control: ".to_vec();
    text.extend_from_slice(value);
    text.push(b'\n');
    parse_bytes(&text)
}

#[test]
fn enumerate_header_date_valued() {
    let parsed = parse(
        "HTTP/1.1 200 OK\nDate: Tue, 07 Aug 2007 23:10:55 GMT\nLast-Modified: Wed, 01 Aug 2007 23:23:45 GMT\n",
    );
    for (name, expected) in [
        (
            b"date".as_slice(),
            b"Tue, 07 Aug 2007 23:10:55 GMT".as_slice(),
        ),
        (b"last-modified", b"Wed, 01 Aug 2007 23:23:45 GMT"),
    ] {
        assert_eq!(parsed.enumerate_header(None, name), Some(expected));
        let mut value = Vec::new();
        assert!(parsed.enumerate_header_value(None, name, &mut value));
        assert_eq!(value, expected);
    }
}

#[test]
fn time_valued_headers() {
    let parsed =
        parse("HTTP/1.1 200 OK\nDate: Tue, 07 Aug 2007 23:10:55\nLast-Modified: bad\nExpires: 0\n");
    assert_eq!(
        parsed.get_date_value(&TestDeps),
        Some(time("Tue, 07 Aug 2007 23:10:55 GMT"))
    );
    assert_eq!(parsed.get_last_modified_value(&TestDeps), None);
    assert_eq!(
        parsed.get_expires_value(&TestDeps),
        Some(Time::from_origin(TimeDelta::MIN))
    );
}

/// `ContentTypeTest`, for the joined header value. The MIME type and the charset
/// need `HttpUtil::ParseContentType`, which is not ported.
#[test]
fn content_type_joined_value() {
    for (headers, _, _, _, _, all) in cases::MIME_TYPE_TESTS {
        let parsed = parse_bytes(headers);
        assert_eq!(
            parsed.get_normalized_header(b"content-type").as_deref(),
            Some(*all)
        );
    }
}

#[test]
fn requires_validation() {
    for (headers, expected) in cases::REQUIRES_VALIDATION_TESTS {
        let actual = parse_bytes(headers).requires_validation(
            &TestDeps,
            time("Wed, 28 Nov 2007 00:40:09 GMT"),
            time("Wed, 28 Nov 2007 00:40:12 GMT"),
            time("Wed, 28 Nov 2007 00:45:20 GMT"),
        );
        assert_eq!(actual, *expected, "{}", String::from_utf8_lossy(headers));
    }
}

#[test]
fn update() {
    for (original, new, expected) in cases::UPDATE_TESTS {
        let mut parsed = parse_bytes(original);
        parsed.update(&parse_bytes(new));
        assert_eq!(simple(&parsed), *expected);
    }
}

#[test]
fn enumerate_header_lines() {
    for (headers, expected) in cases::ENUMERATE_HEADER_TESTS {
        let parsed = parse_bytes(headers);
        let mut lines = Vec::new();
        let mut iter = 0;
        while let Some((name, value)) = parsed.enumerate_header_lines(&mut iter) {
            lines.extend_from_slice(&[&name[..], b": ", &value, b"\n"].concat());
        }
        assert_eq!(lines, *expected);
    }
}

#[test]
fn is_redirect() {
    for (headers, expected_location, expected) in cases::IS_REDIRECT_TESTS {
        let mut location = Vec::new();
        assert_eq!(
            parse_bytes(headers).is_redirect(Some(&mut location)),
            *expected
        );
        assert_eq!(location, *expected_location);
    }
}

#[test]
fn has_storage_access_retry() {
    for (headers, origin, expected) in cases::STORAGE_ACCESS_RETRY_TESTS {
        assert_eq!(
            parse_bytes(headers).has_storage_access_retry_header(*origin),
            *expected,
            "{}",
            String::from_utf8_lossy(headers)
        );
    }
}

#[test]
fn get_content_length() {
    for (headers, expected) in cases::CONTENT_LENGTH_TESTS {
        let actual = parse_bytes(headers).get_content_length();
        assert_eq!(
            actual,
            expected.map(|n| n as u64),
            "{}",
            String::from_utf8_lossy(headers)
        );
    }
}

#[test]
fn get_int64_header_value() {
    for (headers, expected) in cases::INT64_HEADER_TESTS {
        let actual = parse_bytes(headers).get_int64_header_value(b"heaDer");
        assert_eq!(actual, *expected, "{}", String::from_utf8_lossy(headers));
    }
}

#[test]
fn get_content_range_for_206() {
    for (headers, expected, first, last, size) in cases::CONTENT_RANGE_TESTS {
        let (mut f, mut l, mut s) = (7, 7, 7);
        let actual = parse_bytes(headers).get_content_range_for_206(&mut f, &mut l, &mut s);
        assert_eq!((actual, f, l, s), (*expected, *first, *last, *size));
    }
}

#[test]
fn is_keep_alive() {
    for (headers, expected) in cases::KEEP_ALIVE_TESTS {
        assert_eq!(
            parse_bytes(headers).is_keep_alive(),
            *expected,
            "{}",
            String::from_utf8_lossy(headers)
        );
    }
}

#[test]
fn has_strong_validators() {
    for (headers, expected) in cases::STRONG_VALIDATORS_TESTS {
        let parsed = parse_bytes(headers);
        assert_eq!(parsed.has_strong_validators(&TestDeps), *expected);
        if *expected {
            assert!(parsed.has_validators(&TestDeps));
        }
    }
}

#[test]
fn has_validators() {
    for (headers, expected) in [
        ("HTTP/1.1 200 OK", false),
        ("HTTP/1.1 200 OK\netag: \"anything\"", true),
        (
            "HTTP/1.1 200 OK\nLast-Modified: Wed, 28 Nov 2007 00:40:10 GMT",
            true,
        ),
        ("HTTP/1.1 200 OK\netag: W/\"anything\"", true),
    ] {
        assert_eq!(parse(headers).has_validators(&TestDeps), expected);
    }
}

#[test]
fn get_normalized_header() {
    let parsed = parse("HTTP/1.1 200 OK\na:\nb: \nc:*\nd: *\ne:    \na: \nb:*\nc:\nd:*\na:\n");
    let get = |name: &[u8]| parsed.get_normalized_header(name);
    assert_eq!(get(b"a").as_deref(), Some(b", , ".as_slice()));
    assert_eq!(get(b"b").as_deref(), Some(b", *".as_slice()));
    assert_eq!(get(b"c").as_deref(), Some(b"*, ".as_slice()));
    assert_eq!(get(b"d").as_deref(), Some(b"*, *".as_slice()));
    assert_eq!(get(b"e").as_deref(), Some(b"".as_slice()));
    assert_eq!(get(b"f"), None);

    let parsed = parse(
        "HTTP/1.1 200 OK\na: foo, bar\nb: , foo, bar,\nc: ,,,\nd:  ,  ,  ,  \ne:\t,\t,\t,\t\na: ,",
    );
    let get = |name: &[u8]| parsed.get_normalized_header(name);
    assert_eq!(get(b"a").as_deref(), Some(b"foo, bar, ,".as_slice()));
    assert_eq!(get(b"b").as_deref(), Some(b", foo, bar,".as_slice()));
    assert_eq!(get(b"c").as_deref(), Some(b",,,".as_slice()));
    assert_eq!(get(b"d").as_deref(), Some(b",  ,  ,".as_slice()));
    assert_eq!(get(b"e").as_deref(), Some(b",\t,\t,".as_slice()));
    assert_eq!(get(b"f"), None);
}

fn three_line_headers() -> HttpResponseHeaders {
    let headers = HttpResponseHeaders::try_to_create(
        &TestDeps,
        b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\n",
    );
    (*headers.expect("there is no NUL")).clone()
}

#[test]
fn add_header() {
    let mut headers = three_line_headers();
    headers.add_header(b"Content-Length", b"450");
    let first = "HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 450\n";
    assert_eq!(to_simple_string(&headers), first);
    headers.add_header(b"Content-Length", b"   42    ");
    assert_eq!(
        to_simple_string(&headers),
        format!("{first}Content-Length: 42\n")
    );
}

#[test]
fn set_header() {
    let mut headers = three_line_headers();
    headers.set_header(b"Content-Length", b"450");
    headers.set_header(b"Content-Length", b"   42    ");
    assert_eq!(
        to_simple_string(&headers),
        "HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 42\n"
    );
    headers.set_header(b"connection", b"close");
    assert_eq!(
        to_simple_string(&headers),
        "HTTP/1.1 200 OK\nCache-control: max-age=10000\nContent-Length: 42\nconnection: close\n"
    );
}

#[test]
fn write_into_trace() {
    let headers = parse("HTTP/1.1 200 OK\nconnection: keep-alive\n");
    let mut header = Dict::new();
    header.insert(
        "name".to_string(),
        JsonValue::String("connection".to_string()),
    );
    header.insert(
        "value".to_string(),
        JsonValue::String("keep-alive".to_string()),
    );
    let mut expected = Dict::new();
    expected.insert("response_code".to_string(), JsonValue::Int(200));
    expected.insert(
        "headers".to_string(),
        JsonValue::List(vec![JsonValue::Dict(header)]),
    );
    assert_eq!(headers.write_into_trace(), expected);
}

#[test]
fn remove_headers() {
    for (original, name, expected) in cases::REMOVE_HEADER_TESTS {
        let mut parsed = parse_bytes(original);
        parsed.remove_header(name);
        assert_eq!(simple(&parsed), *expected);
    }
    for (original, names, expected) in cases::REMOVE_HEADERS_TESTS {
        let mut parsed = parse_bytes(original);
        parsed.remove_headers(names);
        assert_eq!(simple(&parsed), *expected);
    }
    for (original, name, value, expected) in cases::REMOVE_INDIVIDUAL_HEADER_TESTS {
        let mut parsed = parse_bytes(original);
        parsed.remove_header_line(name, value);
        assert_eq!(simple(&parsed), *expected);
    }
}

#[test]
fn replace_status() {
    for (original, status, expected) in cases::REPLACE_STATUS_TESTS {
        let mut parsed = parse_bytes(original);
        parsed.replace_status_line(status);
        assert_eq!(simple(&parsed), *expected);
    }
}

#[test]
fn update_with_new_range() {
    for (original, expected, expected_with_status) in cases::UPDATE_RANGE_TESTS {
        let range = HttpByteRange::bounded(3, 5);
        let mut parsed = parse_bytes(original);
        let length = parsed.get_content_length().expect("there is a length") as i64;
        parsed.update_with_new_range(&range, length, false);
        assert_eq!(simple(&parsed), *expected);
        parsed.update_with_new_range(&range, length, true);
        assert_eq!(simple(&parsed), *expected_with_status);
    }
}

#[test]
fn cache_control_values() {
    let max_age = |value: &[u8]| {
        with_cache_control(value)
            .get_max_age_value()
            .map(TimeDelta::in_secs)
    };
    assert_eq!(max_age(b"nocache"), None);
    assert_eq!(max_age(b"max-age=,private"), None);
    assert_eq!(max_age(b"max-age= ,private"), None);
    assert_eq!(max_age(b"max-age=1 2"), None);
    assert_eq!(max_age(b"max-age=-7"), None);
    assert_eq!(max_age(b"max-age = 7"), None);
    assert_eq!(max_age(b"max-age= 7  "), Some(7));
    assert_eq!(max_age(b"max-age=10, max-age=20"), Some(10));
    assert_eq!(
        max_age(b"max-age10, max-age=now, max-age=20, max-age=30"),
        Some(20)
    );
    assert_eq!(max_age(b"Max-aGe=15"), Some(15));
    for (text, expected) in cases::MAX_AGE_TESTS {
        assert_eq!(max_age(&[b"max-age=", *text].concat()), *expected);
    }

    let stale = |value: &[u8]| {
        with_cache_control(value)
            .get_stale_while_revalidate_value()
            .map(TimeDelta::in_secs)
    };
    assert_eq!(stale(b"max-age=3600"), None);
    assert_eq!(stale(b"max-age=3600,stale-while-revalidate="), None);
    assert_eq!(stale(b"max-age=3600,stale-while-revalidate=true"), None);
    assert_eq!(
        stale(b"max-age=3600,stale-while-revalidate=7200"),
        Some(7200)
    );
    assert_eq!(
        stale(b"stale-while-revalidate=1,stale-while-revalidate=7200"),
        Some(1)
    );
}

#[test]
fn get_current_age() {
    for (headers, request, response, current, expected) in cases::CURRENT_AGE_TESTS {
        let age = parse_bytes(headers).get_current_age(
            &TestDeps,
            time_bytes(request),
            time_bytes(response),
            time_bytes(current),
        );
        assert_eq!(age.in_secs(), *expected);
    }
}

#[test]
fn builder() {
    for (major, minor) in [(1, 0), (1, 1), (2, 0)] {
        let version = HttpVersion::new(major, minor);
        let headers = Builder::new(version, b"200").build();
        assert_eq!(
            headers.get_status_line(),
            format!("HTTP/{major}.{minor} 200").into_bytes()
        );
        assert_eq!(headers.get_http_version(), version);
    }
    let version = HttpVersion::new(1, 1);
    for (status, line, code, text) in cases::BUILDER_STATUS_LINE_TESTS {
        let headers = Builder::new(version, status).build();
        assert_eq!(headers.get_status_line(), *line);
        assert_eq!(i64::from(headers.response_code()), *code);
        assert_eq!(headers.get_status_text(), *text);
    }
    for (added, expected) in cases::BUILDER_HEADERS_TESTS {
        let mut builder = Builder::new(version, b"200");
        for (name, value) in *added {
            builder.add_header(name, value);
        }
        assert_eq!(simple(&builder.build()), *expected);
    }
}

#[test]
#[should_panic(expected = "embedded NUL")]
fn builder_rejects_nul_in_value() {
    Builder::new(HttpVersion::new(1, 1), b"200")
        .add_header(b"a", b"b\0Set-Cookie:c")
        .build();
}

#[test]
#[should_panic(expected = "embedded NUL")]
fn builder_rejects_nul_in_status() {
    Builder::new(HttpVersion::new(1, 1), b"200 OK\0a:b").build();
}

#[test]
#[should_panic(expected = "embedded NUL")]
fn replace_status_line_rejects_nul() {
    three_line_headers().replace_status_line(b"HTTP/1.1 200 OK\0a:b");
}

#[test]
fn strictly_equals_mismatches() {
    let build = |minor, status: &[u8]| Builder::new(HttpVersion::new(1, minor), status).build();
    for (a, b) in [
        (build(0, b"200"), build(1, b"200")),
        (build(1, b"200"), build(1, b"404")),
        (build(1, b"200 OK"), build(1, b"200 NG")),
        (
            Arc::new(parse("HTTP/1.1 200\nPragma :None\n")),
            Arc::new(parse("HTTP/1.1 200\nPragma: None\n")),
        ),
    ] {
        assert!(!a.strictly_equals(&b));
        assert!(!b.strictly_equals(&a));
    }
}

#[test]
fn serialize_for_mojo_ipc_drops_cookie_headers() {
    let original = parse(
        "HTTP/1.1 200 OK\nSet-Cookie: foo=bar; httponly\nSet-Cookie: bar=foo\nBar: 1\nSet-Cookie2: bar2=foo2\n",
    );
    let actual = HttpResponseHeaders::new(&TestDeps, &original.serialize_for_mojo_ipc());
    assert_eq!(to_simple_string(&actual), "HTTP/1.1 200 OK\nBar: 1\n");
}

#[test]
fn freshness_lifetimes() {
    let check = |deps: &dyn ResponseHeadersDeps, lines: &str, freshness, staleness| {
        let text = format!("HTTP/1.1 200 OK\n{lines}\n\n");
        let headers = HttpResponseHeaders::new(deps, &assemble_raw_headers(text.as_bytes()));
        let lifetimes =
            headers.get_freshness_lifetimes(deps, time("Wed, 28 Nov 2007 00:40:12 GMT"));
        assert_eq!(
            lifetimes.freshness,
            TimeDelta::from_secs(freshness),
            "{lines}"
        );
        assert_eq!(
            lifetimes.staleness,
            TimeDelta::from_secs(staleness),
            "{lines}"
        );
    };
    let immutable = "Cache-Control: max-age=500, immutable\nPragma: no-cache";
    for (lines, freshness, staleness) in [
        (
            "Cache-Control: max-age10, max-age=8a0, max-age= 500, max-age=900",
            500,
            0,
        ),
        (
            "Cache-Control: max-age=300, stale-while-revalidate=600",
            300,
            600,
        ),
        (
            "Cache-Control: max-age=400, must-revalidate, stale-while-revalidate=200",
            400,
            0,
        ),
        ("Cache-Control: no-store", 0, 0),
        ("Cache-Control: no-cache", 0, 0),
        (immutable, 0, 0),
        (
            "Cache-Control: max-age=500, stale-while-revalidate=600, no-store",
            0,
            0,
        ),
    ] {
        check(&TestDeps, lines, freshness, staleness);
    }
    check(&ImmutableDeps, immutable, 500, 0);
}
